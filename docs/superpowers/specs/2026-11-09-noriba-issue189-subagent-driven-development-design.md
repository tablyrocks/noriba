# Design Spec: noriba-subagent-driven-development Skill

- **Date:** 2026-11-09
- **Issue:** [#189](https://github.com/tablyrocks/noriba/issues/189)
- **Status:** Approved
- **Authors:** 洋一郎さん, Antigravity
- **Target:** A dedicated, reusable subagent-driven development skill (`noriba-subagent-driven-development`) running on top of noriba's native terminal management (`noriba-cli terminal open/close`) and inter-terminal peer-to-peer encrypted messaging (`noriba-cli msg send`).

---

## 1. Background & Motivation

Current multi-agent development workflows (such as `superpowers:subagent-driven-development`) rely on the AI harness's built-in subagent tool (e.g. Claude Code's `Task` tool or Antigravity's `invoke_subagent`). While functional, these built-in harnesses present significant constraints:

1. **Black-box execution**: Subagent processes run silently in the background without real-time visible terminal output, hindering developer observation.
2. **Context discard between turns**: Background subagent processes exit on each turn, discarding session history and making iterative fix loops (Rounds 1–3) costly, as subsequent rounds must re-analyze the entire context from scratch.
3. **Single-machine process confinement**: Built-in subagents can only run locally on the current machine, preventing developers from distributing heavy compilation/test workloads or delegating OS-specific tasks (e.g. macOS Metal/AppKit vs Windows Direct2D/ConPTY) across physical machines on the LAN.

noriba provides native terminal orchestration (`noriba-cli terminal open / close`) and inter-terminal P2P encrypted messaging (`noriba-cli msg send`). By establishing noriba as the substrate for subagent-driven development, we enable:
- Transparent supervision in visible tabs.
- Context-preserving fix loops across rounds 1–3 in running sessions.
- Multi-CLI model tiering (fast/cheap workers, capable/reasoning reviewers).
- Dynamic topology discovery and distributed swarm orchestration across heterogeneous physical machines (Windows and macOS).

---

## 2. Spike Verification Summary (Physical Evidence)

Two consecutive exploratory physical spikes verified the feasibility of this architecture:

### 2.1 Local SDD Lifecycle Verification (2026-11-08)
- **Report**: [`docs/superpowers/spikes/2026-11-08-noriba-subagent-driven-development-spike.md`](../spikes/2026-11-08-noriba-subagent-driven-development-spike.md)
- **Findings**: Verified the complete lifecycle with Claude Code (`haiku`) in a spawned tab (`noriba-cli terminal open`). Turn 1 autonomous execution succeeded; Turn 2 fix request was delivered via `noriba-cli msg send` with bracketed paste and `--auto-enter`; the worker retained memory of Turn 1 and applied the fix; the controller closed the tab cleanly via `noriba-cli terminal close`.

### 2.2 Cross-Machine Distributed Swarm Spike (2026-11-09)
- **Report**: [`docs/superpowers/spikes/2026-11-09-cross-machine-subagent-spike.md`](../spikes/2026-11-09-cross-machine-subagent-spike.md)
- **Findings**: Verified P2P encrypted orchestration across the LAN between **Windows 11** (`DANDY`) and **macOS** (`penkichi-5839` on Apple M1 Pro). The Windows controller discovered the Mac terminal via `msg list`, dispatched an environment capability probe over encrypted TCP (port 61363), and the Mac agent autonomously ran shell introspection and returned specs (`macOS 27.0.1 arm64, Apple M1 Pro, main`) with zero human intervention.

---

## 3. System Architecture & Topology

### 3.1 Roles and Responsibilities

```
                     ┌──────────────────────────────┐
                     │ Root Controller (司令総督)   │
                     │ ・Overall Plan Coordination  │
                     │ ・Topology & Node Registry   │
                     └──────────────┬───────────────┘
                                    │ Milestone / Sub-Plan Delegation
              ┌─────────────────────┴─────────────────────┐
              ▼                                           ▼
┌──────────────────────────────┐            ┌──────────────────────────────┐
│ Local Sub-Controller (Win)   │            │ Remote Sub-Controller (Mac)  │
│ ・Area Lead (e.g. Win UI)    │            │ ・Area Lead (e.g. Mac Metal) │
│ ・Local Worker/Reviewer Tabs │            │ ・Local Worker/Reviewer Tabs │
└──────────────┬───────────────┘            └──────────────┬───────────────┘
               │                                           │
        ┌──────┴──────┐                             ┌──────┴──────┐
        ▼             ▼                             ▼             ▼
   [Worker 1]    [Reviewer 1]                  [Worker 2]    [Reviewer 2]
```

1. **Root Controller**: Runs in the user's primary interactive session. Discovers compute resources, manages plan execution, and coordinates sub-controllers and direct workers.
2. **Sub-Controller (Area Lead)**: For large, cross-platform tasks, the Root Controller can delegate a sub-plan (`subplan-<area>.md`) to a Sub-Controller running on another node (or locally). The Sub-Controller manages its own local worker and reviewer tabs, reporting back only when the entire milestone is complete.
3. **Implementer (Worker)**: Responsible for code edits and unit tests for a specific task. Stays active in its terminal tab across fix loops (rounds 1–3) to preserve reasoning memory.
4. **Reviewer (Spec Compliance & Code Quality)**: Spawned in fresh, independent tabs with high-tier reasoning models to maintain 100% strict context isolation.

### 3.2 Adaptive Execution Modes

| Feature | Local-Only Mode (Fallback) | Distributed Swarm Mode |
| :--- | :--- | :--- |
| **Trigger** | No remote peers detected on LAN | LAN peers detected via `noriba-cli msg list` |
| **Worker Launch** | Local tabs via `noriba-cli terminal open` | Remote pre-joined roles (e.g. `mac-worker`) or remote Sub-Controllers |
| **Reviewer Launch**| Local tabs via `noriba-cli terminal open` | Local or remote reviewer roles |
| **Code Sync** | Shared local filesystem (zero overhead) | Git topic branch (`git push` -> worker `git pull` -> execute -> push) |

---

## 4. Multi-CLI Model Catalog & Reasoning Configuration

The skill detects the host agent CLI environment (or accepts an explicit override) and maps tasks to appropriate model tiers:

| AI CLI | Worker (Cheap / Mid) | Reviewer & Lead (Capable) | Reasoning Effort Flag |
| :--- | :--- | :--- | :--- |
| **Claude Code** (`claude`) | `--model haiku`<br>`--model sonnet` | `--model opus` | `--effort <low\|medium\|high>` |
| **Antigravity** (`agy`) | `--model gemini-3.8-flash-low`<br>`--model gemini-3.8-flash-high` | `--model gemini-4-argon-high` | `--effort <low\|medium\|high>` |
| **Codex CLI** (`codex`) | `-m gpt-6-luna`<br>`-m gpt-6-sol` | `-m gpt-6-astra` | `-c reasoning_effort="..."` |

---

## 5. Turn Lifecycle & Messaging Protocol

### 5.1 Pointer-Based Handoff Contracts
To prevent OS argument length limits and shell escaping bugs, all prompts reference Markdown briefs on disk:
- **Task Brief**: `.superpowers/sdd/<plan>/task-<id>-brief.md`
- **Task Report**: `.superpowers/sdd/<plan>/task-<id>-report.md`
- **Review Findings**: `.superpowers/sdd/<plan>/task-<id>-review-findings.md`

### 5.2 Turn Lifecycle Sequence

```mermaid
sequenceDiagram
    autonumber
    actor Controller as Controller
    participant Worker as Worker Tab
    participant Reviewer as Reviewer Tab

    Note over Controller: Write task-N-brief.md
    Controller->>Worker: terminal open --role worker-N (bootstrap prompt)
    Note over Worker: Autonomous execution & unit tests
    Worker->>Controller: msg send --role controller "Status: READY_FOR_REVIEW"
    
    Controller->>Reviewer: terminal open --role reviewer-N (review prompt)
    Note over Reviewer: Independent review (Spec & Quality)
    
    alt Changes Requested (Fix Loop Rounds 1-3)
        Reviewer->>Controller: msg send "Status: CHANGES_REQUESTED"
        Controller->>Worker: msg send "Fix Round 1: ..." (injected into running tab)
        Note over Worker: Retains memory, applies fixes, re-tests
        Worker->>Controller: msg send "Status: READY_FOR_REVIEW"
    else Review Passed (All PASS)
        Reviewer->>Controller: msg send "Status: PASS"
        Controller->>Reviewer: terminal close
        Controller->>Worker: terminal close
    end
```

### 5.3 Normalized Status Strings
- `Status: READY_FOR_REVIEW - <task-id>`
- `Status: PASS - <task-id>`
- `Status: CHANGES_REQUESTED - <task-id> (Round <n>)`
- `Status: SUB-PLAN COMPLETE - <area>`
- `Status: BLOCKED - <reason>`

---

## 6. Repository & File Layout

All skill files are managed cleanly within the `noriba` repository under `skills/`:

```text
skills/
└── noriba-subagent-driven-development/
    ├── SKILL.md                     # Skill entry point, lifecycle rules, commands
    ├── prompts/
    │   ├── implementer-prompt.md    # Worker contract and bootstrap instructions
    │   ├── spec-reviewer-prompt.md  # Spec compliance reviewer contract
    │   └── quality-reviewer-prompt.md # Code quality & noriba rules reviewer contract
    └── references/
        ├── model-catalog.md         # Active model catalog and CLI flags
        └── messaging-protocol.md    # Normalized status codes and messaging formats
```

---

## 7. Superpowers Integration

When `writing-plans` completes inside a noriba terminal (detected via `NORIBA_TERMINAL_ID`), the execution prompt provides `noriba-subagent-driven` as the top recommended choice:

```markdown
Plan complete and saved to `docs/superpowers/plans/<filename>.md`. Execution options:

1. **noriba Subagent-Driven (Recommended in noriba)** 🌟
   - Visible tabs with real-time feedback
   - Context-preserving fix loops across rounds 1-3
   - Hierarchical & multi-PC swarm support (Windows ⇄ macOS)
   - REQUIRED SUB-SKILL: `noriba-subagent-driven-development`

2. **Built-in Subagent-Driven (superpowers standard)**
   - Background subagents via native harness (Task / invoke_subagent)
   - REQUIRED SUB-SKILL: `superpowers:subagent-driven-development`

3. **Inline Execution**
   - Execute tasks in this session using executing-plans
   - REQUIRED SUB-SKILL: `superpowers:executing-plans`
```

---

## 8. Verification & Test Plan

1. **Integration Test Suite**:
   - Extend `crates/noriba-gui/tests/noriba_cli_terminal.rs` to verify terminal spawn, bootstrap command execution, messaging injection, and clean teardown with no resource leaks.
2. **End-to-End Skill Run**:
   - Execute a real test plan using `noriba-subagent-driven-development`, validating Worker spawn, Reviewer two-stage validation, fix loop round 1, and automated tab teardown upon passing.
