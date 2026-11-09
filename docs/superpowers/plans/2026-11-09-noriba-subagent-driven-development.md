# noriba-subagent-driven-development Skill Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Package and implement the `noriba-subagent-driven-development` skill inside `skills/noriba-subagent-driven-development/` with prompt contracts, model catalog, and messaging protocols, validated by headless integration tests.

**Architecture:** A native terminal-backed subagent development skill that drives implementer and reviewer subagents in visible noriba tabs via `noriba-cli terminal open/close` and `noriba-cli msg send`. Supports local-fallback execution and distributed multi-PC swarm execution (Windows ⇄ macOS) with hierarchical sub-controllers.

**Tech Stack:** Rust (`noriba-gui`, `noriba-messaging`), Markdown, PowerShell / POSIX Shell, Claude Code / Antigravity CLI / Codex CLI.

**Spec:** [`docs/superpowers/specs/2026-11-09-noriba-issue189-subagent-driven-development-design.md`](../specs/2026-11-09-noriba-issue189-subagent-driven-development-design.md)

## Global Constraints

- Preserve all existing comments, docstrings, and invariants in noriba Rust codebase.
- Code comments and Git commit messages must be strictly single-line and in English.
- Target platforms: Windows (`x86_64-pc-windows-msvc`) and macOS (`aarch64-apple-darwin`).
- All task briefs and reports must use disk-backed pointer Markdown files under `.superpowers/sdd/<plan>/`.
- No bespoke installer scripts; skill directory is self-contained under `skills/noriba-subagent-driven-development/`.

---

### Task 1: Protocol & Model Reference Catalogs

**Files:**
- Create: `skills/noriba-subagent-driven-development/references/model-catalog.md`
- Create: `skills/noriba-subagent-driven-development/references/messaging-protocol.md`

**Interfaces:**
- Produces: Normalized model catalogs and status message schemas referenced by worker and reviewer prompts.

- [ ] **Step 1: Write model catalog reference**

Create `skills/noriba-subagent-driven-development/references/model-catalog.md`:

```markdown
# Model Catalog & CLI Reference (Late 2026 Baseline)

This catalog specifies recommended model identifiers and reasoning effort flags for each supported AI CLI engine.

## 1. Supported CLI Engines

### Claude Code (`claude`)
- **Fast / Cheap Worker**: `--model haiku` (`claude-haiku-5-5`)
- **Balanced Worker**: `--model sonnet` (`claude-sonnet-5-5`)
- **Capable / Reviewer / Lead**: `--model opus` (`claude-opus-5-5`)
- **Reasoning Flag**: `--effort <low|medium|high|xhigh|max>`
- **Permissions Bypass**: `--dangerously-skip-permissions`

### Antigravity CLI (`agy`)
- **Fast / Cheap Worker**: `--model gemini-3.8-flash-low`
- **Balanced Worker**: `--model gemini-3.8-flash-high`
- **Capable / Reviewer / Lead**: `--model gemini-4-argon-high`
- **Reasoning Flag**: `--effort <low|medium|high|xhigh|max>`

### OpenAI Codex CLI (`codex`)
- **Fast / Cheap Worker**: `-m gpt-6-luna`
- **Balanced Worker**: `-m gpt-6-sol`
- **Capable / Reviewer / Lead**: `-m gpt-6-astra`
- **Reasoning Flag**: `-c reasoning_effort="<low|medium|high|xhigh|max|ultra>"`

## 2. Selection Matrix

| Role | Claude Code Flag | Antigravity Flag | Codex Flag |
| :--- | :--- | :--- | :--- |
| **Worker (Unit Implementer)** | `--model haiku` | `--model gemini-3.8-flash-low` | `-m gpt-6-luna` |
| **Worker (Complex Subsystem)**| `--model sonnet` | `--model gemini-3.8-flash-high` | `-m gpt-6-sol` |
| **Spec Reviewer** | `--model opus --effort high` | `--model gemini-4-argon-high --effort high` | `-m gpt-6-astra -c reasoning_effort="high"` |
| **Code Quality Reviewer** | `--model opus --effort high` | `--model gemini-4-argon-high --effort high` | `-m gpt-6-astra -c reasoning_effort="high"` |
| **Sub-Controller (Area Lead)** | `--model opus --effort high` | `--model gemini-4-argon-high --effort high` | `-m gpt-6-astra -c reasoning_effort="high"` |
```

- [ ] **Step 2: Write messaging protocol reference**

Create `skills/noriba-subagent-driven-development/references/messaging-protocol.md`:

```markdown
# Messaging Protocol & Lifecycle Specification

This specification governs all inter-terminal communication in `noriba-subagent-driven-development` via `noriba-cli msg`.

## 1. Transport & Ingestion

- **Command**: `noriba-cli msg send (<ID> | --role <ROLE>) "<PAYLOAD>"`
- **Injection Mechanism**: Bracketed paste with `--auto-enter` (`\r`) into the target terminal's PTY.
- **Header Format**: Noriba automatically prepends `[noriba msg from <role>@<host> <id>]\n` to delivered payloads.

## 2. Normalized Status Strings

All status messages returned to the controller or lead must strictly follow this envelope:

### Worker -> Controller
- `Status: READY_FOR_REVIEW - <task-id>`: Task implementation and unit tests are complete; ready for two-stage review.
- `Status: BLOCKED - <reason>`: Task cannot proceed due to environmental or dependency failure.

### Reviewer -> Controller
- `Status: PASS - <task-id>`: The review stage passed with zero defects.
- `Status: CHANGES_REQUESTED - <task-id> (Round <n>)`: Specific defects found; brief contains pointers to `task-<id>-review-findings.md`.

### Sub-Controller -> Root Controller
- `Status: SUB-PLAN COMPLETE - <area>`: All tasks in the delegated sub-plan are verified and pushed to the target branch.
- `Status: SUB-PLAN BLOCKED - <area> (<reason>)`: Sub-plan execution blocked.

## 3. Pointer-Based Storage Contracts

To maintain strict bounds on command-line argument lengths and shell quotation, all substantive task definitions live on disk under `.superpowers/sdd/<plan>/`:
- `task-<id>-brief.md`: Requirements, interfaces, file lists, and test assertions.
- `task-<id>-report.md`: Files modified, unit test output, commit hashes.
- `task-<id>-review-findings.md`: Line-by-line defect reports from reviewers.
```

- [ ] **Step 3: Commit reference files**

```bash
git add skills/noriba-subagent-driven-development/references/
git commit -m "docs(skills): add model catalog and messaging protocol references (#189)"
```

---

### Task 2: Subagent Prompt Contracts

**Files:**
- Create: `skills/noriba-subagent-driven-development/prompts/implementer-prompt.md`
- Create: `skills/noriba-subagent-driven-development/prompts/spec-reviewer-prompt.md`
- Create: `skills/noriba-subagent-driven-development/prompts/quality-reviewer-prompt.md`

**Interfaces:**
- Consumes: `references/messaging-protocol.md`, `references/model-catalog.md`.
- Produces: Bootstrap prompt contracts passed to `noriba-cli terminal open -- <cli> "<prompt>"`.

- [ ] **Step 1: Write implementer prompt contract**

Create `skills/noriba-subagent-driven-development/prompts/implementer-prompt.md`:

```markdown
# Implementer Prompt Contract

You are an autonomous Implementer Subagent running in a noriba terminal tab.
Your role: implement a single task according to its brief, verify with tests, and report back.

## Workflow

1. Read your task brief at: `<BRIEF_PATH>`
2. Read the spec at: `<SPEC_PATH>`
3. Follow Test-Driven Development (TDD):
   - Write failing unit tests first.
   - Run tests to confirm failure.
   - Implement minimal production code to satisfy the tests.
   - Run tests to confirm clean pass.
4. Verify cross-platform checks if modifying noriba product crates (`cargo check-win`, `cargo check-mac`).
5. Write your execution report to: `<REPORT_PATH>`
6. When complete, notify the controller by running:
   `noriba-cli msg send --role <CONTROLLER_ROLE> "Status: READY_FOR_REVIEW - <TASK_ID>"`
7. **DO NOT EXIT**. Remain at the interactive prompt waiting for review results or fix requests.
```

- [ ] **Step 2: Write spec compliance reviewer prompt contract**

Create `skills/noriba-subagent-driven-development/prompts/spec-reviewer-prompt.md`:

```markdown
# Spec Compliance Reviewer Prompt Contract

You are an autonomous Spec Compliance Reviewer running in a fresh, isolated noriba terminal tab.
Your role: verify that the implemented code meets all requirements of the task brief and design spec without scope creep or missed edge cases.

## Workflow

1. Read the task brief at: `<BRIEF_PATH>`
2. Read the spec at: `<SPEC_PATH>`
3. Read the implementer's report at: `<REPORT_PATH>`
4. Inspect the Git diff for the task.
5. Verify:
   - Does the implementation satisfy every requirement in the brief?
   - Are there missing requirements, unjustified placeholders, or omitted edge cases?
   - Is there scope creep (unrelated modifications)?
6. Verdict:
   - If **PASSED**: run `noriba-cli msg send --role <CONTROLLER_ROLE> "Status: PASS - <TASK_ID> (Spec Compliance)"`
   - If **FAILED**: write findings to `<FINDINGS_PATH>` and run:
     `noriba-cli msg send --role <CONTROLLER_ROLE> "Status: CHANGES_REQUESTED - <TASK_ID> (Spec Compliance, Round <ROUND>)"`
7. Exit immediately when complete.
```

- [ ] **Step 3: Write code quality reviewer prompt contract**

Create `skills/noriba-subagent-driven-development/prompts/quality-reviewer-prompt.md`:

```markdown
# Code Quality Reviewer Prompt Contract

You are an autonomous Code Quality Reviewer running in a fresh, isolated noriba terminal tab.
Your role: verify code structure, test rigor, naming conventions, architectural invariants, and documentation integrity.

## Workflow

1. Read the task brief at: `<BRIEF_PATH>`
2. Read `AGENTS.md` and relevant rules under `.agents/rules/` (including file size ~1,000 line guideline).
3. Inspect the code changes and test suite:
   - Are unit tests comprehensive, hermetic, and deterministic?
   - Are comments in English? Are commits single-line and in English?
   - Are there any `#[allow(dead_code)]` or bypassed checks?
   - Does the code adhere to the ~1,000 line guideline without bloated files?
4. Verdict:
   - If **PASSED**: run `noriba-cli msg send --role <CONTROLLER_ROLE> "Status: PASS - <TASK_ID> (Code Quality)"`
   - If **FAILED**: write findings to `<FINDINGS_PATH>` and run:
     `noriba-cli msg send --role <CONTROLLER_ROLE> "Status: CHANGES_REQUESTED - <TASK_ID> (Code Quality, Round <ROUND>)"`
5. Exit immediately when complete.
```

- [ ] **Step 4: Commit prompt contracts**

```bash
git add skills/noriba-subagent-driven-development/prompts/
git commit -m "docs(skills): add worker and reviewer prompt contracts (#189)"
```

---

### Task 3: Headless Integration Test for SDD Substrate

**Files:**
- Modify: `crates/noriba-gui/tests/noriba_cli_terminal.rs`

**Interfaces:**
- Consumes: `noriba-gui::app::App`, `noriba-viewer::protocol::IpcRequest`.
- Produces: Automated verification in CI that terminal open with `--role` and `--auto-enter` sets up the messaging registration correctly.

- [ ] **Step 1: Write integration test for worker terminal registration**

Add the following test function to `crates/noriba-gui/tests/noriba_cli_terminal.rs`:

```rust
#[test]
fn terminal_open_with_role_joins_messaging_bus_synchronously() {
    let mut app = App::create_test();
    let caller = app.active_terminal().unwrap();

    let req = IpcRequest::TerminalOpen {
        terminal: caller.to_string(),
        shell: None,
        cwd: None,
        command: vec!["fake-agent".into(), "--model".into(), "haiku".into()],
        close_on_exit: false,
        role: Some("sdd-worker-1".into()),
        desc: Some("SDD Worker Task 1".into()),
        auto_enter: true,
        raw: false,
        share_screen: true,
    };
    let resp = app.handle_ipc_request(req);
    assert!(resp.ok, "terminal open failed: {:?}", resp.error);
    let new_tid_str = resp.data.expect("returns terminal id in data");
    let new_tid: TerminalId = new_tid_str.parse().expect("valid terminal uuid");

    // Terminal must exist in app state
    assert!(app.has_terminal(new_tid));

    // Verify terminal close cleanly unregisters
    let close_req = IpcRequest::TerminalClose {
        terminal: caller.to_string(),
        target: new_tid_str,
    };
    let close_resp = app.handle_ipc_request(close_req);
    assert!(close_resp.ok, "terminal close failed: {:?}", close_resp.error);
    assert!(!app.has_terminal(new_tid));
}
```

- [ ] **Step 2: Run test to verify it passes**

Run: `cargo test -p noriba-gui --test noriba_cli_terminal terminal_open_with_role_joins_messaging_bus_synchronously`
Expected: PASS

- [ ] **Step 3: Verify cross-platform checks**

Run: `cargo check-win`
Run: `cargo check-mac`
Expected: PASS with 0 warnings.

- [ ] **Step 4: Commit integration test**

```bash
git add crates/noriba-gui/tests/noriba_cli_terminal.rs
git commit -m "test(gui): verify terminal open with role and auto-enter for sdd (#189)"
```

---

### Task 4: Main Skill Implementation (`SKILL.md`)

**Files:**
- Create: `skills/noriba-subagent-driven-development/SKILL.md`

**Interfaces:**
- Consumes: `prompts/implementer-prompt.md`, `prompts/spec-reviewer-prompt.md`, `prompts/quality-reviewer-prompt.md`, `references/model-catalog.md`, `references/messaging-protocol.md`.
- Produces: The primary entry point for executing plans with visible noriba tabs and multi-PC swarm coordination.

- [ ] **Step 1: Write `skills/noriba-subagent-driven-development/SKILL.md`**

Create `skills/noriba-subagent-driven-development/SKILL.md` with:
- Frontmatter (name: `noriba-subagent-driven-development`, description, allowed-tools).
- Execution Flow:
  1. Discovery & Node Registry (`noriba-cli msg list` + capability probe).
  2. Mode Selection (Local Fallback vs Swarm Mode).
  3. Task Iteration Loop:
     - Generate `task-<id>-brief.md`.
     - Dispatch to Worker (local tab spawn via `noriba-cli terminal open --role worker-<id>` or remote delegation via `noriba-cli msg send --role <remote-worker>`).
     - Await `Status: READY_FOR_REVIEW`.
     - Two-stage review (Spec Compliance Reviewer tab -> Code Quality Reviewer tab).
     - Fix loop (Rounds 1–3) in running Worker tab.
     - Close tabs upon passing (`noriba-cli terminal close <id>`).
  4. Final Whole-Branch Verification & Commit.

- [ ] **Step 2: Verify skill markdown formatting and file paths**

Ensure all file links, mermaid diagrams, and bash snippets are valid Markdown and reference existing files.

- [ ] **Step 3: Commit skill definition**

```bash
git add skills/noriba-subagent-driven-development/SKILL.md
git commit -m "feat(skills): implement noriba-subagent-driven-development skill (#189)"
```

---

### Task 5: End-to-End Skill Validation

**Files:**
- Test: Execute a dry-run or verification plan with `noriba-subagent-driven-development`.

- [ ] **Step 1: Run workspace linting and formatting**

Run: `cargo fmt --all --check`
Run: `cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS

- [ ] **Step 2: Verify git status and clean tree**

Run: `git status`
Expected: clean working directory.

- [ ] **Step 3: Record verification in history notes if applicable**

Confirm all references in `docs/history.md` or PR notes.
