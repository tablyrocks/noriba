use crate::CursorStyle;
use std::time::{Duration, Instant};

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
    pub(super) start: Option<Instant>,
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
