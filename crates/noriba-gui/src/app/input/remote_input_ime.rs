//! v0.5.17: IME composition in a focused text field - a modal's or the remote
//! reply field. `keyboard.rs`'s IME entry points ask here first, so a preedit
//! lands in the field that has the focus (its `TextField::ime`), never in the
//! terminal's `App.composition`, and the candidate window anchors at that
//! field's caret.

use noriba_gallery::primitives::{BodyMdCaretMetrics, CompositionSnapshot, Rect, TextField};

use crate::composition::CompositionState;
use crate::state::app_state::AppState;
use crate::widget_id::WidgetId;

use super::super::App;

/// The text field `focused_widget` names, when it exists: the top modal's
/// before the reply field (a modal takes the focus over the panel). #354: a
/// click leaves `focused_widget` on `ModalPasscodeField` while Tab / Shift+Tab
/// move `focused_ordinal` back to the name field, so both modal field ids reach
/// `Modal::text_field[_mut]`, which picks the field by ordinal; the IME entry
/// points check `ime_should_be_off` first, so ordinal 1 stays empty.
fn focused_field_in(state: &mut AppState) -> Option<&mut TextField> {
    match state.focused_widget {
        WidgetId::ModalTextField | WidgetId::ModalPasscodeField => {
            state.modal_stack.last_mut()?.text_field_mut()
        }
        WidgetId::RemoteInputField => state.remote_input.as_mut().map(|p| &mut p.field),
        _ => None,
    }
}

impl App {
    /// The text field that has the keyboard focus (a modal's or the reply
    /// field), or `None` when the focus is anywhere else. Both modal field
    /// ids resolve through the modal's ordinal (#354, see `focused_field_in`).
    pub fn focused_text_field(&self) -> Option<&TextField> {
        match self.state.focused_widget {
            WidgetId::ModalTextField | WidgetId::ModalPasscodeField => {
                self.state.modal_stack.last()?.text_field()
            }
            WidgetId::RemoteInputField => self.state.remote_input.as_ref().map(|p| &p.field),
            _ => None,
        }
    }

    /// `focused_text_field`, mutable.
    pub fn focused_text_field_mut(&mut self) -> Option<&mut TextField> {
        focused_field_in(&mut self.state)
    }

    /// The focused field's caret rect in physical pixels of the window the
    /// field is drawn in: a native modal window's client area at that
    /// window's scale (`input_scale`), the reply field the main window's at
    /// its `dpi_scale` (the panel floats over the main window even while the
    /// scale of a modal window would differ).
    pub fn focused_text_field_rect_px(&self) -> Option<Rect> {
        let tf = self.focused_text_field()?;
        let scale = if self.state.focused_widget == WidgetId::RemoteInputField {
            self.present_scale()
        } else {
            self.input_scale()
        };
        let caret = tf.cursor_pixel_rect(&BodyMdCaretMetrics(&self.fonts));
        Some(Rect::new(
            caret.x * scale,
            caret.y * scale,
            caret.width * scale,
            caret.height * scale,
        ))
    }

    /// Apply `edit` to the focused text field and keep its caret in view.
    /// Returns false (and does nothing) when no text field has the focus.
    pub(in crate::app) fn edit_focused_text_field(
        &mut self,
        edit: impl FnOnce(&mut TextField),
    ) -> bool {
        let metrics = BodyMdCaretMetrics(&self.fonts);
        let Some(tf) = focused_field_in(&mut self.state) else {
            return false;
        };
        edit(tf);
        tf.ensure_caret_visible(&metrics);
        if self.remote_input_has_focus() {
            // Preedit and commits are field changes: a full frame, caret shown.
            self.remote_input_changed();
        }
        true
    }

    /// A fresh preedit for the focused text field (the IME always sends the
    /// whole string). Returns false when no text field has the focus. A
    /// field keeps its single-run preedit look, so the clause table is not
    /// used here.
    pub(in crate::app) fn text_field_ime_update(
        &mut self,
        text: String,
        attrs: Vec<u8>,
        cursor_wchar: usize,
    ) -> bool {
        let cs = CompositionState::new(text, attrs, cursor_wchar);
        let snapshot: CompositionSnapshot = (&cs).into();
        if !self.edit_focused_text_field(|tf| tf.on_composition_update(&snapshot)) {
            return false;
        }
        self.update_ime_windows_for_text_field();
        true
    }

    /// Enter in the reply field while it composes: the preedit is committed
    /// as it stands and nothing is sent (the next Enter sends). Returns false
    /// when the field is not composing. The OS composition is cancelled only
    /// after the field committed, so an end / unmark the IME re-enters with
    /// finds no preedit and cannot hand the same text in a second time.
    pub(in crate::app) fn commit_remote_input_preedit(&mut self) -> bool {
        let Some(text) = self
            .state
            .remote_input
            .as_ref()
            .and_then(|p| p.field.ime.as_ref())
            .map(|ime| ime.text.clone())
        else {
            return false;
        };
        self.edit_focused_text_field(|tf| tf.on_composition_commit(&text));
        self.cancel_imm32_composition();
        self.invalidate();
        true
    }
}
