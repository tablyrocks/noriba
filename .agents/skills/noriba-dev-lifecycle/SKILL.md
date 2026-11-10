---
name: noriba-dev-lifecycle
description: "Orchestrate noriba's full development and release lifecycle. Diagnoses the current workspace state (branch, PR, specs, plans, QA manifests) and guides developers and agents to the immediate next phase skill."
argument-hint: "[status | next | <phase-name>]"
allowed-tools: Bash(git *), Bash(gh issue *), Bash(gh pr *), Bash(cargo xtask qa *)
---

# noriba Development & Release Lifecycle Orchestrator

`noriba-dev-lifecycle` is the parent navigation skill governing noriba's disciplined, high-quality development and release lifecycle. It analyzes the active workspace state and guides developers and AI agents through the proper sequence of phases, ensuring no critical step, documentation, or quality gate is skipped.

---

## 1. Lifecycle Overview & Phase Map

```text
┌─────────────────────────────────────────────────────────────────────────────┐
│ 1. noriba-backlog    : 1-at-a-time brainstorm -> Draft Issue -> Board Backlog│
│ 2. noriba-spike      : (Conditional) Hypothesis -> Throwaway prototype -> doc│
│ 3. noriba-spec       : Interactive design -> 2-3 approaches -> Sec -> Branch │
│ 4. noriba-plan       : Bite-sized TDD plan (superpowers:writing-plans)       │
│ 5. SDD Implementation: Early PR -> Visible tabs + P2P msg -> Review comments │
│ 6. noriba-qa-manifest: Strict Rule of Proof -> docs/qa/*.toml & xtask qa lint│
│ 7. noriba-doc-sync   : Audit affected docs -> Ready for Review -> PR wait    │
│ 8. noriba-release-gate: Dual-Gate QA -> Version bump -> history.md -> Rel PR │
└─────────────────────────────────────────────────────────────────────────────┘
```

---

## 2. Workspace State Diagnosis

When invoked with `noriba-dev-lifecycle status` (or without arguments), perform the following state diagnosis:

1. **Git Branch & Cleanliness**:
   ```bash
   git branch --show-current
   git status --short
   ```
   - On `main` / `master` with no active feature branch: Likely Phase 1 (Backlog) or Phase 8 (Post-merge Release Gate).
   - On `feature/<slug>` or `feat/<slug>`: Actively in Phase 3–7.

2. **GitHub Issue & Project Board State**:
   ```bash
   gh issue list --state open -L 10 --search "<keywords>"
   ```
   - Check if an active Issue exists and its column on Project Board #3 (`Backlog`, `ToDo`, `In Progress`, `Done`).

3. **Design & Planning Artifacts**:
   - Check `docs/superpowers/specs/` for the latest design doc matching the feature.
   - Check `docs/superpowers/plans/` for the matching implementation plan.

4. **Pull Request Status**:
   ```bash
   gh pr list --head $(git branch --show-current) --json number,title,isDraft,url
   ```
   - No PR yet: In Phase 3, 4, or beginning of 5.
   - Draft PR active: Inside Phase 5 (SDD loop) or Phase 6 (QA).
   - PR Ready for Review: Phase 7 (Doc sync complete, awaiting human merge).

---

## 3. Phase Routing Table

| Current Workspace State | Current Phase | Immediate Recommended Action / Skill |
| :--- | :--- | :--- |
| Idea in mind, no issue on board | **Phase 1: Ideation** | Run `noriba-backlog` to brainstorm and register Backlog Issue. |
| Issue in Backlog, unfamiliar API/risk | **Phase 2: Spike** | Run `noriba-spike` to test feasibility in isolation. |
| Issue picked for implementation | **Phase 3: Spec** | Run `noriba-spec` for interactive design and branch creation. |
| Spec approved and committed | **Phase 4: Plan** | Run `noriba-plan` to write bite-sized TDD tasks. |
| Plan approved, code work starting | **Phase 5: SDD** | Run `noriba-subagent-driven-development <plan-path>`. Create early PR on Task 1. |
| SDD tasks & Whole-Branch review pass | **Phase 6: QA** | Run `noriba-qa-manifest` to register claims in `docs/qa/*.toml` and lint. |
| QA manifests updated & linted | **Phase 7: Doc Sync**| Run `noriba-doc-sync` to audit/update docs, set PR ready, and wait for merge. |
| Features merged, version release ready | **Phase 8: Release** | Run `noriba-release-gate` for Dual-Gate QA, version bump, and release notes. |

---

## 4. Hard Gate Directives

Every phase enforces a strict `<HARD-GATE>`. AI agents executing noriba tasks MUST comply with these invariants:

1. **Zero Presumption Gate**: Never assume approval, treat silence as consent, or auto-pick options. Always present draft artifacts (Issues, Specs, Plans, PRs) and wait indefinitely for explicit human confirmation.
2. **Zero Autonomous Merge Invariant**: NEVER run `gh pr merge` or autonomously push/merge to protected branches (`main`). Branch integration belongs exclusively to the human maintainer.
3. **Evidence-Before-Assertion Invariant**: Never claim a test or check passes without running the command (`cargo check-win`, `cargo check-mac`, `cargo test`, `cargo xtask qa lint`) and inspecting output.
4. **Early PR Transparency**: Create a draft Pull Request upon the first code commit of implementation and post task review verdicts to PR comments.
