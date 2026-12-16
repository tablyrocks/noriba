# SDD small rules — Stage 4 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add the six small rules of Issue #382 (items 13-18) to the SDD skill:
- the controller writes to the human in the conversation's language, while everything for subagents stays in English (13);
- no question dialog while a subagent or host can deliver a message with auto-enter (14);
- free disk space is checked between tasks (15);
- a privacy declaration in the project's instructions settles Work / Non-Work without asking (16);
- the scratch folder is kept until the branch is merged, and its removal is then offered (17);
- a plan that changes what a user sees has a task that runs the app and looks at it (18).

**Architecture:**
- Skill text only, in `skills/noriba-subagent-driven-development/`, plus two lines in the project's own plan skill `.claude/skills/noriba-plan/SKILL.md` (item 18). No Rust code and no CLI change.
- `SKILL.md` is 437 lines; it must stay at or under 455. Detail that does not fit goes into the existing references (`unattended-mode.md`, `peer-hosts.md`, `progress-list.md`).
- Unattended mode gets a gate-table row for each new human point (disk, privacy declaration, look task), so an unattended run never waits on a human.
- The changes reach `~/.claude/skills` only at the next release (dotfiles sync), as in stages 1-3.

**Tech Stack:** Markdown skill files.

**Spec:** [`docs/superpowers/specs/2026-12-15-noriba-issue382-sdd-helpers-and-peer-selection-design.md`](../specs/2026-12-15-noriba-issue382-sdd-helpers-and-peer-selection-design.md).
- This plan covers **stage ④** only: spec §5.6 and §6 stages ②-④, which are Issue #382 items 13-18.
- Non-goals from spec §2 stay as they are.

**Security Review:** Not Required.
- No code, no IPC, and no file that a program writes changes.
- Item 16 touches the privacy gate. It must not weaken it:
  - only an explicit declaration counts; a licence file alone, or an unclear statement, is not one;
  - two declarations that disagree, or none, mean the question is asked as before;
  - in unattended mode the answers file's `privacy_mode` is still required, and a declaration that contradicts it aborts the run.

## Global Constraints
- Commit messages are single-line English ending in `(#382)`. The skill text is English.
- Keep the skill's existing rules and do not reword them beyond what a task needs: the wake rule, the handoff baseline, the commit check, review weights, the small fix round, the extra round, the terminal registry and the peer-host procedure.
- A run that hits none of the new cases behaves exactly as before.
- Each task ends with these checks (paste the real output in the report):
  - every relative link in the touched files resolves (`grep -o '](.[^)]*)'` plus `test -e`);
  - no placeholder in a prompt is missing from SKILL.md's Prompt Placeholders table: `grep -o '<[A-Z_]*>' prompts/*.md | sort -u` against the table;
  - `wc -l` of SKILL.md (at most 455);
  - `cargo xtask qa lint`.

## File map
- Modify:
  - `skills/noriba-subagent-driven-development/SKILL.md`
  - `skills/noriba-subagent-driven-development/references/unattended-mode.md`
  - `skills/noriba-subagent-driven-development/references/peer-hosts.md`
  - `skills/noriba-subagent-driven-development/references/progress-list.md`
  - `.claude/skills/noriba-plan/SKILL.md` (Task 3 only)

---

### Task 1: Talking to the human (items 13, 14, 16)

**Weight:** combined (skill text only).

**Files:**
- Modify `SKILL.md`:
  - Step 0.1 (privacy declaration, the `environment.md` template);
  - section 8, Invariants & Rules (two new invariants, numbered 13 and 14);
  - Step 3.3 (the three finish options are shown in the human's language).
- Modify `references/peer-hosts.md` §2 and §8 (the question form follows Invariant 14).
- Modify `references/unattended-mode.md` (the Privacy and engine row; the outcome file stays English).

**Interfaces:**
- Produces:
  - `environment.md` line `- privacy_source: <file>:<line> | asked` (Step 0.1).
  - Invariant 13 "Human Language" and Invariant 14 "No Question Dialog While Messages Can Arrive", which Tasks 2 and 3 refer to.

**Requirements:**
- Item 13, Invariant 13:
  - Everything the controller writes to the human in the conversation is in the language the human uses there: questions, progress notes, escalations, the `### Rulings I made` summary (ledger lines are translated or summarized when shown) and the three finish options (same three choices in the same order, translated).
  - The `sdd progress --reason` text is shown to the human, so it is in that language too.
  - Everything a subagent or host reads stays in English: briefs, bootstraps, prompt contracts, probes, fix directives. Reports, findings and the ledger stay in English. Commit messages and PR text follow the Project Profile's conventions.
  - The unattended `outcome.md` stays English, because a program reads it.
- Item 14, Invariant 14:
  - While a message from a subagent or a host can be pasted into the controller's terminal with auto-enter, ask the human in plain text (a numbered list), never with a question dialog such as Claude Code's `AskUserQuestion`. A message auto-entered into an open dialog can answer or dismiss it.
  - That is the case under `wake: message` while any child tab is open, while a probe reply is outstanding (peer-hosts.md §3), while a chosen host's agent is working (§5) and while an Area Lead runs (section 7).
  - Under `wake: wait` with only local tabs, the children send no messages, so a dialog is allowed. Before any tab is opened or any message sent (Step 0.1 and peer-hosts.md §2), a dialog is allowed too.
  - peer-hosts.md §2 keeps its multi-select question, with a pointer to Invariant 14; §8 (a host that appears mid-run) asks in text when Invariant 14 applies.
- Item 16, Step 0.1:
  - Before asking Work / Non-Work, read the root `CLAUDE.md` and `AGENTS.md` (and the rule files they point to) for a privacy declaration: an explicit statement that the project is confidential or must not be used for model training (Work), or that it is personal or open source with nothing confidential (Non-Work).
  - One clear declaration: use it without asking, record `privacy_source: <file>:<line>`, and tell the human in one line which mode was taken and from where.
  - No declaration, an unclear one, or two that disagree: ask as before and record `privacy_source: asked`.
  - A licence file alone, or a README that says the code is public, is not a declaration.
  - The engine rules of each mode do not change.
- Unattended (Privacy and engine row): `privacy_mode` is still required. When the instructions hold a clear declaration that contradicts it, abort.

**Test scenarios** (read through the text, no code):
- A project whose `CLAUDE.md` says "This repository is confidential; do not use it for training" → Work, no question, `privacy_source` names the line.
- A project with only a `LICENSE` file → the question is asked.
- `wake: message`, a worker tab open, the controller needs a decision → a numbered text question, no dialog.

- [x] **Step 1:** Write the Step 0.1 text and the `privacy_source` template line.
- [x] **Step 2:** Add Invariants 13 and 14, and the language note to Step 3.3.
- [x] **Step 3:** Update peer-hosts.md §2 and §8 and the unattended row and outcome note.
- [x] **Step 4:** Run the Global Constraints checks.
- [x] **Step 5:** Commit: `docs(skill): human language, no dialog while messages can arrive, privacy declaration (#382)`. Push, and create the draft PR: title `Tooling: SDD small rules (stage 4)`, body starting `Part of #382 (stage 4 of 4).`

---

### Task 2: Disk check and scratch cleanup (items 15, 17)

**Weight:** combined (skill text only).

**Files:**
- Modify `SKILL.md`: Step 0.2 (one Project Profile field), Step 1.1 (the disk check), Step 3.3 (when `<DIR>` is removed).
- Modify `references/unattended-mode.md`: a new "Disk" row.
- Modify `references/progress-list.md`: the Finish line that says the scratch folder is removed.

**Interfaces:**
- Consumes: Invariant 13 (Task 1) for the wording shown to the human.
- Produces: Project Profile field `- disk_min_gb: <the free space the project's instructions ask for; 10 when they name none>`.

**Requirements:**
- Item 15:
  - Before each task's dispatch (Step 1.1, so between tasks) and before Step 2.1, check the free space of the drive that holds the repository, and of the build output folder when the profile names one on another drive. Use `df -Pk <path>` in a POSIX shell, or `(Get-Item <path>).PSDrive.Free` in PowerShell.
  - Record `Task <N>: disk <free> GB free` in the ledger.
  - Below `disk_min_gb`: do not dispatch. Show the row as stopped (`sdd progress ... stopped --reason ...`) and tell the human how much is free and what usually takes the space (the build output). The controller never deletes build output or caches itself; the human frees space or says to go on.
  - A remote host's disk is the `disk_free` of its probe; it is not checked again.
- Unattended "Disk" row: below `disk_min_gb`, abort with the free space in the reason.
- Item 17:
  - Step 3.3 no longer removes `<DIR>` right after the finish choice.
  - Option 1 (merged here) or a merge the human reports later: offer to remove `<DIR>`, and remove it only on a yes.
  - Option 2 (PR) and option 3 (keep): keep `<DIR>`, because PR feedback rounds use its ledger and reports. Say that it is kept and that removal will be offered after the merge. When the human later says the PR is merged, offer removal then.
  - The same applies when Step 3.3 delegates to `superpowers:finishing-a-development-branch`.
  - `.superpowers/sdd/peer-hosts.md` is outside `<DIR>` and is never part of this cleanup.
  - The unattended Finish row is unchanged: an unattended run never removes `<DIR>`.
- progress-list.md: the "Finish `done`" row says "after the human's choice", without "before the scratch folder is removed". The note that a report must never be a row target stays, reworded so it does not say the folder is deleted at Finish (it is deleted after the merge).

**Test scenarios** (read through the text):
- 8 GB free with `disk_min_gb: 10` → no dispatch, row stopped, the human is told.
- Option 2 chosen → `<DIR>` kept; the human later says "merged" → removal offered.

- [ ] **Step 1:** Add `disk_min_gb` to the profile template and the check to Step 1.1 and before Step 2.1.
- [ ] **Step 2:** Rewrite Step 3.3's removal of `<DIR>`.
- [ ] **Step 3:** Update unattended-mode.md (Disk row) and progress-list.md.
- [ ] **Step 4:** Run the Global Constraints checks.
- [ ] **Step 5:** Commit: `docs(skill): check free disk between tasks and keep the scratch folder until merge (#382)`. Push, and post the review comment.

---

### Task 3: A look task for plans that change the UI (item 18)

**Weight:** combined (skill text only).

**Files:**
- Modify `SKILL.md`: Step 0.2 (one Project Profile field and the check of the plan), Step 1.1 (the `look` weight row or a short paragraph).
- Modify `references/unattended-mode.md`: a new "Look task" row, and one line in the outcome file.
- Modify `.claude/skills/noriba-plan/SKILL.md`: Core Principles item 3 gets one bullet.

**Interfaces:**
- Consumes: Invariant 13 and 14 (Task 1).
- Produces: Project Profile field `- run: <the command that starts the app for a look, as the project's docs write it, with the isolation they name for a dev run; "none">`, and the ledger line `Task <N>: look - <what was seen> - <pass|fail>`.

**Requirements:**
- Step 0.2: when the plan or spec changes what a user sees (windows, screens, rendering, layout, styles, visible text of the app), check that the plan has a task that runs the app and looks at the change (a look task).
  - Missing: before the first dispatch, tell the human and propose a look task at the end of the plan. Add it to the plan only on a yes; on a no, record a Ruling.
- The look task:
  - It has no worker and no task reviewer. The controller starts the app with the profile's `run` command (never invented; when `run` is `none`, ask the human how to start it).
  - The controller looks itself only when it has a screenshot tool; otherwise it asks the human to look, giving the steps and the expected result from the plan.
  - It records the ledger line `Task <N>: look - <what was seen> - <pass|fail>`.
  - A fail becomes a fix task with a worker, under the normal weights.
  - It never runs against the user's real data: it uses the isolation the project's instructions name for a dev run.
- Unattended "Look task" row: nobody can look. Do not mark the task passed. Show the row as stopped with the reason "needs a human look", record a Ruling, continue, and list the task in `outcome.md` under a new line `Left for a human: <task ids, or "none">`.
- noriba-plan: a plan that changes what a user sees ends with a look task: run the app with `NORIBA_DEV_PROFILE` (so the user's own config and data are untouched) and look at each change on the OSes it affects, with the steps and the expected result written out.

**Test scenarios** (read through the text):
- A plan that restyles the sidebar and has no look task → the human is asked before the first dispatch.
- An unattended run of the same plan with the look task → row stopped, `Left for a human:` lists it, the run continues.

- [ ] **Step 1:** Add `run` to the profile template and the plan check to Step 0.2.
- [ ] **Step 2:** Describe the look task in Step 1.1.
- [ ] **Step 3:** Update unattended-mode.md (Look task row, outcome line) and noriba-plan.
- [ ] **Step 4:** Run the Global Constraints checks.
- [ ] **Step 5:** Commit: `docs(skill): add a look task for plans that change what a user sees (#382)`. Push, and post the review comment.

---

### Task 4: Tick the plan

**Weight:** inline.

- [ ] **Step 1:** Tick Tasks 1-4 as each completes (the controller's own commits), as Step 1.6 says.
