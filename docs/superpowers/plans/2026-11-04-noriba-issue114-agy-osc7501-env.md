# Antigravity CLI OSC 7501 Env Var (Issue #114) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Automatically inject `AGY_CLI_OSC7501=on` into all terminal session environments (and `WSLENV` for WSL) so Antigravity CLI deterministically emits OSC 7501 program status updates without manual setup.

**Architecture:** Update `apply_session_env` in `crates/noriba-gui/src/viewer/session_env.rs` to append `("AGY_CLI_OSC7501".into(), "on".into())` if not already set, and append `"AGY_CLI_OSC7501"` to `entries` when building `WSLENV` for WSL sessions. Update unit tests in `session_env.rs`, integration tests in `viewer_session_env.rs`, and the QA manifest item `VIEW-013` in `docs/qa/viewer.toml`.

**Tech Stack:** Rust 1.98.1, `noriba-pty`, `noriba-gui`.

**Spec:** `docs/superpowers/specs/2026-11-04-noriba-issue114-agy-osc7501-env-design.md`

## Global Constraints

- Comments, commit messages, PR and Issue text are single-line English (Directive 3). Commit subjects end with `(#114)`. Branch: `feature/issue114-agy-osc7501-env` (already created; Issue #114 is In Progress).
- Every source file stays under ~1,000 lines (Directive 4). `crates/noriba-gui/src/viewer/session_env.rs` is currently 320 lines, so additions fit comfortably.
- Both `cargo check-win` and `cargo check-mac` pass (Directive 5); `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` clean.
- Never set the Issue to Done by hand; the PR body starts with `Closes #114.`.

---

### Task 1: TDD Unit Tests for `AGY_CLI_OSC7501` in `session_env.rs`

**Files:**
- Modify: `crates/noriba-gui/src/viewer/session_env.rs`

- [ ] **Step 1: Write failing unit tests for default injection, custom override preservation, and WSLENV inclusion**
  Add test functions to `mod tests` in `crates/noriba-gui/src/viewer/session_env.rs`:
  - `agy_cli_osc7501_is_added_by_default()`
  - `agy_cli_osc7501_preserves_existing_value()`
  - Update `wsl_sessions_extend_wslenv_keeping_the_users_entries()` to verify `AGY_CLI_OSC7501` is part of `WSLENV`.

- [ ] **Step 2: Run tests to confirm test failure (Red)**
  Run: `cargo test -p noriba-gui --lib viewer::session_env`
  Confirm failure due to missing `AGY_CLI_OSC7501`.

- [ ] **Step 3: Implement `AGY_CLI_OSC7501` injection in `apply_session_env` (Green)**
  In `crates/noriba-gui/src/viewer/session_env.rs`:
  - Append `("AGY_CLI_OSC7501".into(), "on".into())` if `spec.env` does not already contain `"AGY_CLI_OSC7501"`.
  - Add `"AGY_CLI_OSC7501"` to `entries` when `is_wsl` is true.

- [ ] **Step 4: Run tests to confirm pass (Green)**
  Run: `cargo test -p noriba-gui --lib viewer::session_env`
  Confirm all unit tests in `session_env.rs` pass.

---

### Task 2: Update Integration Tests and QA Manifest

**Files:**
- Modify: `crates/noriba-gui/tests/viewer_session_env.rs`
- Modify: `docs/qa/viewer.toml`

- [ ] **Step 1: Add assertions for `AGY_CLI_OSC7501` to integration tests in `viewer_session_env.rs`**
  - Verify `env_of(&spec, "AGY_CLI_OSC7501") == Some("on")` in `spawned_terminals_get_their_own_id_in_the_env`.
  - Verify `env_of(&spec, "AGY_CLI_OSC7501") == Some("on")` in `reconnect_keeps_the_same_terminal_id`.
  - Verify `env_of(spec, "AGY_CLI_OSC7501") == Some("on")` in `restored_and_first_run_terminals_get_env`.
  - Verify `env_of(&specs[0], "AGY_CLI_OSC7501").is_none()` in `without_a_viewer_env_nothing_is_added`.

- [ ] **Step 2: Run integration tests**
  Run: `cargo test -p noriba-gui --test viewer_session_env`
  Confirm all tests pass.

- [ ] **Step 3: Update QA Manifest item `VIEW-013`**
  Update `docs/qa/viewer.toml` item `VIEW-013` title to reflect `AGY_CLI_OSC7501` and `WSLENV` extension.
  Run: `cargo xtask qa lint`
  Confirm QA manifest validation passes.

---

### Task 3: Quality Gates & Verification

**Files:**
- Verify workspace integrity.

- [ ] **Step 1: Run cross-target compilation checks**
  Run: `cargo check-win`
  Run: `cargo check-mac`

- [ ] **Step 2: Run linter and formatting checks**
  Run: `cargo clippy --workspace --all-targets -- -D warnings`
  Run: `cargo fmt --all --check`

- [ ] **Step 3: Run full workspace test suite**
  Run: `cargo test -p noriba-gui --lib viewer::session_env`
  Run: `cargo test -p noriba-gui --test viewer_session_env`
