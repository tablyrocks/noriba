//! The `licenses` QA gate: the license allow-list (`cargo deny`) and the freshness of
//! `THIRD-PARTY-NOTICES.md` (#363).

use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use crate::exec::{self, Cmd, Exit, Output};
use crate::link::GateStatus;
use crate::notices;

/// Judge the run of `cargo deny check licenses`; cargo itself reports a missing subcommand.
fn judge_deny(result: std::io::Result<Output>) -> Result<String, String> {
    const MISSING: &str = "cargo-deny is not installed: run `cargo install --locked cargo-deny`";
    match result {
        Err(e) if e.kind() == ErrorKind::NotFound => Err(format!("{MISSING} ({e})")),
        Err(e) => Err(format!("cargo deny: {e}")),
        Ok(out) if out.exit.success() => Ok(out.text),
        Ok(out) if out.text.contains("no such command") => Err(MISSING.to_string()),
        Ok(out) if out.exit == Exit::TimedOut => {
            Err(format!("cargo deny timed out:\n{}", out.text))
        }
        Ok(out) => Err(format!("cargo deny failed:\n{}", out.text)),
    }
}

/// Pass only if both checks passed; the log keeps both parts.
fn combine(deny: Result<String, String>, fresh: Result<(), String>) -> (GateStatus, String) {
    let status = if deny.is_ok() && fresh.is_ok() {
        GateStatus::Pass
    } else {
        GateStatus::Fail
    };
    let deny = deny.unwrap_or_else(|e| e);
    let fresh = fresh.map_or_else(|e| e, |()| "ok".to_string());
    let log = format!(
        "cargo deny check licenses:\n{}\n\nnotices:\n{}\n",
        deny.trim_end(),
        fresh.trim_end()
    );
    (status, log)
}

/// Run both checks, so the log shows every problem. The string is the gate log.
pub fn run_gate(root: &Path, cargo: &Path, timeout: Duration) -> (GateStatus, String) {
    let cmd = Cmd::new(cargo)
        .args(["deny", "check", "licenses"])
        .cwd(root)
        .timeout(timeout);
    let deny = judge_deny(exec::run(&cmd));
    combine(deny, notices::check_fresh(root))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INSTALL: &str = "cargo install --locked cargo-deny";

    fn output(exit: Exit, text: &str) -> std::io::Result<Output> {
        Ok(Output {
            exit,
            text: text.into(),
        })
    }

    #[test]
    fn a_missing_cargo_deny_names_the_install_command() {
        let spawn = Err(std::io::Error::from(std::io::ErrorKind::NotFound));
        let no_subcommand = output(Exit::Code(101), "error: no such command: `deny`\n");
        for result in [spawn, no_subcommand] {
            let err = judge_deny(result).unwrap_err();
            assert!(err.contains("not installed"), "{err}");
            assert!(err.contains(INSTALL), "{err}");
        }
    }

    #[test]
    fn a_failing_or_timed_out_deny_run_shows_its_output() {
        for exit in [Exit::Code(1), Exit::TimedOut] {
            let err = judge_deny(output(exit, "rejected: GPL-3.0\n")).unwrap_err();
            assert!(err.contains("rejected: GPL-3.0"), "{err}");
            assert!(!err.contains("not installed"), "{err}");
        }
        assert_eq!(
            judge_deny(output(Exit::Code(0), "licenses ok\n")),
            Ok("licenses ok\n".to_string())
        );
    }

    #[test]
    fn the_gate_passes_only_when_both_checks_pass_and_logs_both() {
        for deny_ok in [true, false] {
            for fresh_ok in [true, false] {
                let deny = if deny_ok {
                    Ok("deny fine".to_string())
                } else {
                    Err("deny broke".to_string())
                };
                let fresh = if fresh_ok {
                    Ok(())
                } else {
                    Err("notices stale".to_string())
                };
                let (status, log) = combine(deny, fresh);
                let want = if deny_ok && fresh_ok {
                    GateStatus::Pass
                } else {
                    GateStatus::Fail
                };
                assert_eq!(status, want, "{log}");
                let deny_text = if deny_ok { "deny fine" } else { "deny broke" };
                let fresh_text = if fresh_ok { "ok" } else { "notices stale" };
                assert_eq!(
                    log,
                    format!("cargo deny check licenses:\n{deny_text}\n\nnotices:\n{fresh_text}\n")
                );
            }
        }
    }
}
