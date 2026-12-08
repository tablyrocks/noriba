//! #359: what went wrong while the first frame's terminals were started,
//! collected by `boot_spawn` and shown as one Notice once the App exists.

use crate::state::modal::Modal;

/// One terminal that did not start the way the workspace or the config asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BootIssue {
    /// A persisted terminal whose shell failed to spawn; it was dropped.
    Dropped {
        project: String,
        terminal: String,
        shell: String,
        error: String,
    },
    /// The first-run shell failed, so the platform default was opened instead.
    FellBack {
        requested: String,
        used: String,
        error: String,
    },
}

pub(crate) const BOOT_NOTICE_TITLE: &str = "Some terminals could not be reopened";
pub(crate) const BOOT_NOTICE_MAX_ITEMS: usize = 8;

fn issue_line(issue: &BootIssue) -> String {
    match issue {
        BootIssue::Dropped {
            project,
            terminal,
            shell,
            error,
        } => format!("{project} / {terminal} — {shell}: {error}"),
        BootIssue::FellBack {
            requested,
            used,
            error,
        } => format!("{requested} could not be started, so {used} was opened instead: {error}"),
    }
}

/// One Notice for all of `issues`; `None` when there is nothing to report.
pub(crate) fn boot_notice(issues: &[BootIssue]) -> Option<Modal> {
    if issues.is_empty() {
        return None;
    }
    let mut paragraphs: Vec<String> = issues
        .iter()
        .take(BOOT_NOTICE_MAX_ITEMS)
        .map(issue_line)
        .collect();
    if issues.len() > BOOT_NOTICE_MAX_ITEMS {
        paragraphs.push(format!(
            "…and {} more.",
            issues.len() - BOOT_NOTICE_MAX_ITEMS
        ));
    }
    Some(Modal::notice(BOOT_NOTICE_TITLE, &paragraphs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::modal::ModalForm;

    fn dropped(n: usize) -> BootIssue {
        BootIssue::Dropped {
            project: "P".into(),
            terminal: format!("t{n}"),
            shell: "PowerShell 7".into(),
            error: "os error 2".into(),
        }
    }

    fn title_and_lines(m: &Modal) -> (String, Vec<String>) {
        let ModalForm::Notice { title, lines } = &m.form else {
            panic!("Notice form");
        };
        (title.clone(), lines.clone())
    }

    #[test]
    fn no_issues_no_notice() {
        assert!(boot_notice(&[]).is_none());
    }

    #[test]
    fn one_dropped_terminal_is_one_line_under_the_title() {
        let (title, lines) = title_and_lines(&boot_notice(&[dropped(1)]).unwrap());
        assert_eq!(title, BOOT_NOTICE_TITLE);
        assert_eq!(lines, vec!["P / t1 — PowerShell 7: os error 2".to_string()]);
    }

    #[test]
    fn more_than_the_cap_ends_with_a_count_of_the_rest() {
        let issues: Vec<BootIssue> = (0..10).map(dropped).collect();
        let (_, lines) = title_and_lines(&boot_notice(&issues).unwrap());
        // Eight single-line paragraphs plus the count, within the line cap.
        assert_eq!(lines.len(), BOOT_NOTICE_MAX_ITEMS + 1);
        assert_eq!(lines.last().unwrap(), "…and 2 more.");
        assert!(lines[0].contains("t0") && lines[7].contains("t7"));
    }

    #[test]
    fn a_fallback_names_both_shells_and_the_error() {
        let issue = BootIssue::FellBack {
            requested: "PowerShell 7".into(),
            used: "PowerShell 5".into(),
            error: "os error 2".into(),
        };
        let (_, lines) = title_and_lines(&boot_notice(&[issue]).unwrap());
        assert_eq!(
            lines.join(" "),
            "PowerShell 7 could not be started, so PowerShell 5 was opened instead: os error 2"
        );
    }
}
