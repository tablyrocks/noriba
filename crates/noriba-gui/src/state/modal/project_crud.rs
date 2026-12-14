//! Project CRUD modal constructors (New / Rename / Delete Project) and the
//! project-name uniqueness check they share, split out of `modal/mod.rs`.

use super::*;

impl Modal {
    pub fn new_project() -> Self {
        let mut text_field = TextField::new(Rect::new(0.0, 0.0, 360.0, 32.0), "");
        text_field.placeholder = "Project name".to_string();
        let mut passcode_field = TextField::new(Rect::new(0.0, 0.0, 360.0, 32.0), "");
        passcode_field.placeholder = "Passcode (optional)".to_string();
        passcode_field.masked = true;
        Self {
            form: ModalForm::NewProject {
                text_field,
                passcode_field,
            },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal: 0,
        }
    }

    pub fn rename_project(
        pid: ProjectId,
        current_name: &str,
        current_passcode: &ProjectPasscode,
    ) -> Self {
        let mut text_field = TextField::new(Rect::new(0.0, 0.0, 360.0, 32.0), current_name);
        text_field.selection = Some(0..current_name.len());
        let mut passcode_field = TextField::new(
            Rect::new(0.0, 0.0, 360.0, 32.0),
            current_passcode.as_set().unwrap_or(""),
        );
        passcode_field.placeholder = match current_passcode {
            ProjectPasscode::Loading => "Reading from the OS credential store…",
            ProjectPasscode::Unreadable(_) => {
                "Couldn't read from the OS credential store. Type it again"
            }
            _ => "Passcode (optional)",
        }
        .to_string();
        passcode_field.masked = true;
        Self {
            form: ModalForm::RenameProject {
                pid,
                text_field,
                passcode_field,
                peers: project_peers::PeerListState::new(),
            },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal: 0,
        }
    }

    pub fn delete_project(
        pid: ProjectId,
        project_name: String,
        child_terminal_count: usize,
    ) -> Self {
        Self {
            form: ModalForm::DeleteProject {
                pid,
                project_name,
                child_terminal_count,
            },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: false,
            // Cancel is index 0, Delete is index 1.
            focused_ordinal: 0,
        }
    }

    /// #354: the passcode field is focused, so the OS IME must be off (as in a Win32 ES_PASSWORD edit or an NSSecureTextField).
    pub fn wants_ime_off(&self) -> bool {
        matches!(
            self.form,
            ModalForm::NewProject { .. } | ModalForm::RenameProject { .. }
        ) && self.focused_ordinal == 1
    }

    /// #354: drop the preedit of both fields of a project modal, so none survives the IME going off.
    pub fn cancel_project_field_preedits(&mut self) {
        if let ModalForm::NewProject {
            text_field,
            passcode_field,
        }
        | ModalForm::RenameProject {
            text_field,
            passcode_field,
            ..
        } = &mut self.form
        {
            text_field.on_composition_cancel();
            passcode_field.on_composition_cancel();
        }
    }
}

/// The reason line under the name when another project already has the name (compared as
/// `passcode_policy::names_collide` does).
pub(super) const NAME_EXISTS: &str = "A project with that name already exists.";

/// The reason line of the rename dialog of a project whose own, unchanged name collides with another
/// project's (made by an older version): messaging is off for both until one is renamed (#357).
pub(super) const OWN_NAME_COLLIDES: &str =
    "A project with that name already exists; messaging stays off until one of them is renamed.";

#[cfg(test)]
#[path = "project_crud_tests.rs"]
mod tests;
