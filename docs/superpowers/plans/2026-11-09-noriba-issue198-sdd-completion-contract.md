# Implementation Plan: SDD Completion Contract & Human Integration Gate

- **Issue**: [#198: skills: align SDD with superpowers completion contract and human integration gate](https://github.com/tablyrocks/noriba/issues/198)
- **Design Spec**: [`docs/superpowers/specs/2026-11-09-noriba-issue198-sdd-completion-contract-design.md`](../specs/2026-11-09-noriba-issue198-sdd-completion-contract-design.md)
- **Status**: Ready for Execution
- **Date**: 2026-11-09

---

## Tasks Breakdown

### Task 1: Create Whole-Branch Reviewer Prompt Contract
- **Files**:
  - `skills/noriba-subagent-driven-development/prompts/whole-branch-reviewer-prompt.md`
- **Description**:
  Create the self-contained prompt contract for Phase 2 Whole-Branch Review. It instructs the reviewer model to inspect `git diff MERGE_BASE..HEAD`, verify cross-platform checks, evaluate architectural integrity against design specs, check QA manifests, and return structured status envelopes (`Status: PASS - whole-branch` or `Status: CHANGES_REQUESTED - whole-branch`).
- **Verification**:
  - Ensure markdown formatting and status strings match the messaging protocol.
- **Commit Message**: `skills(sdd): add whole-branch reviewer prompt contract`

---

### Task 2: Update noriba-subagent-driven-development SKILL.md
- **Files**:
  - `skills/noriba-subagent-driven-development/SKILL.md`
- **Description**:
  1. Add progress ledger (`progress.md`) rules to Phase 0 and Phase 1.
  2. Add Phase 2: Final Whole-Branch Review workflow.
  3. Add Phase 3: Finish via Human Integration Gate, including detection of `superpowers:finishing-a-development-branch` and embedded Native Finish Protocol.
  4. Add explicit Stopping Conditions and "Zero Autonomous Merge" invariant to Section 1 (Core Principles) and Section 7 (Invariants).
  5. Update the sequence diagram to illustrate Phase 2 and Phase 3 human gate.
- **Verification**:
  - Review all links, mermaid diagrams, and bash snippets.
- **Commit Message**: `skills(sdd): incorporate whole-branch review and human integration gate`

---

### Task 3: Synchronize Skill to User Configuration Directory
- **Files**:
  - `~/.gemini/config/skills/noriba-subagent-driven-development/*`
- **Description**:
  Copy the updated `SKILL.md`, `prompts/whole-branch-reviewer-prompt.md`, and any modified references to `C:\Users\yoichiro\.gemini\config\skills\noriba-subagent-driven-development\`.
- **Verification**:
  - Diff check between workspace skill directory and user config directory.
- **Commit Message**: `skills(sdd): sync completion contract to user configuration`

---

### Task 4: Dual-Gate Verification & History Record
- **Files**:
  - `docs/history.md`
- **Description**:
  Run cross-platform checks:
  - `cargo check-win`
  - `cargo check-mac`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo fmt --all --check`
  - `cargo xtask qa lint`
  Record changes in `docs/history.md` under Unreleased / Tooling.
- **Verification**:
  - All test commands exit 0.
- **Commit Message**: `docs(history): record SDD completion contract alignment for issue 198`

---

### Task 5: Finishing Branch via Human Integration Gate
- **Description**:
  - Push branch `feat/198-sdd-human-integration-gate` and create Pull Request referencing `Closes #198.`.
  - Invoke `superpowers:finishing-a-development-branch` (or native gate).
  - Present choices to 洋一郎さん and **STOP / WAIT INDEFINITELY**.
  - **DO NOT AUTONOMOUSLY MERGE INTO MAIN**.
