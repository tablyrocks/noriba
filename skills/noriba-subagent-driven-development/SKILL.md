---
name: noriba-subagent-driven-development
description: "Execute implementation plans using noriba terminal tabs (noriba-cli terminal open/close) and P2P messaging (noriba-cli msg send) for visible, context-preserving, and LAN-distributed subagent development."
argument-hint: "<plan-file-path> [--unattended <answers-file>]"
allowed-tools: Bash(noriba-cli *), Bash(git *), Bash(gh *)
---

# noriba Subagent-Driven Development

`noriba-subagent-driven-development` executes software implementation plans by orchestrating autonomous subagents (implementers and reviewers) inside native **noriba** terminal tabs. It leverages noriba's native terminal lifecycle management (`noriba-cli terminal open/close`) and inter-terminal peer-to-peer encrypted messaging (`noriba-cli msg send`).

The skill is project-agnostic: it works in any repository opened in a noriba terminal, whatever its language or toolchain. Everything specific to the project being built (verification commands, coding conventions, rule files, security focus, QA artifacts, PR conventions) is discovered from that project's own instructions in Phase 0 and recorded in a **Project Profile** that every subagent reads; nothing project-specific is hard-coded here.

---

## 1. Core Principles

1. **Visible Tabs for Transparent Supervision**: Subagents do not execute in silent background black-boxes. Every implementer, reviewer, and sub-controller runs in a dedicated, visible tab in noriba, allowing real-time developer inspection of ANSI terminal output, compiler diagnostics, and live logs. In SDD orchestration, all subagent tabs are spawned with `--background` so that newly created tabs do not steal active focus from the developer's working terminal.
2. **Context Preservation in Fix Loops**: Implementer worker sessions remain alive and interactive across review fix cycles (Rounds 1–3). When reviewers report defects, fixes are injected directly into the running worker tab via `noriba-cli msg send`, preserving reasoning memory and eliminating costly context reconstructions.
3. **Strict Context Isolation for Two-Stage Reviews**: Spec Compliance and Code Quality reviews are conducted in freshly spawned, independent tabs using top-tier reasoning models. Reviewers evaluate code strictly against disk-backed briefs and Git diffs without inheriting the worker's conversational bias.
4. **Adaptive Execution (Local Fallback vs Distributed Swarm)**: Operates seamlessly on a single workstation via local tabs, or scales across heterogeneous physical workstations over the LAN (e.g. Windows 11 host ⇄ macOS Apple Silicon host) when peers are detected on the noriba messaging bus.
5. **Hierarchical Orchestration with Sub-Controllers**: For large multi-milestone or cross-platform architectures, the Root Controller can delegate localized sub-plans to Sub-Controllers (Area Leads), decentralizing execution while preserving unified progress tracking.
6. **Strict Cost Controls & Mandatory Model Tiering**: Subagents must never be spawned without an explicit model flag. Multi-turn implementation loops are constrained to fast, low-cost models at low reasoning effort, while deep single-turn evaluation is reserved for capable reasoning models at high effort. The exact model of each engine and role comes from the [Model Catalog](references/model-catalog.md), never from memory.
7. **Data Privacy & Training Boundaries**: Phase 0 enforces a mandatory human gate to assess Work vs Non-Work context. Consumer tiers that train on user inputs (e.g. Google AI Pro) are strictly excluded on work-related tasks, while child subagent CLI engines are decoupled from the parent controller.
8. **Three-Phase Quality Lifecycle**: Execution proceeds strictly through three disciplined phases: Phase 1 (Per-Task Loops) -> Phase 2 (Final Whole-Branch Review) -> Phase 3 (Finish & Human Integration Gate).
9. **Zero Autonomous Merge Invariant**: The agent must NEVER autonomously merge pull requests into `main` or any protected branch. All branch integration decisions belong exclusively to the human partner.
10. **Strict Terminal Lifecycle Teardown**: The controller takes explicit ownership of terminal lifecycles. Reviewer tabs are closed immediately upon receiving a verdict (`PASS` or `CHANGES_REQUESTED`) via `noriba-cli terminal close "$REVIEWER_TID"`. Worker tabs are closed immediately upon passing Stage 2 review. The controller must never rely on `--close-on-exit` alone because interactive CLI engines remain alive at the prompt after sending messages.
11. **Direct Terminal ID Delivery**: To prevent role collisions and eliminate ghost tabs when multiple tabs share identical roles or iterate quickly, all message dispatches to subagents target the captured terminal UUID directly (`noriba-cli msg send "$TID"`).
12. **Active Watchdog Protection**: The controller must never wait passively indefinitely for subagent messages. It runs an active 60-second watchdog monitoring disk handoff files (`task-<id>-report.md`, findings files) and terminal liveliness. When a definitive status line is present on disk, it auto-advances; if total silence exceeds 5 minutes, it escalates to the human partner.

---

## 2. Architecture & Lifecycle

### Turn Lifecycle Sequence

```mermaid
sequenceDiagram
    autonumber
    actor Controller as Controller (Root / Lead)
    participant Worker as Worker Tab (Implementer)
    participant Reviewer as Reviewer Tab (Fresh Session)
    actor Human as Human Partner

    Note over Controller: Phase 1: Task Iteration Loop
    Note over Controller: Write task-id-brief.md & init progress.md
    Controller->>Worker: noriba-cli terminal open --background (bare launch, capture WORKER_TID)
    Controller->>Worker: noriba-cli msg send "$WORKER_TID" (bootstrap prompt)
    Note over Worker: Autonomous TDD & unit test execution
    Worker->>Controller: msg send (Status: READY_FOR_REVIEW)
    
    Controller->>Reviewer: noriba-cli terminal open --background (bare launch, capture REVIEWER_TID)
    Controller->>Reviewer: noriba-cli msg send "$REVIEWER_TID" (review brief & diff)
    Note over Reviewer: Verify requirements & diff against brief
    alt Changes Requested (Fix Loop Rounds 1-3)
        Reviewer->>Controller: msg send (Status: CHANGES_REQUESTED)
        Controller->>Reviewer: noriba-cli terminal close "$REVIEWER_TID"
        Controller->>Worker: noriba-cli msg send "$WORKER_TID" (Fix findings injected into running tab)
        Note over Worker: Retains memory, fixes code, re-tests
        Worker->>Controller: msg send (Status: READY_FOR_REVIEW)
    else Spec Compliance Passed
        Reviewer->>Controller: msg send (Status: PASS)
        Controller->>Reviewer: noriba-cli terminal close "$REVIEWER_TID"
    end

    Controller->>Reviewer: noriba-cli terminal open --background (bare launch, capture REVIEWER_TID)
    Controller->>Reviewer: noriba-cli msg send "$REVIEWER_TID" (quality review brief)
    Note over Reviewer: Verify invariants, lint, rules & tests
    alt Changes Requested
        Reviewer->>Controller: msg send (Status: CHANGES_REQUESTED)
        Controller->>Reviewer: noriba-cli terminal close "$REVIEWER_TID"
        Controller->>Worker: noriba-cli msg send "$WORKER_TID" (Fix findings injected into running tab)
        Note over Worker: Retains memory, fixes code, re-tests
        Worker->>Controller: msg send (Status: READY_FOR_REVIEW)
    else Code Quality Passed
        Reviewer->>Controller: msg send (Status: PASS)
        Controller->>Reviewer: noriba-cli terminal close "$REVIEWER_TID"
        Controller->>Worker: noriba-cli terminal close "$WORKER_TID"
        Note over Controller: Ledger: Task complete
    end

    Note over Controller: Phase 2: Final Whole-Branch Review
    Controller->>Reviewer: noriba-cli terminal open --background (capture FINAL_REVIEWER_TID)
    Controller->>Reviewer: noriba-cli msg send "$FINAL_REVIEWER_TID" (MERGE_BASE..HEAD diff & brief)
    Note over Reviewer: Holistic architecture, project rules & verification gates
    Reviewer->>Controller: msg send (Status: PASS - whole-branch)
    Controller->>Reviewer: noriba-cli terminal close "$FINAL_REVIEWER_TID"

    Note over Controller: Phase 3: Finish & Human Integration Gate
    Note over Controller: Terminal Cleanup Sweep (ensure only controller remains)
    Note over Controller: Collect rulings from progress.md
    Controller->>Human: Present rulings & 3 options (Merge / PR / Keep)
    Note over Controller,Human: STOP & WAIT INDEFINITELY (Zero Autonomous Merge)
```

### Roles Breakdown

| Role | Responsibility | Execution Environment |
| :--- | :--- | :--- |
| **Root Controller** | Overall plan orchestration, topology discovery, node registry, task dispatching, whole-branch review, and human integration gate. | Primary interactive shell in noriba. |
| **Sub-Controller (Area Lead)** | Milestone or subsystem sub-plan coordination (e.g. platform-specific subsystem or major module). | Dedicated controller tab on local or remote node. |
| **Implementer (Worker)** | Test-driven implementation of a single task, the Project Profile's verification commands, and report generation. | Long-running terminal tab (kept open during fix loops). |
| **Spec Compliance Reviewer** | Verification that code strictly adheres to requirements in task brief and design spec. | Fresh, isolated terminal tab (closed after review). |
| **Code Quality Reviewer** | Verification of code structure, tests, and the project's conventions, invariants and safety rules. | Fresh, isolated terminal tab (closed after review). |
| **Security Reviewer** | (Conditional, when the spec or plan requires it) Audit of the branch diff against the threats the spec declares and the Project Profile's security focus. | Fresh, isolated terminal tab with advanced reasoning model. |
| **Whole-Branch Reviewer** | Holistic evaluation of entire branch diff (`MERGE_BASE..HEAD`), architectural cohesion, and every verification gate in the Project Profile. | Fresh, isolated terminal tab with advanced reasoning model. |

---

## 3. Multi-CLI Model Catalog & Reasoning Tiering

This skill supports multiple AI CLI engines (`claude`, `agy`, `codex`) and matches model tiers and reasoning effort to task complexity. Model names change every few weeks, so this file names none of them: the [Model Catalog Reference](references/model-catalog.md) is the single source, and it gives one launch line per role for each engine:

| Launch line | Roles | Tier |
| :--- | :--- | :--- |
| `<WORKER_LAUNCH>` | Implementer (Worker) | Fast, low-cost model at low reasoning effort |
| `<REVIEWER_LAUNCH>` | Spec Compliance, Code Quality, Security and Whole-Branch Reviewers | Capable model at high reasoning effort |
| `<LEAD_LAUNCH>` | Sub-Controller (Area Lead) | Capable model at medium reasoning effort |

A launch line is the whole command after `--` in `noriba-cli terminal open` (the CLI, its model flag, its effort flag and its permission flags). Step 0.1 reads the catalog, copies the three lines of the chosen engine into `environment.md`, and every launch below runs them verbatim.

> [!CAUTION]
> **Mandatory Model Selection Rule**: Launching a subagent CLI without an explicit model flag is strictly prohibited. Relying on host defaults will cause unconstrained fallback to the most expensive model. Never write a model name from memory either: a retired name fails at launch, and only the catalog is kept current.

---

## 4. Messaging Protocol & Pointer Contracts

To eliminate operating system command line length limits and shell escaping errors, all substantive task handoffs rely on disk-backed pointer Markdown files under `.superpowers/sdd/<plan-name>/`:

- **Project Profile**: `.superpowers/sdd/<plan-name>/project-profile.md` (The project's rule files, verification commands, conventions, security focus, QA artifacts and PR conventions, discovered in Step 0.2).
- **Progress Ledger**: `.superpowers/sdd/<plan-name>/progress.md` (Ledger of completed tasks, commit hashes, and controller rulings).
- **Task Brief**: `.superpowers/sdd/<plan-name>/task-<id>-brief.md` (Scope, requirements, interfaces, files, assertions).
- **Execution Report**: `.superpowers/sdd/<plan-name>/task-<id>-report.md` (Files modified, unit test outputs, commit IDs).
- **Review Findings**: `.superpowers/sdd/<plan-name>/task-<id>-review-findings.md` (Line-by-line defect details and suggested remedies).
- **Final Whole-Branch Review Brief**: `.superpowers/sdd/<plan-name>/final-review-brief.md` (Branch diff range, commit log, spec links).
- **Final Review Findings**: `.superpowers/sdd/<plan-name>/final-review-findings.md` (Whole-branch defect list and remedies).
- **Security Review Findings**: `.superpowers/sdd/<plan-name>/security-review-findings.md` (Vulnerability findings and the security verdict, when Step 2.2 runs).
- **Terminal Registry**: `.superpowers/sdd/<plan-name>/terminals.txt` (One `<TID> <role>` line per auxiliary terminal the controller opened and has not closed yet).

### Prompt Placeholders

Each bootstrap message names the prompt contract to follow and gives the concrete value of every placeholder that contract uses:

| Placeholder | Value |
| :--- | :--- |
| `<PROFILE_PATH>` | `.superpowers/sdd/<plan-name>/project-profile.md` |
| `<BRIEF_PATH>` | `task-<id>-brief.md`, or `final-review-brief.md` for the whole-branch and security reviews |
| `<SPEC_PATH>` / `<PLAN_PATH>` | The design spec and implementation plan read in Step 0.2 |
| `<REPORT_PATH>` | `task-<id>-report.md` |
| `<FINDINGS_PATH>` | `task-<id>-review-findings.md`, `final-review-findings.md`, or `security-review-findings.md` |
| `<LEDGER_PATH>` | `progress.md` |
| `<TASK_ID>` / `<ROUND>` | The task id and the review round |
| `<MERGE_BASE>` / `<HEAD>` | The commits recorded in `final-review-brief.md` |
| `<CONTROLLER_ROLE>` | The controller's bus role (`controller`, or `controller-<area>` for a sub-controller) |

All paths above are under `.superpowers/sdd/<plan-name>/` unless stated otherwise.

### Terminal Registry

`noriba-cli terminal` has only `open` and `close`, so the controller cannot ask noriba which tabs it left open. It keeps its own record instead: every `noriba-cli terminal open` in this skill (worker, reviewers, sub-controller) is followed by registering the captured TID, and every `noriba-cli terminal close` by unregistering it. The controller's own terminal is never in the registry, so an empty registry means only the controller remains.

```bash
REG=.superpowers/sdd/<plan-name>/terminals.txt
# After: WORKER_TID=$(noriba-cli terminal open --background --role "worker-<id>" ...)
echo "$WORKER_TID worker-<id>" >> "$REG"
# After: noriba-cli terminal close "$WORKER_TID"
grep -v "^$WORKER_TID " "$REG" > "$REG.tmp"; mv "$REG.tmp" "$REG"
```

A `noriba-cli terminal close` that fails with `terminal not found: <TID>` means the tab is already gone (closed by hand or exited); unregister it like a successful close. Any other error leaves the entry in place and is reported to the human partner.

### Normalized Status Strings

All communications over `noriba-cli msg` must conform to normalized status envelopes:

- `Status: READY_FOR_REVIEW - <task-id>`: Worker signals implementation and unit tests are complete.
- `Status: PASS - <task-id> (<Review-Stage>)`: Reviewer signals that the designated review stage passed with zero defects.
- `Status: CHANGES_REQUESTED - <task-id> (<Review-Stage>, Round <n>)`: Reviewer signals defects were identified and recorded.
- `Status: PASS - whole-branch`: Whole-Branch Reviewer signals branch diff satisfies all specs and invariants.
- `Status: CHANGES_REQUESTED - whole-branch`: Whole-Branch Reviewer signals branch-level defects identified.
- `Status: PASS - security`: Security Reviewer signals the branch diff passed the security review.
- `Status: CHANGES_REQUESTED - security`: Security Reviewer signals vulnerabilities were identified and recorded.
- `Status: SUB-PLAN COMPLETE - <area>`: Sub-Controller signals that all tasks in its delegated scope are verified and merged.
- `Status: BLOCKED - <reason>`: Subagent signals an unrecoverable environment or dependency failure.

### Active File-Driven Watchdog Loop

Because messaging events over PTY paste may occasionally be dropped, delayed, or fail to wake an idle parent process, the controller must NEVER rely solely on passive event reception. While awaiting subagent completion (worker implementation, Stage 1/2 reviews, security review, whole-branch review), the controller runs an active polling watchdog:

1. **Check Interval**: 60 seconds.
2. **Monitored Targets**:
   - Primary Disk Artifact: Presence and last-modified timestamp of the relevant handoff artifact (`task-<id>-report.md`, `task-<id>-review-findings.md`, `security-review-findings.md`, `final-review-findings.md`).
   - Terminal & Bus Liveliness: Verification that the subagent's terminal ID still appears in the `ID` column of `noriba-cli msg list`. Subagent tabs are opened with `--role`, so they stay joined to the bus until their tab closes; a TID that has vanished from `msg list` while its handoff file shows no status line means the tab is gone. (`noriba-cli terminal` has only `open` and `close`; there is no `terminal list`.)
3. **Autonomous Auto-Detection Fallback**:
   - If the disk artifact contains an explicit terminal status envelope (`Status: READY_FOR_REVIEW`, `Status: PASS`, `Status: CHANGES_REQUESTED`), the controller treats the handoff as fully complete **even if no message was received on the bus**, immediately advancing to the next workflow step.
4. **Timeout Escalation**:
   - If 5 consecutive minutes elapse without any file modifications or status updates, and the subagent process remains unresponsive, the controller must pause execution, alert the human partner with diagnostic details (PID, TID, disk file state), and await manual instructions.

For complete protocol details, transport mechanisms, and bracketed paste behaviors, see the [Messaging Protocol Specification](references/messaging-protocol.md).

---

## 5. Execution Workflow

When invoked with an implementation plan (e.g. `/noriba-subagent-driven-development <plan-file-path>`), execute the following three disciplined phases:

### Unattended Mode

Invoked as `<plan-file-path> --unattended <answers-file>`, the skill runs with no human present, for a caller that starts a run and reads its result later. In unattended mode every point that asks or waits for the human resolves from the answers file, from a fixed rule in that file's gate table, or aborts; it never proceeds on a guess. Read [references/unattended-mode.md](references/unattended-mode.md) before Phase 0, validate the answers file as it describes, and follow its gate table at each step below that carries an *Unattended* note. Without `--unattended`, ignore those notes: every step applies as written.

### Phase 0: Setup, Plan Reading & Topology Discovery

#### Step 0.1: Work vs. Non-Work Privacy Assessment (Mandatory Human Gate)
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), rows "Privacy and engine" and "Stale catalog" and "Scratch ignore".
Before launching any subagent tabs or initializing topology, the Controller MUST ask the user:
> *"Is this task for Work (confidential / model training prohibited) or Non-Work (personal / OSS)?"*

- **If Work**:
  - Prohibit `agy` under consumer accounts (such as "Google AI Pro" where inputs train models).
  - Restrict subagent engines to zero-data-retention options (`claude` via commercial API / Enterprise, or `codex`).
- **If Non-Work / OSS**:
  - Permit `agy`, `claude`, and `codex`.
- **Engine Decoupling**: The child subagent CLI engine is chosen independently from the parent controller (e.g. an Antigravity controller can freely dispatch Claude Code subagents).

Then read the [Model Catalog](references/model-catalog.md) and take the three launch lines of the chosen engine from its "Launch Lines by Role" section. If its "Last verified" date is more than a month old, or a model it names is missing from the engine's own list (`agy models`, `codex debug models`, `/model` in Claude Code), tell the human partner and agree on the replacement before any launch.

Create the storage directory `.superpowers/sdd/<plan-name>/` and make sure Git ignores it: if `git check-ignore -q .superpowers/sdd` fails, ask the human partner whether to add `.superpowers/` to `.gitignore` (or `.git/info/exclude`) before writing anything there, so scratch files are never committed. Record selections in `.superpowers/sdd/<plan-name>/environment.md`:
```markdown
# SDD Environment
- privacy_mode: work | non-work
- engine: claude | agy | codex
- worker_launch: <the engine's WORKER_LAUNCH line from the Model Catalog>
- reviewer_launch: <the engine's REVIEWER_LAUNCH line from the Model Catalog>
- lead_launch: <the engine's LEAD_LAUNCH line from the Model Catalog>
```

#### Step 0.2: Read Specifications & Build the Project Profile
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), row "Verification commands".
- Read the implementation plan file (`<plan-file-path>`) and the design spec it references (wherever the plan links it).
- Read the project's agent instructions: `CLAUDE.md` and `AGENTS.md` at the repository root (and in the directories the plan touches), plus every rule or convention file they point to. Also consult `CONTRIBUTING.md`, the README's development section, and build / CI files (`package.json` scripts, `Makefile`, `justfile`, `.github/workflows/`, `.cargo/config.toml` aliases, ...) when the instructions do not name the commands.
- Write the Project Profile at `.superpowers/sdd/<plan-name>/project-profile.md`, copying exact commands and paths from those files:
  ```markdown
  # Project Profile
  - base_branch: <branch the topic branch will merge into, from the plan or `git symbolic-ref --short refs/remotes/origin/HEAD`; e.g. main>
  - rules: <instruction and rule files every subagent must read, e.g. CLAUDE.md, AGENTS.md, docs/rules/*.md>
  - verify: <exact verification commands, one per line: build, type check, lint, format check, tests, and any doc / manifest linters>
  - conventions: <coding and commit conventions the rules state, e.g. comment language, commit message format, file size limits, forbidden suppressions>
  - security_trigger: <how the project's spec or plan marks that a security review is required, e.g. a "Security Review: Required" header; "none stated" if the project has no such marker>
  - security_focus: <security-sensitive areas and invariant sections the rules name; "none stated" if the project names none>
  - qa_artifacts: <test manifests, changelogs or docs the project requires to stay in sync with code; "none" if not applicable>
  - pr_conventions: <PR title / body conventions, e.g. "<Area>: <what>" titles, a "Closes #<N>." line; "none" if not applicable>
  ```
- Never invent a command. If the project documents no verification commands, or two sources disagree, ask the human partner which commands are authoritative and wait for the answer before dispatching any subagent.
- Every brief, and every bootstrap prompt whose contract reads the profile, passes the profile path as `<PROFILE_PATH>` (see [Prompt Placeholders](#prompt-placeholders)).

#### Step 0.3: Initialize Workspace & Progress Ledger
- Use the storage directory `.superpowers/sdd/<plan-name>/` created in Step 0.1.
- Initialize progress ledger at `.superpowers/sdd/<plan-name>/progress.md` with:
  ```markdown
  # SDD Ledger — plan: <plan-file-path>
  ```
- Create an empty Terminal Registry at `.superpowers/sdd/<plan-name>/terminals.txt` (keep it when resuming; it lists the tabs still open from before).
- **Compaction Recovery**: If resuming after context compaction or session interruption, read `environment.md`, `project-profile.md`, `progress.md` and `terminals.txt`. Tasks marked complete do not need re-dispatch. Any controller decisions overriding ambiguities or defects must be recorded in the ledger as:
  ```markdown
  Task <N>: Ruling: <decision> — <reason> — <cost if wrong>
  ```

Update the progress list ([references/progress-list.md](references/progress-list.md)).

#### Step 0.4: Register Controller
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), rows "Bus messages" and "Preflight".
- Check registration status: `noriba-cli msg status`.
- If not joined, join the bus:
  ```bash
  noriba-cli msg join --role controller --auto-enter
  ```
- Always join with `--auto-enter`: status messages from subagents (`Status: READY_FOR_REVIEW`, `Status: PASS`, ...) are then pasted and submitted at once, so they wake the controller without anyone pressing Enter. If `msg status` shows the controller joined with `Auto-Enter` `OFF`, join again with the command above (joining again replaces the registration).
- **Preflight, when this noriba has the command** (`noriba-cli demo sdd --help` exits 0), once the controller has joined and before the first dispatch, rehearse the terminal flow without any AI: `noriba-cli demo sdd --check` (it takes about 15 s and gives up after `--timeout`, 120 s by default, so give the shell call a limit of at least 150 s). It opens and closes its own fake worker and reviewer tabs and never touches the controller's registration. On exit 0 go on. On any other exit code (1 a step failed, the run timed out or the command itself failed, 2 a usage error or messaging is not usable in this project, 130 interrupted) stop before the first dispatch and tell the human partner, with the summary it printed: a broken delivery path would otherwise show up as a silent worker. A pass covers delivery inside this noriba only: it says nothing about workers on other PCs, so in Distributed Swarm Mode still confirm each remote peer answers (Step 0.5). When the command does not exist (an older noriba), skip this step and say so in `environment.md`.

#### Step 0.5: Discover Topology & Node Registry
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), row "Topology".
- Run `noriba-cli msg list` to detect active peers on the LAN.
- If remote machines are detected (e.g. a macOS Apple Silicon peer while running on Windows):
  - Probe remote capabilities (OS, CPU architecture, git branch status) via `noriba-cli msg send`.
  - Construct a Node Registry assigning platform-specific tasks (e.g. macOS-only code to the Mac peer, Windows-only code to the Windows peer).
  - Activate **Distributed Swarm Mode**.
- If no remote peers are detected:
  - Activate **Local Fallback Mode** (all workers and reviewers spawn as local noriba tabs).

---

### Phase 1: Task Iteration Loop

For each task defined in the plan:

#### Step 1.1: Generate Task Brief
Write the disk-backed task brief at `.superpowers/sdd/<plan-name>/task-<id>-brief.md`:
- Task ID and title.
- Exact file paths to create or modify.
- Target requirements and interfaces.
- Test scenarios and assertions.
- Links to relevant spec sections and invariants.
- The Project Profile path (`.superpowers/sdd/<plan-name>/project-profile.md`) and which of its verification commands apply to this task.

#### Step 1.2: Dispatch Worker Subagent
Determine whether the task is executed locally or delegated remotely:

- **Local Tab Dispatch**:
  Spawn a dedicated, visible worker tab without `--close-on-exit` (so the tab stays open for fix loops) using `<WORKER_LAUNCH>`, the `worker_launch` line recorded in `environment.md`. Dispatch uses a decoupled two-step procedure: bare process launch via `terminal open` (capturing the terminal UUID), followed by prompt delivery via `noriba-cli msg send`:
  
  *Step A: Bare Process Launch*
  ```bash
  WORKER_TID=$(noriba-cli terminal open --background --role "worker-<id>" --desc "Worker Task <id>" -- <WORKER_LAUNCH>)
  ```

  Register the captured TID at once (`echo "$WORKER_TID worker-<id>" >> .superpowers/sdd/<plan-name>/terminals.txt`), as for every terminal this skill opens (see [Terminal Registry](#terminal-registry)).

  *Step B: Prompt Delivery via Messaging*
  ```bash
  noriba-cli msg send "$WORKER_TID" "<bootstrap-prompt>"
  ```

  > [!NOTE]
  > `noriba-cli terminal open` prints the created terminal UUID (`<TID>`) to stdout. Capturing this UUID and sending directly via `noriba-cli msg send "$TID"` guarantees 1:1 delivery to the intended terminal, preventing role collision. Passing `--role <ROLE>` upon creation registers the terminal role on the messaging bus and automatically enables `--auto-enter`. Prompt payloads delivered via `noriba-cli msg send` are written into the agent PTY as one paste, followed by an Enter as a separate write 300 ms plus 2 ms for each character later (30 seconds at most); a terminal opened with a command holds the message until its program reads input (bracketed paste on and 1 second without output, 30 seconds at most), so a send right after `terminal open` is not lost, and a message still held is dropped if the terminal closes, exits or leaves messaging, and once it is pasted its Enter follows unless the terminal closes or exits. Delivering the prompt as a message rather than as a CLI argument avoids CLI argument-length limits and shell escaping issues.

  The bootstrap prompt instructs the worker to follow the [Implementer Prompt Contract](prompts/implementer-prompt.md), implement using TDD, write `.superpowers/sdd/<plan-name>/task-<id>-report.md`, and report readiness.

- **Remote Swarm Delegation**:
  1. Commit current work and push topic branch: `git push origin <branch>`.
  2. Send delegation message to the remote peer:
     ```bash
     noriba-cli msg send --role "<remote-worker-role>" "Start Task <id>: brief at .superpowers/sdd/<plan-name>/task-<id>-brief.md on branch <branch>. Pull before starting."
     ```

Update the progress list ([references/progress-list.md](references/progress-list.md)).

#### Step 1.3: Await Worker Completion
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), rows "Stall" and "Blocked".
Wait for the worker's status message (`Status: READY_FOR_REVIEW - <id>`) or detect it via the **Active Watchdog Loop**:
1. Check every 60 seconds for updates to `.superpowers/sdd/<plan-name>/task-<id>-report.md` and verify process liveliness via `noriba-cli msg list`.
2. If `Status: READY_FOR_REVIEW - <id>` appears in the report file, proceed immediately to review even if the incoming message notification was missed.
3. If 5 consecutive minutes pass without disk updates or process activity, pause and escalate to the human partner.

If the worker sends `Status: BLOCKED - <reason>`, investigate the blocker, resolve dependencies, or provide guidance via `noriba-cli msg send "$WORKER_TID"`.

#### Step 1.4: Stage 1 Review - Spec Compliance
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), rows "Stall" and "Fix loop".
1. Spawn a fresh, isolated tab for the Spec Compliance Reviewer using `<REVIEWER_LAUNCH>`, the `reviewer_launch` line recorded in `environment.md`, capturing its terminal ID, followed by prompt delivery over messaging:
   
   *Step A: Bare Process Launch*
   ```bash
   REVIEWER_TID=$(noriba-cli terminal open --background --role "reviewer-spec-<id>" --desc "Spec Reviewer Task <id>" -- <REVIEWER_LAUNCH>)
   ```

   *Step B: Prompt Delivery via Messaging*
   ```bash
   noriba-cli msg send "$REVIEWER_TID" "<spec-reviewer-bootstrap>"
   ```

   The bootstrap prompt directs the reviewer to execute the [Spec Reviewer Prompt Contract](prompts/spec-reviewer-prompt.md).
2. Await reviewer verdict (via status message or 60s active watchdog checking `.superpowers/sdd/<plan-name>/task-<id>-review-findings.md`):
   - **Passed (`Status: PASS - <id> (Spec Compliance)`)**:
     1. Close the reviewer tab immediately:
        ```bash
        noriba-cli terminal close "$REVIEWER_TID"
        ```
     2. Proceed immediately to Stage 2 Review.
   - **Changes Requested (`Status: CHANGES_REQUESTED - <id> (Spec Compliance, Round <R>)`)**:
     1. Close the reviewer tab immediately:
        ```bash
        noriba-cli terminal close "$REVIEWER_TID"
        ```
     2. Verify reviewer findings at `.superpowers/sdd/<plan-name>/task-<id>-review-findings.md`.
     3. If round $R \le 3$, inject the fix directive into the still-running worker tab:
        ```bash
        noriba-cli msg send "$WORKER_TID" "Fix Round <R>: Review findings in .superpowers/sdd/<plan-name>/task-<id>-review-findings.md. Apply fixes, re-test, update report, and report Status: READY_FOR_REVIEW - <id>."
        ```
     4. Await worker completion and re-dispatch Spec Compliance Review (capturing a fresh `$REVIEWER_TID`).
     5. If round $R > 3$, pause and adjudicate whether the issue is a plan defect or escalate to the human partner.

Update the progress list ([references/progress-list.md](references/progress-list.md)).

#### Step 1.5: Stage 2 Review - Code Quality
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), rows "Stall" and "Fix loop".
1. Spawn a fresh, isolated tab for the Code Quality Reviewer using `<REVIEWER_LAUNCH>`, the `reviewer_launch` line recorded in `environment.md`, capturing its terminal ID, followed by prompt delivery over messaging:
   
   *Step A: Bare Process Launch*
   ```bash
   REVIEWER_TID=$(noriba-cli terminal open --background --role "reviewer-quality-<id>" --desc "Quality Reviewer Task <id>" -- <REVIEWER_LAUNCH>)
   ```

   *Step B: Prompt Delivery via Messaging*
   ```bash
   noriba-cli msg send "$REVIEWER_TID" "<quality-reviewer-bootstrap>"
   ```

   The bootstrap prompt directs the reviewer to execute the [Quality Reviewer Prompt Contract](prompts/quality-reviewer-prompt.md).
2. Await reviewer verdict (via status message or 60s active watchdog checking `.superpowers/sdd/<plan-name>/task-<id>-review-findings.md`):
   - **Passed (`Status: PASS - <id> (Code Quality)`)**:
     1. Close the reviewer tab immediately:
        ```bash
        noriba-cli terminal close "$REVIEWER_TID"
        ```
     2. Both reviews have passed! Proceed to Step 1.6.
   - **Changes Requested (`Status: CHANGES_REQUESTED - <id> (Code Quality, Round <R>)`)**:
     1. Close the reviewer tab immediately:
        ```bash
        noriba-cli terminal close "$REVIEWER_TID"
        ```
     2. Inject fix directive into the running worker tab:
        ```bash
        noriba-cli msg send "$WORKER_TID" "Fix Round <R>: Quality review findings in .superpowers/sdd/<plan-name>/task-<id>-review-findings.md. Apply fixes, re-test, update report, and report Status: READY_FOR_REVIEW - <id>."
        ```
     3. Await worker completion and repeat review verification (capturing a fresh `$REVIEWER_TID`).

Update the progress list ([references/progress-list.md](references/progress-list.md)).

#### Step 1.6: Task Completion, PR Commenting & Tab Teardown
1. Close the worker tab cleanly:
   ```bash
   noriba-cli terminal close "$WORKER_TID"
   ```
2. Verify that no stray tabs of this task remain open: unregister the worker (see [Terminal Registry](#terminal-registry)), then close every entry still in `.superpowers/sdd/<plan-name>/terminals.txt` with the sweep in [Step 3.1](#step-31-terminal-cleanup-sweep). The registry must be empty afterwards.
3. Append completion record to `.superpowers/sdd/<plan-name>/progress.md`:
   ```markdown
   Task <N>: complete (commits <base7>..<head7>, review clean)
   ```
4. Mark task as completed (`- [x]`) in the implementation plan.
5. Push commits and sync with Pull Request (when the repository is hosted on GitHub and `gh` is available; otherwise only push the branch, or skip this step if there is no remote):
   - If Task 1 was just completed and no PR exists yet, create the draft PR, following `pr_conventions` in the Project Profile for the title and body (the body links the plan's Issue, e.g. `Closes #<N>.`, when the plan names one):
     ```bash
     git push -u origin <branch>
     gh pr create --draft --title '<title>' --body-file - <<'EOF'
<body>
EOF
     ```
   - Push task commits to origin:
     ```bash
     git push origin <branch>
     ```
   - Post task review verdict to PR comments, and record the comment URL in the ledger in the same step (post once; the body goes in through a quoted heredoc, never in double quotes):
     ```bash
     LEDGER=".superpowers/sdd/<plan-name>/progress.md"
     URL=$(gh pr comment <PR_NUMBER> --body-file - <<'EOF'
### Task <N> Review Complete: <Title>
- **Spec Compliance**: PASS
- **Code Quality**: PASS
- Commits: `<base7>..<head7>`
EOF
     ) && [ -n "$URL" ] && echo "Task <N>: review comment $URL" >> "$LEDGER"
     ```

Update the progress list ([references/progress-list.md](references/progress-list.md)).

---

### Phase 2: Final Whole-Branch & Conditional Security Review

After all tasks in the plan have been marked complete in `progress.md`:

#### Step 2.1: Generate Whole-Branch Review Brief
1. Determine branch diff boundaries:
   ```bash
   BASE=<base_branch from the Project Profile>
   MERGE_BASE=$(git merge-base "origin/$BASE" HEAD 2>/dev/null || git merge-base "$BASE" HEAD)
   ```
2. Write `.superpowers/sdd/<plan-name>/final-review-brief.md`:
   - `MERGE_BASE` and `HEAD` commit hashes.
   - Summarized commit log (`git log --oneline $MERGE_BASE..HEAD`).
   - Changed files and diff statistics (`git diff --stat $MERGE_BASE..HEAD`).
   - Links to the plan, design spec, the Project Profile, and the `qa_artifacts` it lists.
   - Summary of any parked items or rulings recorded in `progress.md`.

Update the progress list ([references/progress-list.md](references/progress-list.md)).

#### Step 2.2: Conditional Security Review
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), rows "Stall" and "Security findings".
A security review is required when the Implementation Plan or Design Spec says so in any formatting (the marker named under `security_trigger` in the Project Profile, e.g. `Security Review: Required` or `**Security Review:** Required (Areas: ...)`), or when the human partner asks for one:
- **If Required**:
  1. Spawn a dedicated, isolated Security Reviewer tab using `<REVIEWER_LAUNCH>`, the `reviewer_launch` line recorded in `environment.md`, capturing its terminal ID and registering it in the Terminal Registry:
     ```bash
     SECURITY_REVIEWER_TID=$(noriba-cli terminal open --background --role "reviewer-security" --desc "Security Reviewer" -- <REVIEWER_LAUNCH>)
     ```
  2. Deliver the bootstrap via `noriba-cli msg send`, naming the contract and every placeholder it uses (see [Prompt Placeholders](#prompt-placeholders)):
     ```bash
     noriba-cli msg send "$SECURITY_REVIEWER_TID" "Follow the Security Reviewer Prompt Contract (prompts/security-reviewer-prompt.md of the noriba-subagent-driven-development skill). BRIEF_PATH=.superpowers/sdd/<plan-name>/final-review-brief.md PROFILE_PATH=.superpowers/sdd/<plan-name>/project-profile.md SPEC_PATH=<spec> PLAN_PATH=<plan> MERGE_BASE=$MERGE_BASE HEAD=$(git rev-parse HEAD) FINDINGS_PATH=.superpowers/sdd/<plan-name>/security-review-findings.md CONTROLLER_ROLE=controller"
     ```
  3. Await verdict (`Status: PASS - security`):
     - Immediately close the security reviewer tab upon receiving the verdict:
       ```bash
       noriba-cli terminal close "$SECURITY_REVIEWER_TID"
       ```
     - If changes requested, resolve with a worker tab before proceeding.
  4. Post security verdict to PR comment:
     ```bash
     gh pr comment <PR_NUMBER> --body "### Security Review: PASS
Branch diff audited against the threats declared in the design spec and the project's security focus."
     ```
- **If Not Required**: Skip to Step 2.3.

Update the progress list ([references/progress-list.md](references/progress-list.md)).

#### Step 2.3: Dispatch Whole-Branch Reviewer
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), row "Stall".
Spawn an isolated reviewer tab using `<REVIEWER_LAUNCH>`, the `reviewer_launch` line recorded in `environment.md`, capturing its terminal ID:

*Step A: Process Launch*
```bash
FINAL_REVIEWER_TID=$(noriba-cli terminal open --background --role "reviewer-final" --desc "Whole-Branch Reviewer" -- <REVIEWER_LAUNCH>)
```

*Step B: Prompt Delivery via Messaging*
```bash
noriba-cli msg send "$FINAL_REVIEWER_TID" "<whole-branch-reviewer-bootstrap>"
```
The bootstrap prompt directs the reviewer to execute the [Whole-Branch Reviewer Prompt Contract](prompts/whole-branch-reviewer-prompt.md).

Update the progress list ([references/progress-list.md](references/progress-list.md)).

#### Step 2.4: Adjudicate Findings & Final Clean Gate
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), rows "Stall" and "Whole-branch residue".
1. Await reviewer verdict (via status message or 60s active watchdog checking `.superpowers/sdd/<plan-name>/final-review-findings.md`):
   - **Passed (`Status: PASS - whole-branch`)**:
     1. Close the reviewer tab immediately:
        ```bash
        noriba-cli terminal close "$FINAL_REVIEWER_TID"
        ```
     2. Whole-branch evaluation is clean!
        Post whole-branch approval to PR comment:
        ```bash
        gh pr comment <PR_NUMBER> --body "### Whole-Branch Review: APPROVED
Branch diff $MERGE_BASE..HEAD satisfies architectural cohesion, the project's rules, and every verification gate in the Project Profile."
        ```
        Proceed to Phase 3.
   - **Changes Requested (`Status: CHANGES_REQUESTED - whole-branch`)**:
     1. Close the reviewer tab immediately:
        ```bash
        noriba-cli terminal close "$FINAL_REVIEWER_TID"
        ```
     2. Review findings in `.superpowers/sdd/<plan-name>/final-review-findings.md`.
     3. Dispatch at most ONE consolidated fix wave to an implementer tab.
     4. Verify fixes with a scoped re-review tab.
     5. Adjudicate any residual non-load-bearing findings by recording rulings in `progress.md`.

Update the progress list ([references/progress-list.md](references/progress-list.md)).

---

### Phase 3: Finish & Human Integration Gate

Once the whole-branch review passes cleanly:

#### Step 3.1: Terminal Cleanup Sweep
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), row "Close failure".
Perform an active terminal cleanup sweep to ensure no auxiliary worker or reviewer tabs remain:
1. Close every auxiliary worker, reviewer, or sub-controller terminal still in the [Terminal Registry](#terminal-registry), treating `terminal not found` as already closed:
   ```bash
   REG=.superpowers/sdd/<plan-name>/terminals.txt
   : > "$REG.tmp"
   while read -r TID ROLE; do
     [ -n "$TID" ] || continue
     if ! OUT=$(noriba-cli terminal close "$TID" 2>&1 < /dev/null); then
       case "$OUT" in
         *"terminal not found"*) ;;  # already closed
         *) echo "$TID $ROLE" >> "$REG.tmp"; echo "close failed: $TID ($ROLE): $OUT" ;;
       esac
     fi
   done < "$REG"
   mv "$REG.tmp" "$REG"
   ```
2. Verify that the registry is empty, so **ONLY the primary controller terminal** remains open. If an entry stays because its close failed for another reason, report it to the human partner with the error.
   Never leave extra tabs open when presenting final choices to the human partner.

#### Step 3.2: Summarize Rulings
Collect all lines containing `Ruling:` from `.superpowers/sdd/<plan-name>/progress.md` and present them under `### Rulings I made` in the conversation response for human inspection.

#### Step 3.3: Adaptive Completion Gate
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), row "Finish".

Update the progress list ([references/progress-list.md](references/progress-list.md)).

Check whether the `superpowers:finishing-a-development-branch` skill is registered in the agent's available skills catalog:

- **Case A: Superpowers Available**:
  Delegate directly:
  ```text
  Use superpowers:finishing-a-development-branch.
  ```
  Update the progress list ([references/progress-list.md](references/progress-list.md)).

- **Case B: Superpowers Absent (Native Finish Protocol)**:
  Execute the native completion protocol directly:
  1. **Run Verification Commands**: run every command listed under `verify` in `.superpowers/sdd/<plan-name>/project-profile.md` and confirm each one passes. Report any failure with its output instead of presenting the integration options.
  2. **Present Canonical Human Choices**:
     Display the exact three integration options and **STOP / WAIT INDEFINITELY**:
     ```text
     Implementation and whole-branch review are complete! What would you like to do?

     1. Merge back to <base-branch> locally
     2. Push and create a Pull Request
     3. Keep the branch as-is (I'll handle it later)

     Which option?
     ```
  3. **Execute Chosen Option Upon Explicit Human Instruction**:
     - **If Option 1 (Local Merge)**: Switch to `<base-branch>`, pull latest, merge topic branch, verify tests, and delete topic branch if requested.
     - **If Option 2 (Pull Request)**: Push topic branch (`git push origin <branch>`), create PR via `gh pr create`, output the PR link, and **STOP IMMEDIATELY**.
     - **If Option 3 (Keep Branch)**: Retain branch and report.
  4. **Clean Workspace Scratch**:
     Update the progress list ([references/progress-list.md](references/progress-list.md)).
     Remove `.superpowers/sdd/<plan-name>/`.

> [!CAUTION]
> **ZERO AUTONOMOUS MERGE INVARIANT**:
> The controller agent MUST NEVER run `gh pr merge` or merge pull requests into `main` or any protected branch autonomously. PR merging requires human review on GitHub or an explicit, conversational command from the human partner.

---

## 6. Stopping Conditions

The controller agent executes implementation tasks continuously without interrupting the human partner between tasks. However, four non-negotiable conditions halt execution immediately:

1. **Irreversible or Destructive Operations**: Any command that permanently deletes uncommitted code, destroys stashes, drops worktrees with unpushed work, or performs force-pushes (`git push --force`).
2. **Security-Sensitive Actions**: Accessing, modifying, or transferring secrets, certificates, authentication tokens, API keys, or permissions.
3. **External Side Effects Outside Worktree (Zero Autonomous Merge)**:
   - Autonomous merging of pull requests into `main` or any protected branch (`gh pr merge`).
   - Pushing commits directly to protected branches (`main`, `master`, `release/*`) without a pull request.
   - Publishing releases, crates, or packages.
4. **Unresolvable Plan Defects**: When requirements in the implementation plan fundamentally contradict the codebase and every possible forward path is pure guesswork.

Update the progress list ([references/progress-list.md](references/progress-list.md)).

Whenever one of these four conditions is reached, STOP immediately and ask the human partner for explicit guidance.

In unattended mode the same four conditions stop the run, but there is nobody to ask: abort as [unattended-mode.md](references/unattended-mode.md) describes and end with `Status: ABORTED - <reason>`.

---

## 7. Hierarchical Sub-Controller Delegation
> *Unattended:* see [unattended-mode.md](references/unattended-mode.md), row "Topology".

For large, multi-area initiatives, the Root Controller can delegate entire sub-plans:

1. **Sub-Plan Definition**: Create `.superpowers/sdd/<plan-name>/subplan-<area>.md`.
2. **Sub-Controller Dispatch**:
   - Spawn a dedicated sub-controller tab (local or remote) using `<LEAD_LAUNCH>`, the `lead_launch` line recorded in `environment.md`, capturing its terminal ID, then deliver its initial instructions via messaging:
     ```bash
     SUB_CONTROLLER_TID=$(noriba-cli terminal open --background --role "controller-<area>" --desc "Area Lead <area>" -- <LEAD_LAUNCH>)
     noriba-cli msg send "$SUB_CONTROLLER_TID" "<lead-bootstrap>"
     ```
3. **Sub-Controller Autonomous Execution**:
   - The Area Lead manages its own local worker and reviewer tabs according to Phase 1.
   - Keeps all intermediate turn noise within its area.
4. **Milestone Completion Reporting & Teardown**:
   - The Sub-Controller reports completion back to the Root Controller:
     ```text
     Status: SUB-PLAN COMPLETE - <area>
     ```
   - The Root Controller closes the Sub-Controller tab immediately upon receiving completion:
     ```bash
     noriba-cli terminal close "$SUB_CONTROLLER_TID"
     ```

---

## 8. Invariants & Rules

1. **Preserve Comments & Invariants**: Never defeat, bypass, silence, or weaken safety checks, subsystem invariants, or architectural checks. Preserve existing code comments and docstrings.
2. **Project Rules First**: Every subagent follows the rule files, conventions (comment and commit language, commit format, file size limits, ...) and verification commands recorded in the Project Profile. The project's own rules override any general practice in this skill; the skill adds none of its own.
3. **No Invented Commands**: Verification commands come only from the project's documentation or the human partner (Step 0.2), never from guesses about the toolchain.
4. **Context Isolation**: Never reuse an implementer's conversation context for reviews. Always spin up a fresh tab for reviewers.
5. **Worker Tab Persistence**: Do not pass `--close-on-exit` to implementer worker tabs during task execution. Keep worker sessions alive until both review stages pass.
6. **Zero Bare Subagent Invariant**: Subagents must NEVER be spawned without an explicit model flag. Omitting the model flag or falling back to unconstrained host defaults is strictly prohibited; so is a launch line that does not come from the Model Catalog through `environment.md`.
7. **Privacy Boundary Compliance**: When executing work-related tasks, never use CLI tools or subscription accounts (such as consumer Google AI Pro) where user prompts are trained on.
8. **Zero Autonomous Merge Invariant**: Never autonomously merge pull requests into `main` or protected branches without explicit human direction. All integration decisions belong exclusively to the human partner.
9. **Strict Lifecycle Teardown Invariant**: Reviewer terminals must be closed via `noriba-cli terminal close "$REVIEWER_TID"` immediately upon verdict (`PASS` or `CHANGES_REQUESTED`). Worker terminals must be closed via `noriba-cli terminal close "$WORKER_TID"` upon completing Stage 2 review. The controller must never rely on `--close-on-exit` alone, records every terminal it opens in the [Terminal Registry](#terminal-registry), and must ensure the registry is empty (only the primary controller terminal remains open) upon entering Phase 3.
10. **Direct Terminal ID Targeting Invariant**: Message delivery to subagents must use the captured terminal UUID (`noriba-cli msg send "$TID"`) rather than `--role <ROLE>` to eliminate multi-tab collisions and ghost tabs.
11. **Active Watchdog Invariant**: The controller must never wait passively indefinitely for subagent messages. It must actively poll disk artifacts (`task-<id>-report.md`, findings files) at 60-second intervals, auto-advance upon detecting definitive status lines, and escalate after 5 minutes of total inactivity.
12. **Unattended Runs Never Guess and Never Merge**: With `--unattended`, every human gate resolves from the answers file or a fixed rule of the gate table, or aborts the run (see [unattended-mode.md](references/unattended-mode.md)); the run never fills a gap in the answers file with a default, never accepts `finish: merge`, and ends by writing `outcome.md`.

---

## 9. Reference Links

- [Model Catalog Reference](references/model-catalog.md)
- [Messaging Protocol Specification](references/messaging-protocol.md)
- [Unattended Mode](references/unattended-mode.md)
- [Progress List](references/progress-list.md)
- [Implementer Prompt Contract](prompts/implementer-prompt.md)
- [Spec Reviewer Prompt Contract](prompts/spec-reviewer-prompt.md)
- [Quality Reviewer Prompt Contract](prompts/quality-reviewer-prompt.md)
- [Whole-Branch Reviewer Prompt Contract](prompts/whole-branch-reviewer-prompt.md)
- [Security Reviewer Prompt Contract](prompts/security-reviewer-prompt.md)
