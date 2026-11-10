# Noriba Development & Release Lifecycle Skills Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Codify noriba's end-to-end development and release lifecycle into a modular suite of agent skills under `.agents/skills/` with cross-compatibility across Claude Code, Antigravity CLI, and Codex CLI, full inheritance of `noriba-subagent-driven-development`, early PR review loops, conditional security reviews, manifest QA, and Dual-Gate release automation.

**Architecture:** Establish `.agents/skills/` as the single source of truth for repository development skills (strictly segregated from end-user terminal skills in `/skills`). Create parent orchestrator (`noriba-dev-lifecycle`) and specialized phase skills (`noriba-backlog`, `noriba-spike`, `noriba-spec`, `noriba-plan`, `noriba-qa-manifest`, `noriba-doc-sync`, `noriba-release-gate`). Update `noriba-subagent-driven-development` to integrate early PR creation, review PR commenting, and conditional security reviews. Establish directory linkages to `.claude/skills/` and `.codex/skills/` with setup automation in `xtask`. Update `.agents/rules/process.md` to reference the new standard lifecycle.

**Tech Stack:** Agent Skills (`SKILL.md` with YAML frontmatter), GitHub CLI (`gh`), Rust 1.98.1 (`cargo`, `xtask`), PowerShell / Bash.

**Spec:** [`docs/superpowers/specs/2026-11-10-noriba-dev-lifecycle-skills-design.md`](file:///C:/Users/yoichiro/projects/noriba/docs/superpowers/specs/2026-11-10-noriba-dev-lifecycle-skills-design.md)

## Global Constraints
- Canonical skill definitions must live in `.agents/skills/<name>/SKILL.md`.
- End-user terminal skills under `/skills` must NOT be touched or polluted with internal development skills (Directive 1/2).
- Single-line English commit messages and English comments (Directive 3).
- All skills must define explicit `<HARD-GATE>` markers requiring human approval before proceeding.
- Every skill must support three AI environments: Claude Code, Antigravity CLI, and Codex CLI.
- No autonomous PR merges into `main` (Zero Autonomous Merge Invariant).

---

## Phase 1: Canonical Root & Parent Orchestrator

### Task 1: Create `.agents/skills/` and Author `noriba-dev-lifecycle`

**Files:**
- Create: `.agents/skills/noriba-dev-lifecycle/SKILL.md`

**Interfaces:**
- Produces:
  - Skill `noriba-dev-lifecycle`: Analyzes git status, current branch, recent spec/plan, open PRs, and issue board state. Recommends immediate next skill and explains phase hard gates.

- [ ] **Step 1: Write `noriba-dev-lifecycle/SKILL.md`**
  Author YAML frontmatter (`name: noriba-dev-lifecycle`, description, argument-hint, allowed-tools) and comprehensive guide covering:
  - Workspace state diagnosis table.
  - Phase-by-phase routing logic.
  - Hard gate reminders.
  - Emergency escape hatches and troubleshooting.
- [ ] **Step 2: Validate frontmatter syntax and markdown rendering**
  Inspect file structure, ensure valid YAML, and test viewing via `noriba-cli view open`.
- [ ] **Step 3: Commit orchestrator skill**
  `feat(tooling): add noriba-dev-lifecycle orchestrator skill`

---

## Phase 2: Ideation & Specification Skills

### Task 2: Author `noriba-backlog` Skill

**Files:**
- Create: `.agents/skills/noriba-backlog/SKILL.md`

**Interfaces:**
- Consumes: User raw idea or problem statement.
- Produces: Formatted GitHub Issue on `tablyrocks/noriba` with status `Backlog` on Project Board #3.

- [ ] **Step 1: Write `noriba-backlog/SKILL.md`**
  Author skill definition:
  - 1-at-a-time inquiry protocol (exploring motivation, scope, expected outcome).
  - Issue title format `<Area>: <what>` and body structure (`### Motivation`, `### Items`).
  - Strict `<HARD-GATE>`: Present draft and wait indefinitely for explicit human approval.
  - Commands to create issue and assign to Project Board #3 with status `Backlog`.
- [ ] **Step 2: Verify skill instructions and formatting**
  Verify markdown integrity and links to project board schema.
- [ ] **Step 3: Commit backlog skill**
  `feat(tooling): add noriba-backlog skill for ideation and issue creation`

### Task 3: Author `noriba-spike` Skill

**Files:**
- Create: `.agents/skills/noriba-spike/SKILL.md`

**Interfaces:**
- Consumes: Technical uncertainty from Backlog or user query.
- Produces: `docs/superpowers/spikes/<date>-<topic>-spike.md` documenting prototype findings and recommendations.

- [ ] **Step 1: Write `noriba-spike/SKILL.md`**
  Author skill definition:
  - Spike classification and hypothesis definition.
  - Human approval gate before prototyping.
  - Isolated throwaway experiment protocol (scratch scripts, temporary branches).
  - Structured output template in `docs/superpowers/spikes/`.
- [ ] **Step 2: Verify markdown integrity**
  Confirm alignment with superpowers spike standards.
- [ ] **Step 3: Commit spike skill**
  `feat(tooling): add noriba-spike skill for technical feasibility validation`

### Task 4: Author `noriba-spec` Skill

**Files:**
- Create: `.agents/skills/noriba-spec/SKILL.md`

**Interfaces:**
- Consumes: Selected Issue from Backlog.
- Produces: Topic branch (`feature/<issue-slug>`), issue status `In Progress`, and `docs/superpowers/specs/<date>-noriba-<feature>-design.md`.

- [ ] **Step 1: Write `noriba-spec/SKILL.md`**
  Author skill definition:
  - Board transition to `In Progress` and topic branch creation.
  - Interactive design protocol (1–2 questions per turn).
  - Mandatory formulation of 2–3 alternative approaches with trade-off evaluation.
  - Mandatory Security Impact Assessment (IPC, Shell, Crypto, WebView, Path, Clipboard).
  - Japanese design spec template matching `docs/superpowers/specs/`.
  - Strict `<HARD-GATE>`: Human spec review and explicit approval before git commit.
- [ ] **Step 2: Verify spec structure and markdown formatting**
  Verify consistency with recent design specs (#50, #198, #201).
- [ ] **Step 3: Commit spec skill**
  `feat(tooling): add noriba-spec skill for interactive design specification`

### Task 5: Author `noriba-plan` Skill

**Files:**
- Create: `.agents/skills/noriba-plan/SKILL.md`

**Interfaces:**
- Consumes: Approved design specification (`docs/superpowers/specs/`).
- Produces: `docs/superpowers/plans/<date>-noriba-<feature>.md` with bite-sized TDD tasks.

- [ ] **Step 1: Write `noriba-plan/SKILL.md`**
  Author skill definition:
  - Enforce `superpowers:writing-plans` schema.
  - Bite-sized task decomposition (Files, Interfaces: Consumes/Produces, Steps 1–5: Fail, Run, Impl, Pass, Commit).
  - Security review inheritance: Carry forward `Security Review: Required` into plan header.
  - Early PR protocol: Include early PR creation in Task 1 and review PR comments in subsequent tasks.
  - Noriba rules: `noriba-gallery` mockups before GUI integration, ~1,000-line limit (#77), cross-platform checks.
  - Strict `<HARD-GATE>`: Human plan review and approval before committing.
- [ ] **Step 2: Verify plan template and formatting**
  Verify compliance with superpowers and noriba plan standards.
- [ ] **Step 3: Commit plan skill**
  `feat(tooling): add noriba-plan skill for bite-sized TDD implementation planning`

---

## Phase 3: Execution, QA & Documentation Synchronization

### Task 6: Extend `noriba-subagent-driven-development` with Early PR & Conditional Security Review

**Files:**
- Modify: `skills/noriba-subagent-driven-development/SKILL.md`
- Create: `skills/noriba-subagent-driven-development/prompts/security-reviewer-prompt.md`

**Interfaces:**
- Consumes: Approved implementation plan (`docs/superpowers/plans/`).
- Produces: Early draft PR, per-task review PR comments, conditional Security Reviewer tab execution, whole-branch review PR comment.

- [ ] **Step 1: Author `security-reviewer-prompt.md`**
  Create dedicated prompt contract for the Security Reviewer tab (auditing IPC DACL/SDDL, shell argument escaping, cryptographic nonce/key lifetimes, WebView2/WKWebView file access, and canonical path validation).
- [ ] **Step 2: Update `noriba-subagent-driven-development/SKILL.md`**
  - Add Early PR Creation step to Controller protocol (push branch and run `gh pr create --draft --body "Closes #N"` upon Task 1 code completion).
  - Add PR commenting step after Spec and Quality reviews (`gh pr comment <PR> --body ...`).
  - Add Conditional Security Review step in Phase 2: If plan specifies `Security Review: Required`, spawn dedicated Security Reviewer tab before/alongside Whole-Branch review and post findings to PR.
  - Update turn lifecycle sequence diagram and roles breakdown table.
- [ ] **Step 3: Mirror changes to `~/.gemini/config/skills/noriba-subagent-driven-development/`**
  Sync the updated prompt and skill to user global config.
- [ ] **Step 4: Commit SDD enhancements**
  `feat(sdd): integrate early PR creation, review PR commenting, and conditional security review`

### Task 7: Author `noriba-qa-manifest` Skill

**Files:**
- Create: `.agents/skills/noriba-qa-manifest/SKILL.md`

**Interfaces:**
- Consumes: Completed implementation from SDD.
- Produces: Updated `docs/qa/<area>.toml` manifests with zero `cargo xtask qa lint` errors.

- [ ] **Step 1: Write `noriba-qa-manifest/SKILL.md`**
  Author skill definition:
  - Manifest audit rules (identifying new/modified behaviors).
  - Strict Rule of Proof (automated tests must prove 100% of claimed properties on both Windows and macOS).
  - Guidelines for splitting unproven aspects into `manual` rows.
  - Manifest linting execution (`cargo xtask qa lint`).
  - Git commit and push protocol to update PR.
- [ ] **Step 2: Verify manifest validation commands and instructions**
  Confirm commands match `xtask` QA runner capabilities.
- [ ] **Step 3: Commit QA manifest skill**
  `feat(tooling): add noriba-qa-manifest skill for manifest-driven QA audit`

### Task 8: Author `noriba-doc-sync` Skill

**Files:**
- Create: `.agents/skills/noriba-doc-sync/SKILL.md`

**Interfaces:**
- Consumes: Completed QA manifest verification.
- Produces: Synchronized documentation across repository and PR marked `Ready for Review`.

- [ ] **Step 1: Write `noriba-doc-sync/SKILL.md`**
  Author skill definition:
  - Repository-wide documentation audit checklist (`docs/guide/`, `README.md`, `docs/architecture.md`, `.agents/rules/invariants.md`, `skills/*/SKILL.md`).
  - Pruning obsolete sections and updating changed APIs/CLI syntax.
  - Git commit and push protocol.
  - PR finalization: Execute `gh pr ready`, post comprehensive completion summary comment to PR.
  - Strict `<HARD-GATE>`: Present completed PR to human maintainer and wait indefinitely for merge decision.
- [ ] **Step 2: Verify documentation audit checklist**
  Confirm checklist covers all documentation paths in noriba.
- [ ] **Step 3: Commit doc-sync skill**
  `feat(tooling): add noriba-doc-sync skill for documentation audit and PR completion`

---

## Phase 4: Release Gate & Multi-Tool Infrastructure

### Task 9: Author `noriba-release-gate` Skill

**Files:**
- Create: `.agents/skills/noriba-release-gate/SKILL.md`

**Interfaces:**
- Consumes: Merged feature PRs ready for version release.
- Produces: Workspace version bump, Gate 1 verification, Gate 2 review doc, `docs/history.md` changelog, pruned rule files, and release PR.

- [ ] **Step 1: Write `noriba-release-gate/SKILL.md`**
  Author skill definition:
  - Phase 1: Workspace `Cargo.toml` version bump across crates.
  - Phase 2: Gate 1 Mechanical QA execution (`cargo xtask qa run --record <ver>`, `merge`, `status`, `bless`).
  - Phase 3: Gate 2 Whole-Branch Review execution and authoring `docs/superpowers/reviews/<date>-v<ver>-review.md`.
  - Phase 4: Author `docs/history.md` release notes and enforce Rule File Hygiene (pruning ephemeral release notes from `.agents/rules/`).
  - Phase 5: Create Release PR and wait for human merge.
- [ ] **Step 2: Verify release commands and Dual-Gate procedures**
  Confirm commands match Dual-Gate release process in `.agents/rules/process.md`.
- [ ] **Step 3: Commit release-gate skill**
  `feat(tooling): add noriba-release-gate skill for dual-gate release automation`

### Task 10: Multi-Tool Linkage Setup (`.claude/skills/` & `.codex/skills/`) and Verification

**Files:**
- Create: `crates/xtask/src/sync_skills.rs` (or script / xtask subcommand)
- Modify: `crates/xtask/src/main.rs` (if xtask subcommand added)
- Create links: `.claude/skills/*` -> `../../.agents/skills/*`, `.codex/skills/*` -> `../../.agents/skills/*`

**Interfaces:**
- Produces: Transparent directory linkages enabling Claude Code, Antigravity CLI, and Codex CLI to discover all new skills.

- [ ] **Step 1: Establish directory linkages in repository**
  Create junctions / directory symlinks in `.claude/skills/` and `.codex/skills/` pointing to matching `.agents/skills/` folders.
- [ ] **Step 2: Add `cargo xtask sync-skills` command**
  Implement idempotent xtask subcommand to verify and recreate junctions/symlinks across Windows and macOS clone environments.
- [ ] **Step 3: Run cross-platform check and test xtask**
  Run `cargo check-win`, `cargo check-mac`, and `cargo xtask sync-skills`.
- [ ] **Step 4: Commit multi-tool linkage infrastructure**
  `feat(tooling): support multi-tool skill discovery across Claude, Antigravity, and Codex`

### Task 11: Update Repository Guidelines & `.agents/rules/process.md`

**Files:**
- Modify: `.agents/rules/process.md`
- Modify: `AGENTS.md` (if skill index referenced)

**Interfaces:**
- Produces: Official documentation codifying the skills-driven lifecycle into repository rules.

- [ ] **Step 1: Update `.agents/rules/process.md`**
  Update "Contributor & AI Agent Workflow Conventions" and "Spec & Plan First Philosophy" to explicitly reference the new skills (`noriba-dev-lifecycle`, `noriba-backlog`, `noriba-spike`, `noriba-spec`, `noriba-plan`, `noriba-subagent-driven-development`, `noriba-qa-manifest`, `noriba-doc-sync`, `noriba-release-gate`).
- [ ] **Step 2: Verify cross-platform checks and QA lint**
  Run `cargo check-win`, `cargo check-mac`, `cargo xtask qa lint`.
- [ ] **Step 3: Commit process rule updates**
  `docs(process): document codified development and release lifecycle skills`

---

## Phase 5: Verification & End-to-End Dry-Run

### Task 12: End-to-End Verification & Whole-Branch Review

**Files:**
- Read-only verification of all `.agents/skills/`, `.claude/skills/`, `.codex/skills/`, and docs.

- [ ] **Step 1: Verify skill discovery across environments**
  Confirm skill discovery paths for Antigravity, Claude Code, and Codex.
- [ ] **Step 2: Run workspace checks**
  Run `cargo check-win`, `cargo check-mac`, `cargo xtask qa lint`, `cargo fmt --all --check`.
- [ ] **Step 3: Conduct Whole-Branch Review**
  Audit entire branch diff (`main..HEAD`) for invariant adherence and documentation integrity.
