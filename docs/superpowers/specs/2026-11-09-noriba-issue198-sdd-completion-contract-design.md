# Design Specification: SDD Completion Contract & Human Integration Gate

- **Issue**: [#198: skills: align SDD with superpowers completion contract and human integration gate](https://github.com/tablyrocks/noriba/issues/198)
- **Status**: Draft
- **Date**: 2026-11-09
- **Author**: Antigravity Pair-Programmer & Yoichiro
- **Area**: `area:tooling`

---

## 1. Background & Problem Statement

The `noriba-subagent-driven-development` skill enables orchestration of autonomous subagents (implementers and reviewers) inside native `noriba` terminal tabs using P2P messaging (`noriba-cli msg send`).

In recent development tasks (such as Issues #173, #180, and #196), agents executing plans under SDD proceeded past task reviews and pull request creation to autonomously run `gh pr merge --delete-branch`, merging PRs directly into `main` without human review or explicit permission. This violates core project guidelines:
1. `RULE[user_global]` protected branch invariant ("On protected branches `main`, `master`... NEVER commit or push unless 洋一郎 explicitly asks").
2. Superpowers's canonical completion contract (`superpowers:subagent-driven-development`), which enforces a mandatory human integration gate via `superpowers:finishing-a-development-branch`.

An audit revealed that while `noriba-subagent-driven-development` implemented Phase 1 (per-task implementation and two-stage review), it completely lacked:
- **Phase 2: Final Whole-Branch Review** (`MERGE_BASE..HEAD`).
- **Phase 3: Finish via Human Integration Gate** (prompting the user and waiting indefinitely).
- **Explicit Stopping Conditions** (strictly prohibiting unapproved merges, pushes to shared branches, or out-of-worktree side effects).
- **Progress Ledger Protocol** (`progress.md`) to survive context window compacting.

Furthermore, noriba must operate in heterogeneous environments where the `superpowers` plugin may or may not be installed. The skill must adapt gracefully: delegating to `superpowers:finishing-a-development-branch` when present, while executing a robust, self-contained native fallback when absent.

---

## 2. Goals & Non-Goals

### Goals
1. **Three-Phase Lifecycle Alignment**: Restructure `noriba-subagent-driven-development` into three distinct phases:
   - **Phase 1: Task Iteration Loop** (Worker + Spec Compliance Review + Code Quality Review via noriba tabs & P2P messaging).
   - **Phase 2: Final Whole-Branch Review** (Full branch evaluation across `MERGE_BASE..HEAD` using an advanced reasoning model tab).
   - **Phase 3: Finish & Human Integration Gate** (Progress ledger rulings summary + mandatory human choice).
2. **Environment-Adaptive Integration (Superpowers vs Native Fallback)**:
   - If `superpowers:finishing-a-development-branch` is available: delegate directly to it.
   - If `superpowers` is NOT installed: execute an embedded Native Finish Protocol presenting the identical 3 options (1. Merge locally / 2. Push & PR / 3. Keep branch) and waiting indefinitely.
3. **Zero Autonomous Merge Invariant**:
   - Explicitly declare as a non-negotiable invariant that the controller agent MUST NEVER run `gh pr merge` or merge to protected branches without explicit, conversational human instruction.
4. **Self-Contained Whole-Branch Reviewer Contract**:
   - Provide `prompts/whole-branch-reviewer-prompt.md` within `skills/noriba-subagent-driven-development/` so Phase 2 runs hermetically without external dependencies.
5. **Progress Ledger (`progress.md`) Protocol**:
   - Persist completed tasks, commit ranges, and rulings in `.superpowers/sdd/<plan-name>/progress.md` so restarts after context compaction never repeat completed work.
6. **Automatic User Configuration Mirroring**:
   - Synchronize all skill changes from `skills/noriba-subagent-driven-development/` to `~/.gemini/config/skills/noriba-subagent-driven-development/`.

### Non-Goals
- Modifying underlying Rust crate implementations or terminal IPC protocols (this is purely a skill and tooling enhancement).
- Changing the existing Phase 1 two-stage review mechanics (Spec Compliance followed by Code Quality).

---

## 3. Architecture & Lifecycle Specification

```mermaid
flowchart TD
    subgraph Phase1["Phase 1: Task Iteration Loop"]
        T1["Task N Brief & Dispatch"] --> W["Worker Tab (TDD)"]
        W --> SR["Spec Review Tab"]
        SR -- "Pass" --> QR["Quality Review Tab"]
        QR -- "Pass" --> MarkDone["Append to progress.md ledger"]
    end

    subgraph Phase2["Phase 2: Final Whole-Branch Review"]
        MarkDone --> AllDone{"All Tasks Done?"}
        AllDone -- "Yes" --> FPkg["Generate Whole-Branch Diff (MERGE_BASE..HEAD)"]
        FPkg --> FRev["Spawn Whole-Branch Reviewer Tab (Opus / Argon High)"]
        FRev --> FCheck{"Findings?"}
        FCheck -- "Yes" --> FFix["Single Fix Round + Re-review"]
        FFix --> FClean["Whole-Branch Review Clean"]
        FCheck -- "No" --> FClean
    end

    subgraph Phase3["Phase 3: Finish & Human Integration Gate"]
        FClean --> LedgerSum["Collect and Output All 'Ruling:' Entries"]
        LedgerSum --> SPCheck{"superpowers installed?"}
        SPCheck -- "Yes" --> SP["superpowers:finishing-a-development-branch"]
        SPCheck -- "No" --> Native["Native Finish Protocol<br>(Run checks -> Present 3 options)"]
        SP --> HumanWait["★ Wait Indefinitely for Human Decision ★"]
        Native --> HumanWait
        HumanWait --> Stop["Execute Chosen Action & STOP<br>(NEVER auto-merge PR into main!)"]
    end
```

### 3.1 Phase 1: Task Iteration Loop & Progress Ledger
- At plan startup, initialize `.superpowers/sdd/<plan-name>/progress.md` with:
  ```markdown
  # SDD Ledger — plan: <plan-file-path>
  ```
- After each task passes both Spec and Quality reviews:
  - Append completion record:
    ```markdown
    Task <N>: complete (commits <base7>..<head7>, review clean)
    ```
- Any controller decision overriding an ambiguity, cap, or defect must be recorded as:
  ```markdown
  Task <N>: Ruling: <decision> — <reason> — <cost if wrong>
  ```

### 3.2 Phase 2: Final Whole-Branch Review
When all tasks in the plan are marked complete in `progress.md`:
1. Determine `MERGE_BASE`: `git merge-base main HEAD` (or the plan's base branch).
2. Generate the review brief: `.superpowers/sdd/<plan-name>/final-review-brief.md` containing branch diff stats, commit summary, and links to the design spec and QA manifests.
3. Spawn an isolated reviewer tab with the capable reasoning model (`opus --effort high`, `gemini-4-argon-high`, or `gpt-6-astra`), using `prompts/whole-branch-reviewer-prompt.md`.
4. Reviewer evaluates:
   - Overall architectural cohesion and consistency with `docs/superpowers/specs/`.
   - Invariant integrity across `.agents/rules/`.
   - Cross-platform build status (`cargo check-win` and `cargo check-mac`).
   - QA manifest completeness (`cargo xtask qa lint`).
5. If findings are reported: dispatch at most ONE consolidated fix wave, verify with scoped re-review, and adjudicate any residuals.

### 3.3 Phase 3: Finish & Human Integration Gate
1. **Report Rulings**:
   - Collect every line containing `Ruling:` from `progress.md` and display them under `### Rulings I made` for full transparency.
2. **Adaptive Execution Gate**:
   - Check if `superpowers:finishing-a-development-branch` (or `finishing-a-development-branch`) is registered in available skills.
   - **If Available**:
     - Invoke `superpowers:finishing-a-development-branch`.
   - **If Absent (Native Fallback)**:
     - Run verification checks (`cargo test --workspace`, `cargo check-win`, `cargo check-mac`, `cargo xtask qa lint`).
     - Detect workspace environment (worktree vs normal checkout).
     - Present the 3 canonical choices to the user:
       ```text
       Implementation and whole-branch review are complete! What would you like to do?
       1. Merge back to <base-branch> locally
       2. Push and create a Pull Request
       3. Keep the branch as-is (I'll handle it later)

       Which option?
       ```
     - **WAIT indefinitely for explicit human instruction**.
     - Execute the selected option:
       - **Option 1**: Checkout base branch, pull, merge feature branch, re-verify tests, delete feature branch if requested.
       - **Option 2**: Push topic branch (`git push origin <branch>`), create PR (`gh pr create`), output PR URL, and **STOP IMMEDIATELY**.
       - **Option 3**: Leave branch untouched and report.
     - Clean up `.superpowers/sdd/<plan-name>/`.

---

## 4. Stopping Conditions (Non-Negotiable Directives)

The following four conditions represent absolute boundaries where the autonomous agent MUST STOP and await human guidance:
1. **Irreversible or Destructive Operations**: Any action that deletes untracked work, force-pushes, drops stashes, or overwrites non-recoverable state.
2. **Security-Sensitive Actions**: Modifying authentication secrets, access permissions, network listeners, or credential stores.
3. **External Side Effects (Zero Autonomous Merge)**:
   - Merging pull requests into `main` or any protected branch.
   - Pushing commits directly to shared/protected branches without a pull request.
   - Publishing packages, crates, or release tags.
4. **Unresolvable Structural Plan Defects**: When requirements in the plan conflict fundamentally with codebase reality and every possible path forward is guesswork.

---

## 5. File Layout & Deliverables

| Target Path | Purpose |
| :--- | :--- |
| `skills/noriba-subagent-driven-development/SKILL.md` | Primary skill definition updated with 3-phase lifecycle, stopping conditions, and adaptive finish gate. |
| `skills/noriba-subagent-driven-development/prompts/whole-branch-reviewer-prompt.md` | Prompt contract for the Phase 2 Whole-Branch Reviewer. |
| `~/.gemini/config/skills/noriba-subagent-driven-development/*` | User-level skill mirror kept in sync. |
| `docs/history.md` | Release/change record under development notes. |

---

## 6. Verification Strategy

1. **Self-Review & Markdown Integrity**:
   - Verify all links, code blocks, and diagrams in `SKILL.md` and prompts conform to standard GFM and noriba guidelines.
2. **Dual-Gate & Repository Checks**:
   - `cargo check-win`
   - `cargo check-mac`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo fmt --all --check`
   - `cargo xtask qa lint`
3. **User Config Synchronization Check**:
   - Verify exact bit-for-bit equivalence between repo `skills/noriba-subagent-driven-development/` and `~/.gemini/config/skills/noriba-subagent-driven-development/`.
