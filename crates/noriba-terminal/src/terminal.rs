use crate::grid::Row;
use crate::{Attributes, Cell, Color, CursorStyle, Grid, Parser, ParserEvent, Scrollback};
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
    grid: Grid,
    current_attrs: Attributes,
    current_fg: Color,
    current_bg: Color,
    parser: Parser,
    scrollback: Scrollback,
    // UTF-8 continuation buffer: printable bytes arrive one at a time from the
    // parser, but a Japanese character (or any non-ASCII scalar) spans 2-4 of
    // them. We accumulate here until the buffer decodes into one or more chars.
    utf8_buf: Vec<u8>,
    // Tracks whether the shell has enabled xterm bracketed-paste mode (via
    // `ESC[?2004h`). When true, callers pasting from the clipboard should
    // wrap the payload with the `ESC[200~` / `ESC[201~` markers so the
    // shell treats it as one atomic paste; when false, sending the markers
    // corrupts input on shells that would echo them literally.
    bracketed_paste: bool,
    // Latest window title requested via OSC 0 / 2. `None` means the shell has
    // not asked for a specific title yet. Callers poll `title()` and diff
    // against the previous value; v0.1.0 only logs the change, v0.2.0 will
    // reflect it into the OS window title.
    title: Option<String>,
    // Count of BEL (0x07) receipts since the last `take_bell_events` call.
    // v0.1.0 logs the count; v0.2.0 turns it into a visual/audio notification.
    bell_count: u64,
    // Cursor shape and blink behaviour, driven by DECSCUSR (`ESC[<n> q`).
    // v0.1.0 hard-codes the initial state to Blinking Block; Feature 3 will
    // let the config override the default.
    cursor_style: CursorStyle,
    cursor_blinking: bool,
}

impl Terminal {
    /// Convenience constructor using `TerminalDefaults::default()`. Kept for
    /// tests and callers that don't have a config to hand.
    pub fn new(cols: u16, lines: u16) -> Self {
        Self::with_defaults(cols, lines, TerminalDefaults::default())
    }

    /// Construct with an explicit set of initial values. The GUI passes the
    /// user's `config.toml`-derived defaults here.
    pub fn with_defaults(cols: u16, lines: u16, defaults: TerminalDefaults) -> Self {
        Self {
            grid: Grid::new(cols, lines),
            current_attrs: Attributes::default(),
            current_fg: Color::Default,
            current_bg: Color::Default,
            parser: Parser::new(),
            scrollback: Scrollback::new(defaults.scrollback_lines),
            utf8_buf: Vec::with_capacity(4),
            bracketed_paste: false,
            title: None,
            bell_count: 0,
            cursor_style: defaults.cursor_style,
            cursor_blinking: defaults.cursor_blinking,
        }
    }

    /// Current cursor shape, either the default (Blinking Block) or whatever
    /// the last DECSCUSR (`ESC[<n> q`) selected.
    pub fn cursor_style(&self) -> CursorStyle {
        self.cursor_style
    }

    /// Whether the cursor should blink. Renderers use this together with a
    /// blink-phase flag driven by a periodic timer to decide when to omit the
    /// cursor from a frame.
    pub fn cursor_blinking(&self) -> bool {
        self.cursor_blinking
    }

    /// Latest window title requested by the shell via OSC 0 / 2. `None` when
    /// no title has been set yet.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Consume and return the number of BEL (0x07) bytes received since the
    /// last call. Callers use this to fire visual/audio notifications while
    /// keeping the terminal state pure.
    pub fn take_bell_events(&mut self) -> u64 {
        std::mem::take(&mut self.bell_count)
    }

    /// Returns true when the shell has enabled xterm bracketed-paste mode.
    /// Consumers use this to decide whether pasted text should be bracketed
    /// with `ESC[200~` / `ESC[201~` markers.
    pub fn bracketed_paste_active(&self) -> bool {
        self.bracketed_paste
    }

    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    pub fn scrollback(&self) -> &Scrollback {
        &self.scrollback
    }

    /// Resize the terminal grid. Existing cell content is discarded (v0.0.1
    /// scope); the cursor is clamped into the new bounds. SGR state and
    /// scrollback are preserved.
    pub fn resize(&mut self, cols: u16, lines: u16) {
        let cols = cols.max(1);
        let lines = lines.max(1);
        let mut cur = self.grid.cursor();
        self.grid = Grid::new(cols, lines);
        cur.col = cur.col.min(cols - 1);
        cur.row = cur.row.min(lines - 1);
        self.grid.set_cursor(cur);
        self.utf8_buf.clear();
    }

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
                // Any C0 control resets a partially decoded UTF-8 sequence to
                // avoid a stray continuation byte from bleeding into the next
                // scalar.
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

    /// Handle an OSC (Operating System Command). v0.1.0 recognises the
    /// title-setting family (`0` = icon + title, `1` = icon only, `2` = title
    /// only) and stores the new title on the terminal for the App layer to
    /// pick up. All other OSC kinds are silently ignored.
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

    fn handle_print_byte(&mut self, b: u8) {
        // Fast path for ASCII: bypass the buffer entirely.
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
                // Not yet a complete scalar - keep accumulating up to the
                // maximum UTF-8 length (4 bytes). Give up on truly invalid
                // sequences.
                if e.error_len().is_some() || self.utf8_buf.len() >= 4 {
                    self.utf8_buf.clear();
                }
            }
        }
    }

    fn param_or_default(params: &[u16], idx: usize, default: u16) -> u16 {
        params
            .get(idx)
            .copied()
            .filter(|&v| v != 0)
            .unwrap_or(default)
    }

    fn handle_csi(&mut self, params: &[u16], intermediates: &[u8], final_byte: u8) {
        // Private-mode CSIs (`ESC [ ? ... h/l`) drive DEC/xterm modes such as
        // bracketed paste. They must not fall through to the cursor-motion
        // arms below because those assume no intermediates.
        if intermediates == [b'?'] {
            self.handle_private_mode(params, final_byte);
            return;
        }
        // DECSCUSR: `ESC [ <n> SP q` selects the cursor shape and blink.
        // Must be checked before the intermediates-free arms because a stray
        // `q` with no intermediates has no defined meaning we care about.
        if intermediates == [b' '] && final_byte == b'q' {
            self.handle_decscusr(params);
            return;
        }
        let (cols, lines) = self.grid.dims();
        let mut cur = self.grid.cursor();
        match final_byte {
            b'A' => {
                let n = Self::param_or_default(params, 0, 1);
                cur.row = cur.row.saturating_sub(n);
            }
            b'B' => {
                let n = Self::param_or_default(params, 0, 1);
                cur.row = (cur.row + n).min(lines - 1);
            }
            b'C' => {
                let n = Self::param_or_default(params, 0, 1);
                cur.col = (cur.col + n).min(cols - 1);
            }
            b'D' => {
                let n = Self::param_or_default(params, 0, 1);
                cur.col = cur.col.saturating_sub(n);
            }
            b'H' | b'f' => {
                let row = Self::param_or_default(params, 0, 1).saturating_sub(1);
                let col = Self::param_or_default(params, 1, 1).saturating_sub(1);
                cur.row = row.min(lines - 1);
                cur.col = col.min(cols - 1);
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
        self.grid.set_cursor(cur);
    }

    /// DECSCUSR mapping (`ESC[<n> q`). `0` and `1` both mean the default
    /// blinking block per the VT / xterm convention; even numbers are steady,
    /// odd numbers (>= 3) are blinking. Unknown values are ignored so a
    /// forward-looking DECSCUSR variant does not stomp the current state.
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

    /// Handle DEC/xterm private modes: `ESC[?<n>h` sets them, `ESC[?<n>l`
    /// clears them. We only implement modes we react to; the rest are
    /// silently accepted so the shell's state estimate stays coherent.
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
                    // Extended foreground: `38;5;n` (indexed) or `38;2;r;g;b` (RGB).
                    // Advance past the parameters we consumed; fall through with
                    // no change on malformed sequences so a stray `38` doesn't
                    // corrupt the rest of the SGR list.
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
        let (cols, _) = self.grid.dims();
        let cur = self.grid.cursor();
        let (start, end) = match mode {
            0 => (cur.col, cols),
            1 => (0, cur.col + 1),
            2 => (0, cols),
            _ => return,
        };
        for c in start..end {
            self.grid.set_cell(c, cur.row, Cell::default());
        }
    }

    fn erase_in_display(&mut self, mode: u16) {
        let (cols, lines) = self.grid.dims();
        let cur = self.grid.cursor();
        match mode {
            0 => {
                self.erase_in_line(0);
                for r in (cur.row + 1)..lines {
                    for c in 0..cols {
                        self.grid.set_cell(c, r, Cell::default());
                    }
                }
            }
            1 => {
                for r in 0..cur.row {
                    for c in 0..cols {
                        self.grid.set_cell(c, r, Cell::default());
                    }
                }
                for c in 0..=cur.col {
                    self.grid.set_cell(c, cur.row, Cell::default());
                }
            }
            2 | 3 => {
                for r in 0..lines {
                    for c in 0..cols {
                        self.grid.set_cell(c, r, Cell::default());
                    }
                }
            }
            _ => {}
        }
    }

    #[cfg(test)]
    pub(crate) fn grid_mut(&mut self) -> &mut Grid {
        &mut self.grid
    }

    fn backspace(&mut self) {
        let mut cur = self.grid.cursor();
        if cur.col > 0 {
            cur.col -= 1;
        }
        self.grid.set_cursor(cur);
    }

    fn tab(&mut self) {
        let (cols, _) = self.grid.dims();
        let mut cur = self.grid.cursor();
        let next = (cur.col / 8 + 1) * 8;
        cur.col = next.min(cols - 1);
        self.grid.set_cursor(cur);
    }

    fn line_feed(&mut self) {
        let (cols, lines) = self.grid.dims();
        let mut cur = self.grid.cursor();
        if cur.row + 1 >= lines {
            // Scroll up: move top row into scrollback (preserving its
            // `wrapped` flag so a logical line that started off-screen can
            // still be reflowed later), shift the rest up, blank the
            // bottom. The freshly cleared bottom row is *not* wrapped —
            // it's the beginning of whatever the shell prints next.
            let rows = self.grid.rows_mut();
            let top = std::mem::replace(&mut rows[0], Row::blank(cols));
            self.scrollback.push(top);
            for r in 1..(lines as usize) {
                rows.swap(r - 1, r);
            }
            rows[(lines - 1) as usize] = Row::blank(cols);
        } else {
            cur.row += 1;
            // Ensure the row we're moving into is marked as a fresh
            // logical-line start: LF ends the previous line, wherever it
            // sat. This matters because a preceding wrap would otherwise
            // leave the target row's `wrapped` flag stale from earlier
            // content.
            self.grid.rows_mut()[cur.row as usize].wrapped = false;
        }
        self.grid.set_cursor(cur);
    }

    fn carriage_return(&mut self) {
        let mut cur = self.grid.cursor();
        cur.col = 0;
        self.grid.set_cursor(cur);
    }

    fn print(&mut self, ch: char) {
        // East-Asian Wide / Fullwidth characters occupy two grid cells; zero-
        // width chars (combining marks) fall back to one cell for v0.0.1.
        let width = UnicodeWidthChar::width(ch).unwrap_or(1).max(1) as u16;
        let (cols, lines) = self.grid.dims();
        let mut cur = self.grid.cursor();
        if cur.col + width > cols {
            // Wrapping past the right edge: the next row is a *continuation*
            // of the current logical line, so mark it `wrapped = true` before
            // we place the character on it. This is what lets `resize` re-
            // flow the line as one unit later.
            cur.col = 0;
            cur.row = (cur.row + 1).min(lines - 1);
            self.grid.rows_mut()[cur.row as usize].wrapped = true;
        }
        self.grid.set_cell(
            cur.col,
            cur.row,
            Cell {
                ch,
                fg: self.current_fg,
                bg: self.current_bg,
                attrs: self.current_attrs,
            },
        );
        if width == 2 && cur.col + 1 < cols {
            // Mark the continuation cell as blank so the wide glyph rendered
            // in the previous cell isn't overpainted by a stale character.
            self.grid.set_cell(cur.col + 1, cur.row, Cell::default());
        }
        cur.col += width;
        self.grid.set_cursor(cur);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cursor;

    #[test]
    fn feed_printable_ascii_writes_cells_left_to_right() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hi");
        assert_eq!(t.grid().cell(0, 0).ch, 'h');
        assert_eq!(t.grid().cell(1, 0).ch, 'i');
        assert_eq!(t.grid().cell(2, 0).ch, ' ');
        assert_eq!(t.grid().cursor(), Cursor { col: 2, row: 0 });
    }

    #[test]
    fn feed_wraps_to_next_row_when_reaching_right_edge() {
        let mut t = Terminal::new(3, 3);
        t.feed(b"abcd");
        assert_eq!(t.grid().cell(0, 0).ch, 'a');
        assert_eq!(t.grid().cell(2, 0).ch, 'c');
        assert_eq!(t.grid().cell(0, 1).ch, 'd');
        assert_eq!(t.grid().cursor(), Cursor { col: 1, row: 1 });
    }

    #[test]
    fn feed_skips_non_printable_below_0x20_and_above_0x7e_in_this_task() {
        // This task treats \x00..\x1f and \x7f as no-op.
        // Control chars are handled in Task 4.
        let mut t = Terminal::new(5, 2);
        t.feed(b"\x00A\x01B");
        assert_eq!(t.grid().cell(0, 0).ch, 'A');
        assert_eq!(t.grid().cell(1, 0).ch, 'B');
    }

    #[test]
    fn cr_returns_cursor_to_column_zero() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abc\r");
        assert_eq!(t.grid().cursor(), Cursor { col: 0, row: 0 });
    }

    #[test]
    fn lf_moves_cursor_down_one_row_keeping_column() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abc\n");
        assert_eq!(t.grid().cursor(), Cursor { col: 3, row: 1 });
    }

    #[test]
    fn crlf_moves_to_start_of_next_row() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abc\r\n");
        assert_eq!(t.grid().cursor(), Cursor { col: 0, row: 1 });
    }

    #[test]
    fn backspace_moves_cursor_left_but_stops_at_column_zero() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"ab\x08");
        assert_eq!(t.grid().cursor(), Cursor { col: 1, row: 0 });
        t.feed(b"\x08\x08\x08");
        assert_eq!(t.grid().cursor(), Cursor { col: 0, row: 0 });
    }

    #[test]
    fn horizontal_tab_advances_to_next_multiple_of_eight() {
        let mut t = Terminal::new(40, 3);
        t.feed(b"\t");
        assert_eq!(t.grid().cursor(), Cursor { col: 8, row: 0 });
        t.feed(b"X\t");
        assert_eq!(t.grid().cursor(), Cursor { col: 16, row: 0 });
    }

    #[test]
    fn bell_is_consumed_without_moving_cursor_or_writing() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"\x07");
        assert_eq!(t.grid().cursor(), Cursor { col: 0, row: 0 });
        assert_eq!(t.grid().cell(0, 0).ch, ' ');
    }

    #[test]
    fn csi_cuu_moves_cursor_up() {
        let mut t = Terminal::new(10, 5);
        t.grid_mut().set_cursor(Cursor { col: 3, row: 3 });
        t.feed(b"\x1b[2A");
        assert_eq!(t.grid().cursor(), Cursor { col: 3, row: 1 });
    }

    #[test]
    fn csi_cuu_no_param_defaults_to_one() {
        let mut t = Terminal::new(10, 5);
        t.grid_mut().set_cursor(Cursor { col: 3, row: 3 });
        t.feed(b"\x1b[A");
        assert_eq!(t.grid().cursor(), Cursor { col: 3, row: 2 });
    }

    #[test]
    fn csi_cud_moves_cursor_down_bounded_by_lines() {
        let mut t = Terminal::new(10, 5);
        t.grid_mut().set_cursor(Cursor { col: 0, row: 4 });
        t.feed(b"\x1b[3B");
        assert_eq!(t.grid().cursor(), Cursor { col: 0, row: 4 });
    }

    #[test]
    fn csi_cuf_and_cub_move_horizontally() {
        let mut t = Terminal::new(10, 5);
        t.grid_mut().set_cursor(Cursor { col: 5, row: 2 });
        t.feed(b"\x1b[2C");
        assert_eq!(t.grid().cursor(), Cursor { col: 7, row: 2 });
        t.feed(b"\x1b[3D");
        assert_eq!(t.grid().cursor(), Cursor { col: 4, row: 2 });
    }

    #[test]
    fn csi_cup_absolute_positioning_is_one_based() {
        let mut t = Terminal::new(10, 5);
        t.feed(b"\x1b[3;5H");
        // Row 3, Col 5 in 1-based -> Row 2, Col 4 in 0-based.
        assert_eq!(t.grid().cursor(), Cursor { col: 4, row: 2 });
    }

    #[test]
    fn csi_cup_no_params_moves_to_origin() {
        let mut t = Terminal::new(10, 5);
        t.grid_mut().set_cursor(Cursor { col: 4, row: 2 });
        t.feed(b"\x1b[H");
        assert_eq!(t.grid().cursor(), Cursor { col: 0, row: 0 });
    }

    #[test]
    fn csi_el_0_erases_from_cursor_to_end_of_line() {
        let mut t = Terminal::new(5, 2);
        t.feed(b"abcde");
        t.grid_mut().set_cursor(Cursor { col: 2, row: 0 });
        t.feed(b"\x1b[K");
        assert_eq!(t.grid().cell(0, 0).ch, 'a');
        assert_eq!(t.grid().cell(1, 0).ch, 'b');
        assert_eq!(t.grid().cell(2, 0).ch, ' ');
        assert_eq!(t.grid().cell(3, 0).ch, ' ');
        assert_eq!(t.grid().cell(4, 0).ch, ' ');
    }

    #[test]
    fn csi_el_1_erases_from_start_of_line_to_cursor_inclusive() {
        let mut t = Terminal::new(5, 2);
        t.feed(b"abcde");
        t.grid_mut().set_cursor(Cursor { col: 2, row: 0 });
        t.feed(b"\x1b[1K");
        assert_eq!(t.grid().cell(0, 0).ch, ' ');
        assert_eq!(t.grid().cell(1, 0).ch, ' ');
        assert_eq!(t.grid().cell(2, 0).ch, ' ');
        assert_eq!(t.grid().cell(3, 0).ch, 'd');
        assert_eq!(t.grid().cell(4, 0).ch, 'e');
    }

    #[test]
    fn csi_el_2_erases_entire_line() {
        let mut t = Terminal::new(5, 2);
        t.feed(b"abcde");
        t.feed(b"\x1b[2K");
        for c in 0..5 {
            assert_eq!(t.grid().cell(c, 0).ch, ' ');
        }
    }

    #[test]
    fn csi_ed_2_erases_entire_screen() {
        let mut t = Terminal::new(3, 2);
        t.feed(b"abc\r\ndef");
        t.feed(b"\x1b[2J");
        for r in 0..2 {
            for c in 0..3 {
                assert_eq!(t.grid().cell(c, r).ch, ' ');
            }
        }
    }

    #[test]
    fn sgr_reset_returns_to_default_colors_and_attrs() {
        let mut t = Terminal::new(3, 1);
        t.feed(b"\x1b[31;1mA\x1b[0mB");
        assert_eq!(t.grid().cell(0, 0).fg, Color::Indexed(1));
        assert!(t.grid().cell(0, 0).attrs.bold);
        assert_eq!(t.grid().cell(1, 0).fg, Color::Default);
        assert!(!t.grid().cell(1, 0).attrs.bold);
    }

    #[test]
    fn sgr_basic_foreground_colors_30_to_37_set_indexed_0_to_7() {
        let mut t = Terminal::new(8, 1);
        for i in 0..8u8 {
            let seq = format!("\x1b[{}mX", 30 + i);
            t.feed(seq.as_bytes());
        }
        for i in 0..8u8 {
            assert_eq!(t.grid().cell(i as u16, 0).fg, Color::Indexed(i));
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
            assert_eq!(t.grid().cell(i as u16, 0).fg, Color::Indexed(8 + i));
        }
    }

    #[test]
    fn sgr_background_colors_40_to_47_set_indexed_bg() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[41mX");
        assert_eq!(t.grid().cell(0, 0).bg, Color::Indexed(1));
    }

    #[test]
    fn sgr_38_5_n_selects_256_color_foreground() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[38;5;208mA");
        assert_eq!(t.grid().cell(0, 0).fg, Color::Indexed(208));
    }

    #[test]
    fn sgr_38_2_r_g_b_selects_rgb_foreground() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[38;2;255;100;50mA");
        assert_eq!(t.grid().cell(0, 0).fg, Color::Rgb(255, 100, 50));
    }

    #[test]
    fn sgr_48_5_n_selects_256_color_background() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[48;5;123mA");
        assert_eq!(t.grid().cell(0, 0).bg, Color::Indexed(123));
    }

    #[test]
    fn sgr_48_2_r_g_b_selects_rgb_background() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[48;2;20;30;40mA");
        assert_eq!(t.grid().cell(0, 0).bg, Color::Rgb(20, 30, 40));
    }

    #[test]
    fn sgr_extended_color_can_mix_with_other_params() {
        // \e[1;38;5;196;4m: bold + indexed fg 196 + underline in one sequence.
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[1;38;5;196;4mA");
        let cell = t.grid().cell(0, 0);
        assert!(cell.attrs.bold);
        assert_eq!(cell.fg, Color::Indexed(196));
        assert!(cell.attrs.underline);
    }

    #[test]
    fn sgr_extended_color_over_255_gets_clamped() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[38;2;999;500;300mA");
        assert_eq!(t.grid().cell(0, 0).fg, Color::Rgb(255, 255, 255));
    }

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
        // Subsequent calls return 0 until more bells arrive.
        assert_eq!(t.take_bell_events(), 0);
    }

    #[test]
    fn private_mode_does_not_move_the_cursor() {
        // Regression: before intermediates were routed to a private-mode
        // handler, `ESC[?25h` (show cursor) tumbled into the standard CSI
        // match and interpreted the `h` as noise. Make sure the cursor
        // stays put.
        let mut t = Terminal::new(5, 3);
        t.grid_mut().set_cursor(Cursor { col: 2, row: 1 });
        t.feed(b"\x1b[?25h");
        assert_eq!(t.grid().cursor(), Cursor { col: 2, row: 1 });
    }

    #[test]
    fn wide_char_occupies_two_cells_and_advances_cursor_by_two() {
        let mut t = Terminal::new(6, 1);
        t.feed("あA".as_bytes());
        assert_eq!(t.grid().cell(0, 0).ch, 'あ');
        // Continuation cell is blanked so a later render pass does not
        // stamp a stale glyph on top of the wide character.
        assert_eq!(t.grid().cell(1, 0).ch, ' ');
        assert_eq!(t.grid().cell(2, 0).ch, 'A');
        assert_eq!(t.grid().cursor(), Cursor { col: 3, row: 0 });
    }

    #[test]
    fn wide_char_at_row_edge_wraps_to_the_next_row() {
        let mut t = Terminal::new(3, 2);
        // "Aあ" needs 1 + 2 = 3 cells - it fits on row 0. Then another 'あ'
        // needs 2 more, but only col=3 remains, so it must wrap.
        t.feed("Aあ".as_bytes());
        t.feed("あ".as_bytes());
        assert_eq!(t.grid().cell(0, 0).ch, 'A');
        assert_eq!(t.grid().cell(1, 0).ch, 'あ');
        assert_eq!(t.grid().cell(0, 1).ch, 'あ');
        assert_eq!(t.grid().cursor(), Cursor { col: 2, row: 1 });
    }

    #[test]
    fn feed_decodes_multi_byte_utf8_as_a_single_char() {
        // "あ" is U+3042, encoded in UTF-8 as E3 81 82. It is East-Asian Wide,
        // so it occupies two cells and advances the cursor by two.
        let mut t = Terminal::new(4, 1);
        t.feed(&[0xe3, 0x81, 0x82]);
        assert_eq!(t.grid().cell(0, 0).ch, 'あ');
        assert_eq!(t.grid().cell(1, 0).ch, ' ');
        assert_eq!(t.grid().cursor(), Cursor { col: 2, row: 0 });
    }

    #[test]
    fn feed_handles_utf8_split_across_multiple_calls() {
        let mut t = Terminal::new(4, 1);
        t.feed(&[0xe3]);
        t.feed(&[0x81]);
        t.feed(&[0x82]);
        assert_eq!(t.grid().cell(0, 0).ch, 'あ');
    }

    #[test]
    fn ascii_after_multi_byte_utf8_is_placed_two_cells_over() {
        let mut t = Terminal::new(4, 1);
        t.feed("あA".as_bytes());
        assert_eq!(t.grid().cell(0, 0).ch, 'あ');
        // Cell 1 is the wide-char continuation blank; 'A' lands in cell 2.
        assert_eq!(t.grid().cell(2, 0).ch, 'A');
    }

    #[test]
    fn resize_replaces_grid_and_clamps_cursor() {
        let mut t = Terminal::new(10, 5);
        t.grid_mut().set_cursor(Cursor { col: 8, row: 4 });
        t.resize(4, 3);
        assert_eq!(t.grid().dims(), (4, 3));
        assert_eq!(t.grid().cursor(), Cursor { col: 3, row: 2 });
    }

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
            // Move away from the default state first so a no-op wouldn't
            // silently pass the assertion.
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
        t.feed(b"\x1b[6 q"); // move away from default
        t.feed(b"\x1b[ q"); // empty param
        assert_eq!(t.cursor_style(), CursorStyle::Block);
        assert!(t.cursor_blinking());
    }

    #[test]
    fn decscusr_unknown_param_leaves_state_unchanged() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b[5 q"); // Blinking Bar
        t.feed(b"\x1b[9 q"); // undefined
        assert_eq!(t.cursor_style(), CursorStyle::Bar);
        assert!(t.cursor_blinking());
    }

    #[test]
    fn plain_csi_q_without_space_intermediate_does_not_touch_cursor_style() {
        let mut t = Terminal::new(4, 1);
        t.feed(b"\x1b[5 q"); // Blinking Bar
        t.feed(b"\x1b[q"); // no intermediate — must not reset
        assert_eq!(t.cursor_style(), CursorStyle::Bar);
        assert!(t.cursor_blinking());
    }

    #[test]
    fn line_feed_at_last_row_scrolls_and_pushes_top_row_to_scrollback() {
        let mut t = Terminal::new(3, 2);
        t.feed(b"aaa\r\nbbb");
        t.feed(b"\r\n");
        // Now top row "aaa" should have moved into scrollback,
        // "bbb" should be on row 0, and row 1 should be empty.
        assert_eq!(t.scrollback().len(), 1);
        assert_eq!(t.scrollback().get(0).unwrap().cells[0].ch, 'a');
        assert_eq!(t.grid().cell(0, 0).ch, 'b');
        assert_eq!(t.grid().cell(0, 1).ch, ' ');
        assert_eq!(t.grid().cursor().row, 1);
    }

    // ---------- Row `wrapped` flag: print / LF / wide-char ----------

    #[test]
    fn print_past_right_edge_marks_the_new_row_wrapped_true() {
        let mut t = Terminal::new(3, 3);
        t.feed(b"abcd");
        // "abc" fills row 0; 'd' spills to row 1 as a continuation.
        assert!(!t.grid().row(0).wrapped);
        assert!(t.grid().row(1).wrapped);
    }

    #[test]
    fn line_feed_leaves_the_new_row_wrapped_false() {
        let mut t = Terminal::new(3, 3);
        t.feed(b"ab\n");
        // LF ended the logical line; row 1 must not be a continuation.
        assert!(!t.grid().row(1).wrapped);
    }

    #[test]
    fn wrap_then_lf_then_wrap_marks_the_second_continuation_row_only() {
        let mut t = Terminal::new(3, 4);
        // "abc" fills row 0, 'd' wraps to row 1 (wrapped=true).
        // CRLF ends the logical line and drops the cursor to row 2 col 0
        // (wrapped=false). "efgh" then fills row 2 and wraps 'h' to row 3
        // (wrapped=true).
        t.feed(b"abcd\r\nefgh");
        assert!(!t.grid().row(0).wrapped);
        assert!(t.grid().row(1).wrapped);
        assert!(!t.grid().row(2).wrapped);
        assert!(t.grid().row(3).wrapped);
    }

    #[test]
    fn wide_char_forced_wrap_marks_the_next_row_wrapped_true() {
        let mut t = Terminal::new(3, 3);
        // "Aあ" needs 1 + 2 = 3 cells, exactly filling row 0. The next
        // wide char has no room and must wrap; the row it lands on is a
        // continuation of the same logical line.
        t.feed("Aあ".as_bytes());
        t.feed("あ".as_bytes());
        assert!(!t.grid().row(0).wrapped);
        assert!(t.grid().row(1).wrapped);
    }

    #[test]
    fn scrolling_pushes_wrapped_flag_into_scrollback_verbatim() {
        // Fill 2 rows where row 0 is a fresh line and row 1 is a wrapped
        // continuation, then LF twice to scroll both rows into scrollback.
        let mut t = Terminal::new(3, 2);
        t.feed(b"abcd"); // row 0 = "abc", row 1 = "d" wrapped
        assert!(t.grid().row(1).wrapped);
        t.feed(b"\n\n");
        // Newest scrollback entry (index 0) is what was row 1 - a wrapped
        // continuation. Older (index 1) is what was row 0 - not wrapped.
        assert_eq!(t.scrollback().len(), 2);
        assert!(t.scrollback().get(0).unwrap().wrapped);
        assert!(!t.scrollback().get(1).unwrap().wrapped);
    }
}
