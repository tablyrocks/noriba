//! The presentation of the demo (#370, spec section 5.8): the sidebar list
//! with one row per step and the viewer page that explains the step.
//!
//! The controller calls a `Presenter` only in demo mode. Every display call is
//! best effort: a failure is logged and never fails a step or the run.

use super::cli_ops::{CliOutput, CliRunner};
use super::message::display_safe;
use super::run_dir::RunDir;
use super::scenario::{StepName, StepResult};

/// What the viewer shows while the demo runs.
pub(crate) const INTRO_MD: &str = include_str!("assets/intro.md");

/// The file of the run directory the viewer shows.
const INTRO_FILE: &str = "intro.md";

/// The title of the sidebar list.
pub(crate) const LIST_TITLE: &str = "noriba SDD demo";

/// The human text of a step's row.
pub(crate) fn step_label(step: StepName) -> &'static str {
    match step {
        StepName::OpenWorker => "Open worker tab",
        StepName::SendTask => "Send the task to the worker",
        StepName::WorkerReady1 => "Waiting for READY_FOR_REVIEW (attempt 1)",
        StepName::OpenReviewer1 => "Open reviewer tab 1",
        StepName::Review1 => "Waiting for review 1",
        StepName::CloseReviewer1 => "Close reviewer tab 1",
        StepName::SendFix => "Send the fix request to the worker",
        StepName::WorkerReady2 => "Waiting for READY_FOR_REVIEW (attempt 2)",
        StepName::OpenReviewer2 => "Open reviewer tab 2 (fresh context)",
        StepName::Review2 => "Waiting for review 2",
        StepName::CloseAll => "Close reviewer 2 and the worker",
        StepName::CloseAgain => "Close reviewer 1 again (expect not found)",
    }
}

/// One row per step: `[x] ` passed, `[!] ` failed, `[>] ` the `current` step
/// that has no result yet, `[ ] ` otherwise. `current: None` is the final list.
pub(crate) fn progress_rows(current: Option<usize>, results: &[StepResult]) -> String {
    StepName::ALL
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let marker = match results.iter().find(|r| r.name == *step) {
                Some(r) if r.ok => "[x] ",
                Some(_) => "[!] ",
                None if current == Some(i) => "[>] ",
                None => "[ ] ",
            };
            format!("{marker}{}", step_label(*step))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The heading (without `## `) of the intro section a step opens, if any.
pub(crate) fn section_for(step: StepName) -> Option<&'static str> {
    match step {
        StepName::OpenWorker => Some("Opening a worker tab"),
        StepName::SendTask => Some("Sending a task"),
        StepName::WorkerReady1 => Some("Waiting for a reply"),
        StepName::OpenReviewer1 => Some("A fresh reviewer"),
        StepName::CloseReviewer1 => Some("Closing tabs"),
        StepName::CloseAll => Some("The result"),
        // These steps stay on the section of the step before them.
        StepName::Review1
        | StepName::SendFix
        | StepName::WorkerReady2
        | StepName::OpenReviewer2
        | StepName::Review2
        | StepName::CloseAgain => None,
    }
}

/// The display side of the demo, over the same `CliRunner` as the rest.
pub(crate) struct Presenter<'a> {
    pub runner: &'a dyn CliRunner,
    pub dir: &'a RunDir,
}

impl Presenter<'_> {
    /// Writes `intro.md` into the run directory, opens it in the viewer and
    /// shows the list before the first step.
    pub(crate) fn start(&self) {
        match self.dir.write_new(INTRO_FILE, INTRO_MD) {
            Ok(path) => {
                let path = path.display().to_string();
                self.call("view open", &["view", "open", &path], None);
            }
            Err(e) => self.failed("intro.md", &e.to_string()),
        }
        self.show_list(&progress_rows(Some(0), &[]));
    }

    /// The list for the step about to run, then the matching section.
    pub(crate) fn before(&self, step: StepName, index: usize, results: &[StepResult]) {
        self.show_list(&progress_rows(Some(index), results));
        if let Some(heading) = section_for(step) {
            // The heading is one argument: `view find` joins words itself.
            self.call("view find", &["view", "find", heading], None);
        }
    }

    /// The final list, after the last step or after a failure.
    pub(crate) fn finish(&self, results: &[StepResult]) {
        self.show_list(&progress_rows(None, results));
    }

    /// `list set` with the rows on stdin (the `-` form waits for the end of it).
    fn show_list(&self, rows: &str) {
        self.call(
            "list set",
            &["list", "set", "--title", LIST_TITLE, "--display-only", "-"],
            Some(rows),
        );
    }

    /// One display call; a failure goes to the log and nowhere else.
    fn call(&self, what: &str, args: &[&str], stdin: Option<&str>) {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let CliOutput { code, stderr, .. } = self.runner.run(&args, stdin);
        if code != 0 {
            let reason = match stderr.trim() {
                "" => format!("exit {code}"),
                text => text.to_string(),
            };
            self.failed(what, &reason);
        }
    }

    fn failed(&self, what: &str, reason: &str) {
        // A log that cannot be written must not stop the run either.
        let _ = self.dir.log(&format!(
            "display: {what} failed: {}",
            display_safe(reason, 1, 200)
        ));
    }
}

#[cfg(test)]
mod tests;
