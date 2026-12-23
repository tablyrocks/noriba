# Secret Scan Allow List and `secrets` QA Gate Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add `.gitleaks.toml` with the two confirmed false positives, and a `secrets` gate in `cargo xtask qa run` that scans the history of every local ref with gitleaks after checking that the scanner still finds a made-up token.

**Architecture:** A new module `xtask/src/secrets_gate.rs`, shaped like `licenses_gate.rs`: pure judgement functions over `std::io::Result<exec::Output>` (unit tested with hand-made results) and one `run_gate` that starts `gitleaks` three times (version, canary folder, history). `run.rs` gets a thirteenth gate, `secrets`, right after `licenses`. No product crate changes.

**Tech Stack:** Rust 1.98.1, xtask only (`tempfile` 3, already a dependency), gitleaks (not pinned; 8.30.1 on the development PC).

**Spec:** [`docs/superpowers/specs/2026-12-23-noriba-issue364-secret-scan-gate-design.md`](../specs/2026-12-23-noriba-issue364-secret-scan-gate-design.md)

**Security Review:** Not Required (spec §4). Two points every task keeps:
1. gitleaks always runs with `--redact`; no log holds a found value.
2. The canary token is never written whole in any committed file (source, test, plan, ADR): it is joined at run time from two constants.

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon. `secrets_gate.rs` has no per-OS branch.
- Single-line English commit messages ending in `(#364)`; English comments; keep every existing comment and docstring.
- Source file size limit: ~1,000 lines (#77). `run.rs` grows by about 15 lines.
- `cargo check-win` and `cargo check-mac` pass with zero warnings; `cargo fmt --all --check` passes.
- Stage with explicit paths (`git add <path>`), and read `git status --short` before each commit.
- Do not run anything from `target/` directly; use `cargo xtask ...` and `cargo test ...`.
- The scan must stay green on this repository: after every task, `gitleaks git --log-opts=--all --redact --no-banner --no-color -c .gitleaks.toml .` reports `no leaks found`. If a file written by this plan is found, reword that file; do not add an allow-list entry.
- Provisional version for QA items: `v0.15.0` (the same as the other unreleased items).

## Review Focus
- The judgement table of spec §5.2, row by row, against `judge_canary` / `judge_scan` / `combine`.
- `xtask/src/run.rs` tests that count or order gates (`unselected_gates_are_recorded_as_skipped`, `the_licenses_gate_is_selectable_and_follows_lint`) and any test under `xtask/tests/` that lists gates (search for `"licenses"` and `GATES` across `xtask/`).
- `qa merge` / `qa status` reading records made before this gate existed (`docs/qa/results/v0.14.0-*.json` has no `secrets` key).
- No committed file holds the whole canary token.

---

## Phase 1: Allow list

### Task 1: `.gitleaks.toml`

**Files:**
- Create: `.gitleaks.toml`

**Interfaces:**
- Produces: the config file the gate passes with `-c` (Task 2, Task 3).

- [ ] **Step 1: See the failure first**

Run: `gitleaks git --log-opts=--all --redact --no-banner --no-color .`
Expected: `leaks found:` with a count above 0 (the local refs hold part of the 8 known false positives), exit code 1.

- [ ] **Step 2: Write the file**

```toml
# Secret scan settings for `cargo xtask qa run` (the `secrets` gate, #364, ADR 0049).
# Ask the maintainer before adding an entry: an entry lets that text through everywhere.

[extend]
useDefault = true

[[allowlists]]
description = "Not secrets: a cipher name in prose, and the id of the project board"
regexTarget = "secret"
regexes = [
  '''^ChaCha20-Poly1305$''',
  '''^PVT_kwDOA2cJY84BniYK$''',
]
```

- [ ] **Step 3: Verify**

Run: `gitleaks git --log-opts=--all --redact --no-banner --no-color -c .gitleaks.toml .`
Expected: `no leaks found`, exit code 0.

- [ ] **Step 4: Commit, push and create the draft PR**

```bash
git add .gitleaks.toml
git status --short
git commit -m "chore: add the gitleaks allow list for the two confirmed false positives (#364)"
git push -u origin feature/issue-364-secret-scan-gate
gh pr create --draft --title "Tooling: secret scan allow list and a secrets QA gate (#364)" --body-file <file>
```

PR body starts with `Closes #364.`, then links the spec and this plan, and says that the two human checks listed in the Issue (the video attached to #2, the author e-mail addresses) are outside this PR.

---

## Phase 2: The gate

### Task 2: Judgement functions in `secrets_gate.rs`

**Files:**
- Create: `xtask/src/secrets_gate.rs`
- Modify: `xtask/src/lib.rs` (add `pub mod secrets_gate;` after `pub mod screenshot;`)

**Interfaces:**
- Consumes: `crate::exec::{Exit, Output}`, `crate::link::GateStatus`.
- Produces (for Task 3):
  - `const MISSING: &str`
  - `fn canary() -> String`
  - `fn judge_canary(result: std::io::Result<Output>) -> Result<String, String>`
  - `fn judge_scan(result: std::io::Result<Output>) -> Result<String, String>`
  - `fn combine(version: &str, canary: Result<String, String>, scan: Result<String, String>) -> (GateStatus, String)`

- [ ] **Step 1: Write the failing tests**

Create `xtask/src/secrets_gate.rs` with the module doc, the imports, the signatures with `todo!()` bodies, and this test module:

```rust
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
        for exit in [Exit::Code(1), Exit::Code(126), Exit::Abnormal(None), Exit::TimedOut] {
            let err = judge_canary(output(exit, "FTL could not read the config\n")).unwrap_err();
            assert!(err.contains("could not read the config"), "{err}");
            assert!(!err.contains("not installed"), "{err}");
        }
    }

    #[test]
    fn a_history_scan_passes_only_on_exit_zero_and_shows_its_output() {
        assert_eq!(
            judge_scan(output(Exit::Code(0), "INF no leaks found\n")),
            Ok("INF no leaks found\n".to_string())
        );
        for exit in [Exit::Code(1), Exit::Abnormal(None), Exit::TimedOut] {
            let err = judge_scan(output(exit, "WRN leaks found: 2\n")).unwrap_err();
            assert!(err.contains("leaks found: 2"), "{err}");
        }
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
    fn the_canary_has_the_shape_of_a_github_token() {
        let c = canary();
        assert!(c.starts_with("ghp_"), "{c}");
        assert_eq!(c.len(), 40);
        assert!(c[4..].chars().all(|ch| ch.is_ascii_alphanumeric()), "{c}");
    }
}
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p xtask --lib secrets_gate`
Expected: 6 tests, all FAIL (panic `not yet implemented`).

- [ ] **Step 3: Implement**

```rust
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
const CANARY_BODY: &str = "<36 ASCII letters and digits; see the note below>";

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

/// Judge the scan of the history: only exit code 0 passes.
fn judge_scan(result: std::io::Result<Output>) -> Result<String, String> {
    match result {
        Err(e) if e.kind() == ErrorKind::NotFound => Err(format!("{MISSING} ({e})")),
        Err(e) => Err(format!("gitleaks: {e}")),
        Ok(out) if out.exit.success() => Ok(out.text),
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
```

Note on `CANARY_BODY`: write 36 ASCII letters and digits of your own, mixed case, with no dictionary word and no repeated run (gitleaks drops low-entropy values). Do not copy a token from anywhere. Check it in Step 4 of Task 3, where the real scanner must find it.

`Path`, `Duration`, `exec` and `Cmd` are used by `run_gate` in Task 3; until then, import only what this task uses so that clippy stays clean.

- [ ] **Step 4: Run the tests and the checks**

Run: `cargo test -p xtask --lib secrets_gate`
Expected: 6 passed.
Run: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`
Expected: clean. (`judge_*`, `combine` and `canary` are unused outside tests until Task 3: if clippy reports dead code, do Task 3 Step 3 before committing and commit Tasks 2 and 3 together. Never add `#[allow(dead_code)]`.)

- [ ] **Step 5: Commit, push and comment on the PR**

```bash
git add xtask/src/secrets_gate.rs xtask/src/lib.rs
git status --short
git commit -m "feat(xtask): add the judgement of the secrets gate (#364)"
git push origin feature/issue-364-secret-scan-gate
gh pr comment <PR> --body "Task 2: judgement functions and 6 unit tests. <review verdict>"
```

### Task 3: `run_gate` and the thirteenth gate

**Files:**
- Modify: `xtask/src/secrets_gate.rs` (add `run_gate`)
- Modify: `xtask/src/run.rs` (`GATES`, the gate call, the step comments, one test)

**Interfaces:**
- Consumes: Task 1's `.gitleaks.toml`, Task 2's functions.
- Produces: `pub fn run_gate(root: &Path, timeout: Duration) -> (GateStatus, String)`; the gate name `secrets`.

- [ ] **Step 1: Write the failing test in `run.rs`**

Next to `the_licenses_gate_is_selectable_and_follows_lint`:

```rust
#[test]
fn the_secrets_gate_is_selectable_and_follows_licenses() {
    let licenses = GATES.iter().position(|g| *g == "licenses").unwrap();
    assert_eq!(GATES.get(licenses + 1), Some(&"secrets"));
    let o = parse_run_options(&args(&["--gates", "secrets"])).unwrap();
    assert_eq!(o.gates, Some(BTreeSet::from(["secrets".to_string()])));
}
```

- [ ] **Step 2: Run it to verify it fails**

Run: `cargo test -p xtask --lib the_secrets_gate_is_selectable`
Expected: FAIL (`left: Some("fmt")`).

- [ ] **Step 3: Implement**

In `xtask/src/run.rs`: change `pub const GATES: [&str; 12]` to `[&str; 13]` and insert `"secrets",` after `"licenses",`. After the `licenses` block add:

```rust
    // 3. secrets: the history scan and its canary
    if cx.want("secrets") {
        let (status, log) = crate::secrets_gate::run_gate(root, opts.timeout_build);
        cx.log("secrets", &log);
        gates.insert("secrets".into(), status);
    }
```

Renumber the step comments that follow (`3-5. fmt / clippy / cross-target type check` becomes `4-6.`, and so on to the end of the function), changing only the numbers.

In `xtask/src/secrets_gate.rs` add:

```rust
/// Run the canary check and the history scan, so the log shows both. The string is the gate log.
pub fn run_gate(root: &Path, timeout: Duration) -> (GateStatus, String) {
    let config = root.join(".gitleaks.toml");
    let version = match exec::run(&Cmd::new("gitleaks").arg("version").timeout(timeout)) {
        Ok(out) => out.text,
        Err(e) => format!("unknown ({e})"),
    };
    let canary = judge_canary(scan_canary(&config, timeout));
    let scan = Cmd::new("gitleaks")
        .args(["git", "--log-opts=--all"])
        .args(COMMON)
        .arg("-c")
        .arg(config.to_string_lossy())
        .arg(".")
        .cwd(root)
        .timeout(timeout);
    combine(&version, canary, judge_scan(exec::run(&scan)))
}

/// Flags of every scan: found values are never printed.
const COMMON: [&str; 3] = ["--redact", "--no-banner", "--no-color"];

/// Scan a temporary folder that holds only the canary.
fn scan_canary(config: &Path, timeout: Duration) -> std::io::Result<Output> {
    let dir = tempfile::tempdir()?;
    std::fs::write(dir.path().join("canary.txt"), format!("token = \"{}\"\n", canary()))?;
    let cmd = Cmd::new("gitleaks")
        .arg("dir")
        .args(COMMON)
        .arg("-c")
        .arg(config.to_string_lossy())
        .arg(dir.path().to_string_lossy())
        .timeout(timeout);
    exec::run(&cmd)
}
```

Read `Cmd::arg` / `Cmd::args` in `xtask/src/exec.rs` first and adapt the calls to their real parameter types.

- [ ] **Step 4: Run the tests and the gate itself**

Run: `cargo test -p xtask --lib`
Expected: all pass, including `unselected_gates_are_recorded_as_skipped` (it uses `GATES.len()`).
Run: `cargo xtask qa run --gates lint,secrets`
Expected: the report shows `secrets | pass`; `target/qa/<run>/logs/secrets.log` has the three parts, with `canary:\nfound` and `no leaks found`.

Then three negative checks, each undone before the next (use `git diff --stat` to see that the tree is clean again; nothing here is committed):

1. Remove the `[extend]` table from `.gitleaks.toml`. Run the same command. Expected: `secrets | fail`, the log says `did not find the canary`. Restore the file.
2. Remove the two `regexes` lines. Expected: `secrets | fail`, the log shows `leaks found:` with `REDACTED` values and no secret text. Restore the file.
3. Run with gitleaks hidden from `PATH` (in a shell where `PATH` has only the cargo and git folders). Expected: `secrets | fail`, the log names both install commands.

Run: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`
Expected: clean.

- [ ] **Step 5: Check old records**

Run: `cargo xtask qa status v0.14.0`
Expected: the same output as the same command gives on `main` (record that output before Task 3 Step 3, on this branch, since `run.rs` is still unchanged then). A record made before this gate existed has no `secrets` key; that must not be an error (`xtask/src/results.rs`, the loop over `r.gates`).

- [ ] **Step 6: Commit, push and comment on the PR**

```bash
git add xtask/src/secrets_gate.rs xtask/src/run.rs
git status --short
git commit -m "feat(xtask): run the secrets gate after licenses in qa run (#364)"
git push origin feature/issue-364-secret-scan-gate
gh pr comment <PR> --body "Task 3: run_gate, 13 gates, the gate run and the three negative checks. <review verdict>"
```

---

## Phase 3: QA manifest and documents

### Task 4: QA manifest

**Files:**
- Modify: `docs/qa/qa-tooling.toml` (append after `QAT-017`)

- [ ] **Step 1: Add two items**

```toml
[[item]]
id = "QAT-018"
title = "The secrets gate judgement passes only when the canary token is found and the history scan exits 0, logs the gitleaks version and both parts, and a missing gitleaks is an error that names both install commands (#364)"
introduced = "v0.15.0"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "xtask[lib]::secrets_gate::tests::a_missing_gitleaks_names_both_install_commands",
  "xtask[lib]::secrets_gate::tests::the_canary_must_be_found",
  "xtask[lib]::secrets_gate::tests::a_canary_run_that_fails_without_a_finding_is_an_error",
  "xtask[lib]::secrets_gate::tests::a_history_scan_passes_only_on_exit_zero_and_shows_its_output",
  "xtask[lib]::secrets_gate::tests::the_gate_passes_only_when_both_checks_pass_and_logs_all_three_parts",
  "xtask[lib]::secrets_gate::tests::the_canary_has_the_shape_of_a_github_token",
]

[[item]]
id = "QAT-019"
title = "The secrets gate is green on the host: gitleaks finds the canary token with .gitleaks.toml and finds nothing in the history of the local refs (#364)"
introduced = "v0.15.0"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "gate:secrets",
]
```

- [ ] **Step 2: Lint**

Run: `cargo xtask qa lint`
Expected: exit 0. If `gate:secrets` is rejected, find where `gate:licenses` is accepted (`xtask/src/testref.rs`) and make the same change for `secrets`, with a test beside the existing one.

- [ ] **Step 3: Commit, push and comment on the PR**

```bash
git add docs/qa/qa-tooling.toml
git status --short
git commit -m "test(qa): register the secrets gate items (#364)"
git push origin feature/issue-364-secret-scan-gate
```

### Task 5: Rules, README and ADR 0049

**Files:**
- Modify: `.agents/rules/process.md` (Gate 1, the line that says "12 gates")
- Modify: `.agents/rules/cross-platform.md` (after the "License tools" entry)
- Modify: `README.md`, `README.ja.md` (the tools needed for the full QA)
- Create: `docs/adr/0049-secret-scan-gate-and-allow-list.md`
- Modify: `docs/adr/README.md` (index row)

- [ ] **Step 1: `process.md`**

Change "The full run has 12 gates" to 13, and add after the `licenses` sentence: `` `secrets` (after `licenses`) scans the history of every local ref with gitleaks and `.gitleaks.toml`, after checking that the scanner finds a made-up token; it needs gitleaks ([`cross-platform.md`](cross-platform.md)) and fails without it. Ask the maintainer before adding an entry to `.gitleaks.toml`. ``

- [ ] **Step 2: `cross-platform.md`**

Add an entry in the same form as "License tools":

```markdown
- **Secret scanner (Gate 1 only, #364, ADR 0049)**:
  - Windows: `winget install Gitleaks.Gitleaks`. macOS: `brew install gitleaks`.
  - The version is not pinned; the gate log records it. A normal build and the tests never need it.
```

- [ ] **Step 3: READMEs**

In `README.md`, change "Running the full QA also needs two tools for the license gate:" so that it also names gitleaks for the secrets gate, with the two install commands. Make the same change in Japanese in `README.ja.md`.

- [ ] **Step 4: ADR 0049**

English, 30-60 lines, the header form of ADR 0048, sections Context / Decision / Alternatives considered / Consequences / References. Content from the spec:
- Context: the repository becomes public with its history; the scans of 2026-12-18 and 2026-12-23 on a mirror found no real secret (8 false positives, two strings); a config without `[extend] useDefault = true` has no rules and passes silently.
- Decision: `.gitleaks.toml` with two exact-match entries on the secret value, ask before adding; the `secrets` gate after `licenses` (every local ref, canary first, always `--redact`); a missing gitleaks fails the gate; GitHub Secret Protection is enabled right after publication (#361 item 8).
- Alternatives considered: `.gitleaksignore` fingerprints; skipping without the tool; a pre-push hook; the QA gate alone; scanning only `HEAD`; scanning the working tree.
- Write choices as "the maintainer chose ... on 2026-12-23", with the reasons that were put to the maintainer.
- Known limits: PR refs exist only on GitHub and are not in the gate's scope; the gate runs after a push; gitleaks rules differ by version; whether repository-level push protection is free for a public repository was not confirmed in the GitHub documentation on 2026-12-23.
- References: Issue #364, Issue #361, the spec, ADR 0047.

Do not write the canary token in the ADR. Add the index row to `docs/adr/README.md` after 0048.

- [ ] **Step 5: Verify**

Run: `gitleaks git --log-opts=--all --redact --no-banner --no-color -c .gitleaks.toml .` after staging nothing yet, then `gitleaks dir --redact --no-banner --no-color -c .gitleaks.toml docs .agents README.md README.ja.md`
Expected: `no leaks found` both times (the new text itself must not trip the scanner).

- [ ] **Step 6: Commit, push and comment on the PR**

```bash
git add .agents/rules/process.md .agents/rules/cross-platform.md README.md README.ja.md docs/adr/0049-secret-scan-gate-and-allow-list.md docs/adr/README.md
git status --short
git commit -m "docs: describe the secrets gate and add ADR 0049 (#364)"
git push origin feature/issue-364-secret-scan-gate
```

---

## Final verification (before the whole-branch review)

- [ ] `cargo fmt --all --check`
- [ ] `cargo check-win` and `cargo check-mac`
- [ ] `cargo test -p xtask`
- [ ] `cargo xtask qa lint`
- [ ] `cargo xtask qa run --gates lint,licenses,secrets` (three gates pass)
- [ ] `git grep -n "ghp_" -- . ':!docs/superpowers'` shows only `CANARY_PREFIX` and the test's `starts_with`, never a whole token
- [ ] Whole-branch review against the Review Focus above; findings are posted to the PR

Not in this plan: the macOS run of the gate (it happens in Gate 1 of the next release, on the Mac, after `brew install gitleaks`), `noriba-doc-sync`, and enabling Secret Protection on GitHub (#361 item 8, after publication).
