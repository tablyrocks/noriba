//! The heart of the terminal: a buffer + viewport model that follows the
//! Windows Terminal / iTerm / alacritty convention rather than the old
//! "fixed grid on top of a scrollback deque" split.
//!
//! ## Model
//!
//! One append-only `VecDeque<Row>` holds *every* row the shell has ever
//! written (subject to a per-user scrollback cap). The bottom
//! `viewport_rows` rows are the "live viewport" — what the shell believes
//! is its screen right now. Anything above that is historical scrollback.
//! Independently, the *user* has a `viewport_top` that says which row the
//! rendered window starts at; when `follow_live` is true it tracks the
//! live top automatically, and when the user scrolls up with the wheel or
//! Shift+PgUp we clear that flag and pin `viewport_top` in place.
//!
//! The cursor sits at absolute buffer coordinates
//! (`cursor_row`, `cursor_col`) and always lives inside the live viewport.
//! Shell-facing operations (CUP, CUU/CUD/CUF/CUB, EL, ED) are expressed in
//! *live-viewport-relative* coordinates and this module translates them
//! against `live_top()` on the way in and out.
//!
//! ## Why the rewrite
//!
//! The predecessor design kept a `Grid` (bounded rectangle) and a
//! `Scrollback` (VecDeque above it) as two separate structures. That model
//! forced `resize` to shuffle rows between the two containers to stay
//! bottom-aligned, which fought PSReadLine's own redraw logic on window
//! resize and looked nothing like the mainstream terminals users know.
//! Consolidating into one buffer makes the height change a viewport-only
//! operation that never touches the buffer, matching Windows Terminal's
//! visible behaviour exactly.

use crate::grid::{Cursor, Row};
use crate::{Attributes, Cell, Color, CursorStyle, Parser, ParserEvent};
use std::collections::VecDeque;
use unicode_width::UnicodeWidthChar;

/// Initial values Terminal uses when it doesn't yet have shell input to
/// derive them from. Fed by `noriba-config` at startup so users can steer
/// the default cursor and scrollback size via `config.toml`; tests keep
/// calling `Terminal::new` which quietly uses `TerminalDefaults::default()`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerminalDefaults {
    pub cursor_style: CursorStyle,
    pub cursor_blinking: bool,
    pub scrollback_lines: usize,
}

impl Default for TerminalDefaults {
    fn default() -> Self {
        Self {
            cursor_style: CursorStyle::Block,
            cursor_blinking: true,
            scrollback_lines: 10_000,
        }
    }
}

/// Parse the sub-parameters that follow SGR 38 or 48 (extended colour). The
/// first extra parameter selects the mode:
///
/// - `5;n`     -> 256-colour index `n` (2 extra params consumed)
/// - `2;r;g;b` -> 24-bit RGB (4 extra params consumed)
///
/// Returns `None` for anything else so the caller can keep scanning without
/// consuming garbage.
fn parse_extended_color(params: &[u16], start: usize) -> Option<(Color, usize)> {
    match params.get(start).copied()? {
        5 => {
            let n = params.get(start + 1).copied().unwrap_or(0).min(255) as u8;
            Some((Color::Indexed(n), 2))
        }
        2 => {
            let r = params.get(start + 1).copied().unwrap_or(0).min(255) as u8;
            let g = params.get(start + 2).copied().unwrap_or(0).min(255) as u8;
            let b = params.get(start + 3).copied().unwrap_or(0).min(255) as u8;
            Some((Color::Rgb(r, g, b), 4))
        }
        _ => None,
    }
}

pub struct Terminal {
    /// Every row the shell has produced, oldest first. The last
    /// `viewport_rows` entries are the live viewport (what the shell
    /// thinks is on screen); everything before that is scrollback.
    buffer: VecDeque<Row>,
    /// Absolute buffer index of the row the cursor sits on.
    /// Always within `[live_top, live_bottom]`.
    cursor_row: usize,
    /// Column position of the cursor within its row.
    cursor_col: u16,

    /// Grid width in cells.
    cols: u16,
    /// Height of the live viewport (and of what the user sees).
    viewport_rows: u16,

    /// Absolute buffer index of the row the *user's* viewport starts at.
    /// Equals `live_top()` when `follow_live` is true; smaller when the
    /// user is scrolled back into history.
    viewport_top: usize,
    /// When true, `viewport_top` is kept pinned to `live_top()` on every
    /// mutation. Any user-driven scroll clears the flag; typing / snapping
    /// back with `scroll_to_live` re-sets it.
    follow_live: bool,

    /// How many historical rows we retain above the live viewport before
    /// evicting the oldest. Never counts the live viewport itself.
    scrollback_capacity: usize,

    /// Attributes applied to any cell we print next.
    current_attrs: Attributes,
    current_fg: Color,
    current_bg: Color,
    parser: Parser,
    /// UTF-8 continuation buffer: printable bytes arrive one at a time from
    /// the parser, but a Japanese character (or any non-ASCII scalar) spans
    /// 2-4 of them. We accumulate here until the buffer decodes into one or
    /// more chars.
    utf8_buf: Vec<u8>,
    /// Tracks whether the shell has enabled xterm bracketed-paste mode (via
    /// `ESC[?2004h`). When true, callers pasting from the clipboard should
    /// wrap the payload with the `ESC[200~` / `ESC[201~` markers so the
    /// shell treats it as one atomic paste.
    bracketed_paste: bool,
    /// Latest window title requested via OSC 0 / 2.
    title: Option<String>,
    /// Count of BEL (0x07) receipts since the last `take_bell_events` call.
    bell_count: u64,
    /// Cursor shape, driven by DECSCUSR (`ESC[<n> q`).
    cursor_style: CursorStyle,
    /// Whether the cursor should blink; independent from `cursor_style`.
    cursor_blinking: bool,
}

impl Terminal {
    /// Convenience constructor using `TerminalDefaults::default()`. Kept for
    /// tests and callers that don't have a config to hand.
    pub fn new(cols: u16, viewport_rows: u16) -> Self {
        Self::with_defaults(cols, viewport_rows, TerminalDefaults::default())
    }

    /// Construct with an explicit set of initial values. The GUI passes the
    /// user's `config.toml`-derived defaults here.
    pub fn with_defaults(cols: u16, viewport_rows: u16, defaults: TerminalDefaults) -> Self {
        let cols = cols.max(1);
        let viewport_rows = viewport_rows.max(1);
        // Buffer starts exactly filled to viewport height; scrollback grows
        // as the shell writes past the bottom.
        let mut buffer =
            VecDeque::with_capacity(defaults.scrollback_lines + viewport_rows as usize);
        for _ in 0..viewport_rows {
            buffer.push_back(Row::blank(cols));
        }
        Self {
            buffer,
            cursor_row: 0,
            cursor_col: 0,
            cols,
            viewport_rows,
            viewport_top: 0,
            follow_live: true,
            scrollback_capacity: defaults.scrollback_lines,
            current_attrs: Attributes::default(),
            current_fg: Color::Default,
            current_bg: Color::Default,
            parser: Parser::new(),
            utf8_buf: Vec::with_capacity(4),
            bracketed_paste: false,
            title: None,
            bell_count: 0,
            cursor_style: defaults.cursor_style,
            cursor_blinking: defaults.cursor_blinking,
        }
    }

    // -------------------------------------------------------------------
    // Cheap accessors
    // -------------------------------------------------------------------

    /// Grid width in cells.
    pub fn cols(&self) -> u16 {
        self.cols
    }

    /// Height of the live viewport.
    pub fn viewport_rows(&self) -> u16 {
        self.viewport_rows
    }

    /// `(cols, viewport_rows)` — the shell's advertised screen size.
    pub fn dims(&self) -> (u16, u16) {
        (self.cols, self.viewport_rows)
    }

    /// Cursor position expressed relative to the *live viewport* (what
    /// the shell believes is on screen). `row = 0` is the top of the live
    /// viewport, never the top of what the user is looking at.
    pub fn cursor(&self) -> Cursor {
        let live_top = self.live_top();
        // Cursor is guaranteed to sit inside the live viewport by the
        // invariants; the subtraction is safe.
        let row = self.cursor_row.saturating_sub(live_top) as u16;
        Cursor {
            col: self.cursor_col,
            row,
        }
    }

    /// Cell at `(col, screen_row)` in *live-viewport* coordinates. Used
    /// by tests that reason about what the shell has drawn on screen;
    /// production rendering goes through `visible_row` instead so it can
    /// honour the user's scroll position.
    pub fn cell(&self, col: u16, screen_row: u16) -> Cell {
        assert!(col < self.cols, "column out of bounds");
        assert!(
            screen_row < self.viewport_rows,
            "screen row out of live viewport"
        );
        let idx = self.live_top() + screen_row as usize;
        self.buffer[idx].cells[col as usize]
    }

    /// Latest window title requested by the shell via OSC 0 / 2. `None`
    /// when no title has been set yet.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Consume and return the number of BEL (0x07) bytes received since
    /// the last call.
    pub fn take_bell_events(&mut self) -> u64 {
        std::mem::take(&mut self.bell_count)
    }

    /// True when the shell has enabled xterm bracketed-paste mode.
    pub fn bracketed_paste_active(&self) -> bool {
        self.bracketed_paste
    }

    /// Current cursor shape (default, config, or DECSCUSR).
    pub fn cursor_style(&self) -> CursorStyle {
        self.cursor_style
    }

    /// Whether the cursor should blink.
    pub fn cursor_blinking(&self) -> bool {
        self.cursor_blinking
    }

    // -------------------------------------------------------------------
    // Viewport / scrollback UI
    // -------------------------------------------------------------------

    /// Row the renderer should draw at screen position `screen_row`, or
    /// `None` if that position is past the end of the buffer (would only
    /// happen for degenerate states, since we keep buffer >= viewport
    /// rows).
    pub fn visible_row(&self, screen_row: u16) -> Option<&Row> {
        if screen_row >= self.viewport_rows {
            return None;
        }
        let idx = self.viewport_top + screen_row as usize;
        self.buffer.get(idx)
    }

    /// Cursor's position *within the user's viewport*, or `None` when the
    /// user has scrolled into history so the shell's caret is off-screen.
    /// Renderers use this to decide whether to draw the cursor at all.
    pub fn viewport_cursor(&self) -> Option<(u16, u16)> {
        if self.cursor_row < self.viewport_top {
            return None;
        }
        let rel = self.cursor_row - self.viewport_top;
        if rel >= self.viewport_rows as usize {
            return None;
        }
        Some((self.cursor_col, rel as u16))
    }

    /// Shift the user's viewport by `delta` rows. Positive `delta` walks
    /// into history (older rows come into view), negative `delta` walks
    /// back toward live. The result is clamped so the viewport never runs
    /// off either end. Once the viewport rejoins the live top, `follow_live`
    /// snaps back to `true` so new output continues to auto-scroll.
    pub fn scroll_by(&mut self, delta: i32) {
        let live_top = self.live_top() as i64;
        // history_top = 0: the very top of the buffer, oldest row on
        // screen.
        let new_top = (self.viewport_top as i64 - delta as i64).clamp(0, live_top);
        self.viewport_top = new_top as usize;
        self.follow_live = self.viewport_top as i64 == live_top;
    }

    /// Snap the viewport back to the live tail and re-enable auto-follow.
    /// Called from `App` after any key press that will be forwarded to
    /// the PTY — typing must always show the caller what the shell is
    /// actually doing.
    pub fn scroll_to_live(&mut self) {
        self.follow_live = true;
        self.viewport_top = self.live_top();
    }

    /// Whether the user's viewport is currently pinned to the live tail
    /// (`true`) or parked in scrollback (`false`).
    pub fn is_live(&self) -> bool {
        self.follow_live
    }

    /// Number of historical rows currently retained above the live
    /// viewport. `0` when the buffer is exactly viewport-sized.
    pub fn scrollback_len(&self) -> usize {
        self.live_top()
    }

    /// Historical row `index_from_bottom` steps above the live top.
    /// `0` = the newest historical row (just above the live viewport),
    /// `scrollback_len() - 1` = the oldest row still retained.
    pub fn scrollback_row(&self, index_from_bottom: usize) -> Option<&Row> {
        let live_top = self.live_top();
        if index_from_bottom >= live_top {
            return None;
        }
        self.buffer.get(live_top - 1 - index_from_bottom)
    }

    // -------------------------------------------------------------------
    // Feed & event dispatch
    // -------------------------------------------------------------------

    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if let Some(ev) = self.parser.advance(b) {
                self.handle_event(ev);
            }
        }
    }

    fn handle_event(&mut self, ev: ParserEvent) {
        match ev {
            ParserEvent::Print(b) => self.handle_print_byte(b),
            ParserEvent::Execute(b) => {
                self.utf8_buf.clear();
                match b {
                    0x08 => self.backspace(),
                    0x09 => self.tab(),
                    0x0a => self.line_feed(),
                    0x0d => self.carriage_return(),
                    0x07 => self.bell_count = self.bell_count.saturating_add(1),
                    _ => {}
                }
            }
            ParserEvent::Csi {
                params,
                intermediates,
                final_byte,
            } => {
                self.utf8_buf.clear();
                self.handle_csi(&params, &intermediates, final_byte);
            }
            ParserEvent::Osc { params } => {
                self.utf8_buf.clear();
                self.handle_osc(&params);
            }
        }
    }

    fn handle_print_byte(&mut self, b: u8) {
        // ASCII fast path — bypass the UTF-8 buffer entirely.
        if b < 0x80 && self.utf8_buf.is_empty() {
            self.print(b as char);
            return;
        }
        self.utf8_buf.push(b);
        match std::str::from_utf8(&self.utf8_buf) {
            Ok(s) => {
                let chars: Vec<char> = s.chars().collect();
                for c in chars {
                    self.print(c);
                }
                self.utf8_buf.clear();
            }
            Err(e) => {
                if e.error_len().is_some() || self.utf8_buf.len() >= 4 {
                    // Truly invalid, or we've already accumulated the max
                    // UTF-8 length; give up rather than deadlocking on the
                    // next byte.
                    self.utf8_buf.clear();
                }
            }
        }
    }

    /// Handle an OSC (Operating System Command). v0.1.0 recognises the
    /// title-setting family (`0`, `2`) and stores the new title on the
    /// terminal; other OSC kinds are ignored.
    fn handle_osc(&mut self, params: &[Vec<u8>]) {
        let Some(kind) = params.first() else {
            return;
        };
        let Some(value) = params.get(1) else {
            return;
        };
        if kind == b"0" || kind == b"2" {
            if let Ok(s) = std::str::from_utf8(value) {
                self.title = Some(s.to_string());
            }
        }
    }

    fn handle_csi(&mut self, params: &[u16], intermediates: &[u8], final_byte: u8) {
        // Private-mode CSIs (`ESC[?...h/l`) drive DEC/xterm modes.
        if intermediates == [b'?'] {
            self.handle_private_mode(params, final_byte);
            return;
        }
        // DECSCUSR (`ESC[<n> SP q`) selects cursor shape + blink.
        if intermediates == [b' '] && final_byte == b'q' {
            self.handle_decscusr(params);
            return;
        }
        let cols = self.cols;
        let viewport_rows = self.viewport_rows;
        let live_top = self.live_top();
        let live_bottom = live_top + viewport_rows as usize - 1;
        match final_byte {
            b'A' => {
                // CUU: cursor up N, bounded by the live-viewport top.
                let n = Self::param_or_default(params, 0, 1) as usize;
                let target = self.cursor_row.saturating_sub(n);
                self.cursor_row = target.max(live_top);
            }
            b'B' => {
                // CUD: cursor down N, bounded by the live-viewport bottom.
                let n = Self::param_or_default(params, 0, 1) as usize;
                self.cursor_row = (self.cursor_row + n).min(live_bottom);
            }
            b'C' => {
                let n = Self::param_or_default(params, 0, 1);
                self.cursor_col = (self.cursor_col + n).min(cols - 1);
            }
            b'D' => {
                let n = Self::param_or_default(params, 0, 1);
                self.cursor_col = self.cursor_col.saturating_sub(n);
            }
            b'H' | b'f' => {
                // CUP: 1-based, live-viewport relative.
                let row_1b = Self::param_or_default(params, 0, 1) as usize;
                let col_1b = Self::param_or_default(params, 1, 1);
                let row_off = row_1b.saturating_sub(1);
                self.cursor_row = (live_top + row_off).min(live_bottom);
                self.cursor_col = (col_1b.saturating_sub(1)).min(cols - 1);
            }
            b'J' => {
                let mode = params.first().copied().unwrap_or(0);
                self.erase_in_display(mode);
            }
            b'K' => {
                let mode = params.first().copied().unwrap_or(0);
                self.erase_in_line(mode);
            }
            b'm' => self.apply_sgr(params),
            _ => {}
        }
    }

    /// DECSCUSR mapping. `0`/`1` -> Blinking Block, `2` -> Steady Block,
    /// `3`/`4` -> Underscore (blinking / steady), `5`/`6` -> Bar. Unknown
    /// params leave the state alone.
    fn handle_decscusr(&mut self, params: &[u16]) {
        let n = params.first().copied().unwrap_or(0);
        let (style, blinking) = match n {
            0 | 1 => (CursorStyle::Block, true),
            2 => (CursorStyle::Block, false),
            3 => (CursorStyle::Underscore, true),
            4 => (CursorStyle::Underscore, false),
            5 => (CursorStyle::Bar, true),
            6 => (CursorStyle::Bar, false),
            _ => return,
        };
        self.cursor_style = style;
        self.cursor_blinking = blinking;
    }

    /// DEC/xterm private modes. Only bracketed paste (`?2004`) is acted on;
    /// everything else is quietly acknowledged.
    fn handle_private_mode(&mut self, params: &[u16], final_byte: u8) {
        let enable = match final_byte {
            b'h' => true,
            b'l' => false,
            _ => return,
        };
        for &p in params {
            if p == 2004 {
                self.bracketed_paste = enable;
            }
        }
    }

    fn apply_sgr(&mut self, params: &[u16]) {
        let params: Vec<u16> = if params.is_empty() {
            vec![0]
        } else {
            params.to_vec()
        };
        let mut i = 0;
        while i < params.len() {
            let p = params[i];
            match p {
                0 => {
                    self.current_attrs = Attributes::default();
                    self.current_fg = Color::Default;
                    self.current_bg = Color::Default;
                }
                1 => self.current_attrs.bold = true,
                3 => self.current_attrs.italic = true,
                4 => self.current_attrs.underline = true,
                7 => self.current_attrs.reverse = true,
                22 => self.current_attrs.bold = false,
                23 => self.current_attrs.italic = false,
                24 => self.current_attrs.underline = false,
                27 => self.current_attrs.reverse = false,
                30..=37 => self.current_fg = Color::Indexed((p - 30) as u8),
                38 => {
                    if let Some(consumed) = parse_extended_color(&params, i + 1) {
                        let (color, extra) = consumed;
                        self.current_fg = color;
                        i += 1 + extra;
                        continue;
                    }
                }
                39 => self.current_fg = Color::Default,
                40..=47 => self.current_bg = Color::Indexed((p - 40) as u8),
                48 => {
                    if let Some(consumed) = parse_extended_color(&params, i + 1) {
                        let (color, extra) = consumed;
                        self.current_bg = color;
                        i += 1 + extra;
                        continue;
                    }
                }
                49 => self.current_bg = Color::Default,
                90..=97 => self.current_fg = Color::Indexed((p - 90 + 8) as u8),
                100..=107 => self.current_bg = Color::Indexed((p - 100 + 8) as u8),
                _ => {}
            }
            i += 1;
        }
    }

    fn erase_in_line(&mut self, mode: u16) {
        let cols = self.cols;
        let (start, end) = match mode {
            0 => (self.cursor_col, cols),
            1 => (0, self.cursor_col + 1),
            2 => (0, cols),
            _ => return,
        };
        let row = &mut self.buffer[self.cursor_row];
        for c in start..end {
            row.cells[c as usize] = Cell::default();
        }
    }

    fn erase_in_display(&mut self, mode: u16) {
        let cols = self.cols;
        let live_top = self.live_top();
        let live_bottom = live_top + self.viewport_rows as usize - 1;
        match mode {
            0 => {
                self.erase_in_line(0);
                for r in (self.cursor_row + 1)..=live_bottom {
                    if r >= self.buffer.len() {
                        break;
                    }
                    for c in 0..cols {
                        self.buffer[r].cells[c as usize] = Cell::default();
                    }
                }
            }
            1 => {
                for r in live_top..self.cursor_row {
                    for c in 0..cols {
                        self.buffer[r].cells[c as usize] = Cell::default();
                    }
                }
                let row = &mut self.buffer[self.cursor_row];
                for c in 0..=self.cursor_col {
                    row.cells[c as usize] = Cell::default();
                }
            }
            2 | 3 => {
                for r in live_top..=live_bottom {
                    if r >= self.buffer.len() {
                        break;
                    }
                    for c in 0..cols {
                        self.buffer[r].cells[c as usize] = Cell::default();
                    }
                }
            }
            _ => {}
        }
    }

    fn backspace(&mut self) {
        if self.cursor_col > 0 {
            self.cursor_col -= 1;
        }
    }

    fn tab(&mut self) {
        let next = (self.cursor_col / 8 + 1) * 8;
        self.cursor_col = next.min(self.cols - 1);
    }

    /// LF: end the current logical line and drop to the next one.
    fn line_feed(&mut self) {
        self.advance_line(false);
    }

    fn carriage_return(&mut self) {
        self.cursor_col = 0;
    }

    /// Write a printable scalar at the cursor. Handles right-edge wrap by
    /// marking the destination row as a `wrapped` continuation so reflow
    /// can rebuild the logical line later.
    fn print(&mut self, ch: char) {
        let width = char_cell_width(ch);
        let cols = self.cols;
        if self.cursor_col + width > cols {
            self.cursor_col = 0;
            self.advance_line(true);
        }
        let col = self.cursor_col;
        let row = &mut self.buffer[self.cursor_row];
        row.cells[col as usize] = Cell {
            ch,
            fg: self.current_fg,
            bg: self.current_bg,
            attrs: self.current_attrs,
        };
        if width == 2 && col + 1 < cols {
            // Blank out the continuation cell so a later render doesn't
            // stamp a stale glyph on top of the wide character.
            row.cells[(col + 1) as usize] = Cell::default();
        }
        self.cursor_col += width;
    }

    /// Move the cursor to the next line. If it was already sitting at the
    /// bottom of the live viewport we extend the buffer instead — the
    /// buffer + viewport model turns "scroll" into "buffer grows".
    fn advance_line(&mut self, wrapped: bool) {
        let live_bottom = self.live_top() + self.viewport_rows as usize - 1;
        if self.cursor_row >= live_bottom {
            self.extend_buffer_by_one();
            // extend_buffer_by_one() may have shifted cursor_row down (if
            // it evicted from the front) and/or grown buffer.len().
            // Either way, the cursor's new home is the freshly pushed row
            // at the very end.
            self.cursor_row = self.buffer.len() - 1;
        } else {
            self.cursor_row += 1;
        }
        self.buffer[self.cursor_row].wrapped = wrapped;
    }

    /// Grow the buffer by one blank row at the bottom, evicting from the
    /// front if we've exceeded scrollback_capacity + viewport_rows. When we
    /// evict, `cursor_row` and `viewport_top` slide down by the eviction
    /// count so their semantic positions stay the same; when we're in
    /// follow-live mode, `viewport_top` is finally pinned to the new live
    /// top so it always shows the fresh row.
    fn extend_buffer_by_one(&mut self) {
        self.buffer.push_back(Row::blank(self.cols));
        let max_total = self.scrollback_capacity + self.viewport_rows as usize;
        while self.buffer.len() > max_total {
            self.buffer.pop_front();
            self.cursor_row = self.cursor_row.saturating_sub(1);
            self.viewport_top = self.viewport_top.saturating_sub(1);
        }
        if self.follow_live {
            self.viewport_top = self.live_top();
        }
    }

    // -------------------------------------------------------------------
    // Resize / reflow
    // -------------------------------------------------------------------

    /// Change the terminal's on-screen dimensions.
    ///
    /// The two axes are treated independently:
    /// - **cols** change triggers a full-buffer reflow — every logical
    ///   line is reassembled from its `wrapped` chain, trimmed of trailing
    ///   blanks, and re-chunked at the new width. Cursor position rides
    ///   along in `(logical_line, char_offset)` space.
    /// - **viewport_rows** change never touches the buffer. Windows
    ///   Terminal parity: the shell's cursor stays glued to its absolute
    ///   buffer row, so shrinking hides top rows and widening reveals
    ///   scrollback above without pushing the cursor around.
    pub fn resize(&mut self, cols: u16, viewport_rows: u16) {
        let cols = cols.max(1);
        let viewport_rows = viewport_rows.max(1);
        if cols == self.cols && viewport_rows == self.viewport_rows {
            self.utf8_buf.clear();
            return;
        }

        if cols != self.cols {
            self.reflow_to_cols(cols);
        }

        if viewport_rows != self.viewport_rows {
            self.viewport_rows = viewport_rows;
            // Buffer must always contain at least viewport_rows entries so
            // the shell has room to write and visible_row() always returns
            // Some for in-range screen_row.
            while self.buffer.len() < viewport_rows as usize {
                self.buffer.push_back(Row::blank(self.cols));
            }
        }

        // Reconcile viewport_top with the (possibly new) live top.
        let live_top = self.live_top();
        if self.follow_live {
            self.viewport_top = live_top;
        } else {
            self.viewport_top = self.viewport_top.min(live_top);
        }

        // Cursor row must be inside the live viewport. cols-side reflow
        // already made sure of this, but a viewport-only resize that
        // lowers live_top past the cursor (should only happen when the
        // shell parked the cursor before the resize) needs clamping too.
        let live_bottom = live_top + self.viewport_rows as usize - 1;
        if self.cursor_row < live_top {
            self.cursor_row = live_top;
        } else if self.cursor_row > live_bottom {
            self.cursor_row = live_bottom;
        }
        self.cursor_col = self.cursor_col.min(self.cols - 1);

        self.utf8_buf.clear();
    }

    /// Rebuild the buffer at a new column count. Preserves logical-line
    /// structure via each row's `wrapped` flag, tracks the cursor in
    /// `(logical_line, char_offset)` space so it lands on the same
    /// character after reflow.
    fn reflow_to_cols(&mut self, new_cols: u16) {
        // Snapshot everything we need before mutating.
        let old_cursor_row = self.cursor_row;
        let old_cursor_col = self.cursor_col;

        // Trailing rows below `content_end` are unused space in the live
        // viewport — the shell just hasn't written there yet. Reflowing
        // them would materialise empty logical lines that then get placed
        // at the bottom of the new buffer, shoving real content up out of
        // the viewport. Skip them and let the padding step at the end
        // supply fresh blank rows below the cursor instead.
        let mut content_end = old_cursor_row;
        for (r, row) in self.buffer.iter().enumerate() {
            if row.cells.iter().any(|c| *c != Cell::default()) {
                content_end = content_end.max(r);
            }
        }
        let end_exclusive = content_end + 1;

        // 1. Collect logical lines from the "written" portion of the
        //    buffer and locate the cursor within them.
        let (mut logical_lines, cursor_pos) =
            collect_logical_lines(&self.buffer, end_exclusive, old_cursor_row, old_cursor_col);

        // 2. Trim trailing default cells so a widened resize doesn't drag
        //    invisible padding along.
        for line in logical_lines.iter_mut() {
            while line.last().map(|c| *c == Cell::default()).unwrap_or(false) {
                line.pop();
            }
        }

        // 3. Clamp cursor offset to the trimmed line length. Empty lines
        //    keep the caller's original column so an "at column 5 on an
        //    empty line" cursor doesn't slam to column 0.
        let cursor_pos = cursor_pos.map(|(idx, off)| {
            let line_len = logical_lines[idx].len() as u16;
            if line_len > 0 {
                (idx, off.min(line_len))
            } else {
                (idx, off)
            }
        });

        // 4. Re-chunk each logical line at the new width.
        let (new_rows, cursor_visual) = reflow_lines(&logical_lines, new_cols, cursor_pos);

        // 5. Guarantee buffer >= viewport_rows so downstream invariants
        //    hold. If reflow produced fewer visual rows than the viewport
        //    needs (very short shell output), pad blanks at the bottom
        //    below the cursor so the cursor stays where it was semantically.
        let mut new_buffer: VecDeque<Row> = new_rows.into();
        while new_buffer.len() < self.viewport_rows as usize {
            new_buffer.push_back(Row::blank(new_cols));
        }

        // 6. Trim from the front if the reflow inflated us past capacity.
        let max_total = self.scrollback_capacity + self.viewport_rows as usize;
        let mut evicted = 0usize;
        while new_buffer.len() > max_total {
            new_buffer.pop_front();
            evicted += 1;
        }

        // 7. Translate the cursor's visual position back into absolute
        //    buffer coords, applying the eviction offset.
        let (mut new_cursor_row, mut new_cursor_col) = match cursor_visual {
            Some((row, col)) => (row, col),
            None => {
                // Should not happen in practice — we always locate the
                // cursor on some logical line — but fall back to the top
                // of the live viewport rather than corrupting state.
                let ltop = new_buffer.len().saturating_sub(self.viewport_rows as usize);
                (ltop, 0u16)
            }
        };
        new_cursor_row = new_cursor_row.saturating_sub(evicted);
        // If eviction pushed the cursor above buffer bottom, clamp it back
        // into the live viewport.
        let new_live_top = new_buffer.len().saturating_sub(self.viewport_rows as usize);
        if new_cursor_row < new_live_top {
            new_cursor_row = new_live_top;
        }
        if new_cursor_row >= new_buffer.len() {
            new_cursor_row = new_buffer.len() - 1;
        }
        if new_cursor_col >= new_cols {
            new_cursor_col = new_cols - 1;
        }

        self.buffer = new_buffer;
        self.cursor_row = new_cursor_row;
        self.cursor_col = new_cursor_col;
        self.cols = new_cols;
        // viewport_top is reconciled by the outer resize() based on
        // follow_live.
    }

    // -------------------------------------------------------------------
    // Internal helpers
    // -------------------------------------------------------------------

    /// Absolute buffer index of the top of the live viewport (what the
    /// shell believes is row 0 on screen).
    fn live_top(&self) -> usize {
        self.buffer
            .len()
            .saturating_sub(self.viewport_rows as usize)
    }

    fn param_or_default(params: &[u16], idx: usize, default: u16) -> u16 {
        params
            .get(idx)
            .copied()
            .filter(|&v| v != 0)
            .unwrap_or(default)
    }

    // -------------------------------------------------------------------
    // Test helpers
    // -------------------------------------------------------------------

    /// Move the cursor by shell coordinates (live-viewport relative).
    /// Sole purpose is unit tests that used to reach through `Grid`.
    #[cfg(test)]
    pub(crate) fn set_cursor(&mut self, cur: Cursor) {
        let row = (cur.row as usize).min(self.viewport_rows as usize - 1);
        self.cursor_row = self.live_top() + row;
        self.cursor_col = cur.col.min(self.cols - 1);
    }

    /// Direct read of buffer.len(). Tests only.
    #[cfg(test)]
    pub(crate) fn buffer_len(&self) -> usize {
        self.buffer.len()
    }

    /// Read a live-viewport row's `wrapped` flag. Tests only.
    #[cfg(test)]
    pub(crate) fn row_wrapped(&self, screen_row: u16) -> bool {
        let idx = self.live_top() + screen_row as usize;
        self.buffer[idx].wrapped
    }
}

// -------------------------------------------------------------------
// Reflow helpers (free functions so `resize` can call them without
// worrying about &mut self borrow gymnastics).
// -------------------------------------------------------------------

/// Walk the buffer top-down, joining consecutive `wrapped` rows back into
/// the logical lines they came from. Returns the flat cell vectors along
/// with the cursor's `(line_index, character_offset)` — the offset counts
/// characters, not cells, so wide characters count as one unit.
fn collect_logical_lines(
    buffer: &VecDeque<Row>,
    end_exclusive: usize,
    cursor_row: usize,
    cursor_col: u16,
) -> (Vec<Vec<Cell>>, Option<(usize, u16)>) {
    let mut lines: Vec<Vec<Cell>> = Vec::new();
    let mut cursor_pos: Option<(usize, u16)> = None;
    let end = end_exclusive.min(buffer.len());
    for (r, row) in buffer.iter().enumerate().take(end) {
        let cursor_here = if r == cursor_row {
            Some(cursor_col)
        } else {
            None
        };
        append_row(&mut lines, row, cursor_here, &mut cursor_pos);
    }
    (lines, cursor_pos)
}

/// Append a single row's cells to `lines`, joining onto the previous
/// logical line when `row.wrapped` is set. Record the cursor's
/// character-offset position if it lives on this row.
fn append_row(
    lines: &mut Vec<Vec<Cell>>,
    row: &Row,
    cursor_col: Option<u16>,
    cursor_pos: &mut Option<(usize, u16)>,
) {
    if row.wrapped && !lines.is_empty() {
        let idx = lines.len() - 1;
        let base_len = char_count(&lines[idx]);
        if let Some(col) = cursor_col {
            *cursor_pos = Some((idx, base_len + char_count_up_to(&row.cells, col)));
        }
        append_char_cells(&mut lines[idx], &row.cells);
    } else {
        let idx = lines.len();
        if let Some(col) = cursor_col {
            *cursor_pos = Some((idx, char_count_up_to(&row.cells, col)));
        }
        let mut new_line = Vec::new();
        append_char_cells(&mut new_line, &row.cells);
        lines.push(new_line);
    }
}

/// Copy `cells` into `dest`, dropping the second cell of every width-2
/// character. Reflow rebuilds continuation cells from the width, so the
/// logical line only needs the primary cell.
fn append_char_cells(dest: &mut Vec<Cell>, cells: &[Cell]) {
    let mut i = 0;
    while i < cells.len() {
        let cell = cells[i];
        dest.push(cell);
        i += if char_cell_width(cell.ch) == 2 { 2 } else { 1 };
    }
}

/// Character count of a logical-line cell vector (which never holds
/// wide-char continuations, so this is just `cells.len()`).
fn char_count(cells: &[Cell]) -> u16 {
    cells.len() as u16
}

/// Number of logical characters in `cells[0..end]`, treating a width-2
/// character (and its blank continuation) as one unit.
fn char_count_up_to(cells: &[Cell], end: u16) -> u16 {
    let end = (end as usize).min(cells.len());
    let mut count = 0u16;
    let mut i = 0usize;
    while i < end {
        count += 1;
        i += if char_cell_width(cells[i].ch) == 2 {
            2
        } else {
            1
        };
    }
    count
}

/// Chunk each logical line into `Row`s of `cols` width, honouring the
/// wide-char boundary rule: a width-2 character never splits between
/// rows — if it would spill past the right edge it starts a fresh
/// (`wrapped = true`) row instead.
///
/// Returns the flat list of visual rows plus the cursor's `(row_index,
/// col)` if `cursor_pos` was supplied. Empty logical lines become one
/// blank `wrapped = false` row each so LF-created blank lines survive
/// the reflow.
fn reflow_lines(
    lines: &[Vec<Cell>],
    cols: u16,
    cursor_pos: Option<(usize, u16)>,
) -> (Vec<Row>, Option<(usize, u16)>) {
    let mut out: Vec<Row> = Vec::new();
    let mut cursor_visual: Option<(usize, u16)> = None;

    for (line_idx, line) in lines.iter().enumerate() {
        if line.is_empty() {
            if let Some((cl, off)) = cursor_pos {
                if cl == line_idx {
                    cursor_visual = Some((out.len(), off.min(cols - 1)));
                }
            }
            out.push(Row::blank(cols));
            continue;
        }

        let mut cell_idx: usize = 0;
        let mut first_chunk = true;
        while cell_idx < line.len() {
            let chunk_start = cell_idx;
            let mut col_used: u16 = 0;
            while cell_idx < line.len() {
                let w = char_cell_width(line[cell_idx].ch);
                if col_used + w > cols && cell_idx != chunk_start {
                    break;
                }
                col_used += w;
                cell_idx += 1;
                if col_used >= cols {
                    break;
                }
            }
            let chunk_end = cell_idx;

            if cursor_visual.is_none() {
                if let Some((cl, off)) = cursor_pos {
                    let off = off as usize;
                    if cl == line_idx && off >= chunk_start && off <= chunk_end {
                        let vcol: u16 = line[chunk_start..off]
                            .iter()
                            .map(|c| char_cell_width(c.ch))
                            .sum();
                        cursor_visual = Some((out.len(), vcol));
                    }
                }
            }

            let mut cells = vec![Cell::default(); cols as usize];
            let mut col: u16 = 0;
            for cell in line[chunk_start..chunk_end].iter().copied() {
                let w = char_cell_width(cell.ch);
                if (col + w) as usize > cells.len() {
                    break;
                }
                cells[col as usize] = cell;
                if w == 2 && col + 1 < cols {
                    cells[(col + 1) as usize] = Cell::default();
                }
                col += w;
            }
            out.push(Row {
                cells,
                wrapped: !first_chunk,
            });
            first_chunk = false;
        }
    }

    (out, cursor_visual)
}

fn char_cell_width(ch: char) -> u16 {
    UnicodeWidthChar::width(ch).unwrap_or(1).max(1) as u16
}

// -------------------------------------------------------------------
// Tests
// -------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // ---------- Basic printable / control chars ----------

    #[test]
    fn feed_printable_ascii_writes_cells_left_to_right() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hi");
        assert_eq!(t.cell(0, 0).ch, 'h');
        assert_eq!(t.cell(1, 0).ch, 'i');
        assert_eq!(t.cell(2, 0).ch, ' ');
        assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
    }

    #[test]
    fn feed_wraps_to_next_row_when_reaching_right_edge() {
        let mut t = Terminal::new(3, 3);
        t.feed(b"abcd");
        assert_eq!(t.cell(0, 0).ch, 'a');
        assert_eq!(t.cell(2, 0).ch, 'c');
        assert_eq!(t.cell(0, 1).ch, 'd');
        assert_eq!(t.cursor(), Cursor { col: 1, row: 1 });
    }

    #[test]
    fn feed_skips_non_printable_below_0x20_and_above_0x7e_in_this_task() {
        let mut t = Terminal::new(5, 2);
        t.feed(b"\x00A\x01B");
        assert_eq!(t.cell(0, 0).ch, 'A');
        assert_eq!(t.cell(1, 0).ch, 'B');
    }

    #[test]
    fn cr_returns_cursor_to_column_zero() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abc\r");
        assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
    }

    #[test]
    fn lf_moves_cursor_down_one_row_keeping_column() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abc\n");
        assert_eq!(t.cursor(), Cursor { col: 3, row: 1 });
    }

    #[test]
    fn crlf_moves_to_start_of_next_row() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abc\r\n");
        assert_eq!(t.cursor(), Cursor { col: 0, row: 1 });
    }

    #[test]
    fn backspace_moves_cursor_left_but_stops_at_column_zero() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"ab\x08");
        assert_eq!(t.cursor(), Cursor { col: 1, row: 0 });
        t.feed(b"\x08\x08\x08");
        assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
    }

    #[test]
    fn horizontal_tab_advances_to_next_multiple_of_eight() {
        let mut t = Terminal::new(40, 3);
        t.feed(b"\t");
        assert_eq!(t.cursor(), Cursor { col: 8, row: 0 });
        t.feed(b"X\t");
        assert_eq!(t.cursor(), Cursor { col: 16, row: 0 });
    }

    #[test]
    fn bell_is_consumed_without_moving_cursor_or_writing() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"\x07");
        assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
        assert_eq!(t.cell(0, 0).ch, ' ');
    }

    // ---------- CSI cursor motion ----------

    #[test]
    fn csi_cuu_moves_cursor_up() {
        let mut t = Terminal::new(10, 5);
        t.set_cursor(Cursor { col: 3, row: 3 });
        t.feed(b"\x1b[2A");
        assert_eq!(t.cursor(), Cursor { col: 3, row: 1 });
    }

    #[test]
    fn csi_cuu_no_param_defaults_to_one() {
        let mut t = Terminal::new(10, 5);
        t.set_cursor(Cursor { col: 3, row: 3 });
        t.feed(b"\x1b[A");
        assert_eq!(t.cursor(), Cursor { col: 3, row: 2 });
    }

    #[test]
    fn csi_cud_moves_cursor_down_bounded_by_lines() {
        let mut t = Terminal::new(10, 5);
        t.set_cursor(Cursor { col: 0, row: 4 });
        t.feed(b"\x1b[3B");
        assert_eq!(t.cursor(), Cursor { col: 0, row: 4 });
    }

    #[test]
    fn csi_cuf_and_cub_move_horizontally() {
        let mut t = Terminal::new(10, 5);
        t.set_cursor(Cursor { col: 5, row: 2 });
        t.feed(b"\x1b[2C");
        assert_eq!(t.cursor(), Cursor { col: 7, row: 2 });
        t.feed(b"\x1b[3D");
        assert_eq!(t.cursor(), Cursor { col: 4, row: 2 });
    }

    #[test]
    fn csi_cup_absolute_positioning_is_one_based() {
        let mut t = Terminal::new(10, 5);
        t.feed(b"\x1b[3;5H");
        assert_eq!(t.cursor(), Cursor { col: 4, row: 2 });
    }

    #[test]
    fn csi_cup_no_params_moves_to_origin() {
        let mut t = Terminal::new(10, 5);
        t.set_cursor(Cursor { col: 4, row: 2 });
        t.feed(b"\x1b[H");
        assert_eq!(t.cursor(), Cursor { col: 0, row: 0 });
    }

    // ---------- Erase in line / display ----------

    #[test]
    fn csi_el_0_erases_from_cursor_to_end_of_line() {
        let mut t = Terminal::new(5, 2);
        t.feed(b"abcde");
        t.set_cursor(Cursor { col: 2, row: 0 });
        t.feed(b"\x1b[K");
        assert_eq!(t.cell(0, 0).ch, 'a');
        assert_eq!(t.cell(1, 0).ch, 'b');
        assert_eq!(t.cell(2, 0).ch, ' ');
        assert_eq!(t.cell(3, 0).ch, ' ');
        assert_eq!(t.cell(4, 0).ch, ' ');
    }

    #[test]
    fn csi_el_1_erases_from_start_of_line_to_cursor_inclusive() {
        let mut t = Terminal::new(5, 2);
        t.feed(b"abcde");
        t.set_cursor(Cursor { col: 2, row: 0 });
        t.feed(b"\x1b[1K");
        assert_eq!(t.cell(0, 0).ch, ' ');
        assert_eq!(t.cell(1, 0).ch, ' ');
        assert_eq!(t.cell(2, 0).ch, ' ');
        assert_eq!(t.cell(3, 0).ch, 'd');
        assert_eq!(t.cell(4, 0).ch, 'e');
    }

    #[test]
    fn csi_el_2_erases_entire_line() {
        let mut t = Terminal::new(5, 2);
        t.feed(b"abcde");
        t.feed(b"\x1b[2K");
        for c in 0..5 {
            assert_eq!(t.cell(c, 0).ch, ' ');
        }
    }

    #[test]
    fn csi_ed_2_erases_entire_screen() {
        let mut t = Terminal::new(3, 2);
        t.feed(b"abc\r\ndef");
        t.feed(b"\x1b[2J");
        for r in 0..2 {
            for c in 0..3 {
                assert_eq!(t.cell(c, r).ch, ' ');
            }
        }
    }

    // ---------- SGR ----------

    #[test]
    fn sgr_reset_returns_to_default_colors_and_attrs() {
        let mut t = Terminal::new(3, 1);
        t.feed(b"\x1b[31;1mA\x1b[0mB");
        assert_eq!(t.cell(0, 0).fg, Color::Indexed(1));
        assert!(t.cell(0, 0).attrs.bold);
        assert_eq!(t.cell(1, 0).fg, Color::Default);
        assert!(!t.cell(1, 0).attrs.bold);
    }

    #[test]
    fn sgr_basic_foreground_colors_30_to_37_set_indexed_0_to_7() {
        let mut t = Terminal::new(8, 1);
        for i in 0..8u8 {
            let seq = format!("\x1b[{}mX", 30 + i);
            t.feed(seq.as_bytes());
        }
        for i in 0..8u8 {
            assert_eq!(t.cell(i as u16, 0).fg, Color::Indexed(i));
        }
    }

    #[test]
    fn sgr_bright_foreground_90_to_97_set_indexed_8_to_15() {
        let mut t = Terminal::new(8, 1);
        for i in 0..8u8 {
            let seq = format!("\x1b[{}mY", 90 + i);
            t.feed(seq.as_bytes());
        }
        for i in 0..8u8 {
            assert_eq!(t.cell(i as u16, 0).fg, Color::Indexed(8 + i));
        }
    }

    #[test]
    fn sgr_background_colors_40_to_47_set_indexed_bg() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[41mX");
        assert_eq!(t.cell(0, 0).bg, Color::Indexed(1));
    }

    #[test]
    fn sgr_38_5_n_selects_256_color_foreground() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[38;5;208mA");
        assert_eq!(t.cell(0, 0).fg, Color::Indexed(208));
    }

    #[test]
    fn sgr_38_2_r_g_b_selects_rgb_foreground() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[38;2;255;100;50mA");
        assert_eq!(t.cell(0, 0).fg, Color::Rgb(255, 100, 50));
    }

    #[test]
    fn sgr_48_5_n_selects_256_color_background() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[48;5;123mA");
        assert_eq!(t.cell(0, 0).bg, Color::Indexed(123));
    }

    #[test]
    fn sgr_48_2_r_g_b_selects_rgb_background() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[48;2;20;30;40mA");
        assert_eq!(t.cell(0, 0).bg, Color::Rgb(20, 30, 40));
    }

    #[test]
    fn sgr_extended_color_can_mix_with_other_params() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[1;38;5;196;4mA");
        let cell = t.cell(0, 0);
        assert!(cell.attrs.bold);
        assert_eq!(cell.fg, Color::Indexed(196));
        assert!(cell.attrs.underline);
    }

    #[test]
    fn sgr_extended_color_over_255_gets_clamped() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[38;2;999;500;300mA");
        assert_eq!(t.cell(0, 0).fg, Color::Rgb(255, 255, 255));
    }

    // ---------- Bracketed paste ----------

    #[test]
    fn bracketed_paste_starts_off() {
        let t = Terminal::new(2, 1);
        assert!(!t.bracketed_paste_active());
    }

    #[test]
    fn csi_2004_h_enables_bracketed_paste() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[?2004h");
        assert!(t.bracketed_paste_active());
    }

    #[test]
    fn csi_2004_l_disables_bracketed_paste() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[?2004h");
        t.feed(b"\x1b[?2004l");
        assert!(!t.bracketed_paste_active());
    }

    // ---------- OSC / BEL ----------

    #[test]
    fn osc_0_sets_the_window_title() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b]0;my title\x07");
        assert_eq!(t.title(), Some("my title"));
    }

    #[test]
    fn osc_2_also_sets_the_window_title() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b]2;another\x07");
        assert_eq!(t.title(), Some("another"));
    }

    #[test]
    fn unrelated_osc_does_not_touch_the_title() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b]52;c;SGVsbG8=\x07");
        assert!(t.title().is_none());
    }

    #[test]
    fn later_osc_replaces_the_title() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b]0;first\x07");
        t.feed(b"\x1b]0;second\x07");
        assert_eq!(t.title(), Some("second"));
    }

    #[test]
    fn bel_increments_the_take_bell_events_counter() {
        let mut t = Terminal::new(4, 1);
        assert_eq!(t.take_bell_events(), 0);
        t.feed(b"\x07\x07\x07");
        assert_eq!(t.take_bell_events(), 3);
        assert_eq!(t.take_bell_events(), 0);
    }

    #[test]
    fn private_mode_does_not_move_the_cursor() {
        let mut t = Terminal::new(5, 3);
        t.set_cursor(Cursor { col: 2, row: 1 });
        t.feed(b"\x1b[?25h");
        assert_eq!(t.cursor(), Cursor { col: 2, row: 1 });
    }

    // ---------- Wide-char / UTF-8 ----------

    #[test]
    fn wide_char_occupies_two_cells_and_advances_cursor_by_two() {
        let mut t = Terminal::new(6, 1);
        t.feed("あA".as_bytes());
        assert_eq!(t.cell(0, 0).ch, 'あ');
        assert_eq!(t.cell(1, 0).ch, ' ');
        assert_eq!(t.cell(2, 0).ch, 'A');
        assert_eq!(t.cursor(), Cursor { col: 3, row: 0 });
    }

    #[test]
    fn wide_char_at_row_edge_wraps_to_the_next_row() {
        let mut t = Terminal::new(3, 2);
        t.feed("Aあ".as_bytes());
        t.feed("あ".as_bytes());
        assert_eq!(t.cell(0, 0).ch, 'A');
        assert_eq!(t.cell(1, 0).ch, 'あ');
        assert_eq!(t.cell(0, 1).ch, 'あ');
        assert_eq!(t.cursor(), Cursor { col: 2, row: 1 });
    }

    #[test]
    fn feed_decodes_multi_byte_utf8_as_a_single_char() {
        let mut t = Terminal::new(4, 1);
        t.feed(&[0xe3, 0x81, 0x82]);
        assert_eq!(t.cell(0, 0).ch, 'あ');
        assert_eq!(t.cell(1, 0).ch, ' ');
        assert_eq!(t.cursor(), Cursor { col: 2, row: 0 });
    }

    #[test]
    fn feed_handles_utf8_split_across_multiple_calls() {
        let mut t = Terminal::new(4, 1);
        t.feed(&[0xe3]);
        t.feed(&[0x81]);
        t.feed(&[0x82]);
        assert_eq!(t.cell(0, 0).ch, 'あ');
    }

    #[test]
    fn ascii_after_multi_byte_utf8_is_placed_two_cells_over() {
        let mut t = Terminal::new(4, 1);
        t.feed("あA".as_bytes());
        assert_eq!(t.cell(0, 0).ch, 'あ');
        assert_eq!(t.cell(2, 0).ch, 'A');
    }

    // ---------- DECSCUSR ----------

    #[test]
    fn cursor_defaults_to_blinking_block() {
        let t = Terminal::new(4, 1);
        assert_eq!(t.cursor_style(), CursorStyle::Block);
        assert!(t.cursor_blinking());
    }

    #[test]
    fn terminal_with_defaults_honours_the_supplied_cursor_style() {
        let t = Terminal::with_defaults(
            4,
            1,
            TerminalDefaults {
                cursor_style: CursorStyle::Bar,
                cursor_blinking: false,
                scrollback_lines: 100,
            },
        );
        assert_eq!(t.cursor_style(), CursorStyle::Bar);
        assert!(!t.cursor_blinking());
    }

    #[test]
    fn decscusr_0_and_1_both_select_blinking_block() {
        for seq in [b"\x1b[0 q".as_ref(), b"\x1b[1 q".as_ref()] {
            let mut t = Terminal::new(4, 1);
            t.feed(b"\x1b[2 q");
            assert!(!t.cursor_blinking());
            t.feed(seq);
            assert_eq!(t.cursor_style(), CursorStyle::Block);
            assert!(t.cursor_blinking());
        }
    }

    #[test]
    fn decscusr_2_selects_steady_block() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b[2 q");
        assert_eq!(t.cursor_style(), CursorStyle::Block);
        assert!(!t.cursor_blinking());
    }

    #[test]
    fn decscusr_3_and_4_select_underscore() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b[3 q");
        assert_eq!(t.cursor_style(), CursorStyle::Underscore);
        assert!(t.cursor_blinking());
        t.feed(b"\x1b[4 q");
        assert_eq!(t.cursor_style(), CursorStyle::Underscore);
        assert!(!t.cursor_blinking());
    }

    #[test]
    fn decscusr_5_and_6_select_bar() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b[5 q");
        assert_eq!(t.cursor_style(), CursorStyle::Bar);
        assert!(t.cursor_blinking());
        t.feed(b"\x1b[6 q");
        assert_eq!(t.cursor_style(), CursorStyle::Bar);
        assert!(!t.cursor_blinking());
    }

    #[test]
    fn decscusr_no_param_defaults_to_blinking_block() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b[6 q");
        t.feed(b"\x1b[ q");
        assert_eq!(t.cursor_style(), CursorStyle::Block);
        assert!(t.cursor_blinking());
    }

    #[test]
    fn decscusr_unknown_param_leaves_state_unchanged() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b[5 q");
        t.feed(b"\x1b[9 q");
        assert_eq!(t.cursor_style(), CursorStyle::Bar);
        assert!(t.cursor_blinking());
    }

    #[test]
    fn plain_csi_q_without_space_intermediate_does_not_touch_cursor_style() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b[5 q");
        t.feed(b"\x1b[q");
        assert_eq!(t.cursor_style(), CursorStyle::Bar);
        assert!(t.cursor_blinking());
    }

    // ---------- LF at bottom scrolls into scrollback ----------

    #[test]
    fn line_feed_at_last_row_grows_scrollback_and_moves_cursor_to_new_bottom() {
        let mut t = Terminal::new(3, 2);
        t.feed(b"aaa\r\nbbb");
        t.feed(b"\r\n");
        assert_eq!(t.scrollback_len(), 1);
        assert_eq!(t.scrollback_row(0).unwrap().cells[0].ch, 'a');
        assert_eq!(t.cell(0, 0).ch, 'b');
        assert_eq!(t.cell(0, 1).ch, ' ');
        assert_eq!(t.cursor().row, 1);
    }

    // ---------- Row wrapped flag ----------

    #[test]
    fn print_past_right_edge_marks_the_new_row_wrapped_true() {
        let mut t = Terminal::new(3, 3);
        t.feed(b"abcd");
        assert!(!t.row_wrapped(0));
        assert!(t.row_wrapped(1));
    }

    #[test]
    fn line_feed_leaves_the_new_row_wrapped_false() {
        let mut t = Terminal::new(3, 3);
        t.feed(b"ab\n");
        assert!(!t.row_wrapped(1));
    }

    #[test]
    fn wrap_then_lf_then_wrap_marks_the_second_continuation_row_only() {
        let mut t = Terminal::new(3, 4);
        t.feed(b"abcd\r\nefgh");
        assert!(!t.row_wrapped(0));
        assert!(t.row_wrapped(1));
        assert!(!t.row_wrapped(2));
        assert!(t.row_wrapped(3));
    }

    #[test]
    fn wide_char_forced_wrap_marks_the_next_row_wrapped_true() {
        let mut t = Terminal::new(3, 3);
        t.feed("Aあ".as_bytes());
        t.feed("あ".as_bytes());
        assert!(!t.row_wrapped(0));
        assert!(t.row_wrapped(1));
    }

    // ---------- resize / reflow (cols path) ----------
    //
    // Windows-Terminal-parity note: the cursor sits at an *absolute*
    // buffer row after resize, so unlike the old Grid model the reflowed
    // content does not bottom-align by default. What survives is the
    // logical line the cursor was on — its shell-visible row may end up
    // near the top of the new viewport if that's where the reflowed
    // logical line lands.

    fn row_chars(t: &Terminal, screen_row: u16) -> String {
        let (cols, _) = t.dims();
        let mut s = String::new();
        for c in 0..cols {
            s.push(t.cell(c, screen_row).ch);
        }
        s
    }

    #[test]
    fn narrower_resize_wraps_a_long_line_into_multiple_visual_rows() {
        let mut t = Terminal::new(5, 3);
        t.feed(b"abcde");
        t.resize(3, 3);
        // 'abcde' reflows to ["abc" / "de "]. Cursor was at (col=5, row=0)
        // — right after 'e' — so it stays on the continuation row.
        // In a 3-row viewport with 2 reflowed rows and 1 initial blank
        // row above them, the content occupies screen rows 0 and 1.
        assert_eq!(&row_chars(&t, 0)[..], "abc");
        assert_eq!(&row_chars(&t, 1)[..], "de ");
        assert!(!t.row_wrapped(0));
        assert!(t.row_wrapped(1));
    }

    #[test]
    fn wider_resize_merges_wrapped_visual_rows_back_into_one() {
        let mut t = Terminal::new(3, 3);
        t.feed(b"abcde");
        assert!(t.row_wrapped(1));
        t.resize(10, 3);
        // "abcde" collapses back to one row. Its shell-visible position
        // is the top of the live viewport (since only one row of content
        // exists and the buffer padded blanks below the cursor to fit).
        assert_eq!(&row_chars(&t, 0)[..], "abcde     ");
        assert!(!t.row_wrapped(0));
    }

    #[test]
    fn lf_separated_short_lines_stay_separate_after_resize() {
        let mut t = Terminal::new(5, 3);
        t.feed(b"ab\r\ncd");
        t.resize(10, 3);
        assert_eq!(&row_chars(&t, 0)[..10], "ab        ");
        assert_eq!(&row_chars(&t, 1)[..10], "cd        ");
        assert!(!t.row_wrapped(0));
        assert!(!t.row_wrapped(1));
    }

    #[test]
    fn wide_char_at_new_boundary_forces_wrap_after_reflow() {
        let mut t = Terminal::new(10, 3);
        t.feed("aあb".as_bytes());
        t.resize(3, 3);
        assert_eq!(t.cell(0, 0).ch, 'a');
        assert_eq!(t.cell(1, 0).ch, 'あ');
        assert_eq!(t.cell(0, 1).ch, 'b');
        assert!(t.row_wrapped(1));
    }

    #[test]
    fn trailing_blank_cells_are_trimmed_before_reflow() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"ab");
        t.resize(3, 3);
        assert_eq!(&row_chars(&t, 0)[..], "ab ");
    }

    #[test]
    fn resize_to_one_column_puts_each_char_on_its_own_row() {
        let mut t = Terminal::new(5, 5);
        t.feed(b"hello");
        t.resize(1, 5);
        assert_eq!(t.cell(0, 0).ch, 'h');
        assert_eq!(t.cell(0, 1).ch, 'e');
        assert_eq!(t.cell(0, 2).ch, 'l');
        assert_eq!(t.cell(0, 3).ch, 'l');
        assert_eq!(t.cell(0, 4).ch, 'o');
        assert!(!t.row_wrapped(0));
        assert!(t.row_wrapped(1));
        assert!(t.row_wrapped(4));
    }

    #[test]
    fn empty_grid_and_scrollback_resize_does_not_panic() {
        let mut t = Terminal::new(10, 3);
        t.resize(5, 2);
        assert_eq!(t.dims(), (5, 2));
    }

    #[test]
    fn same_size_resize_is_a_semantic_noop() {
        let mut t = Terminal::new(4, 2);
        t.feed(b"ab\r\ncd");
        let before_row_0: Vec<char> = (0..4).map(|c| t.cell(c, 0).ch).collect();
        let before_cursor = t.cursor();
        t.resize(4, 2);
        let after_row_0: Vec<char> = (0..4).map(|c| t.cell(c, 0).ch).collect();
        assert_eq!(before_row_0, after_row_0);
        assert_eq!(before_cursor, t.cursor());
    }

    // ---------- resize / viewport_rows path (Windows Terminal parity) ----------

    #[test]
    fn shrinking_viewport_hides_top_rows_and_leaves_cursor_at_bottom() {
        // Fill enough content that shrinking the viewport hides the top
        // rows without touching the cursor's absolute buffer position.
        let mut t = Terminal::new(10, 5);
        t.feed(b"line1\r\nline2\r\nline3\r\nline4\r\nline5");
        // Cursor is at end of "line5" (screen row 4, col 5).
        assert_eq!(t.cursor(), Cursor { col: 5, row: 4 });
        let buffer_before = t.buffer_len();

        t.resize(10, 3);

        // Buffer is unchanged in row count.
        assert_eq!(t.buffer_len(), buffer_before);
        // Live viewport now shows the last 3 rows: line3/line4/line5.
        assert!(row_chars(&t, 0).starts_with("line3"));
        assert!(row_chars(&t, 1).starts_with("line4"));
        assert!(row_chars(&t, 2).starts_with("line5"));
        // Cursor stayed at its buffer position, which now maps to the
        // bottom of the new live viewport.
        assert_eq!(t.cursor(), Cursor { col: 5, row: 2 });
    }

    #[test]
    fn growing_viewport_reveals_scrollback_and_cursor_stays_put() {
        // Enough LFs to push a few rows into scrollback, then grow the
        // viewport — the historical rows must climb into the visible
        // area and the cursor must retain its absolute buffer position.
        let mut t = Terminal::new(10, 3);
        t.feed(b"aaa\r\nbbb\r\nccc\r\nddd\r\neee");
        assert!(t.scrollback_len() > 0);
        let cursor_row_before = t.cursor().row;

        t.resize(10, 5);

        // Live viewport now shows more history above the cursor.
        assert_eq!(t.viewport_rows(), 5);
        // Cursor's shell-visible row moved *down* (its absolute buffer
        // position is unchanged, live_top decreased so screen_row grew).
        assert!(t.cursor().row > cursor_row_before);
    }

    #[test]
    fn viewport_only_resize_does_not_disturb_buffer_len() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"aaa\r\nbbb\r\nccc\r\nddd");
        let before = t.buffer_len();
        t.resize(10, 5);
        // Buffer may have padded blanks *below* the cursor if it was
        // shorter than the new viewport, but should never shrink.
        assert!(t.buffer_len() >= before);
    }

    // ---------- Scrollback / viewport UI ----------

    #[test]
    fn viewport_starts_pinned_to_live() {
        let t = Terminal::new(4, 3);
        assert!(t.is_live());
        assert_eq!(t.scrollback_len(), 0);
    }

    #[test]
    fn scroll_by_positive_walks_into_history() {
        let mut t = Terminal::new(4, 3);
        // Push several LF-separated lines so scrollback grows.
        for _ in 0..5 {
            t.feed(b"x\r\n");
        }
        assert!(t.scrollback_len() > 0);
        t.scroll_by(2);
        assert!(!t.is_live());
    }

    #[test]
    fn scroll_by_below_zero_pins_back_to_live() {
        let mut t = Terminal::new(4, 3);
        for _ in 0..5 {
            t.feed(b"x\r\n");
        }
        t.scroll_by(2);
        assert!(!t.is_live());
        t.scroll_by(-100);
        assert!(t.is_live());
    }

    #[test]
    fn scroll_by_beyond_scrollback_clamps_to_top() {
        let mut t = Terminal::new(4, 3);
        for _ in 0..5 {
            t.feed(b"x\r\n");
        }
        let sb_len = t.scrollback_len();
        t.scroll_by(10_000);
        assert!(!t.is_live());
        // We can't scroll further than the top of the buffer; the
        // viewport now sits at index 0.
        let viewport_cursor_before = t.viewport_cursor();
        t.scroll_by(10_000);
        assert_eq!(t.viewport_cursor(), viewport_cursor_before);
        assert!(sb_len > 0); // sanity
    }

    #[test]
    fn scroll_to_live_snaps_back_and_re_enables_follow() {
        let mut t = Terminal::new(4, 3);
        for _ in 0..5 {
            t.feed(b"x\r\n");
        }
        t.scroll_by(3);
        assert!(!t.is_live());
        t.scroll_to_live();
        assert!(t.is_live());
    }

    #[test]
    fn viewport_cursor_none_when_scrolled_into_history() {
        let mut t = Terminal::new(4, 3);
        for _ in 0..5 {
            t.feed(b"x\r\n");
        }
        // Live viewport → cursor visible.
        assert!(t.viewport_cursor().is_some());
        t.scroll_by(t.scrollback_len() as i32);
        // Buffer top → cursor is far below the viewport → hidden.
        assert!(t.viewport_cursor().is_none());
    }

    #[test]
    fn output_while_scrolled_keeps_viewport_pinned_to_the_same_content() {
        // While the user is looking at history, new shell output must
        // extend the buffer *without* dragging the viewport forward.
        // In the new model this is a natural consequence of viewport_top
        // being pinned when follow_live is false — but it's important
        // enough to lock in as a test.
        let mut t = Terminal::new(4, 3);
        for _ in 0..5 {
            t.feed(b"x\r\n");
        }
        t.scroll_by(2);
        let anchor = t.viewport_top;
        // Fire more output.
        for _ in 0..3 {
            t.feed(b"y\r\n");
        }
        // Viewport top is still at its scrolled position.
        assert_eq!(t.viewport_top, anchor);
    }

    #[test]
    fn capacity_evicts_oldest_and_shifts_absolute_coords() {
        // A tiny scrollback so we can force an eviction.
        let mut t = Terminal::with_defaults(
            4,
            2,
            TerminalDefaults {
                cursor_style: CursorStyle::Block,
                cursor_blinking: true,
                scrollback_lines: 2,
            },
        );
        // Fill more lines than fit in scrollback + viewport (2 + 2 = 4).
        for i in 0..10 {
            let ch = (b'a' + (i as u8 % 26)) as char;
            let seq = format!("{}\r\n", ch);
            t.feed(seq.as_bytes());
        }
        // buffer should be capped at 4 rows.
        assert_eq!(t.buffer_len(), 4);
        // Cursor must still be inside the buffer.
        let cur = t.cursor();
        assert!(cur.row < t.viewport_rows());
    }
}
