//! v0.5.17: keys, characters and clipboard chords for the remote reply field.
//! `InputRouter` asks here after the modal branch and before the shortcut
//! table and the PTY, so a focused field takes its editing keys while every
//! other noriba shortcut keeps working (spec 2.5).

use noriba_gallery::primitives::{BodyMdCaretMetrics, CursorDir, KeyMods, TextField};

use crate::messaging::remote_input::flatten_for_field;
use crate::shortcut::{ShortcutScheme, key_to_shortcut};
use crate::widget_id::WidgetId;

use super::super::App;

const VK_BACK: u32 = 0x08;
const VK_RETURN: u32 = 0x0D;
const VK_ESCAPE: u32 = 0x1B;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_UP: u32 = 0x26;
const VK_RIGHT: u32 = 0x27;
const VK_DOWN: u32 = 0x28;
const VK_DELETE: u32 = 0x2E;
const VK_A: u32 = 0x41;
const VK_C: u32 = 0x43;
const VK_V: u32 = 0x56;
const VK_X: u32 = 0x58;

impl App {
    /// The reply panel is open and its field has the keyboard focus.
    pub(crate) fn remote_input_has_focus(&self) -> bool {
        // The panel's terminal must still be the active one: a switch shortcut
        // changes it before Phase A closes the panel (spec 2.5).
        self.state.focused_widget == WidgetId::RemoteInputField
            && self
                .state
                .remote_input
                .as_ref()
                .is_some_and(|p| self.state.active_terminal == Some(p.tid))
    }

    /// A keydown while the field may have the focus. Returns whether the
    /// field took it; a key it does not take (a noriba shortcut, a letter
    /// whose character follows, Tab, ...) goes on through the router.
    pub(crate) fn remote_input_key(
        &mut self,
        vk: u32,
        mods: KeyMods,
        scheme: ShortcutScheme,
    ) -> bool {
        if !self.remote_input_has_focus() {
            return false;
        }
        // The modal text field's chords (scheme's primary modifier), which
        // also cover the terminal's own paste / copy chords.
        if scheme.primary_held(mods) {
            match vk {
                VK_A => {
                    self.edit_remote_input_field(TextField::select_all);
                    return true;
                }
                VK_C => {
                    if let Some(text) = self.remote_input_field().and_then(TextField::copy) {
                        let _ = self.window().write_clipboard_text(&text);
                    }
                    return true;
                }
                VK_X => {
                    let mut cut = None;
                    self.edit_remote_input_field(|f| cut = f.cut());
                    if let Some(text) = cut {
                        let _ = self.window().write_clipboard_text(&text);
                    }
                    return true;
                }
                VK_V => return self.remote_input_paste(),
                _ => {}
            }
        }
        if key_to_shortcut(vk, mods, scheme).is_some() {
            return false;
        }
        match vk {
            // While the IME composes, Enter only commits the preedit.
            VK_RETURN => {
                if !self.commit_remote_input_preedit() {
                    self.send_remote_input_text();
                }
            }
            VK_ESCAPE => self.close_remote_input(),
            VK_LEFT => self.edit_remote_input_field(|f| f.move_cursor(CursorDir::Left, mods)),
            VK_RIGHT => self.edit_remote_input_field(|f| f.move_cursor(CursorDir::Right, mods)),
            VK_HOME => self.edit_remote_input_field(|f| f.move_cursor(CursorDir::Home, mods)),
            VK_END => self.edit_remote_input_field(|f| f.move_cursor(CursorDir::End, mods)),
            VK_BACK => self.edit_remote_input_field(TextField::delete_backward),
            VK_DELETE => self.edit_remote_input_field(TextField::delete_forward),
            // The field is one line: nothing to move to.
            VK_UP | VK_DOWN => {}
            _ => return false,
        }
        true
    }

    /// A typed character (Alt / Option ones included: the field is not a
    /// shell). Returns whether the field took it; a control character (the
    /// `WM_CHAR` of Enter, Tab or a Ctrl chord) is taken and inserts nothing.
    pub(crate) fn remote_input_char(&mut self, ch: char) -> bool {
        if !self.remote_input_has_focus() {
            return false;
        }
        if !ch.is_control() {
            self.edit_remote_input_field(|f| f.insert_char(ch));
        }
        true
    }

    /// Paste the clipboard into the focused field as one line (CR / LF / TAB
    /// become spaces, cut at the wire limit). Returns whether it was taken.
    pub(crate) fn remote_input_paste(&mut self) -> bool {
        if !self.remote_input_has_focus() {
            return false;
        }
        if let Some(text) = self.window().read_clipboard_text() {
            let line = flatten_for_field(&text);
            self.edit_remote_input_field(|f| f.paste(&line));
        }
        true
    }

    fn remote_input_field(&self) -> Option<&TextField> {
        self.state.remote_input.as_ref().map(|p| &p.field)
    }

    /// Apply `edit` to the field, keep its caret in view and repaint.
    fn edit_remote_input_field(&mut self, edit: impl FnOnce(&mut TextField)) {
        let metrics = BodyMdCaretMetrics(&self.fonts);
        let Some(panel) = self.state.remote_input.as_mut() else {
            return;
        };
        edit(&mut panel.field);
        panel.field.ensure_caret_visible(&metrics);
        self.remote_input_changed();
    }
}
