# Issue #210: Background Terminal Creation (`--background`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Allow `noriba-cli terminal open` to spawn new terminals in the background without stealing focus from the active terminal tab by adding a `--background` (and `-b`, `--bg`) flag.

**Architecture:** Extend `noriba-viewer::protocol::IpcRequest::TerminalOpen` with a backward-compatible `#[serde(default)] background: bool` field. Parse `--background`, `--bg`, and `-b` flags in `noriba-cli`. In `crates/noriba-gui/src/app`, introduce `TerminalActivation { Foreground, Background }` enum to govern `spawn_terminal_custom` and `answer_terminal_open`, skipping `set_active_terminal` and gradient transitions when `TerminalActivation::Background` is selected. Finally, synchronize `skills/noriba-terminal` and `skills/noriba-subagent-driven-development` to adopt `--background` for subagent tab spawns.

**Tech Stack:** Rust 1.98.1, `noriba-viewer`, `noriba-gui`, `noriba-cli`, CLI argument parsing, IPC serde.

**Spec:** [`docs/superpowers/specs/2026-11-11-noriba-issue210-terminal-open-background-design.md`](../specs/2026-11-11-noriba-issue210-terminal-open-background-design.md)

**Security Review:** Not Required (Wire protocol backwards-compatible field addition only; satisfies §14 Local-Only Invariant).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon (`cargo check-win` and `cargo check-mac`).
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.
- Adhere to early PR transparency and TDD (failing test -> pass -> commit).

---

## Phase 1: Wire Protocol & CLI Argument Parsing

### Task 1: Wire Protocol & CLI Argument Extensions

**Files:**
- Modify: `crates/noriba-viewer/src/protocol.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/args/tests.rs`
- Modify: `crates/noriba-gui/src/bin/noriba-cli/main.rs`
- Test: `crates/noriba-viewer/src/protocol.rs` (in `mod tests`)
- Test: `crates/noriba-gui/src/bin/noriba-cli/args/tests.rs`

**Interfaces:**
- Produces:
  - `IpcRequest::TerminalOpen { ..., background: bool }`
  - `Cli::TerminalOpen { ..., background: bool }`

- [ ] **Step 1: Write failing tests for CLI arg parsing and IPC serde**
  - Add tests in `crates/noriba-gui/src/bin/noriba-cli/args/tests.rs`:
    - `parse_terminal_open_background_flags`: verify `--background`, `--bg`, and `-b` set `background: true`.
    - `parse_terminal_open_default_not_background`: verify omitting the flag leaves `background: false`.
  - Add tests in `crates/noriba-viewer/src/protocol.rs`:
    - `test_terminal_open_background_serde_roundtrip`: verify serialization with `background: true` and deserialization without the field defaults to `false`.

- [ ] **Step 2: Run tests to verify failure**
  ```powershell
  cargo test -p noriba-gui --bin noriba-cli -- parse_terminal_open_background
  cargo test -p noriba-viewer -- test_terminal_open_background
  ```
  Expected: FAIL with compiler errors (unknown field `background`).

- [ ] **Step 3: Implement `background` in protocol and CLI args**
  - Add `#[serde(default)] background: bool` to `IpcRequest::TerminalOpen` in `crates/noriba-viewer/src/protocol.rs`.
  - Add `background: bool` to `Cli::TerminalOpen` in `crates/noriba-gui/src/bin/noriba-cli/args.rs`.
  - In `args.rs`, parse `"--background" | "--bg" | "-b"` into `background = true`.
  - Update usage error strings in `args.rs` to show `[--background|-b|--bg]`.
  - In `crates/noriba-gui/src/bin/noriba-cli/main.rs`, map `Cli::TerminalOpen.background` to `IpcRequest::TerminalOpen.background`.

- [ ] **Step 4: Verify tests pass and run cross-target checks**
  ```powershell
  cargo test -p noriba-gui --bin noriba-cli
  cargo test -p noriba-viewer
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit and create Draft PR**
  ```powershell
  git add crates/noriba-viewer/ crates/noriba-gui/src/bin/noriba-cli/
  git commit -m "feat(cli): add --background flag to noriba-cli terminal open"
  git push -u origin feature/issue-210-terminal-open-background
  gh pr create --draft --title "Terminal: let noriba-cli terminal open create a terminal in the background (--background)" --body "Closes #210`n`nAdds \`--background\` (\`-b\`, \`--bg\`) flag to \`noriba-cli terminal open\` allowing subagents and automation scripts to spawn tabs in the background without stealing active focus."
  ```

---

## Phase 2: Core Activation Control in GUI Pipeline

### Task 2: Core Activation Control in GUI Pipeline

**Files:**
- Modify: `crates/noriba-gui/src/app/terminal_ops.rs`
- Modify: `crates/noriba-gui/src/app/terminal_ipc.rs`
- Test: `crates/noriba-gui/src/app/terminal_ipc.rs` (unit tests)
- Integration Test: `crates/noriba-gui/tests/noriba_cli_terminal.rs`

**Interfaces:**
- Consumes: `IpcRequest::TerminalOpen { background, .. }`
- Produces: `pub(crate) enum TerminalActivation { Foreground, Background }`

- [ ] **Step 1: Write failing tests for background terminal activation**
  - In `crates/noriba-gui/src/app/terminal_ipc.rs`: add unit test `test_terminal_open_background_keeps_active_terminal` verifying that calling `answer_terminal_open` with `background = true` retains the initial active terminal.
  - In `crates/noriba-gui/tests/noriba_cli_terminal.rs`: add integration test `test_cli_terminal_open_background` verifying that `TerminalOpen` with `background: true` returns a valid new TID while leaving `state.active_terminal` unchanged.

- [ ] **Step 2: Run tests to verify failure**
  ```powershell
  cargo test -p noriba-gui -- test_terminal_open_background
  cargo test -p noriba-gui --test noriba_cli_terminal -- test_cli_terminal_open_background
  ```
  Expected: FAIL (assertion failure because active terminal currently changes unconditionally).

- [ ] **Step 3: Implement `TerminalActivation` enum and conditional activation**
  - In `crates/noriba-gui/src/app/terminal_ops.rs`:
    - Define:
      ```rust
      #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
      pub(crate) enum TerminalActivation {
          #[default]
          Foreground,
          Background,
      }
      ```
    - Update `spawn_terminal_custom` signature to accept `activation: TerminalActivation`.
    - In `spawn_terminal_custom`, branch on `activation`:
      ```rust
      match activation {
          TerminalActivation::Foreground => {
              let prev_active = self.state.active_terminal;
              self.state.set_active_terminal(tid);
              self.start_gradient_transition(prev_active, self.state.active_terminal);
          }
          TerminalActivation::Background => {
              if self.state.active_terminal.is_none() {
                  self.state.set_active_terminal(tid);
              }
          }
      }
      ```
    - Update `App::spawn_terminal` to pass `TerminalActivation::Foreground`.
  - In `crates/noriba-gui/src/app/terminal_ipc.rs`:
    - Update `answer_terminal_request` / `answer_terminal_open` to receive `background: bool`.
    - Map `background` to `if background { TerminalActivation::Background } else { TerminalActivation::Foreground }`.
    - Pass `activation` to `self.spawn_terminal_custom(...)`.

- [ ] **Step 4: Verify tests pass and run cross-target checks**
  ```powershell
  cargo test -p noriba-gui
  cargo test -p noriba-gui --test noriba_cli_terminal
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit, push, and comment on Draft PR**
  ```powershell
  git add crates/noriba-gui/src/app/ crates/noriba-gui/tests/
  git commit -m "feat(gui): support background terminal activation in spawn_terminal_custom and IPC"
  git push origin feature/issue-210-terminal-open-background
  gh pr comment <PR_NUMBER> --body "Task 2 completed: TerminalActivation enum implemented and verified with unit and integration tests."
  ```

---

## Phase 3: Agent Skills & Invariants Documentation Synchronization

### Task 3: Agent Skills & Invariants Documentation Synchronization

**Files:**
- Modify: `.agents/rules/invariants.md`
- Modify: `skills/noriba-terminal/SKILL.md`
- Modify: `skills/noriba-subagent-driven-development/SKILL.md`
- Modify: `skills/noriba-subagent-driven-development/references/messaging-protocol.md`
- Copy / Sync: `~/.gemini/config/skills/noriba-terminal/` and `~/.gemini/config/skills/noriba-subagent-driven-development/`

**Interfaces:**
- Produces: Updated documentation, invariants, and automated subagent commands using `--background`.

- [ ] **Step 1: Update `.agents/rules/invariants.md`**
  - In §14 (Terminal Lifecycle CLI), update the CLI argument description and open behavior to document `--background` (`-b`, `--bg`).

- [ ] **Step 2: Update `skills/noriba-terminal`**
  - Add `--background` (`-b`, `--bg`) to the command summary table and option flags list in `skills/noriba-terminal/SKILL.md`.

- [ ] **Step 3: Update `skills/noriba-subagent-driven-development`**
  - Update `skills/noriba-subagent-driven-development/SKILL.md` and `references/messaging-protocol.md` so that all subagent terminal spawn commands (`noriba-cli terminal open --role ...`) include `--background`.
  - Synchronize updated skill files to user local directories:
    `C:\Users\yoichiro\.gemini\config\skills\noriba-terminal/` and `C:\Users\yoichiro\.gemini\config\skills\noriba-subagent-driven-development/`.

- [ ] **Step 4: Verify with `cargo xtask qa lint`**
  ```powershell
  cargo xtask qa lint
  ```

- [ ] **Step 5: Commit, push, and comment on Draft PR**
  ```powershell
  git add .agents/rules/invariants.md skills/
  git commit -m "docs: document --background flag in invariants and skills"
  git push origin feature/issue-210-terminal-open-background
  gh pr comment <PR_NUMBER> --body "Task 3 completed: Documentation, invariants, and SDD subagent skills updated to use --background."
  ```

---

## Phase 4: Verification & Whole-Branch Review

### Task 4: Whole-Branch Review & Quality Assurance

- [ ] **Step 1: Run comprehensive workspace tests**
  ```powershell
  cargo test --workspace
  ```
- [ ] **Step 2: Run cross-target type checks and linting**
  ```powershell
  cargo check-win
  cargo check-mac
  cargo clippy --workspace --all-targets -- -D warnings
  cargo fmt --all --check
  cargo xtask qa lint
  ```
- [ ] **Step 3: Post whole-branch review verdict to PR**
  - Inspect full diff (`git diff origin/main...HEAD`).
  - Post review verdict on PR.
