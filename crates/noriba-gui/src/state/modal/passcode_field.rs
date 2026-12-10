//! The passcode field of the project dialog (#357, spec 5.8): the policy check
//! with its reason line, and the Generate button. The dialog calls in here and
//! carries no policy logic of its own.

use noriba_config::passcode_policy::{self, PolicyError, PolicyVerdict};
use zeroize::Zeroize;

use super::*;

/// Keyboard ordinal of the Generate button: after Cancel, so the ordinals of
/// the name field, passcode field, Create / Save and Cancel keep their numbers.
pub(super) const GENERATE_ORDINAL: usize = 4;

/// Width of the Generate button, DIP.
const GENERATE_WIDTH_DIP: f32 = 88.0;
/// Gap between the passcode field and the Generate button, DIP.
const GENERATE_GAP_DIP: f32 = 8.0;

/// The rects of the passcode field and of the Generate button beside it, inside `body`.
pub(super) fn row_rects(body: Rect) -> (Rect, Rect) {
    let x = body.x + ModalFrame::BODY_PADDING_DIP;
    let y = body.y + ModalFrame::BODY_PADDING_DIP + 40.0;
    let full = body.width - ModalFrame::BODY_PADDING_DIP * 2.0;
    let field_w = full - GENERATE_WIDTH_DIP - GENERATE_GAP_DIP;
    (
        Rect::new(x, y, field_w, 32.0),
        Rect::new(x + field_w + GENERATE_GAP_DIP, y, GENERATE_WIDTH_DIP, 32.0),
    )
}

/// The Generate button as drawn at `rect`.
pub(super) fn generate_button(rect: Rect, focused_ordinal: usize) -> ButtonView {
    ButtonView {
        rect,
        label: "Generate".into(),
        kind: ModalButtonKind::Secondary,
        enabled: true,
        focused: focused_ordinal == GENERATE_ORDINAL,
        widget_id: WidgetId::ModalGeneratePasscode,
    }
}

/// The line under the passcode field for each refusal.
pub(super) fn reason(error: PolicyError) -> &'static str {
    match error {
        PolicyError::TooShort => "Use at least 10 characters.",
        PolicyError::Common => "That passcode is too common. Choose another one.",
        PolicyError::ContainsProjectName => "The passcode must not contain the project name.",
    }
}

impl Modal {
    /// Why the passcode field of a project dialog is refused; `None` when it is
    /// empty (no passcode), acceptable, or this is not a project dialog.
    ///
    /// The one decision is `passcode_policy::check` over the text the dialog
    /// already holds: no copy of the passcode is made here.
    pub(crate) fn passcode_policy_error(&self) -> Option<PolicyError> {
        let (name, passcode) = match &self.form {
            ModalForm::NewProject {
                text_field,
                passcode_field,
            }
            | ModalForm::RenameProject {
                text_field,
                passcode_field,
                ..
            } => (&text_field.text, &passcode_field.text),
            _ => return None,
        };
        passcode_policy::check(passcode, name).err()
    }

    /// Whether the keyboard focus of a project dialog is on its Generate button.
    pub(crate) fn generate_has_focus(&self) -> bool {
        self.focused_ordinal == GENERATE_ORDINAL
    }

    /// The reason line for [`Modal::passcode_policy_error`].
    pub(super) fn passcode_error_text(&self) -> Option<String> {
        self.passcode_policy_error().map(|e| reason(e).to_string())
    }

    /// Fill the passcode field of a project dialog with a random passcode that
    /// passes the policy for the typed project name, select it and show it so it
    /// can be copied. Returns whether a field was filled.
    ///
    /// The generator checks with an empty project name, so the real name is
    /// checked here and the passcode drawn again in the rare case the name occurs
    /// inside it. The generated value is a `Zeroizing<String>`; the field holds
    /// the only other copy, and the text it held before is wiped first.
    pub(crate) fn generate_passcode_into_field(&mut self) -> bool {
        let (text_field, passcode_field) = match &mut self.form {
            ModalForm::NewProject {
                text_field,
                passcode_field,
            }
            | ModalForm::RenameProject {
                text_field,
                passcode_field,
                ..
            } => (text_field, passcode_field),
            _ => return false,
        };
        let generated = loop {
            let candidate = passcode_policy::generate_passcode();
            if passcode_policy::check(&candidate, &text_field.text) == Ok(PolicyVerdict::Ok) {
                break candidate;
            }
        };
        passcode_field.text.zeroize();
        passcode_field.text.push_str(&generated);
        let len = passcode_field.text.len();
        passcode_field.cursor_pos = len;
        passcode_field.selection = Some(0..len);
        // A masked field would hide the one chance to copy the passcode.
        passcode_field.masked = false;
        passcode_field.ime = None;
        passcode_field.scroll_offset_dip = 0.0;
        true
    }
}

#[cfg(test)]
#[path = "passcode_field_tests.rs"]
mod tests;
