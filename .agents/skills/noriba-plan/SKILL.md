---
name: noriba-plan
description: "Author comprehensive, bite-sized TDD implementation plans (docs/superpowers/plans/) adhering strictly to the superpowers:writing-plans schema, early PR transparency, gallery preview, and human review gates."
argument-hint: "<spec-file-path>"
allowed-tools: Bash(git *), Bash(gh *), Bash(cargo *)
---

# noriba Implementation Planning

`noriba-plan` decomposes approved design specifications into comprehensive, bite-sized, TDD-driven implementation plans (`docs/superpowers/plans/YYYY-MM-DD-noriba-<feature>.md`).

---

## 1. Core Principles

1. **Plan-First Rigor**: Never touch implementation code without an approved, written implementation plan.
2. **superpowers Schema Compliance**: Every plan MUST follow the `superpowers:writing-plans` schema:
   - Header with Goal, Architecture, Tech Stack, Spec reference, and Global Constraints.
   - Bite-sized tasks (~2–5 minutes per step).
   - Clear task boundaries with `Files` and `Interfaces` (`Consumes` / `Produces`).
   - TDD steps: 1. Failing test -> 2. Verify failure -> 3. Minimal code -> 4. Pass test -> 5. Commit.
3. **Noriba Domain Constraints**:
   - `noriba-gallery` mockups before GUI integration for UI components.
   - ~1,000-line limit per file (#77) with proactive modular decomposition.
   - Hermetic testing (no real profile mutation, no external network calls).
   - Cross-target compilation checks (`cargo check-win` and `cargo check-mac`).
   - A plan that changes what a user sees ends with a look task: run the app with `NORIBA_DEV_PROFILE=<absolute folder>` (so the user's own config, data and passcodes are untouched; see `.agents/rules/cross-platform.md`) and look at each change on the OSes it affects, with the steps and the expected result written out.
4. **Early PR & Transparency Protocol**:
   - Task 1 MUST specify creating a draft Pull Request upon its code commit.
   - Subsequent tasks MUST specify posting review verdicts to PR comments.
5. **Security Assessment Inheritance**:
   - Carry forward the spec's `Security Review: Required` status and audit criteria into the plan header.

---

## 2. Plan Structure Template

```markdown
# [Feature Name] Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** [One sentence describing what this builds]

**Architecture:** [2-3 sentences summarizing technical approach]

**Tech Stack:** [Crates, languages, APIs]

**Spec:** [`docs/superpowers/specs/YYYY-MM-DD-noriba-<feature>-design.md`](...)

**Security Review:** [Required (Areas: ...) | Not Required]

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.

---

## Phase 1: Core / Foundation / Gallery Mockup

### Task 1: [Component / Data Model]

**Files:**
- Create: `crates/noriba-config/src/...`
- Test: `crates/noriba-config/src/...`

**Interfaces:**
- Produces: [exact enum/struct/trait signatures]

- [ ] **Step 1: Write failing unit test**
- [ ] **Step 2: Run test to verify failure**
- [ ] **Step 3: Implement minimal code**
- [ ] **Step 4: Run test and cross-target check** (`cargo check-win`, `cargo check-mac`)
- [ ] **Step 5: Commit and create Draft PR**
  Commit: `feat(config): add ...`
  Push branch: `git push -u origin <branch>`
  Create draft PR: `gh pr create --draft --title "..." --body "Closes #N ..."`

---

## Phase 2: GUI Integration & Dynamic Wiring

### Task N: [Integration Task]

**Files:**
- Modify: `crates/noriba-gui/src/...`

**Interfaces:**
- Consumes: [from earlier tasks]
- Produces: [for later tasks]

- [ ] **Step 1: Write failing integration test**
- [ ] **Step 2: Run test to verify failure**
- [ ] **Step 3: Implement minimal code**
- [ ] **Step 4: Verify test passes & verify checks**
- [ ] **Step 5: Commit, push, and post review comment to PR**
  Commit: `feat(gui): ...`
  Push: `git push origin <branch>`
  Post review: `gh pr comment <PR> --body "..."`
```

---

## 3. <HARD-GATE> Human Review Gate

<HARD-GATE>
Open the draft plan in noriba's viewer:
```bash
noriba-cli view open "docs/superpowers/plans/YYYY-MM-DD-noriba-<feature>.md"
```
Present the task breakdown in chat and ask the developer for review and approval.
STOP and WAIT INDEFINITELY for explicit confirmation before committing.
</HARD-GATE>

---

## 4. Commit & Transition

Upon receiving approval:
1. Commit the plan:
   ```bash
   git add docs/superpowers/plans/YYYY-MM-DD-noriba-<feature>.md
   git commit -m "docs: add implementation plan for <feature>"
   ```
2. Proceed to `noriba-subagent-driven-development`.
