//! #359: Notices queued by a failed terminal start and shown once no other
//! modal is open.

use super::{App, AppError};
use crate::state::modal::Modal;
use crate::state::shell_choice::{ShellChoice, shell_display_name};
use crate::widget_id::NewTerminalShell;

pub(crate) const SPAWN_FAILED_TITLE: &str = "Could not open a terminal";

/// Pure: the Notice for `shell` failing with `error`. `known_missing` = the
/// last probe said this shell is absent.
pub(crate) fn spawn_failure_notice(
    shell: NewTerminalShell,
    known_missing: bool,
    error: &str,
) -> Modal {
    let (first, missing) = match shell {
        NewTerminalShell::Ps5 => (
            "PowerShell 5 (powershell.exe) could not be started.".to_string(),
            Some("It was not found on PATH."),
        ),
        NewTerminalShell::Ps7 => (
            "PowerShell 7 (pwsh.exe) could not be started.".to_string(),
            Some("It was not found on PATH."),
        ),
        NewTerminalShell::Wsl => (
            "WSL (wsl.exe) could not be started.".to_string(),
            Some("No Linux distribution is installed."),
        ),
        NewTerminalShell::LoginShell => (
            format!(
                "{} could not be started.",
                shell_display_name(&ShellChoice::LoginShell)
            ),
            None,
        ),
    };
    let mut paragraphs = vec![first];
    if let (true, Some(missing)) = (known_missing, missing) {
        paragraphs.push(missing.to_string());
    }
    paragraphs.push(error.to_string());
    Modal::notice(SPAWN_FAILED_TITLE, &paragraphs)
}

impl App {
    /// Queue `notice` until the modal stack is empty.
    pub(crate) fn queue_notice(&mut self, notice: Modal) {
        self.pending_notices.push(notice);
    }

    /// Push the oldest queued Notice when the modal stack is empty (called
    /// once per frame). One per call: a second Notice waits for the first to close.
    #[doc(hidden)]
    pub fn flush_pending_notices(&mut self) {
        if self.state.modal_stack.is_empty() && !self.pending_notices.is_empty() {
            let m = self.pending_notices.remove(0);
            self.push_modal(m);
        }
    }

    /// A terminal for `shell` could not be started: queue a Notice saying why.
    pub(crate) fn report_spawn_failure(&mut self, shell: NewTerminalShell, err: &AppError) {
        let missing = self.state.shell_availability.is_known_missing(shell);
        self.queue_notice(spawn_failure_notice(shell, missing, &err.to_string()));
        self.invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::modal::ModalForm;

    fn notice_text(m: &Modal) -> (String, Vec<String>) {
        let ModalForm::Notice { title, lines } = &m.form else {
            panic!("Notice form");
        };
        (title.clone(), lines.clone())
    }

    /// Offset of `needle` in the body lines joined with spaces (a sentence may
    /// wrap over two lines).
    fn index_of(lines: &[String], needle: &str) -> usize {
        lines
            .join(" ")
            .find(needle)
            .unwrap_or_else(|| panic!("{needle:?} not in {lines:?}"))
    }

    #[test]
    fn a_missing_ps7_names_the_shell_the_path_and_the_error_in_order() {
        let (title, lines) = notice_text(&spawn_failure_notice(
            NewTerminalShell::Ps7,
            true,
            "os error 2",
        ));
        assert_eq!(title, "Could not open a terminal");
        let a = index_of(&lines, "PowerShell 7 (pwsh.exe) could not be started.");
        let b = index_of(&lines, "It was not found on PATH.");
        let c = index_of(&lines, "os error 2");
        assert!(a < b && b < c, "{lines:?}");
    }

    #[test]
    fn an_unknown_cause_has_no_not_found_line() {
        let (_, lines) = notice_text(&spawn_failure_notice(
            NewTerminalShell::Ps7,
            false,
            "os error 2",
        ));
        assert!(!lines.join(" ").contains("not found"), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("os error 2")));
    }

    #[test]
    fn a_login_shell_has_no_missing_line_even_when_known_missing() {
        let (_, lines) = notice_text(&spawn_failure_notice(
            NewTerminalShell::LoginShell,
            true,
            "os error 2",
        ));
        let text = lines.join(" ");
        assert!(!text.contains("not found"), "{lines:?}");
        assert!(!text.contains("PATH"), "{lines:?}");
        // Only the sentence and the error: no "missing" paragraph was added.
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(text.contains("could not be started."), "{lines:?}");
        assert!(text.contains("os error 2"), "{lines:?}");
    }

    #[test]
    fn a_missing_wsl_says_no_distribution_is_installed() {
        let (_, lines) = notice_text(&spawn_failure_notice(NewTerminalShell::Wsl, true, "e"));
        assert!(
            lines
                .join(" ")
                .contains("No Linux distribution is installed."),
            "{lines:?}"
        );
    }
}
