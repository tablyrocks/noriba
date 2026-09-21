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
use crate::screen::{ActiveScreen, SavedCursor, Screen};
use crate::selection::{Selection, SelectionMode, SelectionPoint};
use crate::{Attributes, Cell, Color, CursorStyle, Parser, ParserEvent};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use unicode_properties::{EmojiStatus, UnicodeEmoji};
use unicode_segmentation::UnicodeSegmentation;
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

/// Which kind of mouse event stream the child requested via `?1000` /
/// `?1002`. Kept exhaustive (not `#[non_exhaustive]`) because callers in
/// `noriba-gui` `match` on it to decide what to send to the PTY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseTrackingMode {
    /// No mouse events forwarded to the PTY.
    Off,
    /// `?1000`: report presses and releases only.
    Normal,
    /// `?1002`: report presses, releases, and drags (motion while a
    /// button is held). Superset of `Normal`.
    ButtonEvent,
}

/// Encoding the child requested for mouse event bytes. Only `Sgr`
/// (`?1006`) is actually emitted by noriba; `Default` (X11 encoding) is
/// present so `?1006l` roundtrips cleanly, but the emitter falls back
/// to `Sgr` regardless (see spec §2 non-goals and §8.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseEncoding {
    Default,
    Sgr,
}

/// Tracks a Begin Synchronized Update (`?2026h`) window. `start` is the
/// `Instant` the BSU was received; `None` means we're not in a sync
/// block. Callers consult `is_active_at(now)` in the render path to
/// decide whether to skip the frame. The 150ms deadline that
/// `is_active_at` composes is a spec-shared constant (see
/// `SYNC_OUTPUT_TIMEOUT_MS`).
#[derive(Debug, Default, Clone, Copy)]
pub struct SyncOutput {
    start: Option<Instant>,
}

/// Watchdog timeout for `?2026` synchronized updates, in milliseconds.
/// Longer than a normal frame budget but short enough that a crashed
/// child app doesn't visibly freeze the terminal.
pub const SYNC_OUTPUT_TIMEOUT_MS: u64 = 150;

impl SyncOutput {
    pub fn started_at(&self) -> Option<Instant> {
        self.start
    }

    pub fn watchdog_expired_at(&self, now: Instant, timeout: Duration) -> bool {
        match self.start {
            Some(s) => now.duration_since(s) > timeout,
            None => false,
        }
    }

    pub fn is_active_at(&self, now: Instant) -> bool {
        match self.start {
            Some(_) => {
                !self.watchdog_expired_at(now, Duration::from_millis(SYNC_OUTPUT_TIMEOUT_MS))
            }
            None => false,
        }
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
    /// selection. Any shell output invalidates it — see the `feed` path.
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
            parser: Parser::new(),
            utf8_buf: Vec::with_capacity(4),
            last_leader: None,
            bracketed_paste: false,
            title: None,
            title_updated: false,
            cwd: None,
            bell_count: 0,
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

    /// Shift the user's viewport by `delta` rows. Positive `delta` walks
    /// into history (older rows come into view), negative `delta` walks
    /// back toward live. The result is clamped so the viewport never runs
    /// off either end. Once the viewport rejoins the live top, `follow_live`
    /// snaps back to `true` so new output continues to auto-scroll.
    pub fn scroll_by(&mut self, delta: i32) {
        if self.active == ActiveScreen::Alternate {
            tracing::debug!("scroll_by called while alternate screen is active — ignored");
            return;
        }
        let live_top = self.live_top() as i64;
        // history_top = 0: the very top of the buffer, oldest row on
        // screen.
        let new_top = (self.primary.viewport_top as i64 - delta as i64).clamp(0, live_top);
        self.primary.viewport_top = new_top as usize;
        self.primary.follow_live = self.primary.viewport_top as i64 == live_top;
    }

    /// Snap the viewport back to the live tail and re-enable auto-follow.
    /// Called from `App` after any key press that will be forwarded to
    /// the PTY — typing must always show the caller what the shell is
    /// actually doing.
    pub fn scroll_to_live(&mut self) {
        if self.active == ActiveScreen::Alternate {
            return;
        }
        self.primary.follow_live = true;
        self.primary.viewport_top = self.live_top();
    }

    /// Whether the user's viewport is currently pinned to the live tail
    /// (`true`) or parked in scrollback (`false`). The alternate screen has
    /// no scrollback, so it is always considered live.
    pub fn is_live(&self) -> bool {
        if self.active == ActiveScreen::Alternate {
            return true;
        }
        self.primary.follow_live
    }

    /// Number of historical rows currently retained above the live
    /// viewport. `0` when the buffer is exactly viewport-sized, or when
    /// the alternate screen is active (it never has scrollback).
    pub fn scrollback_len(&self) -> usize {
        if self.active == ActiveScreen::Alternate {
            return 0;
        }
        self.live_top()
    }

    /// Historical row `index_from_bottom` steps above the live top.
    /// `0` = the newest historical row (just above the live viewport),
    /// `scrollback_len() - 1` = the oldest row still retained. Always
    /// `None` while the alternate screen is active.
    pub fn scrollback_row(&self, index_from_bottom: usize) -> Option<&Row> {
        if self.active == ActiveScreen::Alternate {
            return None;
        }
        let live_top = self.live_top();
        if index_from_bottom >= live_top {
            return None;
        }
        self.primary.buffer.get(live_top - 1 - index_from_bottom)
    }

    // -------------------------------------------------------------------
    // Selection
    // -------------------------------------------------------------------

    /// Start a selection at `(screen_row, col)` — coordinates are the
    /// *user's* viewport (row 0 = the top row currently rendered), so a
    /// click on what the user actually sees maps to the correct buffer
    /// row even while scrolled back into history. Both endpoints start on
    /// the click point; a caller-driven drag advances the active endpoint
    /// via [`update_selection`](Self::update_selection).
    pub fn begin_selection(&mut self, screen_row: u16, col: u16, mode: SelectionMode) {
        let point = self.point_from_screen(screen_row, col);
        self.selection = Some(Selection {
            anchor: point,
            active: point,
            mode,
        });
    }

    /// Advance the selection's active endpoint. No-op when no selection is
    /// in progress — callers should not need to track that state
    /// themselves.
    pub fn update_selection(&mut self, screen_row: u16, col: u16) {
        if self.selection.is_none() {
            return;
        }
        let point = self.point_from_screen(screen_row, col);
        if let Some(sel) = self.selection.as_mut() {
            sel.active = point;
        }
    }

    /// Discard any active selection. Called from the GUI when the user
    /// clicks somewhere with no drag, escapes out, or (via `feed`) when
    /// the shell writes new output.
    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    /// Borrow the current selection, if any. Renderer / clipboard code
    /// consults this to decide whether to draw highlight and to extract
    /// text.
    pub fn selection(&self) -> Option<&Selection> {
        self.selection.as_ref()
    }

    /// Materialise the current selection into text suitable for the
    /// clipboard. Returns `None` when there is no selection or when the
    /// mode-specific rule for a bare click (see
    /// [`has_effective_selection`](Self::has_effective_selection)) says
    /// nothing should be copied.
    ///
    /// Trimming and row-separator rules vary by mode:
    ///
    /// | Mode      | Trim trailing spaces? | Join rows with `\n` |
    /// |-----------|-----------------------|----------------------|
    /// | Character | multi-row only        | except across wraps  |
    /// | Word      | multi-row only        | except across wraps  |
    /// | Line      | always                | except across wraps  |
    /// | Block     | never                 | always (per-row)     |
    pub fn selected_text(&self) -> Option<String> {
        if !self.has_effective_selection() {
            return None;
        }
        let sel = self.selection.as_ref()?;
        let (first_row, last_row) = self.effective_row_range()?;

        if first_row == last_row {
            let (from, to) = self.effective_span_for_row(first_row)?;
            let slice = extract_row_slice(&self.active_screen().buffer[first_row], from, to);
            return Some(match sel.mode {
                SelectionMode::Line => slice.trim_end_matches(' ').to_string(),
                _ => slice,
            });
        }

        let block = matches!(sel.mode, SelectionMode::Block);
        let trim_per_row = !block; // Character/Word/Line all trim across rows.
        let mut out = String::new();
        for r in first_row..=last_row {
            let Some((from, to)) = self.effective_span_for_row(r) else {
                continue;
            };
            let slice = extract_row_slice(&self.active_screen().buffer[r], from, to);
            if trim_per_row {
                out.push_str(slice.trim_end_matches(' '));
            } else {
                out.push_str(&slice);
            }
            if r < last_row {
                let next_wrapped = self
                    .active_screen()
                    .buffer
                    .get(r + 1)
                    .map(|nr| nr.wrapped)
                    .unwrap_or(false);
                if block || !next_wrapped {
                    out.push('\n');
                }
            }
        }
        Some(out)
    }

    /// Selection highlights the renderer should paint, one entry per
    /// selected buffer row, expressed as `(buffer_row, col_start,
    /// col_end_inclusive)`. Callers translate `buffer_row` to a screen
    /// row via their own `viewport_top` and skip anything off-screen.
    pub fn selection_spans(&self) -> Vec<(usize, u16, u16)> {
        if !self.has_effective_selection() {
            return Vec::new();
        }
        let Some((first, last)) = self.effective_row_range() else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(last - first + 1);
        for r in first..=last {
            if let Some((from, to)) = self.effective_span_for_row(r) {
                out.push((r, from, to));
            }
        }
        out
    }

    /// Convenience form of [`selection_spans`](Self::selection_spans)
    /// that pre-translates buffer rows to *user-viewport* rows and
    /// drops anything outside the current viewport. This is the shape
    /// the renderer wants.
    pub fn selection_screen_spans(&self) -> Vec<(u16, u16, u16)> {
        let vtop = self.active_screen().viewport_top;
        let vh = self.viewport_rows as usize;
        self.selection_spans()
            .into_iter()
            .filter_map(|(row, from, to)| {
                if row < vtop {
                    return None;
                }
                let screen = row - vtop;
                if screen >= vh {
                    return None;
                }
                Some((screen as u16, from, to))
            })
            .collect()
    }

    /// Whether the current selection would yield any content. Character
    /// and Block modes require a drag (anchor != active); a bare click
    /// silently yields nothing so an accidental click cannot clobber the
    /// clipboard with a lone space. Line mode selects the clicked line
    /// on a bare click, and Word mode selects the clicked word iff the
    /// click landed on a word character.
    fn has_effective_selection(&self) -> bool {
        let Some(sel) = self.selection.as_ref() else {
            return false;
        };
        if !sel.is_collapsed() {
            return true;
        }
        match sel.mode {
            SelectionMode::Character | SelectionMode::Block => false,
            SelectionMode::Line => self.active_screen().buffer.get(sel.anchor.row).is_some(),
            SelectionMode::Word => {
                let ch = self
                    .active_screen()
                    .buffer
                    .get(sel.anchor.row)
                    .and_then(|r| r.cells.get(sel.anchor.col as usize))
                    .map(|c| c.ch)
                    .unwrap_or(' ');
                is_word_char(ch)
            }
        }
    }

    /// Convert an on-screen `(screen_row, col)` to an absolute buffer
    /// point, clamping so callers can pass "one past the edge" without
    /// panicking. Used both by [`begin_selection`](Self::begin_selection)
    /// and [`update_selection`](Self::update_selection).
    fn point_from_screen(&self, screen_row: u16, col: u16) -> SelectionPoint {
        let screen = self.active_screen();
        point_in_buffer(
            screen.viewport_top,
            screen_row,
            col,
            screen.buffer.len(),
            self.cols,
        )
    }

    /// Clamp a stored selection point to the current buffer + cols
    /// dimensions. Points always originate from `point_from_screen`, but
    /// a follow-up resize could in principle shrink the world under a
    /// selection that predates it (Task 3 also clears the selection on
    /// resize, but the clamp keeps us safe if anyone ever changes that).
    fn clamp_point(&self, p: SelectionPoint) -> SelectionPoint {
        SelectionPoint {
            row: p
                .row
                .min(self.active_screen().buffer.len().saturating_sub(1)),
            col: p.col.min(self.cols.saturating_sub(1)),
        }
    }

    /// First-and-last buffer row spanned by the effective (mode-widened)
    /// selection. `None` when there is no selection at all. Whether a
    /// collapsed (anchor == active) selection actually renders anything
    /// is judged separately by
    /// [`has_effective_selection`](Self::has_effective_selection); this
    /// method just computes the geometry.
    fn effective_row_range(&self) -> Option<(usize, usize)> {
        let sel = self.selection.as_ref()?;
        let (start, end) = sel.ordered();
        let start = self.clamp_point(start);
        let end = self.clamp_point(end);
        let range = match sel.mode {
            SelectionMode::Character => (start.row, end.row),
            SelectionMode::Word => {
                let (ws_r, _) = self.widen_to_word_start(start);
                let (we_r, _) = self.widen_to_word_end(end);
                (ws_r, we_r)
            }
            SelectionMode::Line => (self.line_top(start.row), self.line_bottom(end.row)),
            SelectionMode::Block => {
                // Block treats anchor/active as opposing corners, so the
                // row range is the raw min/max of the *unordered* points.
                let a = sel.anchor.row.min(sel.active.row);
                let b = sel.anchor.row.max(sel.active.row);
                let buf_last = self.active_screen().buffer.len().saturating_sub(1);
                (a.min(buf_last), b.min(buf_last))
            }
        };
        Some(range)
    }

    /// Effective `(col_start, col_end_inclusive)` for one buffer row of
    /// the current selection. Returns `None` when the row is outside the
    /// effective range, or when there is no selection at all.
    fn effective_span_for_row(&self, row: usize) -> Option<(u16, u16)> {
        let sel = self.selection.as_ref()?;
        let (start, end) = sel.ordered();
        let start = self.clamp_point(start);
        let end = self.clamp_point(end);
        let (first, last) = self.effective_row_range()?;
        if row < first || row > last {
            return None;
        }
        let row_ref = self.active_screen().buffer.get(row)?;
        let row_last = row_ref.len().saturating_sub(1);
        match sel.mode {
            SelectionMode::Character => {
                let from = if row == start.row { start.col } else { 0 };
                let to = if row == end.row { end.col } else { row_last };
                Some((from, to))
            }
            SelectionMode::Word => {
                let (ws_r, ws_c) = self.widen_to_word_start(start);
                let (we_r, we_c) = self.widen_to_word_end(end);
                let from = if row == ws_r { ws_c } else { 0 };
                let to = if row == we_r { we_c } else { row_last };
                Some((from, to))
            }
            SelectionMode::Line => Some((0, row_last)),
            SelectionMode::Block => {
                let a_col = sel.anchor.col.min(self.cols.saturating_sub(1));
                let b_col = sel.active.col.min(self.cols.saturating_sub(1));
                Some((a_col.min(b_col), a_col.max(b_col)))
            }
        }
    }

    /// Walk left along `p`'s row while the neighbouring cell is a word
    /// character, returning the leftmost cell of the word `p` sits on.
    /// If `p` sits on whitespace we don't widen — the caller-picked
    /// position wins. Word-boundary widening stays within a single row
    /// for v0.1.0; extending across `wrapped` continuations is a
    /// nice-to-have that has never once been the difference between a
    /// good and bad UX in practice.
    fn widen_to_word_start(&self, p: SelectionPoint) -> (usize, u16) {
        let Some(row) = self.active_screen().buffer.get(p.row) else {
            return (p.row, p.col);
        };
        let col = (p.col as usize).min(row.cells.len().saturating_sub(1));
        if !is_word_char(row.cells[col].ch) {
            return (p.row, col as u16);
        }
        let mut c = col;
        while c > 0 && is_word_char(row.cells[c - 1].ch) {
            c -= 1;
        }
        (p.row, c as u16)
    }

    /// Mirror of [`widen_to_word_start`](Self::widen_to_word_start) for
    /// the right edge.
    fn widen_to_word_end(&self, p: SelectionPoint) -> (usize, u16) {
        let Some(row) = self.active_screen().buffer.get(p.row) else {
            return (p.row, p.col);
        };
        let last = row.cells.len().saturating_sub(1);
        let col = (p.col as usize).min(last);
        if !is_word_char(row.cells[col].ch) {
            return (p.row, col as u16);
        }
        let mut c = col;
        while c < last && is_word_char(row.cells[c + 1].ch) {
            c += 1;
        }
        (p.row, c as u16)
    }

    /// Walk up the `wrapped` chain that `row` participates in so callers
    /// can find the top of the logical line for Line-mode selection.
    fn line_top(&self, row: usize) -> usize {
        let screen = self.active_screen();
        let mut r = row.min(screen.buffer.len().saturating_sub(1));
        while r > 0 && screen.buffer[r].wrapped {
            r -= 1;
        }
        r
    }

    /// Mirror of [`line_top`](Self::line_top) for the bottom edge — walk
    /// down while the *next* row is a wrapped continuation of the
    /// current one.
    fn line_bottom(&self, row: usize) -> usize {
        let screen = self.active_screen();
        let last = screen.buffer.len().saturating_sub(1);
        let mut r = row.min(last);
        while r < last && screen.buffer[r + 1].wrapped {
            r += 1;
        }
        r
    }

    // -------------------------------------------------------------------
    // Feed & event dispatch
    // -------------------------------------------------------------------

    pub fn feed(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        // Any shell output invalidates a mouse selection. The buffer
        // absolute indices a selection stores would keep pointing at the
        // right cells for a single append, but eviction on scrollback
        // overflow would silently shift them off — and pragmatically,
        // watching your highlight follow live output around is worse UX
        // than losing it. Mainstream terminals (Windows Terminal, iTerm,
        // alacritty) all clear-on-output too.
        self.selection = None;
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
        if b < 0x80 && self.utf8_buf.is_empty() {
            self.print(b as char);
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

    /// Handle an OSC (Operating System Command). v0.1.0 recognises the
    /// title-setting family (`0`, `2`) and stores the new title on the
    /// terminal; OSC 7 sets the current working directory; other OSC kinds
    /// are ignored.
    fn handle_osc(&mut self, params: &[Vec<u8>]) {
        let Some(kind) = params.first() else {
            return;
        };
        let Some(value) = params.get(1) else {
            return;
        };
        if (kind == b"0" || kind == b"2")
            && let Ok(s) = std::str::from_utf8(value)
        {
            self.title = Some(s.to_string());
            self.title_updated = true;
        } else if kind == b"7"
            && let Some(cwd) = parse_osc7_payload(value)
        {
            self.cwd = Some(cwd);
        }
    }

    fn handle_csi(&mut self, params: &[u16], intermediates: &[u8], final_byte: u8) {
        // Private-mode CSIs (`ESC[?...h/l`) drive DEC/xterm modes.
        if intermediates == *b"?" {
            self.handle_private_mode(params, final_byte);
            return;
        }
        // DECSCUSR (`ESC[<n> SP q`) selects cursor shape + blink.
        if intermediates == *b" " && final_byte == b'q' {
            self.handle_decscusr(params);
            return;
        }
        // XTVERSION (`ESC[>0q`) queries terminal name and version so the
        // caller (Ink, tmux, etc.) can pick capability profiles without
        // waiting for a timeout. Respond with a DCS string identifying
        // this build; Ink treats a response as "capability-known".
        if intermediates == *b">" && final_byte == b'q' {
            self.write_xtversion();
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
                let target = self.active_screen().cursor_row.saturating_sub(n);
                self.active_screen_mut().cursor_row = target.max(live_top);
            }
            b'B' => {
                // CUD: cursor down N, bounded by the live-viewport bottom.
                let n = Self::param_or_default(params, 0, 1) as usize;
                let target = self.active_screen().cursor_row + n;
                self.active_screen_mut().cursor_row = target.min(live_bottom);
            }
            b'C' => {
                let n = Self::param_or_default(params, 0, 1);
                let target = self.active_screen().cursor_col + n;
                self.active_screen_mut().cursor_col = target.min(cols - 1);
            }
            b'D' => {
                let n = Self::param_or_default(params, 0, 1);
                let target = self.active_screen().cursor_col.saturating_sub(n);
                self.active_screen_mut().cursor_col = target;
            }
            b'G' | b'`' => {
                // CHA (`G`) / HPA (`` ` ``): cursor to 1-based absolute
                // column, row unchanged. VT220 has these as distinct opcodes
                // but they share behaviour.
                let col_1b = Self::param_or_default(params, 0, 1);
                self.active_screen_mut().cursor_col = (col_1b.saturating_sub(1)).min(cols - 1);
            }
            b'H' | b'f' => {
                // CUP: 1-based, live-viewport relative.
                let row_1b = Self::param_or_default(params, 0, 1) as usize;
                let col_1b = Self::param_or_default(params, 1, 1);
                let row_off = row_1b.saturating_sub(1);
                let screen = self.active_screen_mut();
                screen.cursor_row = (live_top + row_off).min(live_bottom);
                screen.cursor_col = (col_1b.saturating_sub(1)).min(cols - 1);
            }
            b'd' => {
                // VPA: cursor to 1-based absolute row (live-viewport
                // relative), col unchanged. Clamps to live bottom.
                let row_1b = Self::param_or_default(params, 0, 1) as usize;
                let row_off = row_1b.saturating_sub(1);
                self.active_screen_mut().cursor_row = (live_top + row_off).min(live_bottom);
            }
            b'E' => {
                // CNL: cursor down N lines, col to 0. Clamps to live bottom.
                let n = Self::param_or_default(params, 0, 1) as usize;
                let target = self.active_screen().cursor_row + n;
                let screen = self.active_screen_mut();
                screen.cursor_row = target.min(live_bottom);
                screen.cursor_col = 0;
            }
            b'F' => {
                // CPL: cursor up N lines, col to 0. Clamps to live top.
                let n = Self::param_or_default(params, 0, 1) as usize;
                let target = self.active_screen().cursor_row.saturating_sub(n);
                let screen = self.active_screen_mut();
                screen.cursor_row = target.max(live_top);
                screen.cursor_col = 0;
            }
            b'J' => {
                let mode = params.first().copied().unwrap_or(0);
                self.erase_in_display(mode);
            }
            b'K' => {
                let mode = params.first().copied().unwrap_or(0);
                self.erase_in_line(mode);
            }
            b'X' => {
                // ECH — Erase Character: overwrite Ps cells at the cursor
                // (rightward) with blanks. Cursor does not move. Ink uses
                // this as its main clear-before-write primitive on the
                // `/diff` redraw path; missing it manifests as stale glyphs
                // overlaid under the newly written text.
                let n = Self::param_or_default(params, 0, 1).max(1);
                self.erase_characters(n);
            }
            b'm' => self.apply_sgr(params),
            b'n' => {
                // DSR — Device Status Report. Public (no intermediates)
                // variants we answer today:
                //   [5n → device status; reply "OK" = \E[0n
                //   [6n → CPR (cursor position report)
                // Private variants (`\E[?6n` DECXCPR, `\E[?15n`,
                // `\E[?25n`, `\E[?26n`) are Feature 4 scope-out and hit
                // the private-mode branch above, so this arm doesn't
                // need to gate them again.
                let sel = Self::param_or_default(params, 0, 0);
                match sel {
                    5 => self.push_response(b"\x1b[0n"),
                    6 => self.write_cpr(),
                    _ => {
                        tracing::debug!(sel, "unsupported DSR selector");
                    }
                }
            }
            _ => {
                tracing::warn!(
                    ?params,
                    intermediates = ?intermediates.iter().map(|b| *b as char).collect::<String>(),
                    final_byte_hex = format_args!("{:#x}", final_byte),
                    "unsupported CSI final byte {:?}, silently dropped",
                    final_byte as char
                );
            }
        }
    }

    /// Queue response bytes for the host. Caps at `OUT_BUFFER_CAP` and
    /// warns once when the cap is hit — we drop rather than block, since
    /// a wedged `drain_out` caller is a symptom the user needs to see in
    /// logs, not something we can transparently recover from.
    fn push_response(&mut self, bytes: &[u8]) {
        if self.out_buffer.len() + bytes.len() > OUT_BUFFER_CAP {
            tracing::warn!(
                queued = self.out_buffer.len(),
                incoming = bytes.len(),
                "terminal out_buffer at cap; dropping response"
            );
            return;
        }
        self.out_buffer.extend_from_slice(bytes);
    }

    /// Emit the CPR reply for the *current* active-screen cursor. Row/col
    /// are converted from 0-based (internal) to 1-based (VT100 spec).
    /// Uses `write!` into a small stack buffer via `format!` — the reply
    /// is bounded to ~10 bytes so allocation cost is negligible and the
    /// resulting string never needs escaping.
    fn write_cpr(&mut self) {
        let screen = self.active_screen();
        let live_top = self.live_top();
        let row_1based = screen.cursor_row.saturating_sub(live_top).saturating_add(1);
        let col_1based = (screen.cursor_col as usize).saturating_add(1);
        let bytes = format!("\x1b[{};{}R", row_1based, col_1based).into_bytes();
        self.push_response(&bytes);
    }

    /// Emit the XTVERSION reply. Format: `\EP>|noriba <version>\E\\`
    /// (DCS `>|` payload terminated by ST). The version string is
    /// pulled from Cargo's `CARGO_PKG_VERSION` env var at build time so
    /// tagging bumps automatically flow through.
    fn write_xtversion(&mut self) {
        let bytes = format!("\x1bP>|noriba {}\x1b\\", env!("CARGO_PKG_VERSION")).into_bytes();
        self.push_response(&bytes);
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

    /// DEC/xterm private modes. Bracketed paste (`?2004`) and DECTCEM
    /// cursor visibility (`?25`) are acted on; everything else is quietly
    /// acknowledged.
    fn handle_private_mode(&mut self, params: &[u16], final_byte: u8) {
        let enable = match final_byte {
            b'h' => true,
            b'l' => false,
            _ => return,
        };
        for &p in params {
            match p {
                1 => self.cursor_key_app_mode = enable,
                25 => self.cursor_visible = enable,
                2004 => self.bracketed_paste = enable,
                1049 => self.set_alternate_screen(enable),
                1000 => self.set_mouse_tracking(MouseTrackingMode::Normal, enable),
                1002 => self.set_mouse_tracking(MouseTrackingMode::ButtonEvent, enable),
                1006 => {
                    self.mouse_encoding = if enable {
                        MouseEncoding::Sgr
                    } else {
                        MouseEncoding::Default
                    };
                }
                2026 => {
                    if enable {
                        if self.sync_output.start.is_none() {
                            self.sync_output.start = Some(Instant::now());
                        }
                    } else {
                        self.sync_output.start = None;
                    }
                }
                _ => {
                    tracing::warn!(
                        mode = p,
                        enable,
                        "unsupported DEC private mode, silently dropped"
                    );
                }
            }
        }
    }

    /// Apply a mouse tracking transition. On `h` (enable == true) the given
    /// `mode` becomes the active mode. On `l` (enable == false) tracking
    /// drops to `Off` only when the currently-active mode matches; turning
    /// off a non-active mode is a no-op — this matches xterm behaviour and
    /// keeps the transitions in `dec_1002_supersedes_1000_when_both_set`
    /// working.
    fn set_mouse_tracking(&mut self, mode: MouseTrackingMode, enable: bool) {
        if enable {
            self.mouse_tracking = mode;
        } else if self.mouse_tracking == mode {
            self.mouse_tracking = MouseTrackingMode::Off;
        }
    }

    /// Enter (`enable == true`) or leave (`enable == false`) the alternate
    /// screen. On enter: save primary cursor + SGR into the alternate's
    /// saved-cursor slot, switch active, clear alternate buffer, drop any
    /// active selection. On leave: switch active back to primary, restore
    /// SGR + cursor from the alternate's saved-cursor slot.
    fn set_alternate_screen(&mut self, enable: bool) {
        if enable {
            if self.active == ActiveScreen::Alternate {
                // Already on alternate — idempotent no-op (xterm behavior).
                return;
            }
            let saved = SavedCursor {
                row: self.primary.cursor_row,
                col: self.primary.cursor_col,
                attrs: self.current_attrs,
                fg: self.current_fg,
                bg: self.current_bg,
            };
            self.alternate.saved_cursor = Some(saved);
            self.alternate.clear();
            self.active = ActiveScreen::Alternate;
            // Selection is a primary-buffer concept (absolute buffer coords);
            // dropping it prevents stale spans from lingering across the switch.
            self.selection = None;
        } else {
            if self.active == ActiveScreen::Primary {
                return;
            }
            if let Some(saved) = self.alternate.saved_cursor.take() {
                self.primary.cursor_row = saved.row;
                self.primary.cursor_col = saved.col;
                self.current_attrs = saved.attrs;
                self.current_fg = saved.fg;
                self.current_bg = saved.bg;
            }
            self.active = ActiveScreen::Primary;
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
        let cursor_col = self.active_screen().cursor_col;
        let (start, end) = match mode {
            0 => (cursor_col, cols),
            1 => (0, cursor_col + 1),
            2 => (0, cols),
            _ => return,
        };
        let screen = self.active_screen_mut();
        let row = &mut screen.buffer[screen.cursor_row];
        for c in start..end {
            row.cells[c as usize] = Cell::default();
        }
    }

    /// ECH — Erase Character. Blank out `n` cells starting at the cursor,
    /// rightward. Cursor position is unchanged. `n` is clamped to
    /// end-of-line so a caller like `\E[999X` at col 10 in an 80-col grid
    /// erases exactly cols 10..80 rather than panicking or wrapping.
    /// Cells are reset to `Cell::default()` to match the convention used
    /// by `erase_in_line` / `erase_in_display` (default fg/bg/attrs);
    /// callers that want a coloured erase are expected to write into the
    /// blanks with the desired SGR afterwards, which is what Ink does.
    fn erase_characters(&mut self, n: u16) {
        let cols = self.cols;
        let cursor_col = self.active_screen().cursor_col;
        let end = cursor_col.saturating_add(n).min(cols);
        let screen = self.active_screen_mut();
        let row = &mut screen.buffer[screen.cursor_row];
        for c in cursor_col..end {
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
                let cursor_row = self.active_screen().cursor_row;
                let screen = self.active_screen_mut();
                for r in (cursor_row + 1)..=live_bottom {
                    if r >= screen.buffer.len() {
                        break;
                    }
                    for c in 0..cols {
                        screen.buffer[r].cells[c as usize] = Cell::default();
                    }
                }
            }
            1 => {
                let cursor_row = self.active_screen().cursor_row;
                let cursor_col = self.active_screen().cursor_col;
                let screen = self.active_screen_mut();
                for r in live_top..cursor_row {
                    for c in 0..cols {
                        screen.buffer[r].cells[c as usize] = Cell::default();
                    }
                }
                let row = &mut screen.buffer[cursor_row];
                for c in 0..=cursor_col {
                    row.cells[c as usize] = Cell::default();
                }
            }
            2 | 3 => {
                let screen = self.active_screen_mut();
                for r in live_top..=live_bottom {
                    if r >= screen.buffer.len() {
                        break;
                    }
                    for c in 0..cols {
                        screen.buffer[r].cells[c as usize] = Cell::default();
                    }
                }
            }
            _ => {}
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
    /// evict, `cursor_row` and `viewport_top` slide down by the eviction
    /// count so their semantic positions stay the same; when we're in
    /// follow-live mode, `viewport_top` is finally pinned to the new live
    /// top so it always shows the fresh row.
    fn extend_buffer_by_one(&mut self) {
        let cols = self.cols;
        let viewport_rows = self.viewport_rows as usize;
        {
            let screen = self.active_screen_mut();
            screen.buffer.push_back(Row::blank(cols));
            let max_total = screen.scrollback_capacity + viewport_rows;
            while screen.buffer.len() > max_total {
                screen.buffer.pop_front();
                screen.cursor_row = screen.cursor_row.saturating_sub(1);
                screen.viewport_top = screen.viewport_top.saturating_sub(1);
            }
        }
        if self.active_screen().follow_live {
            let live_top = self.live_top();
            self.active_screen_mut().viewport_top = live_top;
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
            self.last_leader = None;
            return;
        }

        // A cols change reflows the entire buffer — every stored buffer
        // row index we might hold on a selection would land on the wrong
        // content. Even a viewport-only resize can shift where "screen
        // row 0" ends up, so drop the selection either way rather than
        // playing whack-a-mole with edge cases.
        self.selection = None;

        if cols != self.cols {
            self.reflow_to_cols(cols);
        }

        if viewport_rows != self.viewport_rows {
            self.viewport_rows = viewport_rows;
            // Buffer must always contain at least viewport_rows entries so
            // the shell has room to write and visible_row() always returns
            // Some for in-range screen_row. Applied to BOTH screens: the
            // inactive one must stay dimensionally consistent so a later
            // `?1049`/`?1049l` switch back to it never operates against a
            // stale, undersized buffer.
            let cols = self.cols;
            for screen in [&mut self.primary, &mut self.alternate] {
                while screen.buffer.len() < viewport_rows as usize {
                    screen.buffer.push_back(Row::blank(cols));
                }
            }
        }

        // Reconcile viewport_top and clamp the cursor into the live
        // viewport for BOTH screens — not just the active one, for the
        // same reason as above.
        for screen in [&mut self.primary, &mut self.alternate] {
            let live_top = screen.buffer.len().saturating_sub(viewport_rows as usize);
            if screen.follow_live {
                screen.viewport_top = live_top;
            } else {
                screen.viewport_top = screen.viewport_top.min(live_top);
            }
            let live_bottom = live_top + viewport_rows as usize - 1;
            if screen.cursor_row < live_top {
                screen.cursor_row = live_top;
            } else if screen.cursor_row > live_bottom {
                screen.cursor_row = live_bottom;
            }
            screen.cursor_col = screen.cursor_col.min(cols - 1);
        }

        self.utf8_buf.clear();
        self.last_leader = None;
    }

    /// Rebuild both screens' buffers at a new column count. Per spec
    /// §8.1, a resize while the alternate screen is active must rebuild
    /// *both* `primary` and `alternate` — otherwise the inactive screen is
    /// left at the old column count, and a later `?1049`/`?1049l` switch
    /// back to it indexes its (still narrow) rows with the new (wider)
    /// cursor column, panicking. `cols`/`viewport_rows` are Terminal-level
    /// (shared physical dimensions), so both screens always reflow to the
    /// same target width.
    fn reflow_to_cols(&mut self, new_cols: u16) {
        let viewport_rows = self.viewport_rows;
        reflow_screen_to_cols(&mut self.primary, new_cols, viewport_rows);
        reflow_screen_to_cols(&mut self.alternate, new_cols, viewport_rows);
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
        self.active_screen()
            .buffer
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

// -------------------------------------------------------------------
// Reflow helpers (free functions so `resize` can call them without
// worrying about &mut self borrow gymnastics).
// -------------------------------------------------------------------

/// Rebuild one screen's buffer at a new column count. Preserves
/// logical-line structure via each row's `wrapped` flag, tracks the
/// cursor in `(logical_line, char_offset)` space so it lands on the same
/// character after reflow. Takes `viewport_rows` explicitly (rather than
/// reading it off `Terminal`) so callers can apply the same target
/// dimensions to `primary` and `alternate` alike.
fn reflow_screen_to_cols(screen: &mut Screen, new_cols: u16, viewport_rows: u16) {
    // Snapshot everything we need before mutating.
    let old_cursor_row = screen.cursor_row;
    let old_cursor_col = screen.cursor_col;

    // Trailing rows below `content_end` are unused space in the live
    // viewport — the shell just hasn't written there yet. Reflowing
    // them would materialise empty logical lines that then get placed
    // at the bottom of the new buffer, shoving real content up out of
    // the viewport. Skip them and let the padding step at the end
    // supply fresh blank rows below the cursor instead.
    let mut content_end = old_cursor_row;
    for (r, row) in screen.buffer.iter().enumerate() {
        if row.cells.iter().any(|c| *c != Cell::default()) {
            content_end = content_end.max(r);
        }
    }
    let end_exclusive = content_end + 1;

    // 1. Collect logical lines from the "written" portion of the
    //    buffer and locate the cursor within them.
    let (mut logical_lines, cursor_pos) = collect_logical_lines(
        &screen.buffer,
        end_exclusive,
        old_cursor_row,
        old_cursor_col,
    );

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
    while new_buffer.len() < viewport_rows as usize {
        new_buffer.push_back(Row::blank(new_cols));
    }

    // 6. Trim from the front if the reflow inflated us past capacity.
    let max_total = screen.scrollback_capacity + viewport_rows as usize;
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
            let ltop = new_buffer.len().saturating_sub(viewport_rows as usize);
            (ltop, 0u16)
        }
    };
    new_cursor_row = new_cursor_row.saturating_sub(evicted);
    // If eviction pushed the cursor above buffer bottom, clamp it back
    // into the live viewport.
    let new_live_top = new_buffer.len().saturating_sub(viewport_rows as usize);
    if new_cursor_row < new_live_top {
        new_cursor_row = new_live_top;
    }
    if new_cursor_row >= new_buffer.len() {
        new_cursor_row = new_buffer.len() - 1;
    }
    if new_cursor_col >= new_cols {
        new_cursor_col = new_cols - 1;
    }

    screen.buffer = new_buffer;
    screen.cursor_row = new_cursor_row;
    screen.cursor_col = new_cursor_col;
}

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
        let cell = &cells[i];
        let width = char_cell_width(cell.ch);
        dest.push(cell.clone());
        i += if width == 2 { 2 } else { 1 };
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
            if let Some((cl, off)) = cursor_pos
                && cl == line_idx
            {
                cursor_visual = Some((out.len(), off.min(cols - 1)));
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

            if cursor_visual.is_none()
                && let Some((cl, off)) = cursor_pos
            {
                let off = off as usize;
                if cl == line_idx && off >= chunk_start && off <= chunk_end {
                    let vcol: u16 = line[chunk_start..off]
                        .iter()
                        .map(|c| char_cell_width(c.ch))
                        .sum();
                    cursor_visual = Some((out.len(), vcol));
                }
            }

            let mut cells: Vec<Cell> = std::iter::repeat_with(Cell::default)
                .take(cols as usize)
                .collect();
            let mut col: u16 = 0;
            for cell in line[chunk_start..chunk_end].iter().cloned() {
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

pub fn char_cell_width(ch: char) -> u16 {
    UnicodeWidthChar::width(ch).unwrap_or(1).max(1) as u16
}

/// Whether `c` is a Unicode regional indicator symbol (U+1F1E6..=U+1F1FF).
/// A flag emoji is formed by pairing two of these (e.g. 🇯 + 🇵 = 🇯🇵).
/// Kept as a free function so `cluster_cell_width` and any future
/// flag-aware code share the same predicate.
fn is_regional_indicator(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

/// Whether `cluster` is exactly two regional indicator scalars (i.e. a
/// flag). Strict pair check — a single RI is not a flag, and 3+ RI
/// clusters (which `unicode-segmentation` won't produce for well-formed
/// text but which defensive code should reject) are also not flags.
fn is_regional_indicator_pair(cluster: &str) -> bool {
    let mut it = cluster.chars();
    match (it.next(), it.next(), it.next()) {
        (Some(a), Some(b), None) => is_regional_indicator(a) && is_regional_indicator(b),
        _ => false,
    }
}

/// Whether `c` is a Fitzpatrick skin-tone modifier (U+1F3FB..=U+1F3FF),
/// applied after a modifier-base emoji (e.g. 👋 + 🏽 = 👋🏽).
fn is_skin_tone_modifier(c: char) -> bool {
    matches!(c, '\u{1F3FB}'..='\u{1F3FF}')
}

/// Cell width for a grapheme cluster (see spec §7.4). Cascades through:
///   1. Cluster contains U+FE0E (VS15) — forces text presentation → 1
///   2. Cluster contains U+FE0F (VS16) — forces emoji presentation → 2
///   3. First scalar has emoji_presentation=Yes per Unicode TR#51
///      (`unicode_properties::UnicodeEmoji::emoji_status`) → 2
///   4. Cluster is a regional-indicator pair (flag) → 2
///   5. Fallback to unicode-width on the first scalar (via
///      `char_cell_width`) — preserves the pre-Feature-4 behavior for
///      any cluster that doesn't match an emoji rule.
///
/// The VS scans run against `cluster[first_char.len_utf8()..]` (i.e.
/// everything *after* the first scalar) so a raw VS16/VS15 as the sole
/// scalar doesn't false-trigger a wide judgement — such a cluster is
/// pathological, but we err on the side of narrow to avoid gobbling
/// two cells for what will render as nothing.
pub fn cluster_cell_width(cluster: &str) -> u16 {
    let first = match cluster.chars().next() {
        Some(c) => c,
        None => return 1, // defensive: never expect empty, don't panic
    };
    let rest = &cluster[first.len_utf8()..];
    if rest.contains('\u{FE0E}') {
        return 1;
    }
    if rest.contains('\u{FE0F}') {
        return 2;
    }
    if matches!(
        first.emoji_status(),
        EmojiStatus::EmojiPresentation
            | EmojiStatus::EmojiPresentationAndModifierBase
            | EmojiStatus::EmojiPresentationAndEmojiComponent
            | EmojiStatus::EmojiPresentationAndModifierAndEmojiComponent
    ) {
        return 2;
    }
    if is_regional_indicator_pair(cluster) {
        return 2;
    }
    char_cell_width(first)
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

/// Extract the path from an OSC 7 payload. Returns `None` when the payload
/// is malformed. Format: `file://<host><path>` where <host> is an optional
/// ASCII label ([A-Za-z0-9._-]+) followed by either a `/` (Unix path) or
/// a drive letter + `:` (Windows path).
fn parse_osc7_payload(bytes: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(bytes).ok()?;
    let rest = s.strip_prefix("file://")?;
    // Find the earliest path separator: either `/` (Unix) or `:` (Windows drive letter).
    // For Windows paths like "DANDYC:\path", path starts at the drive letter ('C'),
    // which is the character before the ':'.
    let slash_pos = rest.find('/');
    let colon_pos = rest.find(':');
    let path_start = match (slash_pos, colon_pos) {
        (Some(s), Some(c)) => {
            if s < c {
                s // Unix path: `/` comes first
            } else {
                // Windows path: `:` comes first. Path includes the drive letter.
                let before_colon = &rest[..c];
                let last_char = before_colon.chars().last()?;
                c - last_char.len_utf8()
            }
        }
        (Some(s), None) => s,
        (None, Some(c)) => {
            // Windows path only. Path includes the drive letter.
            let before_colon = &rest[..c];
            let last_char = before_colon.chars().last()?;
            c - last_char.len_utf8()
        }
        (None, None) => return None,
    };
    let raw = &rest[path_start..];
    if raw.is_empty() {
        return None;
    }
    Some(percent_decode(raw))
}

/// Decode `%HH` sequences. Any invalid `%HH` is left as-is so a shell
/// that emits raw bytes still round-trips. Accumulates decoded bytes into
/// a buffer and converts to UTF-8 at the end to handle multibyte sequences.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut buf: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                buf.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        buf.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&buf).into_owned()
}

// -------------------------------------------------------------------
// Selection helpers (free functions to avoid &self borrow gymnastics
// inside the selection API).
// -------------------------------------------------------------------

/// Absolute buffer point for `(viewport_top + screen_row, col)`, clamped
/// so callers can pass past-the-edge values without panicking.
fn point_in_buffer(
    viewport_top: usize,
    screen_row: u16,
    col: u16,
    buffer_len: usize,
    cols: u16,
) -> SelectionPoint {
    let row = (viewport_top + screen_row as usize).min(buffer_len.saturating_sub(1));
    let col = col.min(cols.saturating_sub(1));
    SelectionPoint { row, col }
}

/// Whether `ch` is considered part of a word for double-click widening.
/// v0.1.0 keeps the definition dead simple: any non-whitespace scalar
/// is a word char, whitespace (space, tab, non-breaking space, …) is a
/// boundary. Terminals with configurable word rules layer their
/// preferences on top of that same shape.
fn is_word_char(ch: char) -> bool {
    !ch.is_whitespace()
}

/// Collect the characters in `row.cells[start_col..=end_col_inclusive]`
/// into a `String`, honouring cluster leaders (which carry the full
/// grapheme cluster text in `Cell.text`) and skipping over wide-cell
/// continuation cells so we don't emit spurious extra spaces.
fn extract_row_slice(row: &Row, start_col: u16, end_col_inclusive: u16) -> String {
    let cells = &row.cells;
    if cells.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    let last_idx = cells.len() - 1;
    let end = (end_col_inclusive as usize).min(last_idx);
    let mut i = start_col as usize;
    while i <= end {
        let cell = &cells[i];
        if let Some(text) = cell.text.as_deref() {
            out.push_str(text);
        } else {
            out.push(cell.ch);
        }
        let advance = cell
            .text
            .as_deref()
            .map(cluster_cell_width)
            .unwrap_or_else(|| char_cell_width(cell.ch));
        i += advance.max(1) as usize;
    }
    out
}

// -------------------------------------------------------------------
// Tests
// -------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    // ---------- DSR / CPR response infrastructure ----------

    #[test]
    fn drain_out_returns_empty_when_no_response_pending() {
        let mut t = Terminal::new(80, 24);
        assert!(t.drain_out().is_empty());
        assert!(t.drain_out().is_empty()); // idempotent
    }

    #[test]
    fn cpr_at_origin_reports_1_1() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[6n");
        assert_eq!(t.drain_out(), b"\x1b[1;1R".to_vec());
    }

    #[test]
    fn cpr_after_cup_reports_new_position() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[10;20H\x1b[6n");
        assert_eq!(t.drain_out(), b"\x1b[10;20R".to_vec());
    }

    #[test]
    fn cpr_after_printing_reports_advanced_col() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"hello\x1b[6n");
        // 5 chars printed → cursor at col 5 (0-based) → CPR reports 6 (1-based)
        assert_eq!(t.drain_out(), b"\x1b[1;6R".to_vec());
    }

    #[test]
    fn dsr_5_reports_ok() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[5n");
        assert_eq!(t.drain_out(), b"\x1b[0n".to_vec());
    }

    #[test]
    fn unknown_dsr_variant_is_silently_dropped() {
        let mut t = Terminal::new(80, 24);
        // param=99 is not a known DSR selector; must not emit a bogus reply
        t.feed(b"\x1b[99n");
        assert!(t.drain_out().is_empty());
    }

    #[test]
    fn private_dsr_is_silently_dropped() {
        let mut t = Terminal::new(80, 24);
        // \E[?6n = DECXCPR (private CPR variant) — Feature 4 scope-out
        t.feed(b"\x1b[?6n");
        assert!(t.drain_out().is_empty());
    }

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

    // ---------- Cursor visibility (DECTCEM, ?25) ----------

    #[test]
    fn cursor_visible_starts_true() {
        let t = Terminal::new(2, 1);
        assert!(t.cursor_visible());
    }

    #[test]
    fn csi_25_l_hides_cursor() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[?25l");
        assert!(!t.cursor_visible());
    }

    #[test]
    fn csi_25_h_shows_cursor() {
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[?25l");
        t.feed(b"\x1b[?25h");
        assert!(t.cursor_visible());
    }

    #[test]
    fn csi_multi_param_25_and_2004_toggle_together() {
        // Verify the shared handle_private_mode loop still routes each
        // param independently when a single CSI carries several modes.
        let mut t = Terminal::new(2, 1);
        t.feed(b"\x1b[?25;2004h");
        assert!(t.cursor_visible());
        assert!(t.bracketed_paste_active());
        t.feed(b"\x1b[?25;2004l");
        assert!(!t.cursor_visible());
        assert!(!t.bracketed_paste_active());
    }

    #[test]
    fn cursor_visibility_survives_grid_resize() {
        let mut t = Terminal::new(4, 2);
        t.feed(b"\x1b[?25l");
        t.resize(8, 4);
        assert!(!t.cursor_visible());
    }

    // ---------- Alternate screen (?1049) ----------

    #[test]
    fn dec_1049_sets_enter_alternate_screen_active() {
        let mut t = Terminal::new(80, 24);
        // Write a marker into primary so we can prove alternate is a clean slate
        t.feed(b"hello");
        assert_eq!(t.active(), ActiveScreen::Primary);
        // \x1b[?1049h — enter alternate screen (+ save cursor)
        t.feed(b"\x1b[?1049h");
        assert_eq!(t.active(), ActiveScreen::Alternate);
        // Alternate cursor starts at (0, 0)
        let cur = t.cursor();
        assert_eq!(cur.row, 0);
        assert_eq!(cur.col, 0);
    }

    #[test]
    fn dec_1049_leaves_primary_buffer_untouched_on_enter() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"primary content");
        t.feed(b"\x1b[?1049h");
        // Alt is active; write into alt
        t.feed(b"alt content");
        // Go back to primary
        t.feed(b"\x1b[?1049l");
        assert_eq!(t.active(), ActiveScreen::Primary);
        // Row 0 col 0-14 should still be "primary content"
        let row0 = t.visible_row(0).unwrap();
        let text: String = (0..15).map(|c| row0.cells[c as usize].ch).collect();
        assert_eq!(text, "primary content");
    }

    #[test]
    fn dec_1049_restores_cursor_and_sgr_on_leave() {
        let mut t = Terminal::new(80, 24);
        // Move cursor to (2, 5) with red foreground via SGR
        t.feed(b"\x1b[3;6H\x1b[31mX");
        let before = t.cursor();
        t.feed(b"\x1b[?1049h");
        // Reset SGR + move cursor inside alt
        t.feed(b"\x1b[0m\x1b[10;20H");
        // Restore
        t.feed(b"\x1b[?1049l");
        let after = t.cursor();
        assert_eq!(before.row, after.row);
        assert_eq!(before.col, after.col);
        // (SGR restoration is verified indirectly by writing a char and
        // checking the cell colour in a later coverage-oriented test; the
        // key contract here is cursor position + being back on Primary.)
        assert_eq!(t.active(), ActiveScreen::Primary);
    }

    #[test]
    fn dec_1049_enter_clears_alternate_buffer_between_entries() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1049h");
        t.feed(b"first entry text");
        t.feed(b"\x1b[?1049l");
        t.feed(b"\x1b[?1049h");
        // Row 0 should be blank on this second entry
        let row0 = t.visible_row(0).unwrap();
        assert_eq!(row0.cells[0].ch, ' ');
    }

    #[test]
    fn dec_1049_enter_clears_selection() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"selectable text");
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 10);
        assert!(t.selection().is_some());
        t.feed(b"\x1b[?1049h");
        assert!(t.selection().is_none());
    }

    #[test]
    fn resize_while_alternate_active_does_not_panic_after_switch_back() {
        let mut t = Terminal::new(80, 24);
        // Fill primary's row 0 completely at the original 80-col width.
        let line: String = "a".repeat(80);
        t.feed(line.as_bytes());
        t.feed(b"\x1b[?1049h");
        // Widen while the alternate screen is active — before the fix,
        // only `alternate.buffer` got rebuilt to 120 cols, leaving
        // `primary.buffer` stuck at 80-wide rows even though `self.cols`
        // became 120.
        t.resize(120, 24);
        t.feed(b"\x1b[?1049l");
        // Move cursor to col 100 (0-based) on row 0 and print — before the
        // fix this indexed primary's still-80-wide row and panicked.
        t.feed(b"\x1b[1;101H");
        t.feed(b"X");
        assert_eq!(t.cursor().col, 101);
    }

    // ---------- Mouse tracking (?1000 / ?1002 / ?1006) ----------

    #[test]
    fn mouse_tracking_starts_off() {
        let t = Terminal::new(80, 24);
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
        assert!(!t.is_mouse_tracking_active());
    }

    #[test]
    fn dec_1000_toggles_normal_tracking() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1000h");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Normal);
        assert!(t.is_mouse_tracking_active());
        t.feed(b"\x1b[?1000l");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
    }

    #[test]
    fn dec_1002_toggles_button_event_tracking() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1002h");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::ButtonEvent);
        t.feed(b"\x1b[?1002l");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
    }

    #[test]
    fn dec_1002_supersedes_1000_when_both_set() {
        // xterm behavior: setting a mode makes it active regardless of what
        // was there. Turning off the currently-active mode drops to Off;
        // turning off a non-active mode is a no-op.
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1000h");
        t.feed(b"\x1b[?1002h");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::ButtonEvent);
        // Turning off ?1000 while ButtonEvent is active does NOT drop to Off
        t.feed(b"\x1b[?1000l");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::ButtonEvent);
        // Turning off ?1002 does drop to Off
        t.feed(b"\x1b[?1002l");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Off);
    }

    #[test]
    fn mouse_encoding_starts_default() {
        let t = Terminal::new(80, 24);
        assert_eq!(t.mouse_encoding(), MouseEncoding::Default);
    }

    #[test]
    fn dec_1006_toggles_sgr_encoding() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1006h");
        assert_eq!(t.mouse_encoding(), MouseEncoding::Sgr);
        t.feed(b"\x1b[?1006l");
        assert_eq!(t.mouse_encoding(), MouseEncoding::Default);
    }

    #[test]
    fn multi_param_csi_sets_multiple_modes_at_once() {
        // Realistic multi-mode single CSI: xterm docs advertise this form
        // even though Ink sends one mode per CSI in practice.
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?1000;1006h");
        assert_eq!(t.mouse_tracking(), MouseTrackingMode::Normal);
        assert_eq!(t.mouse_encoding(), MouseEncoding::Sgr);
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
    fn take_title_update_returns_new_title_once() {
        let mut t = Terminal::new(4, 1);
        assert_eq!(t.take_title_update(), None);
        t.feed(b"\x1b]0;first\x07");
        assert_eq!(t.take_title_update().as_deref(), Some("first"));
        assert_eq!(t.take_title_update(), None);
        // Emitting the exact same title string triggers an update again
        t.feed(b"\x1b]0;first\x07");
        assert_eq!(t.take_title_update().as_deref(), Some("first"));
        assert_eq!(t.take_title_update(), None);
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

    #[test]
    fn cwd_is_none_before_shell_emits_osc_7() {
        let t = Terminal::new(80, 24);
        assert_eq!(t.cwd(), None);
    }

    #[test]
    fn osc_7_bel_terminated_sets_cwd() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://host/home/yoichiro\x07");
        assert_eq!(t.cwd(), Some("/home/yoichiro"));
    }

    #[test]
    fn osc_7_st_terminated_sets_cwd() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://host/home/yoichiro\x1b\\");
        assert_eq!(t.cwd(), Some("/home/yoichiro"));
    }

    #[test]
    fn osc_7_strips_windows_style_host_prefix() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://DANDYC:\\Users\\yoichiro\x1b\\");
        assert_eq!(t.cwd(), Some("C:\\Users\\yoichiro"));
    }

    #[test]
    fn osc_7_percent_decodes_payload() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://host/home/yo%20ichiro\x07");
        assert_eq!(t.cwd(), Some("/home/yo ichiro"));
    }

    #[test]
    fn osc_7_without_file_scheme_is_ignored() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;not-a-url\x07");
        assert_eq!(t.cwd(), None);
    }

    #[test]
    fn osc_7_empty_payload_is_ignored() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;\x07");
        assert_eq!(t.cwd(), None);
    }

    #[test]
    fn later_osc_7_replaces_the_cwd() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://host/first\x07");
        t.feed(b"\x1b]7;file://host/second\x07");
        assert_eq!(t.cwd(), Some("/second"));
    }

    #[test]
    fn malformed_osc_7_after_valid_preserves_prior_cwd() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]7;file://host/home/yoichiro\x07");
        assert_eq!(t.cwd(), Some("/home/yoichiro"));
        // Malformed follow-up (no file:// scheme) must not clobber the valid cwd.
        t.feed(b"\x1b]7;not-a-url\x07");
        assert_eq!(t.cwd(), Some("/home/yoichiro"));
        // Empty payload also non-destructive.
        t.feed(b"\x1b]7;\x07");
        assert_eq!(t.cwd(), Some("/home/yoichiro"));
    }

    #[test]
    fn osc_7_percent_decodes_multibyte_utf8() {
        let mut t = Terminal::new(80, 24);
        // "/home/やま" — 2 Japanese chars, 6 UTF-8 bytes, encoded as 6 %HH pairs.
        t.feed(b"\x1b]7;file://host/home/%E3%82%84%E3%81%BE\x07");
        assert_eq!(t.cwd(), Some("/home/やま"));
    }

    #[test]
    fn osc_0_does_not_touch_cwd() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b]0;my title\x07");
        assert_eq!(t.cwd(), None);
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

    #[test]
    fn set_cursor_style_overrides_current_value() {
        let mut t = Terminal::new(4, 1);
        assert_eq!(t.cursor_style(), CursorStyle::Block);
        t.set_cursor_style(CursorStyle::Underscore);
        assert_eq!(t.cursor_style(), CursorStyle::Underscore);
        t.set_cursor_style(CursorStyle::Bar);
        assert_eq!(t.cursor_style(), CursorStyle::Bar);
    }

    #[test]
    fn set_cursor_blinking_overrides_current_value() {
        let mut t = Terminal::new(4, 1);
        assert!(t.cursor_blinking());
        t.set_cursor_blinking(false);
        assert!(!t.cursor_blinking());
        t.set_cursor_blinking(true);
        assert!(t.cursor_blinking());
    }

    #[test]
    fn set_cursor_style_survives_until_next_decscusr() {
        let mut t = Terminal::new(4, 1);
        t.set_cursor_style(CursorStyle::Bar);
        t.set_cursor_blinking(false);
        assert_eq!(t.cursor_style(), CursorStyle::Bar);
        assert!(!t.cursor_blinking());
        // Shell DECSCUSR still wins after an external set.
        t.feed(b"\x1b[3 q");
        assert_eq!(t.cursor_style(), CursorStyle::Underscore);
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
        let anchor = t.primary.viewport_top;
        // Fire more output.
        for _ in 0..3 {
            t.feed(b"y\r\n");
        }
        // Viewport top is still at its scrolled position.
        assert_eq!(t.primary.viewport_top, anchor);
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

    // ---------- Selection (Character mode) ----------

    #[test]
    fn selection_defaults_to_none() {
        let t = Terminal::new(10, 3);
        assert!(t.selection().is_none());
        assert!(t.selected_text().is_none());
    }

    #[test]
    fn begin_selection_stores_anchor_and_active_on_the_click() {
        let mut t = Terminal::new(10, 3);
        t.begin_selection(1, 4, SelectionMode::Character);
        let sel = t.selection().expect("selection set");
        assert_eq!(sel.mode, SelectionMode::Character);
        assert_eq!(sel.anchor, sel.active);
        assert_eq!(sel.anchor.col, 4);
        // Buffer is exactly viewport-sized (no scrollback yet) so the
        // click on user-viewport row 1 maps to buffer row 1.
        assert_eq!(sel.anchor.row, 1);
    }

    #[test]
    fn update_selection_moves_the_active_endpoint_only() {
        let mut t = Terminal::new(10, 3);
        t.begin_selection(0, 2, SelectionMode::Character);
        t.update_selection(1, 5);
        let sel = t.selection().expect("selection still there");
        assert_eq!(sel.anchor, SelectionPoint { row: 0, col: 2 });
        assert_eq!(sel.active, SelectionPoint { row: 1, col: 5 });
    }

    #[test]
    fn update_selection_is_a_noop_without_a_prior_begin() {
        let mut t = Terminal::new(10, 3);
        t.update_selection(0, 4);
        assert!(t.selection().is_none());
    }

    #[test]
    fn clear_selection_drops_the_state() {
        let mut t = Terminal::new(10, 3);
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(1, 3);
        t.clear_selection();
        assert!(t.selection().is_none());
    }

    #[test]
    fn selected_text_returns_none_for_a_collapsed_click() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hello");
        t.begin_selection(0, 2, SelectionMode::Character);
        // Never dragged the mouse → anchor == active → treat as "nothing
        // selected" so an accidental click cannot clobber the clipboard.
        assert!(t.selected_text().is_none());
    }

    #[test]
    fn selected_text_single_row_returns_the_char_range_verbatim() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hello");
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 4);
        assert_eq!(t.selected_text().as_deref(), Some("hello"));
    }

    #[test]
    fn selected_text_single_row_keeps_embedded_trailing_spaces() {
        // Within a single row we preserve exactly what the user selected,
        // trailing spaces and all — trimming only applies across rows.
        let mut t = Terminal::new(10, 2);
        t.feed(b"hi");
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 5);
        assert_eq!(t.selected_text().as_deref(), Some("hi    "));
    }

    #[test]
    fn selected_text_multi_row_joins_with_lf_and_trims_trailing_spaces() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hello\r\nworld");
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(1, 4);
        assert_eq!(t.selected_text().as_deref(), Some("hello\nworld"));
    }

    #[test]
    fn selected_text_swaps_endpoints_when_anchor_is_after_active() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abcde\r\nfghij");
        // Drag from the second row backwards into the first — the stored
        // ordering must not affect the extracted text.
        t.begin_selection(1, 3, SelectionMode::Character);
        t.update_selection(0, 1);
        assert_eq!(t.selected_text().as_deref(), Some("bcde\nfghi"));
    }

    #[test]
    fn selected_text_across_wrapped_row_joins_without_lf() {
        // width = 4 forces wrap in the middle of a logical line.
        let mut t = Terminal::new(4, 3);
        t.feed(b"abcdefgh");
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(1, 3);
        // "abcd" on row 0 flows into "efgh" on row 1 with wrapped=true,
        // so no `\n` between them.
        assert_eq!(t.selected_text().as_deref(), Some("abcdefgh"));
    }

    #[test]
    fn selected_text_handles_east_asian_wide_chars_without_duplicate_spaces() {
        let mut t = Terminal::new(6, 2);
        t.feed("あいう".as_bytes());
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 5);
        assert_eq!(t.selected_text().as_deref(), Some("あいう"));
    }

    // ---------- Selection (Word / Line / Block modes) ----------

    #[test]
    fn word_mode_widens_a_single_click_to_the_whole_word() {
        let mut t = Terminal::new(20, 2);
        t.feed(b"hello world foo");
        // Double-click somewhere inside "world" (cols 6..=10).
        t.begin_selection(0, 8, SelectionMode::Word);
        assert_eq!(t.selected_text().as_deref(), Some("world"));
    }

    #[test]
    fn word_mode_extends_word_by_word_on_drag() {
        let mut t = Terminal::new(20, 2);
        t.feed(b"hello world foo");
        t.begin_selection(0, 8, SelectionMode::Word); // inside "world"
        t.update_selection(0, 13); // inside "foo"
        assert_eq!(t.selected_text().as_deref(), Some("world foo"));
    }

    #[test]
    fn word_mode_widens_backwards_when_drag_precedes_anchor() {
        let mut t = Terminal::new(20, 2);
        t.feed(b"hello world foo");
        t.begin_selection(0, 8, SelectionMode::Word); // inside "world"
        t.update_selection(0, 2); // inside "hello"
        assert_eq!(t.selected_text().as_deref(), Some("hello world"));
    }

    #[test]
    fn word_mode_click_on_whitespace_does_not_widen() {
        let mut t = Terminal::new(20, 2);
        t.feed(b"hello world");
        // Column 5 is the space between "hello" and "world"; no widen.
        t.begin_selection(0, 5, SelectionMode::Word);
        assert!(t.selected_text().is_none()); // collapsed on the space
    }

    #[test]
    fn line_mode_selects_the_whole_row_the_user_clicked() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hello\r\nworld\r\n!!");
        t.begin_selection(1, 0, SelectionMode::Line);
        assert_eq!(t.selected_text().as_deref(), Some("world"));
    }

    #[test]
    fn line_mode_extends_across_wrapped_continuation_rows() {
        // Width 4 forces a soft-wrap after "abcd" so "efgh" lives on the
        // next row with wrapped=true.
        let mut t = Terminal::new(4, 3);
        t.feed(b"abcdefgh");
        t.begin_selection(0, 1, SelectionMode::Line);
        // Line-mode widening walks the wrapped chain in both directions,
        // so a click anywhere in it gives the whole logical line.
        assert_eq!(t.selected_text().as_deref(), Some("abcdefgh"));
    }

    #[test]
    fn line_mode_drag_across_multiple_lines_yields_all_lines_joined_by_lf() {
        let mut t = Terminal::new(10, 4);
        t.feed(b"aaa\r\nbbb\r\nccc\r\nddd");
        t.begin_selection(1, 2, SelectionMode::Line);
        t.update_selection(2, 0);
        assert_eq!(t.selected_text().as_deref(), Some("bbb\nccc"));
    }

    #[test]
    fn block_mode_takes_a_rectangle_regardless_of_endpoint_ordering() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abcdefghij\r\nABCDEFGHIJ\r\n0123456789");
        // Rectangle from (row 0, col 2) to (row 2, col 5) inclusive.
        t.begin_selection(0, 5, SelectionMode::Block);
        t.update_selection(2, 2);
        assert_eq!(t.selected_text().as_deref(), Some("cdef\nCDEF\n2345"));
    }

    #[test]
    fn block_mode_always_separates_rows_with_lf_even_across_wrap() {
        let mut t = Terminal::new(4, 3);
        t.feed(b"abcdefgh");
        // Second row was born wrapped, but Block mode ignores that and
        // joins with `\n` regardless. cols 1..=3 → "bcd" / "fgh".
        t.begin_selection(0, 1, SelectionMode::Block);
        t.update_selection(1, 3);
        assert_eq!(t.selected_text().as_deref(), Some("bcd\nfgh"));
    }

    #[test]
    fn selection_spans_returns_one_entry_per_selected_row() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hello\r\nworld");
        t.begin_selection(0, 2, SelectionMode::Character);
        t.update_selection(1, 3);
        let spans = t.selection_spans();
        assert_eq!(spans.len(), 2);
        // Row 0: from col 2 to end of row (col 9).
        assert_eq!(spans[0], (0, 2, 9));
        // Row 1: from col 0 to col 3.
        assert_eq!(spans[1], (1, 0, 3));
    }

    #[test]
    fn selection_spans_is_empty_when_nothing_is_selected() {
        let t = Terminal::new(10, 3);
        assert!(t.selection_spans().is_empty());
    }

    #[test]
    fn selection_screen_spans_filters_out_off_viewport_selections() {
        // Grow enough scrollback that we can scroll back, make a
        // selection there, then snap back to live and check the
        // now-off-screen selection is filtered out.
        let mut t = Terminal::new(6, 3);
        for i in 0..6u8 {
            let seq = format!("r{}\r\n", i);
            t.feed(seq.as_bytes());
        }
        t.scroll_by(2);
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 3);
        assert_eq!(t.selection_screen_spans().len(), 1);
        // Snap back to live — the selected buffer row is now above
        // viewport_top and should stop being reported for painting.
        t.scroll_to_live();
        assert!(t.selection_screen_spans().is_empty());
    }

    #[test]
    fn selection_screen_spans_reports_visible_portion_only() {
        let mut t = Terminal::new(6, 3);
        for i in 0..6u8 {
            let seq = format!("r{}\r\n", i);
            t.feed(seq.as_bytes());
        }
        // Scroll back so screen_row 0 is a historical row, then select
        // exactly the top row that's currently rendered.
        t.scroll_by(2);
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 3);
        let spans = t.selection_screen_spans();
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].0, 0);
    }

    #[test]
    fn selection_spans_returns_block_rectangle_for_block_mode() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"abcdefghij\r\nABCDEFGHIJ");
        t.begin_selection(0, 2, SelectionMode::Block);
        t.update_selection(1, 5);
        let spans = t.selection_spans();
        assert_eq!(spans, vec![(0, 2, 5), (1, 2, 5)]);
    }

    // ---------- Selection auto-invalidation ----------

    #[test]
    fn feed_clears_an_active_selection() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hello");
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 4);
        assert!(t.selection().is_some());
        // Any subsequent shell output wipes the selection.
        t.feed(b"world");
        assert!(t.selection().is_none());
    }

    #[test]
    fn feed_with_empty_slice_leaves_selection_untouched() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hello");
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 4);
        t.feed(b"");
        // An empty write from a chatty shell (or a spurious wake) must
        // not eat the user's selection.
        assert!(t.selection().is_some());
    }

    #[test]
    fn resize_clears_an_active_selection() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hello");
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 4);
        assert!(t.selection().is_some());
        t.resize(12, 4);
        assert!(t.selection().is_none());
    }

    #[test]
    fn resize_that_is_a_semantic_noop_preserves_selection() {
        let mut t = Terminal::new(10, 3);
        t.feed(b"hello");
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(0, 4);
        t.resize(10, 3);
        // No dimension actually changed → the buffer wasn't touched, so
        // the selection stays valid.
        assert!(t.selection().is_some());
    }

    #[test]
    fn scroll_by_preserves_the_selection() {
        let mut t = Terminal::new(6, 3);
        for i in 0..8u8 {
            let seq = format!("row{}\r\n", i);
            t.feed(seq.as_bytes());
        }
        t.begin_selection(0, 0, SelectionMode::Character);
        t.update_selection(1, 3);
        assert!(t.selection().is_some());
        t.scroll_by(2);
        // Scrolling doesn't touch the buffer, just the viewport, so the
        // selection stays put in absolute buffer coords.
        assert!(t.selection().is_some());
    }

    #[test]
    fn begin_selection_respects_the_users_viewport_top() {
        // Enough LFs to build ~10 rows of scrollback so the user can
        // actually scroll back and see history at screen_row = 0.
        let mut t = Terminal::new(6, 3);
        for i in 0..10u8 {
            let seq = format!("row{}\r\n", i);
            t.feed(seq.as_bytes());
        }
        // Scroll the viewport up so screen_row 0 is a historical row.
        t.scroll_by(3);
        let vt_before = t.primary.viewport_top;
        t.begin_selection(0, 0, SelectionMode::Character);
        let sel = t.selection().expect("selection set");
        // Buffer row equals viewport_top + screen_row=0 exactly.
        assert_eq!(sel.anchor.row, vt_before);
    }

    // ---------- ?2026 synchronized output ----------

    #[test]
    fn sync_output_starts_idle() {
        let t = Terminal::new(80, 24);
        assert!(!t.sync_output().is_active_at(Instant::now()));
        assert!(t.sync_output().started_at().is_none());
    }

    #[test]
    fn dec_2026_sets_start_time_and_flag() {
        let mut t = Terminal::new(80, 24);
        let before = Instant::now();
        t.feed(b"\x1b[?2026h");
        let after = Instant::now();
        let start = t.sync_output().started_at().expect("BSU should set start");
        assert!(start >= before && start <= after);
        assert!(t.sync_output().is_active_at(after));
    }

    #[test]
    fn dec_2026_l_clears_sync_state() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?2026h");
        t.feed(b"\x1b[?2026l");
        assert!(t.sync_output().started_at().is_none());
        assert!(!t.sync_output().is_active_at(Instant::now()));
    }

    #[test]
    fn dec_2026_h_when_already_active_keeps_original_start() {
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?2026h");
        let first = t.sync_output().started_at().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        t.feed(b"\x1b[?2026h");
        let second = t.sync_output().started_at().unwrap();
        assert_eq!(first, second, "nested BSU must not restart the clock");
    }

    #[test]
    fn dec_2026_l_when_idle_is_noop() {
        let mut t = Terminal::new(80, 24);
        // No prior BSU; ESU alone should not panic or set anything.
        t.feed(b"\x1b[?2026l");
        assert!(t.sync_output().started_at().is_none());
    }

    #[test]
    fn sync_output_watchdog_expires_at_deadline() {
        use std::time::Duration;
        let mut t = Terminal::new(80, 24);
        t.feed(b"\x1b[?2026h");
        let start = t.sync_output().started_at().unwrap();
        let one_ms_before = start + Duration::from_millis(149);
        let one_ms_after = start + Duration::from_millis(151);
        assert!(
            !t.sync_output()
                .watchdog_expired_at(one_ms_before, Duration::from_millis(150))
        );
        assert!(
            t.sync_output()
                .watchdog_expired_at(one_ms_after, Duration::from_millis(150))
        );
        // is_active_at composes the deadline check
        assert!(t.sync_output().is_active_at(one_ms_before));
        assert!(!t.sync_output().is_active_at(one_ms_after));
    }

    // ---------- Grapheme cluster helpers ----------

    #[test]
    fn regional_indicator_scalar_is_recognised() {
        assert!(is_regional_indicator('\u{1F1EF}')); // 🇯
        assert!(is_regional_indicator('\u{1F1F5}')); // 🇵
        assert!(!is_regional_indicator('A'));
        assert!(!is_regional_indicator('🌈'));
    }

    #[test]
    fn regional_indicator_pair_matches_two_ri() {
        assert!(is_regional_indicator_pair("🇯🇵"));
        assert!(is_regional_indicator_pair("🇺🇸"));
        // Single RI should not count as a pair
        assert!(!is_regional_indicator_pair("\u{1F1EF}"));
        // RI + non-RI should not count
        assert!(!is_regional_indicator_pair("\u{1F1EF}A"));
        // Empty
        assert!(!is_regional_indicator_pair(""));
        // 3 RI (not a real flag, but defensive) — should still not match
        // the strict-pair definition
        assert!(!is_regional_indicator_pair("\u{1F1EF}\u{1F1F5}\u{1F1EF}"));
    }

    #[test]
    fn cluster_cell_width_ascii_letter_is_1() {
        assert_eq!(cluster_cell_width("a"), 1);
        assert_eq!(cluster_cell_width("Z"), 1);
    }

    #[test]
    fn cluster_cell_width_cjk_full_is_2() {
        assert_eq!(cluster_cell_width("あ"), 2);
        assert_eq!(cluster_cell_width("漢"), 2);
        assert_eq!(cluster_cell_width("全"), 2);
    }

    #[test]
    fn cluster_cell_width_eaw_wide_emoji_is_2() {
        assert_eq!(cluster_cell_width("🌈"), 2); // U+1F308
        assert_eq!(cluster_cell_width("🐈"), 2); // U+1F408
    }

    #[test]
    fn cluster_cell_width_bmp_presentation_emoji_is_2() {
        // This is the trap case — unicode-width returns 1 for the base
        // scalar but the actual glyph is emoji-wide by default.
        // unicode-properties' EmojiStatus::EmojiPresentation* variants
        // must catch it.
        assert_eq!(cluster_cell_width("✨"), 2); // U+2728, Emoji_Presentation=Yes

        // U+2764 (bare, no VS16) has Emoji_Presentation=No per Unicode
        // data (unicode-properties reports EmojiOther), so it defaults to
        // text presentation; it only becomes wide with VS16, covered by
        // cluster_cell_width_vs16_forces_emoji_wide.
        assert_eq!(cluster_cell_width("❤"), 1);
    }

    #[test]
    fn cluster_cell_width_vs16_forces_emoji_wide() {
        // Explicit emoji presentation via U+FE0F
        assert_eq!(cluster_cell_width("❤\u{FE0F}"), 2);
        assert_eq!(cluster_cell_width("☂\u{FE0F}"), 2);
        assert_eq!(cluster_cell_width("★\u{FE0F}"), 2);
    }

    #[test]
    fn cluster_cell_width_vs15_forces_text_narrow() {
        // Explicit text presentation via U+FE0E must WIN over any
        // default-emoji classification on the base scalar.
        assert_eq!(cluster_cell_width("❤\u{FE0E}"), 1);
        assert_eq!(cluster_cell_width("☂\u{FE0E}"), 1);
    }

    #[test]
    fn cluster_cell_width_zwj_family_is_2() {
        assert_eq!(cluster_cell_width("👨\u{200D}👩\u{200D}👧"), 2);
        assert_eq!(cluster_cell_width("👨\u{200D}👩\u{200D}👧\u{200D}👦"), 2);
    }

    #[test]
    fn cluster_cell_width_skin_tone_modifier_is_2() {
        assert_eq!(cluster_cell_width("👋\u{1F3FB}"), 2); // 👋🏻
        assert_eq!(cluster_cell_width("👋\u{1F3FD}"), 2); // 👋🏽
        assert_eq!(cluster_cell_width("👋\u{1F3FF}"), 2); // 👋🏿
    }

    #[test]
    fn cluster_cell_width_regional_indicator_pair_is_2() {
        assert_eq!(cluster_cell_width("🇯🇵"), 2);
        assert_eq!(cluster_cell_width("🇺🇸"), 2);
    }

    #[test]
    fn cluster_cell_width_control_char_falls_back_to_1() {
        // Control chars are unusual clusters (unicode-segmentation may or
        // may not treat them as their own grapheme), but the fallback
        // must always return at least 1 to keep grid arithmetic sane.
        assert_eq!(cluster_cell_width("\u{0007}"), 1);
    }

    #[test]
    fn cluster_cell_width_empty_is_1_defensively() {
        // handle_print_byte should never send an empty cluster, but the
        // helper must not panic if one arrives.
        assert_eq!(cluster_cell_width(""), 1);
    }

    // ---------- print_cluster ----------

    #[test]
    fn print_cluster_ascii_stores_no_text() {
        let mut t = Terminal::new(80, 24);
        t.print_cluster("A");
        let cell = t.cell_at(0, 0);
        assert_eq!(cell.ch, 'A');
        assert!(cell.text.is_none());
        assert_eq!(t.cursor_screen_position().1, 1);
    }

    #[test]
    fn print_cluster_wide_cjk_reserves_2_cells() {
        let mut t = Terminal::new(80, 24);
        t.print_cluster("あ");
        let leader = t.cell_at(0, 0);
        let cont = t.cell_at(0, 1);
        assert_eq!(leader.ch, 'あ');
        assert!(leader.text.is_none()); // single-scalar cluster
        assert_eq!(cont.ch, ' '); // continuation blank
        assert!(cont.text.is_none());
        assert_eq!(t.cursor_screen_position().1, 2);
    }

    #[test]
    fn print_cluster_multiscalar_stores_full_text_in_leader() {
        let mut t = Terminal::new(80, 24);
        t.print_cluster("❤\u{FE0F}");
        let leader = t.cell_at(0, 0);
        assert_eq!(leader.ch, '❤');
        assert_eq!(leader.text.as_deref(), Some("❤\u{FE0F}"));
        assert_eq!(t.cursor_screen_position().1, 2); // VS16 → wide
    }

    #[test]
    fn print_cluster_family_zwj_occupies_2_cells() {
        let mut t = Terminal::new(80, 24);
        t.print_cluster("👨\u{200D}👩\u{200D}👧");
        let leader = t.cell_at(0, 0);
        assert_eq!(leader.ch, '👨');
        assert_eq!(leader.text.as_deref(), Some("👨\u{200D}👩\u{200D}👧"));
        assert_eq!(t.cursor_screen_position().1, 2);
    }

    #[test]
    fn print_cluster_wraps_at_right_edge_when_2_wide() {
        let mut t = Terminal::new(3, 24);
        t.print_cluster("A");
        t.print_cluster("B");
        // cursor now at col 2, one cell of headroom
        t.print_cluster("🌈"); // width 2 — must wrap to next row
        assert_eq!(t.cursor_screen_position().1, 2);
        let new_leader = t.cell_at(1, 0);
        assert_eq!(new_leader.ch, '🌈');
    }

    #[test]
    fn is_cluster_potentially_incomplete_detects_trailing_zwj() {
        assert!(is_cluster_potentially_incomplete("👨\u{200D}"));
        // Bare ZWJ (nothing before) also counts — degenerate but defensive
        assert!(is_cluster_potentially_incomplete("\u{200D}"));
    }

    #[test]
    fn is_cluster_potentially_incomplete_detects_lone_regional_indicator() {
        assert!(is_cluster_potentially_incomplete("\u{1F1EF}")); // 🇯 alone
        // A pair is complete — no need to keep buffering
        assert!(!is_cluster_potentially_incomplete("🇯🇵"));
    }

    #[test]
    fn is_cluster_potentially_incomplete_returns_false_for_complete_clusters() {
        assert!(!is_cluster_potentially_incomplete("A"));
        assert!(!is_cluster_potentially_incomplete("あ"));
        assert!(!is_cluster_potentially_incomplete("🌈"));
        assert!(!is_cluster_potentially_incomplete("❤\u{FE0F}"));
        assert!(!is_cluster_potentially_incomplete("👋\u{1F3FD}"));
        assert!(!is_cluster_potentially_incomplete("👨\u{200D}👩\u{200D}👧"));
    }

    #[test]
    fn is_cluster_potentially_incomplete_still_ignores_trailing_vs15() {
        // VS15, like VS16, is a presentation-selector terminator — a
        // trailing VS15 does not imply more characters are coming.
        assert!(!is_cluster_potentially_incomplete("❤\u{FE0E}"));
    }

    #[test]
    fn feed_split_zwj_sequence_across_bytes_reassembles_correctly() {
        let mut t = Terminal::new(80, 24);
        // 👨‍👩‍👧 (family) split byte-by-byte to simulate PTY chunking
        let bytes = "👨\u{200D}👩\u{200D}👧".as_bytes();
        for b in bytes {
            t.feed(&[*b]);
        }
        let leader = t.cell_at(0, 0);
        // If the family is reassembled correctly, the leader should hold
        // the full cluster text — not just the first emoji.
        assert_eq!(leader.text.as_deref(), Some("👨\u{200D}👩\u{200D}👧"));
        assert_eq!(t.cursor_screen_position().1, 2);
    }

    #[test]
    fn feed_split_regional_indicator_across_bytes_becomes_flag() {
        let mut t = Terminal::new(80, 24);
        // 🇯🇵 split byte-by-byte
        let bytes = "🇯🇵".as_bytes();
        for b in bytes {
            t.feed(&[*b]);
        }
        let leader = t.cell_at(0, 0);
        assert_eq!(leader.text.as_deref(), Some("🇯🇵"));
        assert_eq!(t.cursor_screen_position().1, 2);
    }

    #[test]
    fn feed_split_vs16_across_bytes_joins_with_base() {
        let mut t = Terminal::new(80, 24);
        // ❤️ (heart + VS16) split byte-by-byte to simulate PTY chunking
        let bytes = "❤\u{FE0F}".as_bytes();
        for b in bytes {
            t.feed(&[*b]);
        }
        let leader = t.cell_at(0, 0);
        // If the base and VS16 are reassembled correctly, the leader
        // should hold the full cluster text, not just the bare heart.
        assert_eq!(leader.ch, '❤');
        assert_eq!(leader.text.as_deref(), Some("❤\u{FE0F}"));
        assert_eq!(t.cursor_screen_position().1, 2);
    }

    #[test]
    fn feed_ascii_then_vs16_does_not_splice_into_ascii_cell() {
        let mut t = Terminal::new(80, 24);
        // ASCII goes through `print`'s fast path, which must NOT record a
        // `last_leader` — otherwise a VS16 arriving in the next PTY chunk
        // would splice onto the plain 'A' and widen it to 2 cells.
        t.feed(b"A");
        t.feed("\u{FE0F}".as_bytes());
        let a_cell = t.cell_at(0, 0);
        assert_eq!(a_cell.ch, 'A');
        assert!(a_cell.text.is_none(), "'A' must not gain cluster text");
        let vs16_cell = t.cell_at(0, 1);
        // With no valid leader to splice onto, the lone VS16 falls back to
        // being printed as its own (defensive, width=1) cluster.
        assert_eq!(vs16_cell.ch, '\u{FE0F}');
        assert!(vs16_cell.text.is_none());
        assert_eq!(t.cursor_screen_position(), (0, 2));
    }

    #[test]
    fn feed_split_vs15_across_bytes_joins_with_base() {
        let mut t = Terminal::new(80, 24);
        // ❤︎ (heart + VS15) split byte-by-byte to simulate PTY chunking
        let bytes = "❤\u{FE0E}".as_bytes();
        for b in bytes {
            t.feed(&[*b]);
        }
        let leader = t.cell_at(0, 0);
        // If the base and VS15 are reassembled correctly, the leader
        // should hold the full cluster text, not just the bare heart.
        assert_eq!(leader.ch, '❤');
        assert_eq!(leader.text.as_deref(), Some("❤\u{FE0E}"));
        // VS15 forces text presentation, so the cluster stays narrow.
        assert_eq!(t.cursor_screen_position().1, 1);
    }

    #[test]
    fn feed_split_skin_tone_across_bytes_joins_with_base() {
        let mut t = Terminal::new(80, 24);
        // 👋🏽 (wave + skin-tone modifier) split byte-by-byte
        let bytes = "👋\u{1F3FD}".as_bytes();
        for b in bytes {
            t.feed(&[*b]);
        }
        let leader = t.cell_at(0, 0);
        assert_eq!(leader.ch, '👋');
        assert_eq!(leader.text.as_deref(), Some("👋\u{1F3FD}"));
        assert_eq!(t.cursor_screen_position().1, 2);
    }

    // ---------- extract_row_slice cluster preservation ----------

    #[test]
    fn extract_row_slice_returns_full_cluster_text_for_multiscalar_leader() {
        let mut t = Terminal::new(80, 24);
        t.feed("A❤\u{FE0F}B".as_bytes());
        // Cell 0 = 'A', Cells 1..=2 = ❤️ (leader + continuation), Cell 3 = 'B'
        let row = &t.active_screen().buffer[t.live_top()];
        let extracted = extract_row_slice(row, 0, 3);
        assert_eq!(extracted, "A❤\u{FE0F}B");
    }

    #[test]
    fn extract_row_slice_returns_full_family_cluster() {
        let mut t = Terminal::new(80, 24);
        t.feed("👨\u{200D}👩\u{200D}👧".as_bytes());
        let row = &t.active_screen().buffer[t.live_top()];
        let extracted = extract_row_slice(row, 0, 1);
        assert_eq!(extracted, "👨\u{200D}👩\u{200D}👧");
    }

    #[test]
    fn extract_row_slice_still_works_for_single_scalar_cells() {
        let mut t = Terminal::new(80, 24);
        t.feed("hello".as_bytes());
        let row = &t.active_screen().buffer[t.live_top()];
        let extracted = extract_row_slice(row, 0, 4);
        assert_eq!(extracted, "hello");
    }
}
