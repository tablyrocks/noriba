//! Character decoding and scalar routing for Win32 `WM_CHAR`/`WM_SYSCHAR`
//! and macOS `insertText:`. Moved out of `router.rs` under the ~1,000-line
//! guideline (#77, #108).

use noriba_gallery::primitives::KeyMods;
use noriba_input::{CharDecoder, KeyEvent, Modifiers};

use super::router::InputRouter;
use crate::app::App;
use crate::input::char_to_key_event;

impl InputRouter {
    /// One UTF-16 code unit from Windows `WM_CHAR`. Astral scalars (emoji,
    /// higher-plane CJK) arrive as a surrogate pair across two messages;
    /// the decoder buffers the high half until the low half lands, then
    /// the scalar goes through `on_scalar`. `repeat` is the message's
    /// repeat count: a swallowed control character is dropped whole.
    pub fn on_char(&mut self, app: &mut App, ch: u16, repeat: u16) {
        // One-shot: a non-matching unit clears the expectation and is
        // processed normally.
        if self.swallow_char.take() == Some(ch) {
            // Also drop any partially-buffered surrogate half so the next
            // real character starts from a clean state.
            self.char_decoder = CharDecoder::new();
            return;
        }
        let Some(scalar) = self.char_decoder.feed(ch) else {
            return;
        };
        Self::send_scalar(app, scalar, repeat);
    }

    /// One UTF-16 code unit from Windows `WM_SYSCHAR`: the character of an
    /// Alt+key, sent to the shell as `ESC` + the character (readline Meta).
    /// Control characters (Alt+Backspace / Enter / Tab / Escape) were
    /// already encoded from their `WM_SYSKEYDOWN`, and a modal never takes
    /// Alt input, so both are dropped. `repeat` is the message's repeat
    /// count, applied to the shell send only.
    pub fn on_sys_char(&mut self, app: &mut App, ch: u16, repeat: u16) {
        if !app.modal_stack().is_empty() {
            return;
        }
        let Some(scalar) = char::from_u32(u32::from(ch)) else {
            return;
        };
        if char_to_key_event(scalar, 0).is_some() {
            Self::send_meta_scalar(app, scalar, repeat);
        }
    }

    /// One already-decoded scalar (macOS `insertText:`, or `on_char` once
    /// its surrogate pair is complete). Deliberately ignores
    /// `swallow_char`: that expectation compensates for the WM_CHAR that
    /// Win32 `TranslateMessage` generates after a handled keydown, which
    /// has no macOS counterpart.
    pub fn on_scalar(&mut self, app: &mut App, scalar: char) {
        Self::send_scalar(app, scalar, 1);
    }

    /// A scalar typed `repeat` times: a modal takes it once, the shell
    /// gets every repeat.
    fn send_scalar(app: &mut App, scalar: char, repeat: u16) {
        if app.dispatch_key_maybe_modal(0, KeyMods::default(), Some(scalar)) {
            app.invalidate();
            return;
        }
        if app.remote_input_char(scalar) {
            return;
        }
        if let Some(ev) = char_to_key_event(scalar, 0) {
            app.send_key_repeated(ev, repeat);
        }
    }

    /// One scalar typed with an Option key acting as Meta (macOS, spec
    /// §1-4): the PTY gets `ESC` + the scalar through the same encoder path
    /// as a Windows Alt+char. A modal still receives it as a character.
    pub fn on_meta_scalar(&mut self, app: &mut App, scalar: char) {
        Self::send_meta_scalar(app, scalar, 1);
    }

    /// A Meta scalar typed `repeat` times: a modal or the remote reply
    /// field takes it once, the shell gets every repeat (as `send_scalar`).
    fn send_meta_scalar(app: &mut App, scalar: char, repeat: u16) {
        let alt = KeyMods {
            alt: true,
            ..KeyMods::default()
        };
        if app.dispatch_key_maybe_modal(0, alt, Some(scalar)) {
            app.invalidate();
            return;
        }
        if app.remote_input_char(scalar) {
            return;
        }
        let ev = KeyEvent::char(scalar).with_modifiers(Modifiers {
            alt: true,
            ..Modifiers::default()
        });
        app.send_key_repeated(ev, repeat);
    }
}
