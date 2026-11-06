# Issue #178: Terminal Open & Close via CLI with Agent Orchestration Design

- **Status**: Draft (Reviewed with 洋一郎さん)
- **Author**: Antigravity & 洋一郎さん
- **Date**: 2026-11-06
- **Issue**: [#178](https://github.com/tablyrocks/noriba/issues/178)
- **Branch**: `feat/issue178-terminal-open-close`

---

## 1. Background & Motivation

In noriba today, terminal tabs can only be opened or closed manually by the user through GUI interactions (the `+` button in the sidebar header or keyboard shortcut `Ctrl+Shift+T` / `Cmd+T`).

This creates a significant capability barrier for automated workflows and AI coding agents:
1. **No Agent-Driven Helper Setup**:
   An AI agent running inside noriba cannot dynamically provision auxiliary worker terminals (for example, a test runner, a documentation reviewer in a separate git worktree, or a long-lived watcher process) where the human user can visibly observe them. Background processes remain hidden and unobservable inside the agent.
2. **Missing Terminal Lifecycle Control Plane**:
   While noriba provides cross-machine messaging (`noriba-cli msg`) and file viewing (`noriba-cli view`), there is no programmatic CLI primitive to add or tear down terminal sessions inside the current project window.
3. **Single-Window Orchestrator Vision**:
   Rather than spawning fragmented, detached OS windows, noriba adheres to a strict single-window philosophy. Dynamic terminals must appear as tabs/sessions within the caller's project in the existing window, participate in the secure messaging bus, and cleanly self-terminate or drop back to interactive shell prompts when their work completes.

By introducing `noriba-cli terminal open` and `noriba-cli terminal close`, noriba transforms into an interactive, visible multi-agent execution platform and orchestrator substrate.

---

## 2. Goals & Non-Goals

### Goals
- **CLI Terminal Lifecycle**: Provide `noriba-cli terminal open` (with alias `term open`) and `noriba-cli terminal close` (alias `term close`) for programmatic session management.
- **Unique ID Return**: `terminal open` prints the unique UUID string of the newly created terminal to stdout on exit code 0, enabling caller scripts to capture it and pass it to messaging or close commands.
- **Cross-Platform Shell Selection**: Allow specifying `--shell <pwsh|powershell|wsl|login>` (or specific WSL distro) and working directory `--cwd <path>`.
- **Race-Free Messaging Binding**: Allow passing `msg join` options (`--role <ROLE>`, `--desc <TEXT>`, `--auto-enter`, `--raw`, `--no-screen`) directly to `terminal open` so the new terminal is synchronously joined to the messaging bus upon creation with zero startup race condition.
- **Agnostic Command Execution**: Allow passing arbitrary command and argument vectors via POSIX trailing separator `-- <command> [args...]`. Noriba remains completely agnostic to the executed binary, flags, or AI models.
- **Controllable Lifecycle**: Support `--close-on-exit` to automatically close the terminal tab when `<command>` completes with exit code 0, or default to retaining an interactive shell prompt.
- **Strict Invariant Adherence**:
  - Maintain the single-window invariant (terminals are added/removed as tabs within the caller's project).
  - Enforce a local-only boundary (creation only accepted via local IPC, never over remote network messaging).
  - Enforce a runaway guard (maximum 32 concurrent terminals per project).
- **Manifest-Driven QA**: Add automated QA items to `docs/qa/session-lifecycle.toml` and verify on both Windows and macOS Apple Silicon.

### Non-Goals
- Remote terminal creation (triggering terminal creation on another machine over `noriba-messaging` is explicitly prohibited).
- Multi-window management (noriba maintains its single-window architecture).
- Custom task queuing, scheduling algorithms, or agent retry state machines inside the GUI core (noriba acts as the execution substrate; orchestration logic remains with the caller scripts or lead agents).

---

## 3. Architecture & Key Decisions

### Decisions Table

| # | Topic | Decision | Rationale |
|---|---|---|---|
| **D1** | **Command Naming** | `noriba-cli terminal open` and `noriba-cli terminal close` (with `term` alias). | Mirrors `noriba-cli view open` / `close` naming conventions. |
| **D2** | **Terminal ID Delivery** | `terminal open` writes the 36-character terminal UUID (`\n` terminated) to stdout. | Matches UNIX / Docker conventions (`CONTAINER_ID=$(docker run -d ...)`) for easy shell variable capture. |
| **D3** | **Integrated Messaging Join** | Accept `--role`, `--desc`, `--auto-enter`, `--raw`, `--no-screen` on `terminal open` and perform synchronous join during GUI session creation. | Completely eliminates timing race conditions between terminal launch and bus discovery. |
| **D4** | **Agnostic Trailing Arguments** | Use POSIX `-- <command> [args...]` syntax. | Completely separates CLI parser flags from child process flags and models. |
| **D5** | **Lifecycle & Prompt Retention** | Default to retaining interactive prompt (`-NoExit` / `exec $SHELL`). `--close-on-exit` closes the tab on clean exit (`0`). | Human-in-the-loop debugging is paramount; abnormal exits are preserved by noriba's native `exit_reap` policy. |
| **D6** | **PowerShell Quoting Engine** | Wrap arguments in single quotes with `'` escaped to `''`, invoked via `; & '<cmd>' '<args>'`. | Tested in Mini-Spike: immune to parameter splitting, variable expansion, or special characters. |
| **D7** | **POSIX (zsh/bash/WSL) Engine** | Wrap arguments in single quotes with `'` escaped to `'\''`, wrapped in `( <cmd> ) \|\| true; exec $SHELL -l`. | Tested in live macOS Mini-Spike: prevents Ctrl+C (SIGINT) from prematurely killing the parent shell. |
| **D8** | **Runaway Guard** | Hard cap of 32 concurrent terminals per project. | Prevents runaway agent recursion or infinite fork bombs. |
| **D9** | **IPC Wire Format** | Add `TerminalOpen` and `TerminalClose` to `IpcRequest`; return ID in `IpcResponse.data`. | Reuses existing `IpcResponse::ok_with_data` payload mechanism without protocol breakage. |

---

## 4. Detailed Specification

### 4.1 CLI Interface (`noriba-cli`)

#### 4.1.1 Syntax
```bash
noriba-cli terminal open [OPTIONS] [-- <command>...]
noriba-cli terminal close <TERMINAL_ID>
# Aliases
noriba-cli term open ...
noriba-cli term close ...
```

#### 4.1.2 Options for `terminal open`
- `--shell <pwsh|powershell|wsl|login>`: Shell environment to launch. Optional; defaults to project's active or default shell.
- `--cwd <path>`: Working directory. Optional; defaults to caller terminal's CWD.
- `--close-on-exit`: Automatically close terminal session if `<command>` exits with code 0.
- `--role <ROLE>`: Automatically join noriba messaging bus with this role upon creation.
- `--desc <TEXT>`: Optional role description for messaging status.
- `--auto-enter`: Auto-submit incoming messages (default `true` when `--role` is specified).
- `--raw`: Raw message delivery without sender header.
- `--no-screen`: Do not publish screen/preview to remote viewers.
- `-- <command>...`: Command and arguments to execute upon startup.

#### 4.1.3 Outputs & Exit Codes
- `terminal open`:
  - stdout: `<UUID>\n` on success.
  - stderr: error description on failure.
  - exit code: `0` on success, `2` on error.
- `terminal close <TERMINAL_ID>`:
  - `<TERMINAL_ID>` accepts full 36-char UUID or unambiguous prefix (8+ characters).
  - exit code: `0` on success, `2` on error (e.g. terminal not found).

---

### 4.2 IPC Wire Protocol (`noriba-viewer::protocol`)

In `crates/noriba-viewer/src/protocol.rs`:

```rust
pub enum IpcRequest {
    // ... existing variants ...

    TerminalOpen {
        terminal: String, // Caller terminal ID (identifies calling project)
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shell: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<PathBuf>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        command: Vec<String>,
        #[serde(default)]
        close_on_exit: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        desc: Option<String>,
        #[serde(default = "default_true")]
        auto_enter: bool,
        #[serde(default)]
        raw: bool,
        #[serde(default = "default_true")]
        share_screen: bool,
    },

    TerminalClose {
        terminal: String,
        target_id: String,
    },
}
```

Response mapping:
- On `TerminalOpen` success: `IpcResponse::ok_with_data(new_terminal_id.to_string())`.
- On `TerminalClose` success: `IpcResponse::ok()`.
- On failure: `IpcResponse::err("...")`.

---

### 4.3 GUI Dispatch & Execution (`noriba-gui::app`)

1. **Request Reception**:
   - `dispatch_ipc_request` routes `TerminalOpen` and `TerminalClose` directly to synchronous UI-thread handler `self.answer_terminal_request(req)`.
2. **Project & Terminal Resolution**:
   - Resolve caller's `TerminalId` to its parent `ProjectId`.
   - Runaway guard check: if `project.terminals.len() >= 32`, return `IpcResponse::err("terminal limit reached (maximum 32 terminals per project)")`.
3. **ShellChoice & PtySpec Construction**:
   - If `shell` is given: parse string into `ShellChoice` (`pwsh` -> `PowerShell7`, `powershell` -> `PowerShell5`, `wsl` -> `Wsl { distribution: None }`, `login` -> `LoginShell`).
   - If omitted: use project default shell.
   - Target directory: use specified `cwd`, or caller terminal's `cwd`.
   - Command synthesis:
     - **PowerShell**:
       ```text
       # When close_on_exit is false:
       -NoLogo -NoExit -Command "[Console]::...; <integration>; & 'cmd' 'arg1' 'arg2'"
       # When close_on_exit is true:
       -NoLogo -Command "[Console]::...; <integration>; & 'cmd' 'arg1' 'arg2'"
       ```
     - **macOS (Login Shell)**:
       ```text
       # When close_on_exit is false:
       -l -c "( 'cmd' 'arg1' 'arg2' ) || true; exec $SHELL -l"
       # When close_on_exit is true:
       -l -c "'cmd' 'arg1' 'arg2'"
       ```
     - **WSL2**:
       Pass synthesized command through `--exec sh -c "( 'cmd' 'arg1' ) || true; exec $SHELL"`.
4. **Session Spawning & Messaging Registration**:
   - Call `self.spawn_terminal_custom(...)` to instantiate the PTY session and record `TerminalSpec` in `project.terminals`.
   - Environment variables `NORIBA_TERMINAL_ID` and `NORIBA_IPC` are injected into child environment.
   - If `role` is provided: immediately call `messaging.join(new_tid, role, desc, auto_enter, raw, share_screen)`.
   - Invalidate render tree (`self.mark_dirty()`, `self.invalidate()`).
   - Return `IpcResponse::ok_with_data(new_tid)`.

---

### 4.4 Process Exit & Lifecycle Reaping

Noriba's native `exit_reap` (`crates/noriba-gui/src/app/exit_reap.rs`) governs session completion:
- If `<command>` exits with `0` (clean exit):
  - When `--close-on-exit` was requested: PTY reaches EOF, waiter records `success = true`, noriba resolves `ExitDecision::Close`, and the tab is cleanly removed from the UI.
  - When `--close-on-exit` was omitted: shell transitions to interactive prompt, session remains `Alive`.
- If `<command>` exits with non-zero code or abnormal signal:
  - Session transitions to `Dead(status)`. Tab remains open, showing crash/error toast with exit code, allowing inspection and reconnection.

---

## 5. Manifest-Driven QA & Test Plan

### 5.1 QA Manifest Entries (`docs/qa/session-lifecycle.toml`)

Three new automated QA items will be added:

```toml
[[item]]
id = "SESS-008"
title = "noriba-cli terminal open opens a new terminal in the caller's project and prints its unique id"
introduced = "v0.5.18"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-gui[test:noriba_cli_terminal]::terminal_open_spawns_session_in_active_project_and_outputs_id",
  "noriba-gui[test:noriba_cli_terminal]::terminal_open_respects_custom_cwd_and_shell",
]

[[item]]
id = "SESS-009"
title = "noriba-cli terminal open with --role joins the messaging bus immediately on spawn"
introduced = "v0.5.18"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-gui[test:noriba_cli_terminal]::terminal_open_with_role_joins_messaging_synchronously",
]

[[item]]
id = "SESS-010"
title = "noriba-cli terminal close <id> terminates the session and removes it from AppState"
introduced = "v0.5.18"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-gui[test:noriba_cli_terminal]::terminal_close_removes_session_cleanly",
  "noriba-gui[test:noriba_cli_terminal]::terminal_close_with_prefix_succeeds",
  "noriba-gui[test:noriba_cli_terminal]::terminal_close_unknown_fails",
]
```

### 5.2 Unit & Integration Tests

1. **CLI Parsing (`crates/noriba-gui/src/bin/noriba-cli.rs`)**:
   - `parse_args` unit tests verifying all flags, positionals, and trailing `-- <cmd>...`.
   - Error cases: missing ID on close, unknown flags.
2. **Quoting Pure Functions (`crates/noriba-gui/src/state/shell_choice/command_spec.rs`)**:
   - Tests for PowerShell quoting: single quotes, embedded spaces, quotes, `$`, empty string.
   - Tests for POSIX quoting: embedded single quotes, spaces, special shell characters.
3. **Integration Suite (`crates/noriba-gui/tests/noriba_cli_terminal.rs`)**:
   - Full IPC round-trip tests using mock `App` harness.
   - Verification of runaway limit (rejecting 33rd terminal).
   - Verification of messaging join registration.

---

## 6. Verification & Dual-Gate Plan

1. **QA Manifest Validation**:
   - `cargo xtask qa lint` passes with 0 warnings.
2. **Cross-Platform Checks**:
   - `cargo check-win` (Windows MSVC target) passes with `-D warnings`.
   - `cargo check-mac` (Apple Silicon target) passes with `-D warnings`.
3. **Automated Test Matrix**:
   - `cargo test -p noriba-viewer`
   - `cargo test -p noriba-gui --test noriba_cli_terminal`
   - `cargo test --workspace`
4. **Live Verification**:
   - Launch GUI via `cargo run -p noriba-gui`.
   - Inside terminal, run `noriba-cli terminal open --role worker -- pwsh -NoLogo -Command "Write-Host 'Agent initialized'"` and verify ID is printed, tab appears in sidebar, and message can be delivered.
