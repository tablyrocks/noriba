//! #332: conversion between a project's in-memory passcode state and the
//! two workspace.toml fields (`passcode`, `passcode_in_store`).

use crate::state::project::{PasscodeHome, ProjectPasscode};

/// The `(passcode, passcode_in_store)` pair to save for a project. Plain
/// text is written only while the passcode still lives in the file.
pub(super) fn passcode_to_persisted(p: &ProjectPasscode) -> (Option<String>, bool) {
    match p {
        ProjectPasscode::None => (None, false),
        ProjectPasscode::Set {
            value,
            home: PasscodeHome::File,
        } => (Some(value.clone()), false),
        ProjectPasscode::Set { .. } | ProjectPasscode::Loading | ProjectPasscode::Unreadable(_) => {
            (None, true)
        }
    }
}

/// The state a saved project starts in: plain text wins over the marker, a
/// bare marker means "read it from the store", and an empty text is absent.
pub(super) fn passcode_from_persisted(passcode: Option<&str>, in_store: bool) -> ProjectPasscode {
    match passcode.filter(|v| !v.is_empty()) {
        Some(value) => ProjectPasscode::Set {
            value: value.to_string(),
            home: PasscodeHome::File,
        },
        None if in_store => ProjectPasscode::Loading,
        None => ProjectPasscode::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::passcode_store::StoreError;

    fn set(home: PasscodeHome) -> ProjectPasscode {
        ProjectPasscode::Set {
            value: "pw".into(),
            home,
        }
    }

    #[test]
    fn set_in_file_persists_plain_text() {
        assert_eq!(
            passcode_to_persisted(&set(PasscodeHome::File)),
            (Some("pw".into()), false)
        );
    }

    #[test]
    fn set_in_store_persists_the_marker_only() {
        assert_eq!(
            passcode_to_persisted(&set(PasscodeHome::Store)),
            (None, true)
        );
    }

    #[test]
    fn pending_and_session_only_never_persist_plain_text() {
        for home in [PasscodeHome::Pending, PasscodeHome::SessionOnly] {
            assert_eq!(passcode_to_persisted(&set(home)), (None, true));
        }
    }

    #[test]
    fn loading_persists_the_marker_only() {
        assert_eq!(
            passcode_to_persisted(&ProjectPasscode::Loading),
            (None, true)
        );
    }

    #[test]
    fn unreadable_persists_the_marker_only() {
        assert_eq!(
            passcode_to_persisted(&ProjectPasscode::Unreadable(StoreError::Denied)),
            (None, true)
        );
    }

    #[test]
    fn none_persists_nothing() {
        assert_eq!(passcode_to_persisted(&ProjectPasscode::None), (None, false));
    }

    #[test]
    fn plain_text_restores_as_set_in_file() {
        assert_eq!(
            passcode_from_persisted(Some("pw"), false),
            set(PasscodeHome::File)
        );
    }

    #[test]
    fn plain_text_wins_over_the_marker() {
        assert_eq!(
            passcode_from_persisted(Some("pw"), true),
            set(PasscodeHome::File)
        );
    }

    #[test]
    fn a_bare_marker_restores_as_loading() {
        assert_eq!(
            passcode_from_persisted(None, true),
            ProjectPasscode::Loading
        );
    }

    #[test]
    fn nothing_restores_as_none() {
        assert_eq!(passcode_from_persisted(None, false), ProjectPasscode::None);
    }

    #[test]
    fn empty_plain_text_is_absent() {
        assert_eq!(
            passcode_from_persisted(Some(""), false),
            ProjectPasscode::None
        );
        assert_eq!(
            passcode_from_persisted(Some(""), true),
            ProjectPasscode::Loading
        );
    }

    #[test]
    fn a_project_in_the_store_saves_no_passcode_text() {
        let (mut state, pid) = crate::state::app_state::AppState::seeded();
        state
            .projects
            .iter_mut()
            .find(|p| p.id == pid)
            .unwrap()
            .passcode = ProjectPasscode::set_in_store("s3cret-332");
        let dir = tempfile::TempDir::new().unwrap();
        let path = noriba_config::workspace_io::WorkspacePath {
            file: dir.path().join("workspace.toml"),
        };
        noriba_config::workspace_io::save_atomic(&path, &crate::state::persist::snapshot(&state))
            .unwrap();
        let text = std::fs::read_to_string(dir.path().join("workspace.toml")).unwrap();
        assert!(!text.contains("s3cret-332"), "{text}");
        assert!(text.contains("passcode_in_store = true"), "{text}");
    }
}
