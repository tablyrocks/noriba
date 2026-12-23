//! The `secrets` QA gate: a gitleaks scan of the history of every local ref, after a check
//! that the scanner and `.gitleaks.toml` still find a made-up token (#364).

use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use crate::exec::{self, Cmd, Exit, Output};
use crate::link::GateStatus;

const MISSING: &str = "gitleaks is not installed: run `winget install Gitleaks.Gitleaks` (Windows) or `brew install gitleaks` (macOS)";

// The canary is joined at run time so that no committed file holds a whole token.
const CANARY_PREFIX: &str = "ghp_";
const CANARY_BODY: &str = "Qm4Zx9Lt2Rv7Bn5Hc8Wd3Kp6Jy1Fs0GaEu7T";

/// Flags of every scan: found values are never printed.
const COMMON: [&str; 3] = ["--redact", "--no-banner", "--no-color"];

/// A made-up token in the shape of a GitHub personal access token.
fn canary() -> String {
    format!("{CANARY_PREFIX}{CANARY_BODY}")
}

/// Judge the scan of the canary folder: it must report exactly the one made-up token.
fn judge_canary(result: std::io::Result<Output>) -> Result<String, String> {
    match result {
        Err(e) if e.kind() == ErrorKind::NotFound => Err(format!("{MISSING} ({e})")),
        Err(e) => Err(format!("gitleaks: {e}")),
        Ok(out) if out.exit == Exit::Code(1) && out.text.contains("leaks found: 1") => {
            Ok("found".to_string())
        }
        Ok(out) if out.exit.success() => Err(format!(
            "the scanner did not find the canary token: check `.gitleaks.toml` (it needs `[extend] useDefault = true`)\n{}",
            out.text
        )),
        Ok(out) if out.exit == Exit::TimedOut => {
            Err(format!("gitleaks timed out on the canary:\n{}", out.text))
        }
        Ok(out) => Err(format!("gitleaks failed on the canary:\n{}", out.text)),
    }
}

/// The number in gitleaks' "N commits scanned." line.
fn commits_scanned(text: &str) -> Option<u64> {
    text.lines().find_map(|line| {
        let (before, _) = line.split_once(" commits scanned")?;
        before.split_whitespace().last()?.parse().ok()
    })
}

/// Exit code 0 alone is not proof of a clean history: gitleaks also exits 0 with "no leaks
/// found" when the `git log` it runs fails or writes to stderr.
fn clean_scan(text: String) -> Result<String, String> {
    let logged_error = text
        .lines()
        .any(|line| line.split_whitespace().any(|word| word == "ERR"));
    if logged_error {
        return Err(format!(
            "gitleaks reported an error, so the history may not have been scanned:\n{text}"
        ));
    }
    if commits_scanned(&text).unwrap_or(0) == 0 {
        return Err(format!("gitleaks scanned no commit:\n{text}"));
    }
    Ok(text)
}

/// Judge the scan of the history: it passes only on exit code 0 with at least one commit
/// scanned and no error logged.
fn judge_scan(result: std::io::Result<Output>) -> Result<String, String> {
    match result {
        Err(e) if e.kind() == ErrorKind::NotFound => Err(format!("{MISSING} ({e})")),
        Err(e) => Err(format!("gitleaks: {e}")),
        Ok(out) if out.exit.success() => clean_scan(out.text),
        Ok(out) if out.exit == Exit::TimedOut => Err(format!("gitleaks timed out:\n{}", out.text)),
        Ok(out) => Err(format!(
            "gitleaks found a secret or failed (values are redacted):\n{}",
            out.text
        )),
    }
}

/// Pass only if both checks passed; the log keeps the version and both parts.
fn combine(
    version: &str,
    canary: Result<String, String>,
    scan: Result<String, String>,
) -> (GateStatus, String) {
    let status = if canary.is_ok() && scan.is_ok() {
        GateStatus::Pass
    } else {
        GateStatus::Fail
    };
    let canary = canary.unwrap_or_else(|e| e);
    let scan = scan.unwrap_or_else(|e| e);
    let log = format!(
        "gitleaks version:\n{}\n\ncanary:\n{}\n\nhistory scan:\n{}\n",
        version.trim_end(),
        canary.trim_end(),
        scan.trim_end()
    );
    (status, log)
}

/// A `.gitleaksignore` file would hide findings from the history scan (ADR 0049 rejects it).
fn no_ignore_file(root: &Path) -> Result<(), String> {
    if root.join(".gitleaksignore").exists() {
        return Err("a `.gitleaksignore` file is in the repository root and hides findings from this scan: remove it (a confirmed false positive goes into `.gitleaks.toml`, after asking the maintainer)".to_string());
    }
    Ok(())
}

/// Scan a temporary folder that holds only the canary.
fn scan_canary(config: &Path, timeout: Duration) -> std::io::Result<Output> {
    let dir = tempfile::tempdir()?;
    std::fs::write(
        dir.path().join("canary.txt"),
        format!("token = \"{}\"\n", canary()),
    )?;
    let cmd = Cmd::new("gitleaks")
        .arg("dir")
        .args(COMMON)
        .arg("-c")
        .arg(config.to_string_lossy())
        .arg(dir.path().to_string_lossy())
        .timeout(timeout);
    exec::run(&cmd)
}

/// The scan of the history of every local ref. `--verbose` lists each finding (file, commit,
/// line) in the log, with its value redacted; a `gitleaks:allow` comment does not hide one.
fn history_scan(root: &Path, config: &Path, timeout: Duration) -> Cmd {
    Cmd::new("gitleaks")
        .args([
            "git",
            "--log-opts=--all",
            "--verbose",
            "--ignore-gitleaks-allow",
        ])
        .args(COMMON)
        .arg("-c")
        .arg(config.to_string_lossy())
        .arg(".")
        .cwd(root)
        .timeout(timeout)
}

/// Run the canary check and the history scan, so the log shows both. The string is the gate log.
pub fn run_gate(root: &Path, timeout: Duration) -> (GateStatus, String) {
    let config = root.join(".gitleaks.toml");
    let version = match exec::run(&Cmd::new("gitleaks").arg("version").timeout(timeout)) {
        Ok(out) => out.text,
        Err(e) => format!("unknown ({e})"),
    };
    let canary = judge_canary(scan_canary(&config, timeout));
    let scan = no_ignore_file(root)
        .and_then(|()| judge_scan(exec::run(&history_scan(root, &config, timeout))));
    combine(&version, canary, scan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(exit: Exit, text: &str) -> std::io::Result<Output> {
        Ok(Output {
            exit,
            text: text.into(),
        })
    }

    fn not_found() -> std::io::Result<Output> {
        Err(std::io::Error::from(ErrorKind::NotFound))
    }

    #[test]
    fn a_missing_gitleaks_names_both_install_commands() {
        for err in [
            judge_canary(not_found()).unwrap_err(),
            judge_scan(not_found()).unwrap_err(),
        ] {
            assert!(err.contains("not installed"), "{err}");
            assert!(err.contains("winget install Gitleaks.Gitleaks"), "{err}");
            assert!(err.contains("brew install gitleaks"), "{err}");
        }
    }

    #[test]
    fn the_canary_must_be_found() {
        let found = output(Exit::Code(1), "WRN leaks found: 1\n");
        assert_eq!(judge_canary(found), Ok("found".to_string()));

        let clean = judge_canary(output(Exit::Code(0), "INF no leaks found\n")).unwrap_err();
        assert!(clean.contains("did not find the canary"), "{clean}");
        assert!(clean.contains(".gitleaks.toml"), "{clean}");
    }

    #[test]
    fn a_canary_run_that_fails_without_a_finding_is_an_error() {
        for exit in [
            Exit::Code(1),
            Exit::Code(126),
            Exit::Abnormal(None),
            Exit::TimedOut,
        ] {
            let err = judge_canary(output(exit, "FTL could not read the config\n")).unwrap_err();
            assert!(err.contains("could not read the config"), "{err}");
            assert!(!err.contains("not installed"), "{err}");
        }
    }

    #[test]
    fn a_history_scan_passes_only_on_exit_zero_and_shows_its_output() {
        let clean = "INF 12 commits scanned.\nINF no leaks found\n";
        assert_eq!(
            judge_scan(output(Exit::Code(0), clean)),
            Ok(clean.to_string())
        );
        for exit in [Exit::Code(1), Exit::Abnormal(None), Exit::TimedOut] {
            let err = judge_scan(output(exit, "WRN leaks found: 2\n")).unwrap_err();
            assert!(err.contains("leaks found: 2"), "{err}");
        }
    }

    #[test]
    fn an_exit_zero_scan_that_logged_an_error_or_scanned_no_commit_fails() {
        // gitleaks exits 0 with "no leaks found" when its `git log` fails or writes to stderr.
        let logged_error =
            "ERR error=\"stderr is not empty\"\nINF 5 commits scanned.\nINF no leaks found\n";
        let err = judge_scan(output(Exit::Code(0), logged_error)).unwrap_err();
        assert!(err.contains("reported an error"), "{err}");
        assert!(err.contains("stderr is not empty"), "{err}");

        for text in [
            "INF 0 commits scanned.\nINF no leaks found\n",
            "INF no leaks found\n",
            "",
        ] {
            let err = judge_scan(output(Exit::Code(0), text)).unwrap_err();
            assert!(err.contains("scanned no commit"), "{err}");
        }
    }

    #[test]
    fn a_gitleaksignore_file_in_the_repository_fails_the_scan() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(no_ignore_file(root.path()), Ok(()));
        std::fs::write(root.path().join(".gitleaksignore"), "").unwrap();
        let err = no_ignore_file(root.path()).unwrap_err();
        assert!(err.contains(".gitleaksignore"), "{err}");
        assert!(err.contains(".gitleaks.toml"), "{err}");
    }

    #[test]
    fn the_gate_passes_only_when_both_checks_pass_and_logs_all_three_parts() {
        for canary_ok in [true, false] {
            for scan_ok in [true, false] {
                let canary = if canary_ok {
                    Ok("found".to_string())
                } else {
                    Err("canary broke".to_string())
                };
                let scan = if scan_ok {
                    Ok("scan fine".to_string())
                } else {
                    Err("scan broke".to_string())
                };
                let (status, log) = combine("8.30.1\n", canary, scan);
                let want = if canary_ok && scan_ok {
                    GateStatus::Pass
                } else {
                    GateStatus::Fail
                };
                assert_eq!(status, want, "{log}");
                let canary_text = if canary_ok { "found" } else { "canary broke" };
                let scan_text = if scan_ok { "scan fine" } else { "scan broke" };
                assert_eq!(
                    log,
                    format!(
                        "gitleaks version:\n8.30.1\n\ncanary:\n{canary_text}\n\nhistory scan:\n{scan_text}\n"
                    )
                );
            }
        }
    }

    #[test]
    fn the_history_scan_covers_every_ref_redacts_values_and_lists_its_findings() {
        let cmd = history_scan(
            Path::new("repo"),
            Path::new("repo/.gitleaks.toml"),
            Duration::from_secs(1),
        );
        let line = cmd.display();
        for flag in [
            "git",
            "--log-opts=--all",
            "--redact",
            "--verbose",
            "--ignore-gitleaks-allow",
            "-c",
        ] {
            assert!(line.contains(flag), "{flag} is missing: {line}");
        }
    }

    #[test]
    fn the_canary_has_the_shape_of_a_github_token() {
        let c = canary();
        assert!(c.starts_with("ghp_"), "{c}");
        assert_eq!(c.len(), 40);
        assert!(c[4..].chars().all(|ch| ch.is_ascii_alphanumeric()), "{c}");
    }
}
