# Issue #196: Pure Messaging Dispatch in Subagent-Driven Development Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:noriba-subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Refactor `noriba-subagent-driven-development` skill so that subagents are spawned with bare process execution flags and all initial prompts and instructions are dispatched exclusively via `noriba-cli msg send`.

**Architecture:** Update `SKILL.md`, `references/model-catalog.md`, `references/messaging-protocol.md`, and prompt templates in `skills/noriba-subagent-driven-development/`, and synchronize to `~/.gemini/config/skills/noriba-subagent-driven-development/`.

**Tech Stack:** Markdown, Shell Scripting, noriba CLI (`noriba-cli terminal`, `noriba-cli msg`).

**Spec:** `docs/superpowers/specs/2026-11-09-noriba-issue196-sdd-pure-msg-dispatch-design.md`

## Global Constraints

- Pinned toolchain: Rust 1.98.1 (`cargo check-win` and `cargo check-mac` with zero Clippy warnings).
- Single-line English commits and English comments.
- Zero Bare Subagent Invariant: When executing tasks via subagents, always specify `--model <model>` and `--effort <level>`.

---

### Task 1: Update Model Catalog & Messaging Protocol References

**Files:**
- Modify: `skills/noriba-subagent-driven-development/references/model-catalog.md`
- Modify: `skills/noriba-subagent-driven-development/references/messaging-protocol.md`

- [x] **Step 1: Update `references/model-catalog.md`**
Remove all `<prompt>` positional and `-i` flags from launch commands. State explicitly that agents are spawned interactively with model and permissions flags only, awaiting instructions via `noriba-cli msg send`.

- [x] **Step 2: Update `references/messaging-protocol.md`**
Add bootstrap prompt delivery as the initial message step over `noriba-cli msg send`.

- [x] **Step 3: Commit changes**
```powershell
git commit -am "docs(skills): update SDD model catalog and protocol for pure messaging (#196)"
```

---

### Task 2: Update SDD SKILL.md & Prompt Templates

**Files:**
- Modify: `skills/noriba-subagent-driven-development/SKILL.md`
- Modify: `skills/noriba-subagent-driven-development/prompts/implementer-prompt.md`
- Modify: `skills/noriba-subagent-driven-development/prompts/spec-reviewer-prompt.md`
- Modify: `skills/noriba-subagent-driven-development/prompts/quality-reviewer-prompt.md`

- [x] **Step 1: Update `SKILL.md` sequence diagram and dispatch steps**
Update Sequence Diagram to show Controller launching the bare tab, then calling `msg send`. Update Step 1.2 (Worker Dispatch), Step 1.4 (Spec Reviewer Dispatch), and Step 1.6 (Quality Reviewer Dispatch).

- [x] **Step 2: Update prompt templates**
Ensure prompt templates reflect receiving bootstrap instructions via `[noriba msg from controller@<host> <id>]`.

- [x] **Step 3: Commit changes**
```powershell
git commit -am "feat(skills): dispatch SDD subagent prompts via pure messaging (#196)"
```

---

### Task 3: Mirror to User Config, Dual-Gate Verification & History Documentation

**Files:**
- Mirror: `C:\Users\yoichiro\.gemini\config\skills\noriba-subagent-driven-development\`
- Modify: `docs/history.md`

- [x] **Step 1: Mirror updated skill files to user config directory**
Copy all updated files from `skills/noriba-subagent-driven-development/` to `C:\Users\yoichiro\.gemini\config\skills\noriba-subagent-driven-development/`.

- [x] **Step 2: Run verification and checks**
```powershell
cargo check-win
cargo check-mac
cargo fmt --all --check
cargo xtask qa lint
```

- [x] **Step 3: Update `docs/history.md`**
Record Issue #196 under `## Unreleased / Next Release`.

- [x] **Step 4: Commit documentation updates**
```powershell
git commit -am "docs: record SDD pure messaging dispatch in history (#196)"
```
