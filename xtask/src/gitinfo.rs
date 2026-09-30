//! Thin wrappers over git, plus the pure `git status --porcelain` parser.

use crate::exec::{self, Cmd, Exit};
use std::path::Path;
use std::time::Duration;

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let cmd = Cmd::new("git")
        .args(args.iter().copied())
        .cwd(root)
        .timeout(Duration::from_secs(120));
    let out = exec::run(&cmd).map_err(|e| format!("git: {e}"))?;
    if !out.exit.success() {
        return Err(format!(
            "git {} failed: {}",
            args.join(" "),
            out.text.trim()
        ));
    }
    Ok(out.text)
}

fn last_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or_default()
        .to_string()
}

pub fn head(root: &Path) -> Result<String, String> {
    Ok(last_line(&git(root, &["rev-parse", "HEAD"])?))
}

/// True when anything outside `docs/qa/results/` is modified or untracked.
pub fn porcelain_is_dirty(out: &str) -> bool {
    out.lines()
        .map(|l| l.trim_end_matches('\r'))
        // porcelain v1 entries are "XY path"; merged-in warnings are not.
        .filter(|l| l.len() > 3 && l.as_bytes()[2] == b' ')
        .any(|l| {
            // A rename touches both sides: moving a tracked file INTO results/ still
            // deletes the source, so both paths must be inside results/.
            l[3..]
                .split(" -> ")
                .any(|p| !p.trim_matches('"').starts_with("docs/qa/results/"))
        })
}

pub fn dirty(root: &Path) -> Result<bool, String> {
    Ok(porcelain_is_dirty(&git(root, &["status", "--porcelain"])?))
}

pub fn changed_files(root: &Path, from: &str, to: &str) -> Result<Vec<String>, String> {
    Ok(
        git(root, &["diff", "--name-only", &format!("{from}..{to}")])?
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && !l.starts_with("warning:"))
            .collect(),
    )
}

/// The nearest tag reachable from the parent of `commit` (either series).
pub fn describe_prev_tag(root: &Path, commit: &str) -> Result<String, String> {
    Ok(last_line(&git(
        root,
        &["describe", "--tags", "--abbrev=0", &format!("{commit}^")],
    )?))
}

pub fn is_ancestor(root: &Path, a: &str, b: &str) -> Result<bool, String> {
    let cmd = Cmd::new("git")
        .args(["merge-base", "--is-ancestor", a, b])
        .cwd(root)
        .timeout(Duration::from_secs(120));
    match exec::run(&cmd).map_err(|e| format!("git: {e}"))?.exit {
        Exit::Code(0) => Ok(true),
        Exit::Code(1) => Ok(false),
        other => Err(format!("git merge-base --is-ancestor {a} {b}: {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::porcelain_is_dirty;

    #[test]
    fn porcelain_ignores_warnings_and_results_dir() {
        assert!(!porcelain_is_dirty(""));
        assert!(!porcelain_is_dirty(
            " M docs/qa/results/v0.4.16-windows.json\n?? docs/qa/results/\n"
        ));
        assert!(!porcelain_is_dirty(
            "warning: in the working copy of 'a.rs', LF will be replaced by CRLF the next time Git touches it\r\n"
        ));
        assert!(porcelain_is_dirty(" M xtask/src/run.rs\n"));
        assert!(porcelain_is_dirty(
            "R  old.rs -> \"new \\346\\227\\245.rs\"\n"
        ));
        // The source of this rename is a tracked file outside results/.
        assert!(porcelain_is_dirty("R  docs/a.md -> docs/qa/results/a.md\n"));
        assert!(!porcelain_is_dirty(
            "R  docs/qa/results/a.json -> docs/qa/results/b.json\n"
        ));
    }
}
