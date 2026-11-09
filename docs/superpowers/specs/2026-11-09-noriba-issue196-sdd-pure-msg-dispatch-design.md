# Issue #196: Pure Messaging Dispatch in Subagent-Driven Development Design Specification

## 1. Background & Motivation

In `noriba-subagent-driven-development`, subagents (implementers, spec compliance reviewers, and code quality reviewers) execute inside native `noriba` terminal tabs.

Previously, the bootstrap prompt for a subagent was passed as a trailing command-line argument when invoking `noriba-cli terminal open`:
```bash
# Previous approach: Prompt passed in CLI launch command
noriba-cli terminal open --role worker-1 -- claude --model sonnet --effort low --dangerously-skip-permissions "<bootstrap-prompt>"
```

### Problems with CLI Launch Prompts
1. **CLI Engine Incompatibilities**:
   - Claude Code (`claude`) accepts an optional positional string argument as the prompt.
   - Antigravity CLI (`agy`) strictly rejects positional arguments (`Error: unexpected argument ... Prompts are read only from -p, -i, or stdin`), requiring `-i "<prompt>"`.
   - OpenAI Codex CLI (`codex`) has its own positional / flag syntax.
   Forcing initial prompts into the CLI launch command introduces tool-specific argument parsing friction.
2. **Shell Escaping & Argument Length Hazards**:
   - Embedding multi-line prompts or prompts with backticks, quotation marks, and Unicode inside shell command arguments frequently causes syntax errors or argument clipping, particularly on Windows PowerShell and cmd.
3. **Bypassing the Messaging Bus**:
   - `noriba` was purpose-built with a high-performance, P2P encrypted terminal messaging bus (`noriba-cli msg`).
   - Passing prompts via process CLI arguments bypassed this bus for the first turn, breaking message auditability and provenance headers (`[noriba msg from <role>@<host> <id>]`).

## 2. Architectural Design: Pure Messaging Dispatch

In this redesign, **100% of inter-agent communication is conducted via `noriba-cli msg send`**.

### 2.1 Two-Step Subagent Activation
Subagent invocation is decoupled into two clean, standardized steps:

1. **Step 1: Process Launch (No Prompt)**:
   Launch the terminal session with the agent's model selection and permission flags only:
   ```bash
   WORKER_TID=$(noriba-cli terminal open --role "worker-<id>" --desc "Worker Task <id>" -- <ENGINE_CMD>)
   ```
   *Examples*:
   - Claude Code: `claude --model sonnet --effort low --dangerously-skip-permissions`
   - Antigravity CLI: `agy --model gemini-3.8-flash-low --effort low --dangerously-skip-permissions`
   - OpenAI Codex: `codex -m gpt-6-sol -c reasoning_effort="low" --dangerously-bypass-approvals-and-sandbox`

2. **Step 2: Prompt Dispatch via Bus**:
   Immediately send the task instruction to the newly joined role via `noriba-cli msg send`:
   ```bash
   noriba-cli msg send --role "worker-<id>" "You are worker-<id> implementing Task <id>. Read .superpowers/sdd/<plan>/task-<id>-brief.md, implement using TDD, verify tests, commit, write task-<id>-report.md, and reply with 'Status: READY_FOR_REVIEW - <id>'."
   ```

### 2.2 Guarantees & Invariants
- **Synchronous Role Registration**: `noriba-cli terminal open --role <ROLE>` registers the session on the local messaging bus *before* the CLI command exits. This prevents delivery race conditions when `noriba-cli msg send` is executed immediately after.
- **Automatic Submission (`--auto-enter`)**: `terminal open --role <ROLE>` automatically enables `--auto-enter` on the new terminal session. Messages injected into the terminal's PTY are submitted automatically into the agent's interactive prompt.
- **Reviewer Lifecycle**:
  Reviewer tabs are launched cleanly without `--close-on-exit` or with `--close-on-exit` (if running a one-shot turn):
  ```bash
  noriba-cli terminal open --role "reviewer-spec-<id>" --desc "Spec Reviewer Task <id>" -- <ENGINE_CMD>
  noriba-cli msg send --role "reviewer-spec-<id>" "You are reviewer-spec-<id> conducting Spec Compliance Review for Task <id>..."
  ```
  After review completion, the controller closes the reviewer tab with `noriba-cli terminal close <id>`.

## 3. Component Updates

1. **`skills/noriba-subagent-driven-development/SKILL.md`**:
   - Update Turn Lifecycle sequence diagram.
   - Update Step 1.2 (Worker Dispatch) to spawn the bare process and send the prompt via `noriba-cli msg send`.
   - Update Step 1.4 (Spec Reviewer Dispatch) and Step 1.6 (Quality Reviewer Dispatch) to use pure messaging.
2. **`skills/noriba-subagent-driven-development/references/model-catalog.md`**:
   - Remove `<prompt>` argument from all CLI engine invocation patterns.
   - Clarify that all CLI engines launch interactively without prompt flags, waiting for input from the messaging bus.
3. **`skills/noriba-subagent-driven-development/references/messaging-protocol.md`**:
   - Document bootstrap prompt delivery as Message Type 1 on the messaging bus.
4. **Prompt Templates (`prompts/*.md`)**:
   - Clarify bootstrap expectations so agents expect instructions arriving as `[noriba msg from controller@<host> <id>]`.
5. **Skill Synchronization**:
   - Synchronize all changes to `~/.gemini/config/skills/noriba-subagent-driven-development/`.
