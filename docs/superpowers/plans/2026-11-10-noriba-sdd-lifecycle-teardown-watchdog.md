# Issue #204: SDD Lifecycle Teardown, Targeted Delivery, and Active Watchdog Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `noriba-subagent-driven-development` or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Enforce immediate terminal teardown, direct `<TID>` message targeting, and a file-driven active watchdog in `noriba-subagent-driven-development` to prevent terminal accumulation, ghost tabs, and passive controller hangs.

**Architecture:** Update `skills/noriba-subagent-driven-development/SKILL.md` to mandate controller-driven `terminal close <TID>` upon receiving any reviewer verdict, transition message delivery from `--role` to captured terminal UUIDs, define a 60-second active watchdog checking disk artifacts, update prompt contracts to guarantee terminal status recording, update `.agents/rules/process.md`, and synchronize with the user's skill mirror.

**Tech Stack:** Markdown, Bash, Antigravity Customization System, `noriba-cli`.

**Spec:** [`docs/superpowers/specs/2026-11-10-noriba-sdd-lifecycle-teardown-watchdog-design.md`](file:///C:/Users/yoichiro/projects/noriba/docs/superpowers/specs/2026-11-10-noriba-sdd-lifecycle-teardown-watchdog-design.md)

**Security Review:** Not Required (touches skill documentation, prompt contracts, and terminal orchestration conventions only).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.
- `cargo xtask qa lint` must exit 0.

---

## Phase 1: Skill Teardown & Targeted Delivery Architecture

### Task 1: Update `SKILL.md` and `messaging-protocol.md` with Teardown and TID Targeting

**Files:**
- Modify: `skills/noriba-subagent-driven-development/SKILL.md`
- Modify: `skills/noriba-subagent-driven-development/references/messaging-protocol.md`

- [ ] **Step 1: Update terminal teardown directives in `SKILL.md`**
  - In `Step 1.4` (Stage 1 Review): specify that the controller captures `$REVIEWER_TID=$(noriba-cli terminal open ...)` and immediately executes `noriba-cli terminal close "$REVIEWER_TID"` upon receiving ANY verdict (`PASS` or `CHANGES_REQUESTED`) before moving to the next action.
  - In `Step 1.5` (Stage 2 Review): mandate the same immediate `noriba-cli terminal close "$REVIEWER_TID"` for both outcomes.
  - In `Step 1.6`: enforce closing `$WORKER_TID` upon passing both reviews.
  - In `Step 2.4`: enforce closing `$FINAL_REVIEWER_TID` upon whole-branch review verdict.
  - In `Step 3.1` (Finish Phase): add an explicit terminal cleanup sweep verifying that only the main controller terminal remains open.

- [ ] **Step 2: Update message delivery to direct `<TID>` targeting**
  - In `SKILL.md` and `references/messaging-protocol.md`: replace `noriba-cli msg send --role <ROLE>` with `noriba-cli msg send "$TID"` for all task handoffs.
  - Update sequence diagram and protocol documentation to reflect direct 1:1 TID delivery.

- [ ] **Step 3: Verify document consistency**
  Review `SKILL.md` and `references/messaging-protocol.md` to ensure zero stale `--role` delivery instructions remain for subagents.

- [ ] **Step 4: Commit and create Draft PR**
  - Commit: `feat(tooling): enforce immediate terminal teardown and TID delivery in SDD (#204)`
  - Push branch: `git push -u origin feature/issue-204-sdd-lifecycle-teardown-watchdog`
  - Create draft PR:
    ```powershell
    gh pr create --draft --title "feat(tooling): enforce strict terminal lifecycle teardown, targeted ID delivery, and active watchdogs in SDD (#204)" --body "Closes #204. Prevents terminal clutter, uncontacted ghost tabs, and passive controller hangs in SDD."
    ```

---

## Phase 2: Active Watchdog Loop & Prompt Contracts

### Task 2: Implement File-Driven Watchdog Loop and Update Prompt Contracts

**Files:**
- Modify: `skills/noriba-subagent-driven-development/SKILL.md`
- Modify: `skills/noriba-subagent-driven-development/prompts/implementer-prompt.md`
- Modify: `skills/noriba-subagent-driven-development/prompts/spec-reviewer-prompt.md`
- Modify: `skills/noriba-subagent-driven-development/prompts/quality-reviewer-prompt.md`
- Modify: `skills/noriba-subagent-driven-development/prompts/whole-branch-reviewer-prompt.md`
- Modify: `.agents/rules/process.md`

- [ ] **Step 1: Document the Active Watchdog Loop in `SKILL.md`**
  - Add a dedicated subsection detailing the active watchdog protocol:
    1. Check interval: 60 seconds.
    2. Check target: disk artifact existence and timestamp (`task-<id>-report.md`, `*-findings.md`), plus terminal process state.
    3. Auto-detection fallback: if the output file contains a definitive status line (`Status: READY_FOR_REVIEW`, `Status: PASS`, `Status: CHANGES_REQUESTED`), proceed autonomously even if the messaging event did not wake the controller.
    4. Timeout escalation: 5 minutes of total silence without disk artifact updates triggers human escalation.

- [ ] **Step 2: Update Prompt Contracts with mandatory status line requirements**
  - `implementer-prompt.md`: instruct worker to append `Status: READY_FOR_REVIEW - <TASK_ID>` to the report file before messaging.
  - `spec-reviewer-prompt.md`, `quality-reviewer-prompt.md`, `whole-branch-reviewer-prompt.md`: instruct reviewers to append their definitive status line to their findings file.

- [ ] **Step 3: Update `.agents/rules/process.md`**
  - Update the SDD process description to mandate immediate terminal teardown and active watchdogs.

- [ ] **Step 4: Commit, push, and post review comment to PR**
  - Commit: `feat(tooling): add active watchdog loop and status recording contracts in SDD (#204)`
  - Push: `git push origin feature/issue-204-sdd-lifecycle-teardown-watchdog`
  - Post review comment:
    ```powershell
    gh pr comment 204 --body "Task 2 Complete: Documented 60s active watchdog loop, updated all prompt contracts with disk status recording, and updated process rules."
    ```

---

## Phase 3: Mirror Synchronization & Verification

### Task 3: Synchronize Skill Mirror and Run QA Lint

**Files:**
- Sync to: `C:\Users\yoichiro\.gemini\config\skills\noriba-subagent-driven-development/`

- [ ] **Step 1: Synchronize skill mirror to `~/.gemini/config/skills/`**
  Copy all updated files from `skills/noriba-subagent-driven-development/` to `C:\Users\yoichiro\.gemini\config\skills\noriba-subagent-driven-development/`:
  - `SKILL.md`
  - `references/messaging-protocol.md`
  - `prompts/*.md`

- [ ] **Step 2: Verify bit-for-bit equivalence**
  Verify using file hash or diff check that the repo skill and user mirror are identical.

- [ ] **Step 3: Run QA lint and formatting checks**
  ```powershell
  cargo xtask qa lint
  cargo fmt --all --check
  ```

- [ ] **Step 4: Commit, push, and post review comment to PR**
  - Commit: `chore(tooling): synchronize SDD skill mirror and verify QA lint (#204)`
  - Push: `git push origin feature/issue-204-sdd-lifecycle-teardown-watchdog`
  - Post review comment:
    ```powershell
    gh pr comment 204 --body "Task 3 Complete: Skill mirror synchronized to user config, exact equivalence verified, and cargo xtask qa lint passed."
    ```
