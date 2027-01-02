//! Pure helpers for remote input (v0.5.17): cleaning reply text, a per-connection
//! rate limit and the key events behind the reply panel's key buttons.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use noriba_input::{KeyCode, KeyEvent, Modifiers};
use noriba_messaging::mirror::{InputAction, InputKey, MAX_INPUT_TEXT, TerminalUuid};

use super::sanitize_content;

/// Replace each CR / LF / TAB with one space.
fn flatten_breaks(text: &str) -> String {
    text.chars()
        .map(|c| {
            if matches!(c, '\r' | '\n' | '\t') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Publisher side (spec D15): `sanitize_content`, then CR / LF / TAB -> one
/// space each. `None` when the result is empty (spaces count as text) or
/// longer than `MAX_INPUT_TEXT` bytes.
pub fn clean_reply_text(text: &str) -> Option<String> {
    let cleaned = flatten_breaks(&sanitize_content(text));
    if cleaned.is_empty() || cleaned.len() > MAX_INPUT_TEXT {
        None
    } else {
        Some(cleaned)
    }
}

/// Viewer side (spec D18): CR / LF / TAB -> one space, cut at `MAX_INPUT_TEXT`
/// bytes on a char boundary.
pub fn flatten_for_field(text: &str) -> String {
    let mut out = flatten_breaks(text);
    if out.len() > MAX_INPUT_TEXT {
        let mut end = MAX_INPUT_TEXT;
        while !out.is_char_boundary(end) {
            end -= 1;
        }
        out.truncate(end);
    }
    out
}

/// `Input` frames queued for the UI thread at most.
pub const MAX_PENDING_INPUTS: usize = 64;

/// #155: one `Seen` frame accepted from a subscriber, waiting for the UI thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingSeen {
    pub subscriber: u64,
    /// The subscriber's `Hello` host name (the sender's claim).
    pub host: String,
    pub terminal: TerminalUuid,
    pub epoch: u64,
}

/// One `Input` frame accepted from a subscriber, waiting for the UI thread.
#[derive(Clone, PartialEq, Eq)]
pub struct IncomingInput {
    pub subscriber: u64,
    /// The subscriber's `Hello` host name (the sender's claim).
    pub host: String,
    /// The authenticated peer instance of the connection.
    pub instance: [u8; 16],
    pub seq: u64,
    pub terminal: TerminalUuid,
    pub action: InputAction,
    /// The credential epoch of the connection it arrived on; Phase A drops an input whose epoch is not the
    /// project's live one.
    pub epoch: u64,
}

/// The reply text is the user's private words: a log line shows its length only.
impl std::fmt::Debug for IncomingInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut d = f.debug_struct("IncomingInput");
        d.field("subscriber", &self.subscriber)
            .field("host", &self.host)
            .field("seq", &self.seq)
            .field("terminal", &self.terminal);
        match &self.action {
            InputAction::Text(t) => d.field("action", &format_args!("Text({} bytes)", t.len())),
            InputAction::Key(k) => d.field("action", &format_args!("Key({k:?})")),
        };
        d.finish()
    }
}

/// Input frames accepted per connection per second.
pub const INPUT_RATE_PER_SEC: usize = 20;

/// Sliding one-second window: at most `INPUT_RATE_PER_SEC` allowed calls.
#[derive(Debug, Default)]
pub struct InputRateLimit {
    stamps: VecDeque<Instant>,
}

impl InputRateLimit {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn allow(&mut self, now: Instant) -> bool {
        while let Some(&front) = self.stamps.front() {
            if now.saturating_duration_since(front) > Duration::from_secs(1) {
                self.stamps.pop_front();
            } else {
                break;
            }
        }
        if self.stamps.len() >= INPUT_RATE_PER_SEC {
            return false;
        }
        self.stamps.push_back(now);
        true
    }
}

/// The `KeyEvent` that `noriba_input::encode` turns into the key's bytes
/// (CtrlC = Ctrl + 'c' -> 0x03).
pub fn key_event_for(key: InputKey) -> KeyEvent {
    match key {
        InputKey::Up => KeyEvent::special(KeyCode::Up),
        InputKey::Down => KeyEvent::special(KeyCode::Down),
        InputKey::Left => KeyEvent::special(KeyCode::Left),
        InputKey::Right => KeyEvent::special(KeyCode::Right),
        InputKey::Enter => KeyEvent::special(KeyCode::Enter),
        InputKey::Escape => KeyEvent::special(KeyCode::Escape),
        InputKey::Tab => KeyEvent::special(KeyCode::Tab),
        InputKey::CtrlC => KeyEvent::char('c').with_modifiers(Modifiers {
            ctrl: true,
            ..Modifiers::default()
        }),
        InputKey::PageUp => KeyEvent::special(KeyCode::PageUp),
        InputKey::PageDown => KeyEvent::special(KeyCode::PageDown),
        InputKey::ScrollUp => KeyEvent::special(KeyCode::PageUp).with_modifiers(Modifiers {
            shift: true,
            ..Modifiers::default()
        }),
        InputKey::ScrollDown => KeyEvent::special(KeyCode::PageDown).with_modifiers(Modifiers {
            shift: true,
            ..Modifiers::default()
        }),
        InputKey::Backspace => KeyEvent::special(KeyCode::Backspace),
        InputKey::Delete => KeyEvent::special(KeyCode::Delete),
        InputKey::Home => KeyEvent::special(KeyCode::Home),
        InputKey::End => KeyEvent::special(KeyCode::End),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noriba_input::encode;
    use std::time::Duration;

    #[test]
    fn debug_of_an_incoming_input_never_shows_the_text() {
        let mut input = IncomingInput {
            subscriber: 1,
            host: "h".into(),
            instance: [0; 16],
            seq: 2,
            terminal: [0; 16],
            action: InputAction::Text("my secret reply".into()),
            epoch: 0,
        };
        let shown = format!("{input:?}");
        assert!(!shown.contains("secret"), "{shown}");
        assert!(shown.contains("15 bytes"), "{shown}");
        input.action = InputAction::Key(InputKey::CtrlC);
        assert!(format!("{input:?}").contains("Key(CtrlC)"));
    }

    #[test]
    fn clean_reply_text_strips_controls_and_flattens_line_breaks() {
        assert_eq!(
            clean_reply_text("a\x1b[31mb\r\nc\td").as_deref(),
            Some("a[31mb  c d")
        );
    }

    #[test]
    fn clean_reply_text_refuses_empty_and_too_long() {
        assert_eq!(clean_reply_text("\x1b"), None);
        assert_eq!(clean_reply_text(""), None);
        assert_eq!(clean_reply_text(&"あ".repeat(1366)), None);
        let exact = format!("{}a", "あ".repeat(1365));
        assert_eq!(exact.len(), 4096);
        assert_eq!(clean_reply_text(&exact).as_deref(), Some(exact.as_str()));
    }

    #[test]
    fn flatten_for_field_cuts_on_a_char_boundary() {
        let out = flatten_for_field(&"あ".repeat(2000));
        assert_eq!(out.len(), 4095);
        assert_eq!(out.chars().count(), 1365);
        assert_eq!(flatten_for_field("a\r\nb\tc"), "a  b c");
    }

    #[test]
    fn rate_limit_allows_twenty_per_second() {
        let mut limit = InputRateLimit::new();
        let now = Instant::now();
        for _ in 0..INPUT_RATE_PER_SEC {
            assert!(limit.allow(now));
        }
        assert!(!limit.allow(now));
        assert!(limit.allow(now + Duration::from_millis(1001)));
    }

    #[test]
    fn key_events_encode_to_the_expected_bytes() {
        let b = |k, app| encode(&key_event_for(k), app);
        assert_eq!(b(InputKey::Up, false), b"\x1b[A");
        assert_eq!(b(InputKey::Up, true), b"\x1bOA");
        assert_eq!(b(InputKey::Down, false), b"\x1b[B");
        assert_eq!(b(InputKey::Right, false), b"\x1b[C");
        assert_eq!(b(InputKey::Left, false), b"\x1b[D");
        assert_eq!(b(InputKey::Enter, false), b"\r");
        assert_eq!(b(InputKey::Escape, false), b"\x1b");
        assert_eq!(b(InputKey::Tab, false), b"\t");
        assert_eq!(b(InputKey::CtrlC, false), vec![0x03]);
        assert_eq!(b(InputKey::PageUp, false), b"\x1b[5~");
        assert_eq!(b(InputKey::PageDown, false), b"\x1b[6~");
        assert_eq!(b(InputKey::ScrollUp, false), b"\x1b[5;2~");
        assert_eq!(b(InputKey::ScrollDown, false), b"\x1b[6;2~");
        assert_eq!(b(InputKey::Backspace, false), vec![0x7f]);
        assert_eq!(b(InputKey::Delete, false), b"\x1b[3~");
        assert_eq!(b(InputKey::Home, false), b"\x1b[H");
        assert_eq!(b(InputKey::End, false), b"\x1b[F");
    }
}
