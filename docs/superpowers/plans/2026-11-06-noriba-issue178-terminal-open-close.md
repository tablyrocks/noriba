# Issue #178: Terminal Open & Close via CLI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement `noriba-cli terminal open` and `noriba-cli terminal close` commands with integrated shell selection, CWD specification, agnostic command execution, and synchronous messaging bus binding.

**Architecture:** Extend `noriba-viewer::protocol` with `TerminalOpen` and `TerminalClose` IPC requests. Implement a pure quoting engine in `noriba-gui::state::shell_choice::command_spec` for PowerShell and POSIX shells. Add CLI parsing in `noriba-cli.rs`. Implement synchronous UI-thread dispatch in `noriba-gui::app` with runaway guards (max 32 terminals) and immediate `messaging.join` registration.

**Tech Stack:** Rust 1.98.1, `serde`, `noriba-viewer` IPC protocol, `noriba-gui` AppState / Session, `noriba-messaging`.

**Spec:** `docs/superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md`

## Global Constraints
- **Directive 1 (Read rules first)**: Adhere to `.agents/rules/` across all tasks.
- **Directive 2 (Invariant integrity)**: Preserve single-window invariant, local-only IPC boundary, non-blocking UI thread.
- **Directive 3 (English convention)**: All comments, commit messages (strictly single-line), and documentation in English.
- **Directive 4 (~1,000 lines guideline)**: Keep files focused; isolate quoting helpers in `command_spec.rs` and IPC handling in `terminal_ipc.rs`.
- **Directive 5 (Cross-platform rigor)**: Must pass `cargo check-win` and `cargo check-mac`.

---

### Task 1: Wire Protocol Extensions (`IpcRequest::TerminalOpen` & `TerminalClose`)

**Files:**
- Modify: `crates/noriba-viewer/src/protocol.rs`
- Test: `crates/noriba-viewer/src/protocol.rs` (inline tests)

**Interfaces:**
- Produces: `IpcRequest::TerminalOpen`, `IpcRequest::TerminalClose`

- [ ] **Step 1: Write failing tests for serialization / deserialization of `TerminalOpen` and `TerminalClose`**

Add unit tests to `crates/noriba-viewer/src/protocol.rs`:
```rust
#[test]
fn ipc_request_terminal_open_round_trips_json() {
    let req = IpcRequest::TerminalOpen {
        terminal: "term-123".into(),
        shell: Some("pwsh".into()),
        cwd: Some(PathBuf::from(r"C:\work")),
        command: vec!["claude".into(), "--model".into(), "sonnet".into()],
        close_on_exit: true,
        role: Some("coder".into()),
        desc: Some("auxiliary worker".into()),
        auto_enter: true,
        raw: false,
        share_screen: true,
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let back: IpcRequest = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(req, back);
}

#[test]
fn ipc_request_terminal_close_round_trips_json() {
    let req = IpcRequest::TerminalClose {
        terminal: "term-123".into(),
        target_id: "target-456".into(),
    };
    let json = serde_json::to_string(&req).expect("serialize");
    let back: IpcRequest = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(req, back);
}
```

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p noriba-viewer --lib protocol::tests::ipc_request_terminal_open_round_trips_json`
Expected: FAIL with missing variant `TerminalOpen` in `IpcRequest`.

- [ ] **Step 3: Implement `TerminalOpen` and `TerminalClose` in `IpcRequest`**

In `crates/noriba-viewer/src/protocol.rs`:
```rust
    TerminalOpen {
        terminal: String,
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
```

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p noriba-viewer`
Expected: PASS with 0 errors.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-viewer/src/protocol.rs
git commit -m "feat(viewer): add TerminalOpen and TerminalClose variants to IpcRequest"
```

---

### Task 2: Pure Shell Quoting & Command Spec Engine (`command_spec.rs`)

**Files:**
- Create: `crates/noriba-gui/src/state/shell_choice/command_spec.rs`
- Modify: `crates/noriba-gui/src/state/shell_choice/mod.rs`
- Test: `crates/noriba-gui/src/state/shell_choice/command_spec.rs` (inline tests)

**Interfaces:**
- Produces:
  - `pub fn powershell_quote_arg(arg: &str) -> String`
  - `pub fn posix_quote_arg(arg: &str) -> String`
  - `pub fn synthesize_powershell_command(integration_script: &str, command: &[String]) -> String`
  - `pub fn synthesize_posix_command(command: &[String], close_on_exit: bool) -> String`

- [ ] **Step 1: Write failing tests for quoting and command synthesis**

Create `crates/noriba-gui/src/state/shell_choice/command_spec.rs` with tests:
```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn powershell_quote_preserves_special_characters_and_quotes() {
        assert_eq!(powershell_quote_arg("hello world"), "'hello world'");
        assert_eq!(powershell_quote_arg("it's"), "'it''s'");
        assert_eq!(powershell_quote_arg("$VAR"), "'$VAR'");
        assert_eq!(powershell_quote_arg(""), "''");
    }

    #[test]
    fn posix_quote_preserves_special_characters_and_quotes() {
        assert_eq!(posix_quote_arg("hello world"), "'hello world'");
        assert_eq!(posix_quote_arg("it's"), r"'it'\''s'");
        assert_eq!(posix_quote_arg("$VAR"), "'$VAR'");
        assert_eq!(posix_quote_arg(""), "''");
    }

    #[test]
    fn synthesize_powershell_command_appends_call_operator() {
        let cmd = vec!["claude".into(), "--model".into(), "sonnet 3.7".into()];
        let s = synthesize_powershell_command("init_hook;", &cmd);
        assert_eq!(s, "init_hook; & 'claude' '--model' 'sonnet 3.7'");
    }

    #[test]
    fn synthesize_posix_command_wraps_in_subshell_with_exec_fallback() {
        let cmd = vec!["claude".into(), "--model".into(), "sonnet 3.7".into()];
        let keep_open = synthesize_posix_command(&cmd, false);
        assert_eq!(keep_open, "( 'claude' '--model' 'sonnet 3.7' ) || true; exec $SHELL -l");

        let auto_close = synthesize_posix_command(&cmd, true);
        assert_eq!(auto_close, "'claude' '--model' 'sonnet 3.7'");
    }
}
```

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-gui --lib state::shell_choice::command_spec`
Expected: FAIL with compilation error (module/functions not found).

- [ ] **Step 3: Implement quoting and synthesis functions**

In `crates/noriba-gui/src/state/shell_choice/command_spec.rs`:
```rust
//! Pure argument quoting and command line synthesis for shell launches.

/// Quote an argument for PowerShell by enclosing in single quotes and doubling internal quotes.
pub fn powershell_quote_arg(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', "''"))
}

/// Quote an argument for POSIX shells (zsh, bash, sh) by enclosing in single quotes and escaping internal quotes.
pub fn posix_quote_arg(arg: &str) -> String {
    format!("'{}'", arg.replace('\'', r"'\''"))
}

/// Synthesize a PowerShell command string appending `; & <cmd> <args...>`.
pub fn synthesize_powershell_command(prefix: &str, command: &[String]) -> String {
    if command.is_empty() {
        return prefix.to_string();
    }
    let invocations: Vec<String> = command.iter().map(|s| powershell_quote_arg(s)).collect();
    let invocation_str = invocations.join(" ");
    if prefix.trim().is_empty() {
        format!("& {invocation_str}")
    } else {
        let sep = if prefix.trim_end().ends_with(';') { " " } else { "; " };
        format!("{prefix}{sep}& {invocation_str}")
    }
}

/// Synthesize a POSIX shell command string, protecting Ctrl+C and chaining `exec $SHELL -l` unless `close_on_exit`.
pub fn synthesize_posix_command(command: &[String], close_on_exit: bool) -> String {
    let quoted: Vec<String> = command.iter().map(|s| posix_quote_arg(s)).collect();
    let inner = quoted.join(" ");
    if close_on_exit {
        inner
    } else {
        format!("( {inner} ) || true; exec $SHELL -l")
    }
}
```
Expose `pub mod command_spec;` in `crates/noriba-gui/src/state/shell_choice/mod.rs`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p noriba-gui --lib state::shell_choice::command_spec`
Expected: PASS with 4 passed tests.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/state/shell_choice/command_spec.rs crates/noriba-gui/src/state/shell_choice/mod.rs
git commit -m "feat(gui): implement command quoting and synthesis for shell launches"
```

---

### Task 3: CLI Parsing & Execution (`noriba-cli terminal open / close`)

**Files:**
- Modify: `crates/noriba-gui/src/bin/noriba-cli.rs`
- Test: `crates/noriba-gui/src/bin/noriba-cli.rs` (inline tests in `noriba-cli.rs`)

**Interfaces:**
- Consumes: `IpcRequest::TerminalOpen`, `IpcRequest::TerminalClose`
- Produces: CLI support for `noriba-cli terminal open` and `noriba-cli terminal close`

- [ ] **Step 1: Write failing tests for parsing `terminal open` and `terminal close`**

In `crates/noriba-gui/src/bin/noriba-cli.rs` test module:
```rust
#[test]
fn parse_args_terminal_open_full_options() {
    let args = vec![
        "terminal", "open",
        "--shell", "pwsh",
        "--cwd", "C:\\test",
        "--role", "coder",
        "--desc", "worker",
        "--close-on-exit",
        "--no-screen",
        "--", "claude", "--model", "sonnet"
    ];
    let cli = parse_args(&to_os(args)).unwrap();
    match cli {
        Cli::TerminalOpen { shell, cwd, close_on_exit, role, desc, auto_enter, raw, share_screen, command } => {
            assert_eq!(shell.as_deref(), Some("pwsh"));
            assert_eq!(cwd.as_deref(), Some(Path::new("C:\\test")));
            assert!(close_on_exit);
            assert_eq!(role.as_deref(), Some("coder"));
            assert_eq!(desc.as_deref(), Some("worker"));
            assert!(auto_enter);
            assert!(!raw);
            assert!(!share_screen);
            assert_eq!(command, vec!["claude", "--model", "sonnet"]);
        }
        other => panic!("unexpected: {other:?}"),
    }
}

#[test]
fn parse_args_terminal_close_with_id() {
    let args = vec!["term", "close", "4c5ce1f8-ecb6-40a1-bfa5-578f2638fb2d"];
    let cli = parse_args(&to_os(args)).unwrap();
    assert_eq!(cli, Cli::TerminalClose { target_id: "4c5ce1f8-ecb6-40a1-bfa5-578f2638fb2d".into() });
}
```

- [ ] **Step 2: Run tests to verify failure**

Run: `cargo test -p noriba-gui --bin noriba-cli`
Expected: FAIL with unrecognized subcommand / variants.

- [ ] **Step 3: Implement `Cli::TerminalOpen` & `Cli::TerminalClose` parsing in `noriba-cli.rs`**

- Extend `enum Cli` with:
  ```rust
  TerminalOpen {
      shell: Option<String>,
      cwd: Option<PathBuf>,
      close_on_exit: bool,
      role: Option<String>,
      desc: Option<String>,
      auto_enter: bool,
      raw: bool,
      share_screen: bool,
      command: Vec<String>,
  },
  TerminalClose {
      target_id: String,
  },
  ```
- Implement `parse_terminal(sub, rest)` handling `open` and `close` (supporting both `terminal` and `term`).
- In `main`: map `Cli::TerminalOpen` to `IpcRequest::TerminalOpen` and `Cli::TerminalClose` to `IpcRequest::TerminalClose`.
- For `TerminalOpen`: print `resp.data.unwrap()` to stdout upon success.
- Update `USAGE` string to include `terminal open` and `terminal close`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test -p noriba-gui --bin noriba-cli`
Expected: PASS with 0 errors.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/bin/noriba-cli.rs
git commit -m "feat(cli): parse and dispatch terminal open and close commands"
```

---

### Task 4: GUI App IPC Handler (`App::answer_terminal_request`)

**Files:**
- Create: `crates/noriba-gui/src/app/terminal_ipc.rs`
- Modify: `crates/noriba-gui/src/app/mod.rs`
- Modify: `crates/noriba-gui/src/app/messaging.rs`
- Modify: `crates/noriba-gui/src/app/terminal_ops.rs`
- Test: `crates/noriba-gui/src/app/terminal_ipc.rs` (inline tests)

**Interfaces:**
- Consumes: `IpcRequest::TerminalOpen`, `IpcRequest::TerminalClose`, `command_spec`
- Produces: `App::answer_terminal_request(&mut self, req: IpcRequest) -> IpcResponse`

- [ ] **Step 1: Write failing test for handling terminal IPC requests**

Create test in `crates/noriba-gui/src/app/terminal_ipc.rs`:
```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;

    #[test]
    fn answer_terminal_open_creates_terminal_and_returns_id() {
        let mut app = App::create_test();
        let caller_tid = app.active_terminal().expect("test app has active terminal");
        let req = IpcRequest::TerminalOpen {
            terminal: caller_tid.to_string(),
            shell: None,
            cwd: None,
            command: vec![],
            close_on_exit: false,
            role: None,
            desc: None,
            auto_enter: true,
            raw: false,
            share_screen: true,
        };
        let resp = app.answer_terminal_request(req);
        assert!(resp.ok, "error: {:?}", resp.error);
        let new_id_str = resp.data.expect("returns id in data");
        let new_tid: noriba_terminal::TerminalId = new_id_str.parse().expect("valid uuid");
        assert_ne!(new_tid, caller_tid);
        assert!(app.has_terminal(new_tid));
    }
}
```

- [ ] **Step 2: Run test to verify failure**

Run: `cargo test -p noriba-gui --lib app::terminal_ipc`
Expected: FAIL with missing method `answer_terminal_request`.

- [ ] **Step 3: Implement `App::answer_terminal_request`**

In `crates/noriba-gui/src/app/terminal_ipc.rs`:
- Implement `answer_terminal_request`:
  - `TerminalOpen`:
    - Resolve caller `tid` and `pid`.
    - Enforce runaway limit (max 32 terminals in project).
    - Parse `shell` string to `ShellChoice` or default.
    - Synthesize `PtySpec` applying `command_spec` when `command` is non-empty.
    - Call `spawn_terminal` variant.
    - If `role` is provided, synchronously execute `messaging.join(...)`.
    - Return `IpcResponse::ok_with_data(new_tid.to_string())`.
  - `TerminalClose`:
    - Resolve caller `tid` and `pid`.
    - Find target terminal by full UUID or prefix within project.
    - Call `self.close_terminal(target_tid)`.
    - Return `IpcResponse::ok()`.
- Wire into `crates/noriba-gui/src/app/messaging.rs`:
  ```rust
  IpcRequest::TerminalOpen { .. } | IpcRequest::TerminalClose { .. } => {
      IpcStep::Reply(self.answer_terminal_request(req))
  }
  ```

- [ ] **Step 4: Run test to verify pass**

Run: `cargo test -p noriba-gui --lib app::terminal_ipc`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/app/terminal_ipc.rs crates/noriba-gui/src/app/mod.rs crates/noriba-gui/src/app/messaging.rs crates/noriba-gui/src/app/terminal_ops.rs
git commit -m "feat(gui): implement terminal open and close IPC handlers in App"
```

---

### Task 5: End-to-End Integration Tests (`noriba_cli_terminal.rs`)

**Files:**
- Create: `crates/noriba-gui/tests/noriba_cli_terminal.rs`

**Interfaces:**
- Consumes: `App::handle_ipc_request`, `noriba-cli` IPC pipeline

- [ ] **Step 1: Write end-to-end integration tests**

Create `crates/noriba-gui/tests/noriba_cli_terminal.rs`:
```rust
use noriba_gui::app::App;
use noriba_terminal::TerminalId;
use noriba_viewer::protocol::{IpcRequest, IpcResponse};

#[test]
fn terminal_open_spawns_session_in_active_project_and_outputs_id() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();

    let req = IpcRequest::TerminalOpen {
        terminal: caller.to_string(),
        shell: None,
        cwd: None,
        command: vec!["echo".into(), "hello".into()],
        close_on_exit: false,
        role: None,
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
    };
    let resp = app.handle_ipc_request(req);
    assert!(resp.ok, "response: {:?}", resp.error);
    let new_tid: TerminalId = resp.data.unwrap().parse().unwrap();
    assert!(app.has_terminal(new_tid));
}

#[test]
fn terminal_open_with_role_joins_messaging_synchronously() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();

    let req = IpcRequest::TerminalOpen {
        terminal: caller.to_string(),
        shell: None,
        cwd: None,
        command: vec![],
        close_on_exit: false,
        role: Some("tester".into()),
        desc: Some("integration test worker".into()),
        auto_enter: true,
        raw: false,
        share_screen: true,
    };
    let resp = app.handle_ipc_request(req);
    assert!(resp.ok);
    let new_tid: TerminalId = resp.data.unwrap().parse().unwrap();

    // Verify messaging status has the joined terminal
    let status_req = IpcRequest::MsgStatus { terminal: new_tid.to_string() };
    let status_resp = app.handle_ipc_request(status_req);
    assert!(status_resp.ok);
    assert!(status_resp.data.unwrap().contains("Role: tester"));
}

#[test]
fn terminal_close_removes_session_cleanly() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();

    let open_req = IpcRequest::TerminalOpen {
        terminal: caller.to_string(),
        shell: None,
        cwd: None,
        command: vec![],
        close_on_exit: false,
        role: None,
        desc: None,
        auto_enter: true,
        raw: false,
        share_screen: true,
    };
    let open_resp = app.handle_ipc_request(open_req);
    let new_tid_str = open_resp.data.unwrap();
    let new_tid: TerminalId = new_tid_str.parse().unwrap();
    assert!(app.has_terminal(new_tid));

    let close_req = IpcRequest::TerminalClose {
        terminal: caller.to_string(),
        target_id: new_tid_str,
    };
    let close_resp = app.handle_ipc_request(close_req);
    assert!(close_resp.ok);
    assert!(!app.has_terminal(new_tid));
}
```

- [ ] **Step 2: Run integration tests**

Run: `cargo test -p noriba-gui --test noriba_cli_terminal`
Expected: PASS with 3 passed integration tests.

- [ ] **Step 3: Commit**

```bash
git add crates/noriba-gui/tests/noriba_cli_terminal.rs
git commit -m "test(gui): add end-to-end integration tests for terminal open and close"
```

---

### Task 6: Manifest-Driven QA Registration & Cross-Platform Dual-Gate Verification

**Files:**
- Modify: `docs/qa/session-lifecycle.toml`

**Interfaces:**
- Produces: QA items `SESS-008`, `SESS-009`, `SESS-010`

- [ ] **Step 1: Append QA items to `docs/qa/session-lifecycle.toml`**

Add `SESS-008`, `SESS-009`, `SESS-010` matching the exact integration test functions created in Task 5:
```toml
[[item]]
id = "SESS-008"
title = "noriba-cli terminal open opens a new terminal in the caller's project and prints its unique id"
introduced = "v0.5.18"
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-gui[test:noriba_cli_terminal]::terminal_open_spawns_session_in_active_project_and_outputs_id",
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
]
```

- [ ] **Step 2: Validate QA manifest syntax and links**

Run: `cargo xtask qa lint`
Expected: PASS with 0 lint errors.

- [ ] **Step 3: Verify Cross-Target Dual-Gate**

Run:
1. `cargo check-win`
2. `cargo check-mac`
3. `cargo test --workspace`
Expected: ALL PASS with 0 warnings.

- [ ] **Step 4: Commit and Push**

```bash
git add docs/qa/session-lifecycle.toml
git commit -m "docs(qa): register SESS-008, SESS-009, SESS-010 for terminal open and close"
git push origin feat/issue178-terminal-open-close
```
