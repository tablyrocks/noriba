//! One live shell session: a PTY plus the terminal grid it drives.
//!
//! `Session` is the seam between the OS-facing PTY (which may be a real
//! `WindowsPty` in production or a `FakePty` in tests) and the pure-Rust
//! terminal state. Keeping it Win32-free lets `noriba-gui` grow a
//! `Vec<Session>` for tabs without further churn, and lets us unit-test the
//! read/write/resize plumbing without spawning a real shell.
//!
//! The renderer intentionally lives outside `Session` (one window = one
//! renderer, shared across future tabs), and the `WakeFn` that nudges the
//! Win32 message loop is constructed by `App` and injected into the PTY
//! before it is handed here — `Session` itself never touches Win32.

use noriba_pty::{Pty, PtyError};
use noriba_terminal::{CursorStyle, Grid, Row, Terminal, TerminalDefaults};

pub struct Session {
    pty: Box<dyn Pty>,
    terminal: Terminal,
    cols: u16,
    rows: u16,
    /// How many rows above the live tail the viewport currently shows.
    /// `0` = live (bottom of scrollback + grid). Growing values reveal
    /// older scrollback content. Clamped to `scrollback.len()` — the
    /// viewport can never show non-existent history.
    viewport_offset: u16,
}

impl Session {
    /// Convenience constructor using `TerminalDefaults::default()`. Kept for
    /// tests and callers that don't have a config to hand.
    pub fn new(pty: Box<dyn Pty>, cols: u16, rows: u16) -> Self {
        Self::with_defaults(pty, cols, rows, TerminalDefaults::default())
    }

    /// Construct with an explicit set of terminal defaults so the GUI can
    /// steer cursor style / scrollback size from `config.toml`.
    pub fn with_defaults(
        pty: Box<dyn Pty>,
        cols: u16,
        rows: u16,
        defaults: TerminalDefaults,
    ) -> Self {
        let cols = cols.max(1);
        let rows = rows.max(1);
        Self {
            pty,
            terminal: Terminal::with_defaults(cols, rows, defaults),
            cols,
            rows,
            viewport_offset: 0,
        }
    }

    pub fn cols(&self) -> u16 {
        self.cols
    }

    pub fn rows(&self) -> u16 {
        self.rows
    }

    pub fn grid(&self) -> &Grid {
        self.terminal.grid()
    }

    /// Whether the shell has opted into xterm bracketed-paste mode. Callers
    /// pasting from the clipboard should wrap the payload with `ESC[200~` /
    /// `ESC[201~` iff this returns true.
    pub fn bracketed_paste_active(&self) -> bool {
        self.terminal.bracketed_paste_active()
    }

    /// Latest window title requested by the shell via OSC 0 / 2.
    pub fn title(&self) -> Option<&str> {
        self.terminal.title()
    }

    /// Number of BEL bytes received since the last call; consuming.
    pub fn take_bell_events(&mut self) -> u64 {
        self.terminal.take_bell_events()
    }

    /// Cursor shape the terminal is currently requesting (via DECSCUSR or
    /// the default). Renderers use this to pick the right glyph.
    pub fn cursor_style(&self) -> CursorStyle {
        self.terminal.cursor_style()
    }

    /// Whether the current cursor style is blinking. `false` means the
    /// cursor should be drawn every frame; `true` hands the visibility
    /// decision back to the caller's blink-phase flag.
    pub fn cursor_blinking(&self) -> bool {
        self.terminal.cursor_blinking()
    }

    /// Encode-ready bytes → PTY. Callers (App) are responsible for turning
    /// KeyEvents into byte sequences via `noriba_input::encode`.
    pub fn send(&mut self, bytes: &[u8]) -> Result<(), PtyError> {
        self.pty.write(bytes)
    }

    /// Drain whatever the PTY reader thread has queued into the terminal
    /// grid. Mirrors the previous `App::pump_pty` behaviour: cap the number
    /// of read iterations so a chatty shell can't starve the message loop.
    ///
    /// When the user is scrolled up (viewport_offset > 0), we also nudge
    /// the offset forward by the number of rows that spilled into
    /// scrollback so they keep looking at the same content instead of the
    /// display sliding out from under them. When scrollback is at capacity
    /// the diff underreports growth (rows are evicted as they arrive) and
    /// the viewport drifts a little — an accepted v0.1.0 limitation.
    pub fn pump(&mut self) {
        let before_len = self.terminal.scrollback().len();
        let mut buf = [0u8; 8192];
        for _ in 0..8 {
            match self.pty.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => self.terminal.feed(&buf[..n]),
                Err(_) => break,
            }
        }
        if self.viewport_offset > 0 {
            let after_len = self.terminal.scrollback().len();
            let growth = after_len.saturating_sub(before_len) as u16;
            if growth > 0 {
                let max_offset = after_len as u16;
                self.viewport_offset = self.viewport_offset.saturating_add(growth).min(max_offset);
            }
        }
    }

    /// Resize both the PTY and the terminal grid. Returns the PTY error if
    /// the underlying resize fails; the terminal grid is only resized on
    /// success, so a failed PTY resize leaves both sides consistent.
    ///
    /// The viewport snaps back to live because reflow rewrites scrollback
    /// contents — an offset that made sense before the resize would point
    /// at unrelated rows afterwards, which is worse than a snap.
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), PtyError> {
        let cols = cols.max(1);
        let rows = rows.max(1);
        if (cols, rows) == (self.cols, self.rows) {
            return Ok(());
        }
        self.pty.resize(cols, rows)?;
        self.terminal.resize(cols, rows);
        self.cols = cols;
        self.rows = rows;
        self.viewport_offset = 0;
        Ok(())
    }

    // ---------- viewport / scrollback UI ----------

    /// Rows above the live tail currently on screen. `0` = live.
    pub fn viewport_offset(&self) -> u16 {
        self.viewport_offset
    }

    /// Whether the viewport is showing history (not the live tail).
    /// Callers use this to hide the cursor and skip a few live-only
    /// affordances while the user is browsing back.
    pub fn is_scrolled(&self) -> bool {
        self.viewport_offset > 0
    }

    /// Shift the viewport by `delta` rows. Positive `delta` walks into
    /// history (toward older rows), negative `delta` walks back toward
    /// live. The result is clamped to `[0, scrollback.len()]` so the
    /// viewport never runs off either end of the buffer.
    pub fn scroll_by(&mut self, delta: i32) {
        let max = self.terminal.scrollback().len() as i32;
        let new_offset = (self.viewport_offset as i32 + delta).clamp(0, max);
        self.viewport_offset = new_offset as u16;
    }

    /// Snap the viewport back to the live tail. Called from `App` after
    /// any key press that will be forwarded to the PTY — typing must
    /// always show the caller what the shell is actually doing.
    pub fn scroll_to_live(&mut self) {
        self.viewport_offset = 0;
    }

    /// The `self.rows` rows the renderer should draw this frame,
    /// top-to-bottom. Combines scrollback and the live grid according to
    /// `viewport_offset` so the caller doesn't have to know which storage
    /// each row lives in. Always returns exactly `self.rows` entries.
    pub fn visible_rows(&self) -> Vec<&Row> {
        let scrollback = self.terminal.scrollback();
        let grid = self.terminal.grid();
        let s = scrollback.len();
        let l = self.rows as usize;
        let k = self.viewport_offset as usize;
        let mut out = Vec::with_capacity(l);
        for i in 0..l {
            // `k` is clamped to `<= s` so `s + i - k` never underflows
            // for `i < l`.
            let abs = (s + i).saturating_sub(k);
            if abs < s {
                // Scrollback::get counts from the newest row (0 = newest,
                // s-1 = oldest); flip the axis to match `abs`.
                out.push(
                    scrollback
                        .get(s - 1 - abs)
                        .expect("in-range scrollback index"),
                );
            } else {
                out.push(grid.row((abs - s) as u16));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_pty::FakePty;
    use std::sync::{Arc, Mutex};

    /// Adapter that lets a test keep a handle on a `FakePty` after the
    /// Session takes ownership. Only used from `#[cfg(test)]`, so the
    /// runtime cost of the mutex is fine.
    struct SharedFake(Arc<Mutex<FakePty>>);

    impl Pty for SharedFake {
        fn write(&mut self, data: &[u8]) -> Result<(), PtyError> {
            self.0.lock().unwrap().write(data)
        }
        fn read(&mut self, buf: &mut [u8]) -> Result<usize, PtyError> {
            self.0.lock().unwrap().read(buf)
        }
        fn resize(&mut self, cols: u16, rows: u16) -> Result<(), PtyError> {
            self.0.lock().unwrap().resize(cols, rows)
        }
        fn is_alive(&self) -> bool {
            self.0.lock().unwrap().is_alive()
        }
    }

    fn session_with_fake(cols: u16, rows: u16) -> (Session, Arc<Mutex<FakePty>>) {
        let fake = Arc::new(Mutex::new(FakePty::new()));
        let session = Session::new(Box::new(SharedFake(fake.clone())), cols, rows);
        (session, fake)
    }

    #[test]
    fn new_reports_requested_dimensions() {
        let (s, _) = session_with_fake(80, 24);
        assert_eq!(s.cols(), 80);
        assert_eq!(s.rows(), 24);
        assert_eq!(s.grid().dims(), (80, 24));
    }

    #[test]
    fn new_clamps_zero_dimensions_to_one() {
        let (s, _) = session_with_fake(0, 0);
        assert_eq!(s.cols(), 1);
        assert_eq!(s.rows(), 1);
    }

    #[test]
    fn send_forwards_bytes_to_the_pty() {
        let (mut s, fake) = session_with_fake(80, 24);
        s.send(b"hello").unwrap();
        assert_eq!(fake.lock().unwrap().outgoing(), b"hello");
    }

    #[test]
    fn pump_drains_incoming_into_the_terminal_grid() {
        let (mut s, fake) = session_with_fake(80, 24);
        fake.lock().unwrap().push_incoming(b"hi");
        s.pump();
        let g = s.grid();
        assert_eq!(g.cell(0, 0).ch, 'h');
        assert_eq!(g.cell(1, 0).ch, 'i');
    }

    #[test]
    fn resize_propagates_to_pty_and_terminal() {
        let (mut s, fake) = session_with_fake(80, 24);
        s.resize(120, 40).unwrap();
        assert_eq!(s.cols(), 120);
        assert_eq!(s.rows(), 40);
        assert_eq!(s.grid().dims(), (120, 40));
        assert_eq!(fake.lock().unwrap().size(), (120, 40));
    }

    #[test]
    fn resize_is_a_noop_when_dimensions_are_unchanged() {
        let (mut s, fake) = session_with_fake(80, 24);
        s.resize(80, 24).unwrap();
        // FakePty starts at (80, 24) and Session::new does not touch it, so
        // a same-size resize must leave the recorded size untouched.
        assert_eq!(fake.lock().unwrap().size(), (80, 24));
    }

    #[test]
    fn resize_clamps_zero_to_one() {
        let (mut s, _) = session_with_fake(80, 24);
        s.resize(0, 0).unwrap();
        assert_eq!(s.cols(), 1);
        assert_eq!(s.rows(), 1);
    }

    // ---------- viewport / scrollback UI ----------

    /// Push enough LFs into the terminal to grow `scrollback` by exactly
    /// `n` rows. Small helper so the viewport tests don't have to fiddle
    /// with a 3-row grid each time.
    fn accumulate_scrollback(session: &mut Session, fake: &Arc<Mutex<FakePty>>, n: usize) {
        // With a 3-row grid, each LF beyond the second one pushes one
        // top row into scrollback.
        // We use printable bytes + LF pairs so the pushed rows aren't all
        // blank (some assertions check `wrapped` / cell content later).
        let mut payload = Vec::new();
        for i in 0..n {
            payload.push(b'A' + (i as u8 % 26));
            payload.extend_from_slice(b"\r\n");
        }
        fake.lock().unwrap().push_incoming(&payload);
        session.pump();
    }

    #[test]
    fn viewport_offset_starts_at_zero_and_is_not_scrolled() {
        let (s, _) = session_with_fake(4, 3);
        assert_eq!(s.viewport_offset(), 0);
        assert!(!s.is_scrolled());
    }

    #[test]
    fn scroll_by_positive_moves_into_history_when_scrollback_has_content() {
        let (mut s, fake) = session_with_fake(4, 3);
        accumulate_scrollback(&mut s, &fake, 5);
        s.scroll_by(3);
        assert_eq!(s.viewport_offset(), 3);
        assert!(s.is_scrolled());
    }

    #[test]
    fn scroll_by_negative_walks_back_toward_live() {
        let (mut s, fake) = session_with_fake(4, 3);
        // 8 LF-terminated lines pushes ~6 rows into scrollback (the first
        // 2 stay in the live grid), giving us headroom for scroll_by(4).
        accumulate_scrollback(&mut s, &fake, 8);
        s.scroll_by(4);
        s.scroll_by(-2);
        assert_eq!(s.viewport_offset(), 2);
    }

    #[test]
    fn scroll_by_below_zero_clamps_to_zero() {
        let (mut s, fake) = session_with_fake(4, 3);
        accumulate_scrollback(&mut s, &fake, 5);
        s.scroll_by(-100);
        assert_eq!(s.viewport_offset(), 0);
        assert!(!s.is_scrolled());
    }

    #[test]
    fn scroll_by_beyond_scrollback_clamps_to_scrollback_len() {
        let (mut s, fake) = session_with_fake(4, 3);
        accumulate_scrollback(&mut s, &fake, 5);
        let sb_len = s.terminal.scrollback().len() as u16;
        s.scroll_by(10_000);
        assert_eq!(s.viewport_offset(), sb_len);
    }

    #[test]
    fn scroll_by_on_empty_scrollback_stays_at_zero() {
        let (mut s, _) = session_with_fake(4, 3);
        s.scroll_by(50);
        assert_eq!(s.viewport_offset(), 0);
    }

    #[test]
    fn scroll_to_live_resets_offset() {
        let (mut s, fake) = session_with_fake(4, 3);
        accumulate_scrollback(&mut s, &fake, 5);
        s.scroll_by(3);
        s.scroll_to_live();
        assert_eq!(s.viewport_offset(), 0);
    }

    #[test]
    fn visible_rows_length_always_matches_rows() {
        let (mut s, fake) = session_with_fake(4, 3);
        assert_eq!(s.visible_rows().len(), 3);
        accumulate_scrollback(&mut s, &fake, 5);
        assert_eq!(s.visible_rows().len(), 3);
        s.scroll_by(2);
        assert_eq!(s.visible_rows().len(), 3);
    }

    #[test]
    fn visible_rows_at_live_returns_grid_rows_in_order() {
        let (mut s, fake) = session_with_fake(4, 3);
        accumulate_scrollback(&mut s, &fake, 5);
        // At live, the grid rows and the visible_rows must line up
        // pointer-for-pointer (same underlying Row).
        let grid = s.terminal.grid();
        let expected: Vec<*const _> = (0..3).map(|r| grid.row(r) as *const _).collect();
        let got: Vec<*const _> = s.visible_rows().iter().map(|r| *r as *const _).collect();
        assert_eq!(got, expected);
    }

    #[test]
    fn visible_rows_when_scrolled_mixes_scrollback_tail_and_grid_head() {
        let (mut s, fake) = session_with_fake(4, 3);
        // Push enough rows that we have several scrollback entries.
        accumulate_scrollback(&mut s, &fake, 8);
        s.scroll_by(2);
        // With rows=3 and offset=2, visible_rows should be:
        //   [scrollback newest-2, scrollback newest-1, grid row 0]
        // (i.e. two scrollback entries followed by the live top row).
        let visible = s.visible_rows();
        assert_eq!(visible.len(), 3);
        let grid_row0 = s.terminal.grid().row(0) as *const _;
        assert_eq!(visible[2] as *const _, grid_row0);
        // The first two visible rows are the two newest scrollback
        // entries (in oldest-first order): sb.get(1) then sb.get(0).
        let sb = s.terminal.scrollback();
        assert_eq!(visible[0] as *const _, sb.get(1).unwrap() as *const _);
        assert_eq!(visible[1] as *const _, sb.get(0).unwrap() as *const _);
    }

    #[test]
    fn pump_bumps_viewport_offset_forward_to_keep_scrolled_content_in_view() {
        let (mut s, fake) = session_with_fake(4, 3);
        accumulate_scrollback(&mut s, &fake, 4);
        s.scroll_by(2);
        assert_eq!(s.viewport_offset(), 2);
        // Feed more content while the user is scrolled — the offset must
        // grow by the number of newly pushed scrollback rows so the same
        // history stays on screen.
        let sb_before = s.terminal.scrollback().len();
        fake.lock().unwrap().push_incoming(b"X\r\nY\r\n");
        s.pump();
        let sb_after = s.terminal.scrollback().len();
        let growth = (sb_after - sb_before) as u16;
        assert_eq!(s.viewport_offset(), 2 + growth);
    }

    #[test]
    fn resize_snaps_viewport_back_to_live() {
        let (mut s, fake) = session_with_fake(4, 3);
        accumulate_scrollback(&mut s, &fake, 5);
        s.scroll_by(3);
        assert_eq!(s.viewport_offset(), 3);
        s.resize(6, 5).unwrap();
        assert_eq!(s.viewport_offset(), 0);
    }
}
