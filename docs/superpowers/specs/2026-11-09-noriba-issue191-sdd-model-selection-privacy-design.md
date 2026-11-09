# Issue #191: SDD Model Selection, Cost Controls, and Privacy Boundary Design

- **Status**: Draft (Reviewed with 洋一郎さん)
- **Author**: Antigravity & 洋一郎さん
- **Date**: 2026-11-09
- **Issue**: [#191](https://github.com/tablyrocks/noriba/issues/191)
- **Branch**: `feat/191-sdd-model-selection-and-privacy-boundary`

---

## 1. Background & Motivation

In Issue #189, `noriba-subagent-driven-development` was introduced to execute implementation plans by orchestrating autonomous subagents (implementers and reviewers) inside native noriba terminal tabs.

During the first live dogfooding run (Issue #107), a critical operational and cost anomaly occurred:
1. **Unconstrained Model Fallback**:
   The controller agent spawned worker and reviewer tabs without explicitly passing `--model` flags. As a result, the underlying CLI engine (`claude`) defaulted to its heavyweight default model (`claude-opus-5-5`), causing lightweight multi-turn TDD implementation tasks to run on the most expensive model.
2. **Missing Cost Controls**:
   Cost control is foundational to multi-agent swarms. Token accumulation in implementation loops (which account for 80–90% of total plan tokens) must be strictly constrained to fast, economical models. Running without explicit model selection violates this core principle.
3. **Data Privacy & Training Boundary**:
   Under consumer subscription plans (such as "Google AI Pro"), transmitted user prompt data is used for model training. When developing work-related, enterprise, or confidential software, using an engine bound to model training terms represents an unacceptable data leak risk. Conversely, for non-work, personal, or open-source projects, high-throughput engines like Antigravity CLI (`agy`) with Gemini 3.8 Flash provide exceptional cost efficiency.
4. **Parent/Child Agent Decoupling**:
   There is no architectural reason why a child subagent must inherit the parent agent's CLI engine. An Antigravity CLI controller can safely spawn Claude Code or Codex subagents, and vice versa.

This design establishes mandatory model tiering, strict CLI argument templates, and an upfront Phase 0 privacy assessment.

---

## 2. Goals & Non-Goals

### Goals
- **Mandatory `--model` Invariant**: Prohibit launching subagent terminal tabs without explicit model identification. Every worker and reviewer command must pass `--model <MODEL>` (or equivalent CLI flag).
- **Upfront Phase 0 Work vs. Non-Work Privacy Assessment**: Before dispatching any subagents, the controller must ask the human partner whether the task is work (confidential / model training prohibited) or non-work (OSS / personal).
- **Privacy-Aware CLI Filtering**:
  - If **Work**: Disallow `agy` under consumer Google AI Pro accounts where inputs are trained upon; restrict subagent engines to zero-data-retention options (`claude` via commercial API / Zero Data Retention, or OpenAI Codex).
  - If **Non-Work / OSS**: Permit `agy` (Gemini 3.8 Flash / Argon) alongside `claude` and `codex`.
- **Role-Based Reasoning Tiering**:
  - **Worker (Implementer)**: Fast, economical model with low reasoning effort (`claude --model sonnet --effort low`, `agy --model gemini-3.8-flash-low`, `codex -m gpt-6-sol -c reasoning_effort="low"`).
  - **Reviewers (Spec & Quality)**: Top-tier reasoning model with high effort (`claude --model opus --effort high`, `agy --model gemini-4-argon-high --effort high`, `codex -m gpt-6-astra -c reasoning_effort="high"`).
- **Skill Documentation & Sync**: Update `skills/noriba-subagent-driven-development/` and mirror to user config (`~/.gemini/config/skills/`).

### Non-Goals
- Modifying noriba native Rust code (this change affects agent skills and documentation under `skills/`).
- Managing cloud subscription billing or API token keys inside noriba.

---

## 3. Architecture & Key Decisions

### Decisions Table

| # | Topic | Decision | Rationale |
|---|---|---|---|
| **D1** | **Mandatory Model Selection** | Never permit bare `<cli>` without `--model`. The skill explicitly marks omitting `--model` as an invariant violation. | Prevents silent fallback to expensive default models (e.g. Opus 5.5). |
| **D2** | **Phase 0 Privacy Gate** | Add an explicit user prompt at Phase 0 asking Work vs. Non-Work. | Solves Google AI Pro data training risk before any worker or reviewer is spawned. |
| **D3** | **Parent-Child Independence** | Subagents select their CLI engine independently from the controller. | The controller running in Antigravity can dispatch Claude Code workers without conflict. |
| **D4** | **Token Economics Optimization** | Implementers use fast models (Sonnet/Flash/Sol) with low effort; Reviewers use deep models (Opus/Argon/Astra) with high effort. | Workers generate 80-90% of tokens in iterative tool loops; Reviewers generate <20% in single-shot evaluation. |
| **D5** | **Environment Snapshot** | Store chosen engine, privacy mode, and models in `.superpowers/sdd/<plan-name>/environment.md`. | Preserves consistency across turns, restarts, and multi-day plans. |

---

## 4. Detailed Specification

### 4.1 Phase 0 Privacy & Engine Gate

In `skills/noriba-subagent-driven-development/SKILL.md`:

```markdown
### Phase 0: Setup, Plan Reading & Topology Discovery

#### Step 0.1: Work vs. Non-Work Privacy Assessment (Mandatory Human Gate)
Before launching any subagent tabs, the Controller MUST ask the user:
"Is this task for Work (confidential / model training prohibited) or Non-Work (personal / OSS)?"

- **If Work**:
  - Restrict engine choices to Zero-Data-Retention engines (`claude` via commercial API / Enterprise, or `codex`).
  - Prohibit `agy` (Google AI Pro consumer terms train on data).
- **If Non-Work / OSS**:
  - Permit `agy` (`gemini-3.8-flash-low`, `gemini-4-argon-high`), `claude`, and `codex`.

Record decisions in `.superpowers/sdd/<plan-name>/environment.md`:
- `privacy_mode`: `work` or `non-work`
- `engine`: `claude` | `agy` | `codex`
- `worker_model`: exact model string
- `reviewer_model`: exact model string
```

### 4.2 Updated Model & Flag Catalog (`references/model-catalog.md`)

```markdown
| Role | Claude Code (`claude`) | Antigravity CLI (`agy`) | OpenAI Codex CLI (`codex`) |
| :--- | :--- | :--- | :--- |
| **Worker (Unit Implementer)** | `--model sonnet --effort low` *(small tasks: `--model haiku`)* | `--model gemini-3.8-flash-low --effort low` | `-m gpt-6-sol -c reasoning_effort="low"` |
| **Spec Reviewer** | `--model opus --effort high` | `--model gemini-4-argon-high --effort high` | `-m gpt-6-astra -c reasoning_effort="high"` |
| **Code Quality Reviewer** | `--model opus --effort high` | `--model gemini-4-argon-high --effort high` | `-m gpt-6-astra -c reasoning_effort="high"` |
| **Sub-Controller (Area Lead)** | `--model sonnet --effort medium` | `--model gemini-4-argon-medium --effort medium` | `-m gpt-6-sol -c reasoning_effort="medium"` |
```

### 4.3 Hardened Command Invocation Templates

In `SKILL.md` Section 5:

- **Worker Launch**:
  ```bash
  # Claude Code
  noriba-cli terminal open --role "worker-<id>" --desc "Worker Task <id>" -- claude --model sonnet --effort low --dangerously-skip-permissions "<bootstrap-prompt>"

  # Antigravity CLI (Non-Work only)
  noriba-cli terminal open --role "worker-<id>" --desc "Worker Task <id>" -- agy --model gemini-3.8-flash-low --effort low --dangerously-skip-permissions "<bootstrap-prompt>"

  # OpenAI Codex
  noriba-cli terminal open --role "worker-<id>" --desc "Worker Task <id>" -- codex -m gpt-6-sol -c reasoning_effort="low" --dangerously-bypass-approvals-and-sandbox "<bootstrap-prompt>"
  ```

- **Spec Reviewer Launch**:
  ```bash
  # Claude Code
  noriba-cli terminal open --role "reviewer-spec-<id>" --close-on-exit -- claude --model opus --effort high --dangerously-skip-permissions "<spec-reviewer-bootstrap>"

  # Antigravity CLI (Non-Work only)
  noriba-cli terminal open --role "reviewer-spec-<id>" --close-on-exit -- agy --model gemini-4-argon-high --effort high --dangerously-skip-permissions "<spec-reviewer-bootstrap>"

  # OpenAI Codex
  noriba-cli terminal open --role "reviewer-spec-<id>" --close-on-exit -- codex -m gpt-6-astra -c reasoning_effort="high" --dangerously-bypass-approvals-and-sandbox "<spec-reviewer-bootstrap>"
  ```

- **Code Quality Reviewer Launch**:
  ```bash
  # Claude Code
  noriba-cli terminal open --role "reviewer-quality-<id>" --close-on-exit -- claude --model opus --effort high --dangerously-skip-permissions "<quality-reviewer-bootstrap>"

  # Antigravity CLI (Non-Work only)
  noriba-cli terminal open --role "reviewer-quality-<id>" --close-on-exit -- agy --model gemini-4-argon-high --effort high --dangerously-skip-permissions "<quality-reviewer-bootstrap>"

  # OpenAI Codex
  noriba-cli terminal open --role "reviewer-quality-<id>" --close-on-exit -- codex -m gpt-6-astra -c reasoning_effort="high" --dangerously-bypass-approvals-and-sandbox "<quality-reviewer-bootstrap>"
  ```

---

## 5. Verification Plan

1. Verify skill documentation formatting and links:
   - Check all references between `SKILL.md`, `references/model-catalog.md`, and `prompts/`.
2. Verify synchronization:
   - Mirror updated files from `skills/noriba-subagent-driven-development/` to `C:\Users\yoichiro\.gemini\config\skills\noriba-subagent-driven-development/`.
3. Working tree and Git audit:
   - Run `git status` and verify clean diffs with single-line English commits.
