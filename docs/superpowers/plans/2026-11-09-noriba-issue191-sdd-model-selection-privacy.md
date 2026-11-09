# Issue #191: SDD Model Selection, Cost Controls, and Privacy Boundary Implementation Plan

**Goal:** Enforce mandatory model selection, cost controls, and an upfront Phase 0 privacy assessment in `noriba-subagent-driven-development` to prevent runaway costs on heavyweight default models and prevent unauthorized data training under consumer subscription tiers.

**Architecture:** Update `skills/noriba-subagent-driven-development/SKILL.md` to introduce a mandatory Phase 0 privacy assessment gate (Work vs Non-Work), strictly enforce `--model` flags on all subagent launches, update `references/model-catalog.md` with role-based reasoning tierings, and sync to the user's local skill directory.

**Spec:** `docs/superpowers/specs/2026-11-09-noriba-issue191-sdd-model-selection-privacy-design.md`

## Global Constraints

- Pinned toolchain: English conventions for commit messages and comments.
- Zero Bare Subagent Invariant: Subagents must never be launched without explicit `--model` flags.
- Privacy Compliance: Consumer Google AI Pro / Antigravity CLI must be strictly excluded for work-related projects to prevent model training on user data.

---

### Task 1: Update Model Catalog & CLI Reference

**Files:**
- Modify: `skills/noriba-subagent-driven-development/references/model-catalog.md`

- [x] **Step 1: Update model catalog with verified CLI flags and models**
- [x] **Step 2: Commit changes** (Commit `6bbd072c docs(skills): update sdd model catalog with cost tiers and privacy boundary (#191)`)

---

### Task 2: Harden `SKILL.md` with Mandatory Privacy Gate and Invariants

**Files:**
- Modify: `skills/noriba-subagent-driven-development/SKILL.md`

- [x] **Step 1: Add Phase 0 Privacy Assessment and Mandatory Model Invariant**
- [x] **Step 2: Commit changes** (Commit `0f58070a feat(skills): add privacy gate and enforce explicit models in sdd skill (#191)`)

---

### Task 3: Sync to Local Skill Directory and Update History

**Files:**
- Modify: `docs/history.md`
- Copy to: `C:\Users\yoichiro\.gemini\config\skills\noriba-subagent-driven-development/`

- [x] **Step 1: Mirror updated skill files to user local config**
- [x] **Step 2: Update `docs/history.md`**
- [x] **Step 3: Commit documentation updates**
