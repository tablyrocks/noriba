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
use noriba_terminal::{CursorStyle, Grid, Terminal, TerminalDefaults};

pub struct Session {
    pty: Box<dyn Pty>,
    terminal: Terminal,
    cols: u16,
    rows: u16,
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
    pub fn pump(&mut self) {
        let mut buf = [0u8; 8192];
        for _ in 0..8 {
            match self.pty.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => self.terminal.feed(&buf[..n]),
                Err(_) => break,
            }
        }
    }

    /// Resize both the PTY and the terminal grid. Returns the PTY error if
    /// the underlying resize fails; the terminal grid is only resized on
    /// success, so a failed PTY resize leaves both sides consistent.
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
        Ok(())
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
}
