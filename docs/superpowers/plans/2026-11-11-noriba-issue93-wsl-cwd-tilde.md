# WSL Terminal CWD Tilde Abbreviation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Enable WSL terminal rows in the sidebar to abbreviate Linux home directories (`/home/<user>`) to `~` by notifying noriba of `$HOME` via shell integration (`OSC 133 ; P ; home=...`).

**Architecture:** The bash and zsh shell integration hooks emit `OSC 133 ; P ; home=<encoded-path>` once on startup. `noriba-terminal` parses property `P` and records `Terminal.home`. `noriba-gui` mirrors `Session.observed_home()` into `TerminalSpec.home` during `sync_terminal_cwds`, and the sidebar layout (`current_rows`) passes the per-terminal home into separator-agnostic `display_cwd_path`.

**Tech Stack:** Rust (1.98.1), `noriba-terminal` (VT parser / OSC handling), `noriba-gui` (AppState, widget_tree, cwd_sync), POSIX shell (bash, zsh).

**Spec:** [`docs/superpowers/specs/2026-11-11-noriba-issue93-wsl-cwd-tilde-design.md`](file:///C:/Users/yoichiro/projects/noriba/docs/superpowers/specs/2026-11-11-noriba-issue93-wsl-cwd-tilde-design.md)

**Security Review:** Required (Areas: `terminal-stream`, `shell-integration`)

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.

---

## Phase 1: Pure Logic & Separator Normalization

### Task 1: Separator-Agnostic Prefix Matching in `display_cwd_path`

**Files:**
- Modify: `crates/noriba-gui/src/cwd_sync.rs`

**Interfaces:**
- Produces: `pub fn display_cwd_path(path: &Path, home: Option<&Path>) -> String` (enhanced with slash-agnostic comparison)

- [x] **Step 1: Write failing unit tests for mixed separators and WSL paths**
  Add unit tests to `crates/noriba-gui/src/cwd_sync.rs::tests`:
  - `display_cwd_path(Path::new("C:/Users/y/projects/noriba"), Some(Path::new(r"C:\Users\y"))) == r"~\projects\noriba"` or `"~/projects/noriba"`
  - `display_cwd_path(Path::new("/home/y/projects/noriba"), Some(Path::new("/home/y"))) == "~/projects/noriba"`
- [x] **Step 2: Run test to verify failure**
  Command: `cargo test -p noriba-gui --lib cwd_sync::tests::display_cwd_path`
- [x] **Step 3: Implement minimal code**
  In `crates/noriba-gui/src/cwd_sync.rs`:
  Update `display_cwd_path` to compare `head` and `home` characters with slash equivalence (`/` matches `\` and vice versa) and case insensitivity on Windows.
- [x] **Step 4: Verify test passes & verify checks**
  Command: `cargo test -p noriba-gui --lib cwd_sync::tests`
  Command: `cargo check-win`
  Command: `cargo check-mac`
- [x] **Step 5: Commit and create Draft PR**
  Commit: `fix(gui): support mixed separators in display_cwd_path (#93)`
  Push branch: `git push -u origin feature/issue-93-wsl-cwd-tilde`
  Create draft PR: `gh pr create --draft --title "UI: abbreviate WSL terminals' cwd with ~ (#93)" --body "Closes #93."`

---

## Phase 2: Terminal Stream & OSC 133 Property Parsing

### Task 2: `Terminal` Home Storage and `OSC 133 ; P` Property Handler

**Files:**
- Modify: `crates/noriba-terminal/src/terminal/mod.rs`
- Modify: `crates/noriba-terminal/src/terminal/vt/osc.rs`
- Test: `crates/noriba-terminal/src/terminal/vt/osc_tests.rs` (or inline tests in `osc.rs`)

**Interfaces:**
- Produces: `Terminal::home(&self) -> Option<&str>`
- Consumes: `OSC 133 ; P ; home=<path>` byte stream

- [x] **Step 1: Write failing unit test for OSC 133 P property parsing**
  Add tests for:
  - `b"\x1b]133;P;home=/home/yoichiro\x1b\\"` -> `terminal.home() == Some("/home/yoichiro")`
  - Percent-encoded payload: `b"\x1b]133;P;home=/home/%E3%83%86%E3%82%B9%E3%83%88\x1b\\"` -> `terminal.home() == Some("/home/テスト")`
  - Rejection: paths exceeding 1,024 bytes or containing ASCII control characters are ignored.
- [x] **Step 2: Run test to verify failure**
  Command: `cargo test -p noriba-terminal --lib osc`
- [x] **Step 3: Implement minimal code**
  - Add `pub(crate) home: Option<String>` to `Terminal` struct.
  - Add `pub fn home(&self) -> Option<&str>` to `Terminal`.
  - In `handle_osc_133` (`crates/noriba-terminal/src/terminal/vt/osc.rs`), handle `b"P"`:
    Check `home=` prefix, validate length <= 1,024 and no control chars, percent-decode and assign to `self.home`.
- [x] **Step 4: Verify tests pass & verify checks**
  Command: `cargo test -p noriba-terminal`
  Command: `cargo check-win`
  Command: `cargo check-mac`
- [x] **Step 5: Commit, push, and comment on PR**
  Commit: `feat(terminal): parse OSC 133 P home property and store on Terminal (#93)`
  Push: `git push origin feature/issue-93-wsl-cwd-tilde`
  Comment: `gh pr comment --body "Task 2 complete: OSC 133 P property parsing and Terminal.home implemented and verified."`

---

## Phase 3: Shell Integration Hooks

### Task 3: Emit `$HOME` via OSC 133 P in `bash` and `zsh` Integration Scripts

**Files:**
- Modify: `crates/noriba-gui/src/shell_integration/bash-rcfile.sh`
- Modify: `crates/noriba-gui/src/shell_integration/noriba-integration.zsh`
- Modify: `crates/noriba-gui/src/shell_integration/mod.rs` (tests)

**Interfaces:**
- Produces: `printf '\e]133;P;home=%s\e\\'` on initial precmd invocation

- [x] **Step 1: Write failing test checking hook templates emit OSC 133 P**
  In `crates/noriba-gui/src/shell_integration/mod.rs::tests`:
  Verify `bash-rcfile.sh` and `noriba-integration.zsh` contain `133;P;home=`.
- [x] **Step 2: Run test to verify failure**
  Command: `cargo test -p noriba-gui --lib shell_integration::tests`
- [x] **Step 3: Implement minimal code**
  - In `bash-rcfile.sh`, add one-shot emission in `_noriba_bash_precmd`:
    ```bash
    if [ -z "$_noriba_saw_home" ]; then
        _noriba_saw_home=1
        _noriba_urlencode "$HOME"
        printf '\e]133;P;home=%s\e\\' "$_noriba_url"
    fi
    ```
  - In `noriba-integration.zsh`, add one-shot emission in `_noriba_precmd`:
    ```zsh
    if [[ -z "$_noriba_saw_home" ]]; then
        _noriba_saw_home=1
        local REPLY
        _noriba_urlencode "$HOME"
        printf '\e]133;P;home=%s\e\\' "$REPLY"
    fi
    ```
- [x] **Step 4: Verify tests pass & verify checks**
  Command: `cargo test -p noriba-gui --lib shell_integration`
  Command: `cargo check-win`
  Command: `cargo check-mac`
- [x] **Step 5: Commit, push, and comment on PR**
  Commit: `feat(shell-integration): emit OSC 133 P home property on startup (#93)`
  Push: `git push origin feature/issue-93-wsl-cwd-tilde`
  Comment: `gh pr comment --body "Task 3 complete: bash and zsh shell integration hooks updated to emit OSC 133 P home property."`

---

## Phase 4: State Synchronization

### Task 4: Expose `Session.observed_home()` and Mirror into `TerminalSpec.home`

**Files:**
- Modify: `crates/noriba-gui/src/session.rs`
- Modify: `crates/noriba-gui/src/state/project.rs`
- Modify: `crates/noriba-gui/src/cwd_sync.rs`

**Interfaces:**
- Consumes: `Session::observed_home(&self) -> Option<&str>`
- Produces: `TerminalSpec.home: Option<PathBuf>`

- [x] **Step 1: Write failing unit test in `cwd_sync.rs` for home mirroring**
  Add test `sync_terminal_cwds_mirrors_observed_home_into_terminal_spec` asserting that when a session has `observed_home() == Some("/home/yoichiro")`, `sync_terminal_cwds` populates `spec.home` with `Some(PathBuf::from("/home/yoichiro"))`.
- [x] **Step 2: Run test to verify failure**
  Command: `cargo test -p noriba-gui --lib cwd_sync::tests::sync_terminal_cwds_mirrors_observed_home`
- [x] **Step 3: Implement minimal code**
  - In `crates/noriba-gui/src/session.rs`: add `pub fn home(&self) -> Option<&str>` and `pub fn observed_home(&self) -> Option<&str>` delegating to `self.terminal.home()`.
  - In `crates/noriba-gui/src/state/project.rs`: add `pub home: Option<PathBuf>` to `TerminalSpec`, initializing it to `None` in `plant_with_id`.
  - In `crates/noriba-gui/src/cwd_sync.rs`: in `sync_terminal_cwds`, mirror `session.observed_home()` into `spec.home`.
- [x] **Step 4: Verify tests pass & verify checks**
  Command: `cargo test -p noriba-gui --lib cwd_sync`
  Command: `cargo check-win`
  Command: `cargo check-mac`
- [x] **Step 5: Commit, push, and comment on PR**
  Commit: `feat(gui): mirror session observed home into TerminalSpec (#93)`
  Push: `git push origin feature/issue-93-wsl-cwd-tilde`
  Comment: `gh pr comment --body "Task 4 complete: Session.observed_home wired to TerminalSpec.home via sync_terminal_cwds."`

---

## Phase 5: UI Integration & Verification

### Task 5: Pass Per-Terminal Home to `display_cwd_path` in `current_rows`

**Files:**
- Modify: `crates/noriba-gui/src/widget_tree/build.rs`
- Test: `crates/noriba-gui/src/widget_tree/build_sidebar_tests.rs` (or `tests/cwd_sync.rs`)

**Interfaces:**
- Consumes: `TerminalSpec.home`
- Produces: `TerminalRow.secondary` formatted with `~` for WSL terminals

- [x] **Step 1: Write failing test in `build_sidebar_tests.rs`**
  Add a test with a WSL terminal having `spec.home = Some(PathBuf::from("/home/yoichiro"))` and `spec.cwd = Some(PathBuf::from("/home/yoichiro/projects/noriba"))`, verifying that the resulting `TerminalRow.secondary` is `Some("~/projects/noriba")`.
- [x] **Step 2: Run test to verify failure**
  Command: `cargo test -p noriba-gui --lib widget_tree::build_sidebar_tests`
- [x] **Step 3: Implement minimal code**
  In `crates/noriba-gui/src/widget_tree/build.rs` (`current_rows`):
  Use `let term_home = spec.home.as_deref().or(home);` when formatting `spec.cwd` with `display_cwd_path(cwd, term_home)`.
- [x] **Step 4: Verify test passes & verify checks**
  Command: `cargo test -p noriba-gui --lib widget_tree::build_sidebar_tests`
  Command: `cargo test --workspace`
  Command: `cargo check-win`
  Command: `cargo check-mac`
- [x] **Step 5: Commit, push, and comment on PR**
  Commit: `feat(gui): format WSL terminal row cwd with per-terminal home (#93)`
  Push: `git push origin feature/issue-93-wsl-cwd-tilde`
  Comment: `gh pr comment --body "Task 5 complete: sidebar row uses per-terminal home, enabling tilde abbreviation for WSL terminals."`

---

## Phase 6: QA Manifest & Rule of Proof Registration

### Task 6: Audit & Register QA Claims in `docs/qa/sidebar.toml`

**Files:**
- Modify: `docs/qa/sidebar.toml`

- [x] **Step 1: Audit QA Manifest**
  Inspect `docs/qa/sidebar.toml` for `SIDEBAR-002` or cwd abbreviation items.
  Add automated proof link to the new tests in `cwd_sync` / `build_sidebar_tests`.
- [x] **Step 2: Run `cargo xtask qa lint`**
  Verify manifest syntax and references:
  `cargo xtask qa lint`
- [x] **Step 3: Commit, push, and comment on PR**
  Commit: `qa(sidebar): register proof for WSL cwd tilde abbreviation (#93)`
  Push: `git push origin feature/issue-93-wsl-cwd-tilde`
  Comment: `gh pr comment --body "Task 6 complete: QA manifest verified with cargo xtask qa lint."`
