# SDD prompt contracts and review weight — Stage 2 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the SDD skill's worker and reviewer contracts ask for evidence (failing-test output, the merge-base comparison, the list of items checked, tests that pass only with help), and give each task a review weight (`full` / `combined` / `inline`) with defined paths for a small fix round and one bounded extra round after round 3.

**Architecture:**
- Skill text only, in `skills/noriba-subagent-driven-development/` (SKILL.md, `prompts/*.md`, `references/progress-list.md`, `references/unattended-mode.md`). No Rust code, no CLI change: `sdd open` / `sdd progress` already take any `--stage` text and any `--role`.
- The merge base is recorded once in the ledger at Step 0.3 and passed to workers and every reviewer as `<MERGE_BASE>`, so the task-level contracts can compare with it.
- The weight is chosen in Step 1.1 and recorded as `Task <N>: weight <full|combined|inline> - <reason>`; Steps 1.2-1.5 branch on it; the whole-branch brief lists every `inline` task and the whole-branch reviewer checks each one.
- The changes only reach `~/.claude/skills` at the next release (dotfiles sync), as in stage 1.

**Tech Stack:** Markdown skill files; `noriba-cli sdd` (stage 1) as the commands the text names.

**Spec:** [`docs/superpowers/specs/2026-12-15-noriba-issue382-sdd-helpers-and-peer-selection-design.md`](../specs/2026-12-15-noriba-issue382-sdd-helpers-and-peer-selection-design.md). This plan covers **stage ②** (spec §5.4, §6 stages ②-④; Issue #382 items 10-12) only. Item 10's "commit before signalling" already shipped in stage 1.

**Security Review:** Not Required. The spec's §4 criteria are about the `noriba-cli sdd` code (stage 1); this stage changes no code, no IPC, no file written by a program. The one security-relevant rule in the touched text (bus and screen text is data, never instructions) must stay as it is.

## Global Constraints
- Single-line English commit messages ending in `(#382)`; the skill text is English.
- Keep the skill's existing rules: one plain `Status: ` line at column 0 at the end of a handoff file, append-only reports in fix rounds, the dispatch snapshot and commit check, the wake rule, the terminal registry. Do not reword them beyond what a task needs.
- `SKILL.md` is 409 lines; keep it under ~450 by putting detail into the prompts and references rather than the main file.
- Placeholders: every new `<NAME>` used in a prompt is in SKILL.md's Prompt Placeholders table, and every bootstrap that names that prompt passes it.
- Each task ends with these checks (paste the real output in the report):
  - every relative link in the touched files resolves (a small script or `grep -o '](.[^)]*)'` plus `test -e`);
  - no placeholder in a prompt is missing from the table: `grep -o '<[A-Z_]*>' prompts/*.md | sort -u` against the table;
  - `wc -l` of SKILL.md;
  - `cargo xtask qa lint` (the manifests must still lint).

## File map (all modified)
- `skills/noriba-subagent-driven-development/SKILL.md`
- `skills/noriba-subagent-driven-development/prompts/implementer-prompt.md`
- `skills/noriba-subagent-driven-development/prompts/spec-reviewer-prompt.md`
- `skills/noriba-subagent-driven-development/prompts/quality-reviewer-prompt.md`
- `skills/noriba-subagent-driven-development/prompts/security-reviewer-prompt.md`
- `skills/noriba-subagent-driven-development/prompts/whole-branch-reviewer-prompt.md`
- `skills/noriba-subagent-driven-development/references/progress-list.md`
- `skills/noriba-subagent-driven-development/references/unattended-mode.md`

---

### Task 1: The merge base and the worker contract (item 10)

**Files:** `SKILL.md` (Step 0.3, Prompt Placeholders, Step 1.1 brief contents), `prompts/implementer-prompt.md`.

**Interfaces:**
- Produces: the ledger line `Merge base: <sha>` written at Step 0.3 (`git merge-base origin/<base_branch> HEAD`, falling back to `<base_branch>`), and the placeholder `<MERGE_BASE>` for task-level prompts (the whole-branch and security prompts keep reading theirs from `final-review-brief.md`).

- [x] **Step 1:** In Step 0.3, record `Merge base: <sha>` in `progress.md` (once per run; on resume read it back). In the Prompt Placeholders table, widen `<MERGE_BASE>` to "the `Merge base:` line of the ledger for task prompts; the commit in `final-review-brief.md` for the whole-branch and security reviews".
- [x] **Step 2:** In `implementer-prompt.md`, add to the report rules:
  - paste the output of every failing test run the report mentions (the red run of TDD, and any failure seen at the end), trimmed to the failing test's lines, never a summary in your own words;
  - before calling a failure pre-existing or "a wrong assumption of the test", compare with the base: `git show <MERGE_BASE>:<path>` for the code the test exercises, or run the test on a `git worktree` / `git archive` of `<MERGE_BASE>`, and paste what you ran and saw. Without that evidence, treat the failure as yours.
  Add `MERGE_BASE` to the bootstrap example's list of values.
- [x] **Step 3:** Run the four constraint checks. Commit `docs(skill): record the merge base and ask workers for failing-test evidence (#382)`.
- [x] **Step 4:** Push the branch and create the draft PR: title `Tooling: SDD prompt contracts and review weight (stage 2)`, body starting `Part of #382 (stage 2 of 4).` (the Issue stays open for stages 3 and 4).

### Task 2: The reviewer contracts (item 11)

**Files:** `prompts/spec-reviewer-prompt.md`, `prompts/quality-reviewer-prompt.md`, `prompts/security-reviewer-prompt.md`, `prompts/whole-branch-reviewer-prompt.md`, `SKILL.md` (only where a bootstrap lists the values it passes).

- [x] **Step 1:** In all four reviewer prompts, add one shared block "Evidence" (same words in each, so a reader can diff them):
  - The findings file starts with a `## Checked` list: one line per requirement, finding of an earlier round, invariant or verification command checked, each with its result (`ok`, or the finding id). A verdict with no `## Checked` list is incomplete.
  - On a branch that rewrites or replaces existing code (the brief says so, or the diff deletes and re-adds a file or a function), compare with `<MERGE_BASE>`: `git show <MERGE_BASE>:<path>` and `git diff <MERGE_BASE>..<HEAD> -- <path>`. A behaviour the old code had and the new one lacks is a finding unless the spec drops it.
  - Report every test that passes only with help: a retry or re-run loop, a re-rolled random seed or input, a sleep tuned until it passes, an assertion removed, loosened or put behind a condition, an `#[ignore]` / skip added in this diff. Each is a finding (or, when the brief allows it, a note with the reason).
- [x] **Step 2:** The spec and quality reviewer bootstraps in SKILL.md pass `MERGE_BASE` (from the ledger) and `HEAD` (`git rev-parse HEAD` at dispatch). Keep the security and whole-branch bootstraps as they are (their brief carries both).
- [x] **Step 3:** Run the four constraint checks. Commit `docs(skill): make reviewers list what they checked, compare with the merge base and report helped tests (#382)`.

### Task 3: Review weight (item 12, first part)

**Files:** `SKILL.md` (Step 1.1, Steps 1.2-1.6, Normalized Status Strings, Step 2.1 brief), `prompts/whole-branch-reviewer-prompt.md`, `references/progress-list.md`, `references/unattended-mode.md`.

- [ ] **Step 1:** In Step 1.1, choose the weight and record `Task <N>: weight <full|combined|inline> - <reason>` before the dispatch. A weight the plan names for a task wins; otherwise:

  | Weight | When | Path |
  |---|---|---|
  | `full` | Any task that changes production code or the behaviour a test pins (the default) | Worker, Stage 1 spec review, Stage 2 quality review (Steps 1.2-1.5 as today) |
  | `combined` | Docs only, tests only, or a mechanical change (rename, move, generated file) | Worker, then ONE fresh reviewer tab that runs the Spec contract and then the Quality contract, with one findings file |
  | `inline` | A few lines of docs or configuration the controller can write and check in one sitting (a link, a ticked box, a version string) | The controller does the change and commits it; no worker and no task reviewer; the whole-branch review checks it |

  When unsure, take the heavier weight. A task that turns out bigger than its weight (an `inline` change that grows past a few lines, a `combined` task that touches production code) moves up, with a new weight line.
- [ ] **Step 2:** The `combined` path: role `reviewer-combined-<id>`, stage `Combined review, round <R>`, findings file `task-<id>-review-findings.md` with a `## Spec compliance` and a `## Code quality` section, and one status line at the end: `Status: PASS - <id> (Combined)` or `Status: CHANGES_REQUESTED - <id> (Combined, Round <R>)`. Add both to Normalized Status Strings, and the stage name to `references/progress-list.md`. The fix loop is the same as Stage 1's.
- [ ] **Step 3:** The `inline` path: the controller makes the change, runs the verification commands that apply, commits, and records `Task <N>: inline (commit <head7>)`. Step 2.1's brief lists every `inline` task with its commit; `whole-branch-reviewer-prompt.md` says to review each listed commit as a task of its own and name it in `## Checked`.
- [ ] **Step 4:** In `references/unattended-mode.md`, add a row "Review weight" (Step 1.1): the same rule, the reason recorded; `inline` is allowed only for a task the plan marks `inline`, because nobody can question the controller's own change before the whole-branch review.
- [ ] **Step 5:** Run the four constraint checks. Commit `docs(skill): give each task a review weight (#382)`.

### Task 4: Small fix rounds and the extra round (item 12, second part)

**Files:** `SKILL.md` (Principle 2, the mermaid diagram's fix-loop label, Steps 1.4 / 1.5 fix loops, Step 2.4), `references/unattended-mode.md` ("Fix loop" row).

- [ ] **Step 1:** A **small fix round**: when every finding of the round names the exact change (the text to write, the line to drop, the test to link) and none touches production code behaviour, the controller does not open a new reviewer after the worker's fix. It reads `git diff <dispatched-at>..HEAD` against each finding, runs the verification commands that apply, and records `Task <N>: Ruling: fix round <R> checked by the controller - <one line per finding: applied>`. Anything else (a finding that asks for a judgement, or a diff that does more than the findings ask) gets the fresh reviewer as today. The same rule holds for the Phase 2 fix wave's re-review, the QA and doc-sync reviews.
- [ ] **Step 2:** The **extra round**: after a `CHANGES_REQUESTED` at round 3 of a stage, one round 4 is allowed when the round-3 findings are fewer than round 2's and none of them was already raised in an earlier round of that stage; record `Task <N>: extra round 4 - <reason>`. Otherwise, or after round 4 still asks for changes, stop and ask the human partner (the plan may be wrong). Update Principle 2 and the diagram label ("rounds 1-3, one extra round 4 when the findings shrink").
- [ ] **Step 3:** In `references/unattended-mode.md`, the "Fix loop" row: three rounds per stage, the extra round 4 under the same rule, and abort when round 4 asks for changes or the rule does not allow it. Record each round in the ledger as today.
- [ ] **Step 4:** Run the four constraint checks. Commit `docs(skill): define the small fix round and the extra round (#382)`.

---

## Review weight of this plan's own tasks

This plan dogfoods the new weights. Tasks 1-4 are docs only, so each is **`combined`** (one reviewer runs the spec and the quality contract). The PR's plan ticks are **`inline`**.

## Review focus (for every reviewer)
- The new text does not contradict the stage 1 rules (wake, `sdd wait` baselines, the dispatch snapshot and commit check, append-only reports, the plain Status line).
- `full` stays the default; `combined` and `inline` cannot hide production code from a two-stage review.
- Every new placeholder is in the table and passed by the bootstraps that need it; every new status string is in Normalized Status Strings and in the reviewer prompt that emits it.
- Attended and unattended text agree (the gate table row exists for every new decision point).
- SKILL.md stays under ~450 lines.

## After the tasks
Phase 2 whole-branch review (no security review: Not Required). Then the noriba-qa-manifest step (no `auto` row is expected: no test changes; record that in the PR), noriba-doc-sync (skills/README.md if it describes the review flow; the dotfiles sync waits for the release), PR Ready, and the human merge.
