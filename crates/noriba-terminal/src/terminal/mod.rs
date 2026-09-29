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
use crate::screen::{ActiveScreen, Screen};
use crate::selection::Selection;
#[cfg(test)]
use crate::selection::{SelectionMode, SelectionPoint};
use crate::{Attributes, Cell, Color, CursorStyle, Parser, ParserEvent};
use std::sync::Arc;
use unicode_segmentation::UnicodeSegmentation;

mod types;
use types::Charset;
pub use types::{
    MouseEncoding, MouseTrackingMode, SYNC_OUTPUT_TIMEOUT_MS, SyncOutput, TerminalDefaults,
};
mod ops;
#[cfg(test)]
use ops::extract_row_slice;
pub mod shell_integration;
pub use shell_integration::ShellIntegrationEvent;
mod vt;
mod width;
use width::is_regional_indicator;
#[cfg(test)]
use width::is_regional_indicator_pair;
pub use width::{char_cell_width, cluster_cell_width};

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

/// Soft upper bound on how many response bytes may queue between
/// `drain_out` calls. Serves two purposes: prevents pathological
/// growth if the caller never drains (e.g. pty crashed silently),
/// and gives us a place to `warn!` when we start dropping so the
/// symptom is visible in logs rather than a mysterious hang.
const OUT_BUFFER_CAP: usize = 4096;

pub struct Terminal {
    /// Buffer, cursor, viewport, and scrollback for the primary screen.
    primary: Screen,
    /// Alternate screen buffer — held even when inactive so alt-screen apps
    /// keep their contents across a `?1049h`/`?1049l` toggle cycle inside
    /// a single session. `scrollback_capacity` is `0` per xterm convention.
    alternate: Screen,
    /// Which of `primary` / `alternate` receives parser output and is
    /// rendered. Flipped by `?1049h` / `?1049l`.
    active: ActiveScreen,

    /// Grid width in cells.
    cols: u16,
    /// Height of the live viewport (and of what the user sees).
    viewport_rows: u16,

    /// Attributes applied to any cell we print next.
    current_attrs: Attributes,
    current_fg: Color,
    current_bg: Color,
    /// Charsets designated into G0 / G1 by SCS (`ESC ( F` / `ESC ) F`).
    /// Lives beside the SGR state because, like it, it shapes every glyph
    /// printed next and is shared by both screens.
    charsets: [Charset; 2],
    /// Which of `charsets` is invoked into GL: 0 after SI (0x0F), 1 after
    /// SO (0x0E).
    gl: usize,
    parser: Parser,
    /// UTF-8 continuation buffer: printable bytes arrive one at a time from
    /// the parser, but a Japanese character (or any non-ASCII scalar) spans
    /// 2-4 of them. We accumulate here until the buffer decodes into one or
    /// more chars.
    utf8_buf: Vec<u8>,
    /// Position/text of the most recently written leader cell. Exists to
    /// recover from a PTY chunk boundary that falls *between* a base emoji
    /// and the Zero-Width Joiner that glues it to more emoji: the base
    /// flushes immediately (see `is_cluster_potentially_incomplete`'s
    /// doc comment), so by the time the ZWJ arrives the joining context
    /// would otherwise be lost. `handle_print_byte` detects a decoded
    /// buffer that *starts* with a lone ZWJ, checks the cursor still sits
    /// immediately after this leader (proving nothing else interposed),
    /// and if so re-prepends `text` and rewinds the cursor so the eventual
    /// flush overwrites this cell with the fully joined cluster instead of
    /// starting a new one. Invalidated (set to `None`) anywhere the cursor
    /// or buffer can move out from under it — see the `utf8_buf.clear()`
    /// call sites in `handle_event` and `resize`.
    last_leader: Option<LastLeader>,
    /// Tracks whether the shell has enabled xterm bracketed-paste mode (via
    /// `ESC[?2004h`). When true, callers pasting from the clipboard should
    /// wrap the payload with the `ESC[200~` / `ESC[201~` markers so the
    /// shell treats it as one atomic paste.
    bracketed_paste: bool,
    /// Latest window title requested via OSC 0 / 2.
    title: Option<String>,
    /// Whether a new window title was received via OSC 0 / 2 since the last `take_title_update`.
    title_updated: bool,
    /// Latest cwd requested by the shell via OSC 7 (`file://<host><path>`).
    /// `<path>` is stored verbatim (native separators preserved, percent
    /// escapes decoded, `file://` scheme + host label stripped). `None`
    /// until the shell has emitted an OSC 7 payload at least once.
    cwd: Option<String>,
    /// Count of BEL (0x07) receipts since the last `take_bell_events` call.
    bell_count: u64,
    /// v0.4.6: OSC 133 events accumulated since the last drain by
    /// `take_shell_events`. Populated by `handle_osc_133`.
    shell_events: Vec<ShellIntegrationEvent>,
    /// v0.4.6: command line captured from OSC 133 ; E, consumed by the
    /// next OSC 133 ; C. Reset when consumed.
    pending_command_line: Option<String>,
    /// Cursor shape, driven by DECSCUSR (`ESC[<n> q`).
    cursor_style: CursorStyle,
    /// Whether the cursor should blink; independent from `cursor_style`.
    cursor_blinking: bool,
    /// Whether the cursor should be drawn at all (DECTCEM, `?25h` / `?25l`).
    /// Independent from `cursor_blinking` and `cursor_style` — a hidden
    /// cursor is simply not drawn, and blink phase keeps advancing so a
    /// subsequent `?25h` picks up wherever the timer currently sits.
    cursor_visible: bool,
    /// DECCKM cursor-keys application mode (`?1h` / `?1l`). When true the
    /// caller's `encode` path emits `\EOA/B/C/D` for the arrow keys instead
    /// of `\E[A/B/C/D`; vim/less/Ink toggle this to distinguish "cursor key"
    /// from other CSI-A/B/C/D sequences their key bindings might see.
    cursor_key_app_mode: bool,
    /// User-driven text selection, if any. Coordinates are absolute buffer
    /// indices so scrolling the viewport does not disturb an active
    /// selection. Scrollback eviction slides it up (or drops it once its
    /// rows are gone) — see `extend_buffer_by_one`.
    selection: Option<Selection>,
    /// Mouse event stream mode requested via `?1000` / `?1002`.
    mouse_tracking: MouseTrackingMode,
    /// Mouse event byte encoding requested via `?1006`.
    mouse_encoding: MouseEncoding,
    /// Synchronized output window requested via `?2026`.
    sync_output: SyncOutput,

    /// Response bytes queued for the caller to drain and write back to
    /// the PTY. Filled by DSR/CPR handling and any future terminal→host
    /// response paths (DA, DECRQM, XTGETTCAP …). Drained by
    /// `App::pump_pty` after each parse pass so replies land in the
    /// pty as soon as the next event loop tick fires.
    out_buffer: Vec<u8>,
}

/// See `Terminal::last_leader`.
#[derive(Debug, Clone)]
struct LastLeader {
    row: usize,
    col: u16,
    width: u16,
    text: Arc<str>,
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
        Self {
            primary: Screen::new(cols, viewport_rows, defaults.scrollback_lines),
            alternate: Screen::new(cols, viewport_rows, 0),
            active: ActiveScreen::Primary,
            cols,
            viewport_rows,
            current_attrs: Attributes::default(),
            current_fg: Color::Default,
            current_bg: Color::Default,
            charsets: [Charset::Ascii; 2],
            gl: 0,
            parser: Parser::new(),
            utf8_buf: Vec::with_capacity(4),
            last_leader: None,
            bracketed_paste: false,
            title: None,
            title_updated: false,
            cwd: None,
            bell_count: 0,
            shell_events: Vec::new(),
            pending_command_line: None,
            cursor_style: defaults.cursor_style,
            cursor_blinking: defaults.cursor_blinking,
            cursor_visible: true,
            cursor_key_app_mode: false,
            selection: None,
            mouse_tracking: MouseTrackingMode::Off,
            mouse_encoding: MouseEncoding::Default,
            sync_output: SyncOutput::default(),
            out_buffer: Vec::new(),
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
        let screen = self.active_screen();
        // Cursor is guaranteed to sit inside the live viewport by the
        // invariants; the subtraction is safe.
        let row = screen.cursor_row.saturating_sub(live_top) as u16;
        Cursor {
            col: screen.cursor_col,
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
        self.active_screen().buffer[idx].cells[col as usize].clone()
    }

    /// Extract text near the current cursor position on the current
    /// line, as UTF-8. Used by the GUI layer to answer
    /// `IMR_DOCUMENTFEED` (surrounding context for IME predictive
    /// conversion, e.g. ATOK 推測変換). `before_chars` is how many cells
    /// to walk left from the cursor; `after_chars` is how many cells to
    /// walk right (inclusive of / starting at the cursor cell).
    ///
    /// Wide-char continuation cells (leader has width 2) are skipped —
    /// only the leader's glyph is emitted, so `"こんにちは"` (5 wide
    /// chars = 10 cells) contributes 5 chars, not 10.
    ///
    /// Empty cells (unwritten grid) render as literal spaces; the
    /// caller can trim if they want but the padding preserves column
    /// positions in the extracted string.
    pub fn extract_line_around_caret(&self, before_chars: usize, after_chars: usize) -> String {
        let cur = self.cursor();
        let cols = self.cols;
        let start = (cur.col as usize)
            .saturating_sub(before_chars)
            .min(u16::MAX as usize) as u16;
        let end = (cur.col as usize + after_chars).min(cols as usize) as u16;
        let mut out = String::new();
        let mut c = start;
        while c < end {
            let cell = self.cell(c, cur.row);
            // Skip wide-char continuation cell (a blank right half of
            // a preceding wide char).
            let is_continuation = cell.ch == ' ' && cell.text.is_none() && c > 0 && {
                let prev = self.cell(c - 1, cur.row);
                char_cell_width(prev.ch) == 2
                    || prev.text.as_deref().is_some_and(|t| {
                        use unicode_width::UnicodeWidthStr;
                        UnicodeWidthStr::width(t) == 2
                    })
            };
            if !is_continuation {
                if let Some(text) = cell.text.as_deref() {
                    out.push_str(text);
                } else {
                    out.push(cell.ch);
                }
            }
            c += 1;
        }
        out
    }

    /// Currently-active screen (Primary by default). Only mutated via
    /// `?1049h` / `?1049l`; exposed for tests and diagnostics.
    pub fn active(&self) -> ActiveScreen {
        self.active
    }

    /// Borrow the screen that parser output should write into. All grid
    /// mutations must go through this or `active_screen_mut()` rather than
    /// reaching into `self.primary` directly, so `?1049` toggling routes
    /// output correctly.
    fn active_screen(&self) -> &Screen {
        match self.active {
            ActiveScreen::Primary => &self.primary,
            ActiveScreen::Alternate => &self.alternate,
        }
    }

    fn active_screen_mut(&mut self) -> &mut Screen {
        match self.active {
            ActiveScreen::Primary => &mut self.primary,
            ActiveScreen::Alternate => &mut self.alternate,
        }
    }

    /// Latest window title requested by the shell via OSC 0 / 2. `None`
    /// when no title has been set yet.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// Consume and return the window title if a new OSC 0 / 2 sequence was
    /// received since the last call. Subsequent calls return `None` until
    /// the shell emits another OSC 0 / 2.
    pub fn take_title_update(&mut self) -> Option<String> {
        if self.title_updated {
            self.title_updated = false;
            self.title.clone()
        } else {
            None
        }
    }

    /// Latest cwd requested by the shell via OSC 7. `None` when no OSC 7
    /// payload has been received yet, or when every received payload has
    /// failed validation (missing `file://` scheme, empty path, ...).
    pub fn cwd(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    /// Consume and return the number of BEL (0x07) bytes received since
    /// the last call.
    pub fn take_bell_events(&mut self) -> u64 {
        std::mem::take(&mut self.bell_count)
    }

    /// v0.4.6: drain the accumulated shell integration events. The buffer
    /// is emptied; subsequent calls return `Vec::new()` until the shell
    /// emits more OSC 133 sequences.
    pub fn take_shell_events(&mut self) -> Vec<ShellIntegrationEvent> {
        std::mem::take(&mut self.shell_events)
    }

    /// Fabricate a shell integration event directly, bypassing the OSC 133
    /// parser. Used by `noriba-gui`'s integration tests to drive
    /// `App::sync_shell_integration_events` without an OSC 133 byte stream.
    #[doc(hidden)]
    pub fn push_shell_event_for_test(&mut self, event: ShellIntegrationEvent) {
        self.shell_events.push(event);
    }

    /// Drain queued host-response bytes (DSR/CPR replies for now, more
    /// VT responses later). Returns an owned `Vec<u8>` via `mem::take`
    /// so the caller can hand it straight to `pty.write` without a
    /// second copy. Idempotent — calling twice yields empty the second
    /// time.
    pub fn drain_out(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.out_buffer)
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

    /// Override the current cursor shape from outside DECSCUSR — used by
    /// the GUI when the user changes Terminal Settings and expects the
    /// change to reflect on every already-open terminal, not just newly
    /// spawned ones. A subsequent DECSCUSR from the shell still wins as
    /// before.
    pub fn set_cursor_style(&mut self, style: CursorStyle) {
        self.cursor_style = style;
    }

    /// Override the cursor blink flag; see `set_cursor_style`.
    pub fn set_cursor_blinking(&mut self, blinking: bool) {
        self.cursor_blinking = blinking;
    }

    /// Whether the cursor should be drawn (DECTCEM `?25`). Hidden by an
    /// app with `\x1b[?25l`, restored with `\x1b[?25h`. Defaults to true.
    pub fn cursor_visible(&self) -> bool {
        self.cursor_visible
    }

    /// Whether the shell has requested cursor-keys application mode
    /// (DECCKM `?1`). When true, callers translating arrow keys should
    /// emit `\EOA/B/C/D` instead of `\E[A/B/C/D`. Defaults to false
    /// (normal mode) — vim/less/Ink enable it during their own sessions.
    pub fn cursor_key_app_mode(&self) -> bool {
        self.cursor_key_app_mode
    }

    /// Current mouse tracking mode (`?1000` / `?1002`). `Off` by default.
    pub fn mouse_tracking(&self) -> MouseTrackingMode {
        self.mouse_tracking
    }

    /// Current mouse event byte encoding (`?1006`). `Default` (X11) until
    /// the shell requests SGR.
    pub fn mouse_encoding(&self) -> MouseEncoding {
        self.mouse_encoding
    }

    /// Convenience: `mouse_tracking() != MouseTrackingMode::Off`.
    pub fn is_mouse_tracking_active(&self) -> bool {
        self.mouse_tracking != MouseTrackingMode::Off
    }

    /// Current `?2026` synchronized output state.
    pub fn sync_output(&self) -> &SyncOutput {
        &self.sync_output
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
        let screen = self.active_screen();
        let idx = screen.viewport_top + screen_row as usize;
        screen.buffer.get(idx)
    }

    /// Cursor's position *within the user's viewport*, or `None` when the
    /// user has scrolled into history so the shell's caret is off-screen.
    /// Renderers use this to decide whether to draw the cursor at all.
    pub fn viewport_cursor(&self) -> Option<(u16, u16)> {
        let screen = self.active_screen();
        if screen.cursor_row < screen.viewport_top {
            return None;
        }
        let rel = screen.cursor_row - screen.viewport_top;
        if rel >= self.viewport_rows as usize {
            return None;
        }
        Some((screen.cursor_col, rel as u16))
    }

    // -------------------------------------------------------------------
    // Feed & event dispatch
    // -------------------------------------------------------------------

    pub fn feed(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        // Shell output does not clear a mouse selection: a running
        // command's steady output would otherwise wipe it before the
        // user can copy it. The stored absolute rows stay valid as the
        // buffer grows, and `extend_buffer_by_one` slides them up on
        // scrollback eviction (dropping the selection once its text is
        // evicted).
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
                self.last_leader = None;
                match b {
                    0x08 => self.backspace(),
                    0x09 => self.tab(),
                    0x0a => self.line_feed(),
                    0x0d => self.carriage_return(),
                    0x07 => self.bell_count = self.bell_count.saturating_add(1),
                    0x0e => self.gl = 1,
                    0x0f => self.gl = 0,
                    _ => {}
                }
            }
            ParserEvent::Csi {
                params,
                intermediates,
                final_byte,
            } => {
                self.utf8_buf.clear();
                self.last_leader = None;
                self.handle_csi(&params, &intermediates, final_byte);
            }
            ParserEvent::Osc { params } => {
                self.utf8_buf.clear();
                self.last_leader = None;
                self.handle_osc(&params);
            }
            ParserEvent::Esc {
                intermediates,
                final_byte,
            } => {
                self.utf8_buf.clear();
                self.last_leader = None;
                self.handle_esc(&intermediates, final_byte);
            }
        }
    }

    /// Feed one printable byte into the character-assembly pipeline.
    ///
    /// ASCII bytes short-circuit into `print(char)` for latency — the
    /// common case for ordinary text should not pay for grapheme
    /// segmentation. Everything else accumulates in `utf8_buf` until we
    /// hold a complete UTF-8 sequence *and* the final grapheme cluster
    /// isn't obviously incomplete (see `is_cluster_potentially_incomplete`).
    /// Complete clusters are dispatched via `print_cluster`; the last
    /// cluster is held back if it could still grow, so ZWJ / regional-
    /// indicator sequences that arrive one byte at a time reassemble
    /// correctly.
    ///
    /// The buffer cap is 32 bytes — enough for a family emoji with skin
    /// tones (~20 bytes) plus headroom, but bounded so a malformed stream
    /// can't accumulate indefinitely.
    fn handle_print_byte(&mut self, b: u8) {
        // ASCII fast path — bypass UTF-8 buffer and cluster iteration.
        // The GL charset only ever remaps ASCII, so it rides this path.
        if b < 0x80 && self.utf8_buf.is_empty() {
            self.print(self.charsets[self.gl].map(b));
            return;
        }
        self.utf8_buf.push(b);
        match std::str::from_utf8(&self.utf8_buf) {
            Ok(s) => {
                // Own a copy so `graphemes`/`last` don't keep borrowing
                // `self.utf8_buf` — `print_cluster` below needs `&mut self`.
                let mut s = s.to_owned();
                // A decoded buffer that *starts* with a lone ZWJ, VS16,
                // VS15, or skin-tone modifier means the base character it
                // should glue to was already flushed by a *previous* call
                // (see `last_leader`'s doc comment). Recover the lost
                // context by pulling that cluster back in as a prefix and
                // rewinding the cursor to its cell — provided the cursor
                // still sits exactly where that cluster left it, proving
                // nothing else interposed.
                let starts_with_continuation = s.chars().next().is_some_and(|c| {
                    c == '\u{200D}'
                        || c == '\u{FE0F}'
                        || unicode_properties::emoji::is_text_presentation_selector(c)
                        || is_skin_tone_modifier(c)
                });
                if starts_with_continuation {
                    let adjacent = self.last_leader.as_ref().is_some_and(|prev| {
                        let screen = self.active_screen();
                        screen.cursor_row == prev.row
                            && screen.cursor_col == prev.col.saturating_add(prev.width)
                    });
                    if adjacent {
                        let prev = self.last_leader.take().unwrap();
                        s = format!("{}{}", prev.text, s);
                        let screen = self.active_screen_mut();
                        screen.cursor_row = prev.row;
                        screen.cursor_col = prev.col;
                    }
                }
                let graphemes: Vec<&str> = s.graphemes(true).collect();
                if graphemes.is_empty() {
                    self.utf8_buf.clear();
                    return;
                }
                // All clusters except the last one are unambiguously
                // complete (a following char would have started a new
                // cluster already).
                for g in &graphemes[..graphemes.len() - 1] {
                    self.print_cluster(g);
                }
                let last = graphemes[graphemes.len() - 1];
                if is_cluster_potentially_incomplete(last) {
                    // Retain only the trailing cluster; drop everything
                    // that's already been printed. Rebuilt from `s` rather
                    // than drained from the old `utf8_buf`, since `s` may
                    // have grown via the reconstitution above.
                    let consumed = s.len() - last.len();
                    self.utf8_buf.clear();
                    self.utf8_buf.extend_from_slice(&s.as_bytes()[consumed..]);
                } else {
                    self.print_cluster(last);
                    self.utf8_buf.clear();
                }
            }
            Err(e) => {
                if e.error_len().is_some() || self.utf8_buf.len() >= 32 {
                    // Malformed-input guard: if bytes keep piling up but
                    // never form valid UTF-8, drop them at 32 bytes to
                    // prevent unbounded growth. This does NOT bound cluster
                    // length — a valid-UTF-8 emoji sequence 40+ bytes long
                    // stays buffered until it's flushed, since
                    // `str::from_utf8` succeeds on each intermediate valid
                    // prefix (see the `Ok(s)` arm above) and we drain into
                    // `graphemes(true)` there instead of hitting this cap.
                    self.utf8_buf.clear();
                }
            }
        }
    }

    fn backspace(&mut self) {
        let screen = self.active_screen_mut();
        if screen.cursor_col > 0 {
            screen.cursor_col -= 1;
        }
    }

    fn tab(&mut self) {
        let cols = self.cols;
        let screen = self.active_screen_mut();
        let next = (screen.cursor_col / 8 + 1) * 8;
        screen.cursor_col = next.min(cols - 1);
    }

    /// LF: end the current logical line and drop to the next one.
    fn line_feed(&mut self) {
        self.advance_line(false);
    }

    fn carriage_return(&mut self) {
        self.active_screen_mut().cursor_col = 0;
    }

    /// Write a printable scalar at the cursor. Handles right-edge wrap by
    /// marking the destination row as a `wrapped` continuation so reflow
    /// can rebuild the logical line later.
    fn print(&mut self, ch: char) {
        let width = char_cell_width(ch);
        let cols = self.cols;
        if self.active_screen().cursor_col + width > cols {
            self.active_screen_mut().cursor_col = 0;
            self.advance_line(true);
        }
        let fg = self.current_fg;
        let bg = self.current_bg;
        let attrs = self.current_attrs;
        let screen = self.active_screen_mut();
        let col = screen.cursor_col;
        let row_idx = screen.cursor_row;
        let row = &mut screen.buffer[row_idx];
        row.cells[col as usize] = Cell {
            ch,
            text: None,
            fg,
            bg,
            attrs,
        };
        if width == 2 && col + 1 < cols {
            // Continuation cell inherits leader's bg/fg/attrs so SGR
            // background highlight covers both halves of a wide character.
            // ch stays as space and text stays None — the renderer paints
            // the leader's glyph across both cells, and this cell only
            // contributes background/attribute fill.
            row.cells[(col + 1) as usize] = Cell {
                ch: ' ',
                text: None,
                fg,
                bg,
                attrs,
            };
        }
        // Deliberately does NOT set `last_leader` — only genuine cluster
        // leaders from `print_cluster` are valid splice targets. Setting it
        // here would let a following VS16/ZWJ/skin-tone byte splice onto
        // plain ASCII (e.g. "A" + "\u{FE0F}"), widening an ordinary letter
        // to 2 cells.
        self.active_screen_mut().cursor_col += width;
    }

    /// Print a full grapheme cluster into one leader cell. When the
    /// cluster is a single scalar (ASCII / CJK / a bare emoji code point)
    /// we skip the `Arc<str>` allocation and store only `ch` — matching
    /// what `print(char)` would do — so the common path stays cheap. For
    /// multi-scalar clusters (VS16/VS15, ZWJ sequences, skin-tone
    /// modifiers, regional-indicator pairs) the full cluster text is
    /// materialised into an `Arc<str>` on the leader cell, and the
    /// continuation cell (if width==2) is blanked so a later renderer
    /// doesn't stamp stale glyphs.
    ///
    /// Wrap semantics mirror `print(char)`: a cluster that would overflow
    /// the right edge advances the line first (with `wrapped=true`) so
    /// reflow later rebuilds the logical line correctly.
    fn print_cluster(&mut self, cluster: &str) {
        if cluster.is_empty() {
            return; // defensive; handle_print_byte should never send empty
        }
        let cols = self.cols;
        // Clamp width to cols per spec §10.2.1 — a pathological cols=1
        // grid with a width=2 cluster would otherwise let cursor_col
        // sit at 2 (out of range) between calls, and every subsequent
        // print would waste a row wrapping. Clip lets the cluster
        // occupy the whole degenerate row instead.
        let width = cluster_cell_width(cluster).min(cols).max(1);
        if self.active_screen().cursor_col + width > cols {
            self.active_screen_mut().cursor_col = 0;
            self.advance_line(true);
        }
        let fg = self.current_fg;
        let bg = self.current_bg;
        let attrs = self.current_attrs;
        let first_char = cluster.chars().next().unwrap_or(' ');
        let mut chars = cluster.chars();
        chars.next();
        let is_multiscalar = chars.next().is_some();
        let text = if is_multiscalar {
            Some(Arc::<str>::from(cluster))
        } else {
            None
        };
        // Reuse the same allocation for `last_leader.text` rather than
        // allocating a second time — the leader is either the Cell's own
        // `Arc<str>` (multi-scalar) or freshly built from the single-scalar
        // cluster (Cell.text stays None for that fast path).
        let leader_text: Arc<str> = match &text {
            Some(t) => Arc::clone(t),
            None => Arc::<str>::from(cluster),
        };
        let screen = self.active_screen_mut();
        let col = screen.cursor_col;
        let row_idx = screen.cursor_row;
        let row = &mut screen.buffer[row_idx];
        row.cells[col as usize] = Cell {
            ch: first_char,
            text,
            fg,
            bg,
            attrs,
        };
        if width == 2 && col + 1 < cols {
            row.cells[(col + 1) as usize] = Cell {
                ch: ' ',
                text: None,
                fg,
                bg,
                attrs,
            };
        }
        self.last_leader = Some(LastLeader {
            row: row_idx,
            col,
            width,
            text: leader_text,
        });
        self.active_screen_mut().cursor_col += width;
    }

    /// Move the cursor to the next line. If it was already sitting at the
    /// bottom of the live viewport we extend the buffer instead — the
    /// buffer + viewport model turns "scroll" into "buffer grows".
    fn advance_line(&mut self, wrapped: bool) {
        let live_bottom = self.live_top() + self.viewport_rows as usize - 1;
        if self.active_screen().cursor_row >= live_bottom {
            self.extend_buffer_by_one();
            // extend_buffer_by_one() may have shifted cursor_row down (if
            // it evicted from the front) and/or grown buffer.len().
            // Either way, the cursor's new home is the freshly pushed row
            // at the very end.
            let screen = self.active_screen_mut();
            screen.cursor_row = screen.buffer.len() - 1;
        } else {
            self.active_screen_mut().cursor_row += 1;
        }
        let screen = self.active_screen_mut();
        screen.buffer[screen.cursor_row].wrapped = wrapped;
    }

    /// Grow the buffer by one blank row at the bottom, evicting from the
    /// front if we've exceeded scrollback_capacity + viewport_rows. When we
    /// evict, `cursor_row`, `viewport_top` and the selection rows are
    /// decremented by the eviction count so their semantic positions stay
    /// the same; when
    /// we're in follow-live mode, `viewport_top` is finally pinned to the
    /// new live top so it always shows the fresh row.
    fn extend_buffer_by_one(&mut self) {
        let cols = self.cols;
        let viewport_rows = self.viewport_rows as usize;
        let mut evicted = 0usize;
        {
            let screen = self.active_screen_mut();
            screen.buffer.push_back(Row::blank(cols));
            let max_total = screen.scrollback_capacity + viewport_rows;
            while screen.buffer.len() > max_total {
                screen.buffer.pop_front();
                screen.cursor_row = screen.cursor_row.saturating_sub(1);
                screen.viewport_top = screen.viewport_top.saturating_sub(1);
                evicted += 1;
            }
        }
        if evicted > 0 {
            self.shift_selection_up(evicted);
        }
        if self.active_screen().follow_live {
            let live_top = self.live_top();
            self.active_screen_mut().viewport_top = live_top;
        }
    }

    /// Slide the selection's absolute rows up by `evicted` rows removed
    /// from the buffer front. Drops the selection when either endpoint
    /// sat on an evicted row: part of the text the user picked is gone,
    /// so the range no longer describes it.
    fn shift_selection_up(&mut self, evicted: usize) {
        let Some(sel) = self.selection.as_mut() else {
            return;
        };
        match (
            sel.anchor.row.checked_sub(evicted),
            sel.active.row.checked_sub(evicted),
        ) {
            (Some(anchor_row), Some(active_row)) => {
                sel.anchor.row = anchor_row;
                sel.active.row = active_row;
            }
            _ => self.selection = None,
        }
    }

    // -------------------------------------------------------------------
    // Internal helpers
    // -------------------------------------------------------------------

    /// Absolute buffer index of the top of the live viewport (what the
    /// shell believes is row 0 on screen).
    fn live_top(&self) -> usize {
        self.active_screen()
            .buffer
            .len()
            .saturating_sub(self.viewport_rows as usize)
    }

    // -------------------------------------------------------------------
    // Test helpers
    // -------------------------------------------------------------------

    /// Move the cursor by shell coordinates (live-viewport relative).
    /// Sole purpose is unit tests that used to reach through `Grid`.
    #[cfg(test)]
    pub(crate) fn set_cursor(&mut self, cur: Cursor) {
        let row = (cur.row as usize).min(self.viewport_rows as usize - 1);
        let live_top = self.live_top();
        let cols = self.cols;
        let screen = self.active_screen_mut();
        screen.cursor_row = live_top + row;
        screen.cursor_col = cur.col.min(cols - 1);
    }

    /// Direct read of buffer.len(). Tests only.
    #[cfg(test)]
    pub(crate) fn buffer_len(&self) -> usize {
        self.active_screen().buffer.len()
    }

    /// Read a live-viewport row's `wrapped` flag. Tests only.
    #[cfg(test)]
    pub(crate) fn row_wrapped(&self, screen_row: u16) -> bool {
        let idx = self.live_top() + screen_row as usize;
        self.active_screen().buffer[idx].wrapped
    }

    /// Read-only accessor for a specific cell in the active screen's live
    /// viewport. Intended for integration tests that assert on grid state
    /// after feeding byte sequences; production code should route through
    /// higher-level APIs (renderer's `viewport_rows`, selection, etc.).
    ///
    /// `screen_row` is 0-based relative to the top of the live viewport;
    /// `col` is 0-based column. Both are clamped so callers can pass
    /// past-the-edge values without panicking.
    pub fn cell_at(&self, screen_row: u16, col: u16) -> &Cell {
        let screen = self.active_screen();
        let cols = self.cols.max(1);
        let viewport_rows = self.viewport_rows.max(1);
        let row_off = (screen_row as usize).min(viewport_rows as usize - 1);
        let col_idx = (col as usize).min(cols as usize - 1);
        let row_idx = (self.live_top() + row_off).min(screen.buffer.len() - 1);
        &screen.buffer[row_idx].cells[col_idx]
    }

    /// Current cursor position in the active screen, expressed as
    /// (screen_row, col) with `screen_row` relative to the live viewport
    /// top (0-based). Same intent as `cell_at`: integration tests only.
    pub fn cursor_screen_position(&self) -> (u16, u16) {
        let screen = self.active_screen();
        let row = screen.cursor_row.saturating_sub(self.live_top()) as u16;
        (row, screen.cursor_col)
    }
}

/// Whether `c` is a Fitzpatrick skin-tone modifier (U+1F3FB..=U+1F3FF),
/// applied after a modifier-base emoji (e.g. 👋 + 🏽 = 👋🏽).
fn is_skin_tone_modifier(c: char) -> bool {
    matches!(c, '\u{1F3FB}'..='\u{1F3FF}')
}

/// Whether `cluster` might grow when the *next* byte arrives from the
/// PTY. Kept intentionally pragmatic (rather than a full Unicode
/// break-analysis) because a false negative merely means we split a
/// cluster early — recoverable, visible as symptom (c) — while a
/// false positive holds bytes hostage indefinitely if the shell
/// never sends a continuation. Only two cases stall the flush:
///
///   1. Cluster ends in a Zero-Width Joiner (U+200D). A ZWJ is only
///      meaningful as glue between emoji, so seeing one at the tail
///      strongly implies "more emoji coming".
///   2. Cluster is a lone regional indicator (single scalar in
///      U+1F1E6..=U+1F1FF). Flags are two RIs; one alone is either
///      the first half of a flag or (rarely) a leftover — we assume
///      the former.
///
/// Anything else — VS-precedable base emoji without VS, skin-tone-
/// eligible base emoji without a modifier, etc. — flushes immediately.
/// Those cases are theoretically extensible but in practice shells
/// emit them as a single chunk; waiting on them would freeze normal
/// text output.
fn is_cluster_potentially_incomplete(cluster: &str) -> bool {
    let Some(last_char) = cluster.chars().last() else {
        return false;
    };
    if last_char == '\u{200D}' {
        return true;
    }
    if is_regional_indicator(last_char) && cluster.chars().count() == 1 {
        return true;
    }
    false
}

#[cfg(test)]
impl Terminal {
    pub fn shell_events_len_for_test(&self) -> usize {
        self.shell_events.len()
    }
}

// -------------------------------------------------------------------
// Tests
// -------------------------------------------------------------------

#[cfg(test)]
mod tests;
