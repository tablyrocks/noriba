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
    /// Version of the application that owns the terminal, reported by
    /// XTVERSION (`ESC [ > 0 q`) as `noriba <version>`. `None` (the default)
    /// makes the reply carry the name only. Pass printable ASCII only: it
    /// is written into the reply as is.
    pub app_version: Option<&'static str>,
}

impl Default for TerminalDefaults {
    fn default() -> Self {
        Self {
            cursor_style: CursorStyle::Block,
            cursor_blinking: true,
            scrollback_lines: 10_000,
            app_version: None,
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

/// Character set designated into G0 / G1 via SCS (`ESC ( F` / `ESC ) F`).
/// Only the two sets real applications use are modelled; every other SCS
/// final byte falls back to `Ascii`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Charset {
    /// `B`: US-ASCII — bytes print as themselves.
    #[default]
    Ascii,
    /// `0`: DEC Special Graphics — 0x5F..=0x7E become line-drawing and
    /// symbol glyphs (see `dec_special_graphics`).
    DecSpecialGraphics,
}

impl Charset {
    /// Map an SCS final byte to the charset it designates.
    pub(crate) fn from_scs_final(final_byte: u8) -> Self {
        match final_byte {
            b'0' => Self::DecSpecialGraphics,
            _ => Self::Ascii,
        }
    }

    /// Translate a printable ASCII byte through this charset.
    pub(crate) fn map(self, byte: u8) -> char {
        match self {
            Self::Ascii => byte as char,
            Self::DecSpecialGraphics => dec_special_graphics(byte),
        }
    }
}

/// DEC Special Graphics → Unicode, following xterm's table. Bytes outside
/// 0x5F..=0x7E are unchanged. 0x5F is "blank" in the DEC set; we emit a
/// plain U+0020 space (as alacritty does) rather than xterm's U+00A0 so
/// copied text does not pick up a no-break space.
fn dec_special_graphics(byte: u8) -> char {
    match byte {
        b'_' => ' ',
        b'`' => '\u{25C6}', // ◆
        b'a' => '\u{2592}', // ▒
        b'b' => '\u{2409}', // ␉
        b'c' => '\u{240C}', // ␌
        b'd' => '\u{240D}', // ␍
        b'e' => '\u{240A}', // ␊
        b'f' => '\u{00B0}', // °
        b'g' => '\u{00B1}', // ±
        b'h' => '\u{2424}', // ␤
        b'i' => '\u{240B}', // ␋
        b'j' => '\u{2518}', // ┘
        b'k' => '\u{2510}', // ┐
        b'l' => '\u{250C}', // ┌
        b'm' => '\u{2514}', // └
        b'n' => '\u{253C}', // ┼
        b'o' => '\u{23BA}', // ⎺
        b'p' => '\u{23BB}', // ⎻
        b'q' => '\u{2500}', // ─
        b'r' => '\u{23BC}', // ⎼
        b's' => '\u{23BD}', // ⎽
        b't' => '\u{251C}', // ├
        b'u' => '\u{2524}', // ┤
        b'v' => '\u{2534}', // ┴
        b'w' => '\u{252C}', // ┬
        b'x' => '\u{2502}', // │
        b'y' => '\u{2264}', // ≤
        b'z' => '\u{2265}', // ≥
        b'{' => '\u{03C0}', // π
        b'|' => '\u{2260}', // ≠
        b'}' => '\u{00A3}', // £
        b'~' => '\u{00B7}', // ·
        _ => byte as char,
    }
}
