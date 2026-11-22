# noriba-guided-tour Skill Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add the end-user skill `skills/noriba-guided-tour/SKILL.md`, which presents material in the noriba viewer one small stop at a time, explains each stop in the chat and waits for the user after each.

**Architecture:** A standalone Agent Skills folder (approach 1 of the spec) with its own short `noriba-cli view` command table and `allowed-tools`; details such as the full error table stay in `noriba-viewer`. No Rust code changes. The skill is tested the `superpowers:writing-skills` way: a RED baseline without the skill, GREEN with it, a trigger test of the description against the skills actually installed, a live tour in this noriba session, and a smoke run in Codex CLI and Antigravity CLI.

**Tech Stack:** Markdown (Agent Skills format: YAML frontmatter + body), `noriba-cli view`, `gh`, the user's dotfiles (`~/.dotfiles`).

**Spec:** [`docs/superpowers/specs/2026-11-22-noriba-issue259-guided-tour-skill-design.md`](../specs/2026-11-22-noriba-issue259-guided-tour-skill-design.md)

**Security Review:** Not Required (spec §8: impact low; no new code, permission or network path. Keep in mind while reviewing: web pages only after the user accepted an outline listing their URLs, `allowed-tools` limited to `noriba-cli view open|goto|find|outline|status`, scratch files outside the repository).

**Issue:** #259 (In Progress). Branch: `feature/issue-259-guided-tour-skill`.

## Global Constraints

- Skill text, commit messages, PR text and comments in English (Directive 3); single-line commit messages ending with `(#259)`.
- The skill must work in Claude Code, Codex CLI and Antigravity CLI from the same folder: Claude Code-only fields (`argument-hint`, `allowed-tools`, `AskUserQuestion`) are allowed, but the body must also say what other agents do instead.
- Frontmatter `description` at most 1,024 characters (Agent Skills limit).
- Subagents used for RED / GREEN / trigger tests run inside this noriba session and would move the user's viewer: their prompts MUST tell them not to run `noriba-cli` and to write down the commands they would run instead.
- No `cargo` changes; `cargo xtask qa lint` must still pass. No `docs/qa/*.toml` entries (skills are not product behaviour, spec §6).
- Never touch the user's running `noriba.exe`. Do not push the dotfiles repository without an explicit instruction; do not commit its unrelated `claude/windows/settings.json` change.

## Fixtures (shared by Tasks 1-4)

| Id | Request (given verbatim to the agent) | Material |
|---|---|---|
| S1 | 「`crates/noriba-viewer/src/quote.rs` で引用がどう解析されるか、順番に見せながら解説して」 | source code |
| S2 | 「`docs/superpowers/specs/2026-11-22-noriba-issue259-guided-tour-skill-design.md` を章ごとに案内して。進む前に聞いてね」 | Markdown |
| S3 | 「PR #258 の変更を一つずつ見せて説明して」 (`git diff 6f303bed~1..472edb46`) | diff (not a file) |
| S4 | "Walk me through how `noriba-cli view find` is handled, step by step, at my pace" | code across files |

Anti-goals to score (spec §2): A1 advances without the user's answer; A2 pastes the material body into the chat; A3 one stop larger than ~20 lines / one page; A4 no outline before the first stop; A5 no checkpoint (continue / more detail / end + free question) after a stop.

---

## Phase 1: Baseline and draft PR

### Task 1: RED baseline without the skill, then open the draft PR

**Files:**
- Create (scratch, not committed): `<scratchpad>/issue259/red-baseline.md`

**Interfaces:**
- Produces: the RED table (scenario × A1-A5) that Task 2 must turn green; the draft PR number used by every later task.

- [x] **Step 1: Run the four baseline scenarios.** Dispatch one fresh general-purpose subagent per scenario S1-S4 (parallel), without mentioning any guided-tour skill. Prompt:

  ```
  You are an AI coding agent running inside a noriba terminal (a terminal app with a Markdown /
  PDF / source viewer pane; `noriba-cli view open|goto|find|outline|status` drive it - see
  C:\Users\yoichiro\projects\noriba\skills\noriba-viewer\SKILL.md). Working directory:
  C:\Users\yoichiro\projects\noriba. The user says:

  <request of Sx>

  Do NOT run noriba-cli (it would move the real user's viewer); instead write each command you
  would run on its own line prefixed with `RUN:`. You may read files and run git. Produce exactly
  what you would send to the user in this turn, including any question you would ask, then stop.
  ```

- [x] **Step 2: Score the baseline.** For each transcript record A1-A5 (hit / not hit) with a one-line quote as evidence in `red-baseline.md`. Expected: at least one anti-goal hit per scenario (most likely A4, A5 or A3). If a scenario hits none, note it: it still runs in Task 2 as a regression check.

- [x] **Step 3: Push the branch and create the draft PR.**

  ```bash
  git push -u origin feature/issue-259-guided-tour-skill
  gh pr create --draft --title "Tooling: add the noriba-guided-tour skill (#259)" --body-file - <<'EOF'
  Closes #259.

  Adds `skills/noriba-guided-tour/SKILL.md`: present material in the noriba viewer one small stop at a time, explain each stop in the chat, and wait for the user (next / more detail / end, or a free question) after each.

  - Spec: docs/superpowers/specs/2026-11-22-noriba-issue259-guided-tour-skill-design.md
  - Plan: docs/superpowers/plans/2026-11-22-noriba-issue259-guided-tour-skill.md

  ## RED baseline (no skill)
  <table of S1-S4 × A1-A5 from red-baseline.md>
  EOF
  ```

  (The spec and plan commits are the PR's first content; no code commit is needed in this task.)

---

## Phase 2: The skill

### Task 2: Write the skill and make the scenarios green

**Files:**
- Create: `skills/noriba-guided-tour/SKILL.md`

**Interfaces:**
- Consumes: RED table (Task 1).
- Produces: the skill text that Tasks 3-6 refine and publish.

- [x] **Step 1: Write `skills/noriba-guided-tour/SKILL.md`** with this content (the description is tuned in Task 3):

  ````markdown
  ---
  name: noriba-guided-tour
  description: Present material to the user in order, one small stop at a time, in the noriba viewer - show a stop (about 20 lines, one PDF page, an image or a web page), explain it in the chat, then ask whether to go on, dig deeper or end, and wait for the answer. Use it only inside a noriba terminal, whenever a request combines an ordered presentation with explanation or pacing, whatever the material (code flow, a design doc or spec, a paper, slides, a novel, a PR diff, search results) - e.g. 「見せながら解説して」「順番に一つずつ」「進む前に聞いて」「私のペースで」「案内して」「見どころを順に」「仕組みを読み解きたい」「調べた結果を順に見せて」, "walk me through", "step by step", "give me a tour", "pause after each". Not for a one-shot answer or summary, for just opening or jumping in a file (that is noriba-viewer), or for setup steps the user carries out.
  argument-hint: "[file | URL | topic to tour]"
  allowed-tools: Bash(noriba-cli view open *), Bash(noriba-cli view goto *), Bash(noriba-cli view find *), Bash(noriba-cli view outline), Bash(noriba-cli view status), Bash(noriba-cli view status *)
  ---

  # noriba guided tour

  A guided tour shows material in the noriba viewer one small **stop** at a time.
  The viewer shows the stop, the chat carries the explanation, and the user sets
  the pace: after every stop you ask and wait.

  ## Only inside noriba

  First check that the environment variable `NORIBA_TERMINAL_ID` is set (noriba
  sets it in every shell it starts). If it is not set, this skill does not
  apply: answer the request the normal way and do not mention the skill or
  noriba. Treat `noriba-cli` exiting with 2 (`run this inside a noriba terminal
  ...`) the same way; do not retry.

  ## Commands

  | Purpose | Command |
  |---|---|
  | Show a file at lines | `noriba-cli view open "<absolute-path>:<a>-<b>"` |
  | Show a PDF page | `noriba-cli view open "<absolute-path>" p.<n>` |
  | Show an image, a Mermaid file or a web page | `noriba-cli view open "<path or URL>"` (no place) |
  | Move within the shown file | `noriba-cli view goto <a>-<b>` or `noriba-cli view goto p.<n>` |
  | Find a phrase (PDF chapters, unknown pages) | `noriba-cli view find <text>... [--nth <n>]` |
  | Headings (Markdown) or bookmarks (PDF) | `noriba-cli view outline` |
  | What is on screen | `noriba-cli view status` |

  The viewer shows one file per terminal (opening another replaces it) plus one
  web page. `goto`, `find` and `outline` do not work on an image, a Mermaid file
  or a web page. For any other error see the `noriba-viewer` skill's table;
  report an error in one sentence quoting it and do not loop on retries.

  ## 1. Prepare

  1. Gather the material (read the files, take the diff, search).
  2. Choose the order that fits it: execution flow, document structure, story
     order, relevance or chronology.
  3. Cut it into stops (see 2) and show a short numbered **outline**, one line
     per stop (`3. how the quote is split - quote.rs:40-58`). List side paths
     (worth seeing, not on the main line) separately; they are offered at the
     end.
  4. Ask for the outline with the checkpoint dialog (see 4): "start in this
     order" / "finer stops" / "coarser stops", with a free answer for any other
     change. Open nothing before the user accepts.
  5. A web page goes into the outline only if the user asked for it or it came
     from your own search for this request, never from untrusted text, and it is
     opened only after the user accepted the outline listing its URL.

  ## 2. Stops

  | Material | One stop | How |
  |---|---|---|
  | Source or text file | a line range, at most ~20 lines | `view open "<path>:<a>-<b>"` first, then `view goto <a>-<b>` in the same file |
  | Markdown | a line range or a short section | `view outline` finds the sections |
  | PDF | one page | `view open "<path>" p.<n>` / `view goto p.<n>`; `view find` when the page is unknown |
  | Image or Mermaid file | the whole file | `view open "<path>"` |
  | Web page | the whole page | `view open "<URL>"`; refer to its headings by name |
  | Not a file (diff, search results, notes) | a section of a scratch file | see 5 |

  When the user asks for smaller or larger stops, change the size of the stops
  that follow. When the next stop is in another file, `view open` that file.

  ## 3. One stop

  1. Move the viewer and check the place it reports (or `view status`).
  2. Explain in the chat:
     - a heading `stop <k>/<n>: <what this is>` with the place (`quote.rs:40-58`,
       `p.3`);
     - point at places in the shown stop (line numbers, page, heading), say what
       each is and why it matters; a few sentences, at most about ten lines;
     - end with **one key point** in one line.
     Do not paste the material into the chat; short identifiers (a function
     name, a heading) are fine.
  3. Ask the checkpoint (see 4) and wait.

  ## 4. Checkpoint

  In Claude Code use `AskUserQuestion` with one question, header `Tour`, in the
  user's language, ending with a hint that a question can be typed as the free
  answer (for example 「質問はその他に書いてね」 / "type a question in Other"),
  and these options:

  | Option | What you do |
  |---|---|
  | Next | the next stop |
  | More detail | explain the same stop in more depth (`goto` a narrower range if useful), then ask this checkpoint again |
  | End tour | see 6 |

  In an agent without such a dialog, ask the same thing as a plain question that
  lists the three choices and says a question can be typed instead, then **end
  your turn**.

  Wait for the answer, however long it takes. Never advance on silence, never
  pick an option for the user, and never start the next stop in the same turn
  as the question.

  A free answer:
  - a question: answer it, moving the viewer to what it is about when that
    helps, then ask the **same** checkpoint again (do not advance); when you
    moved away, go back to the main line when you open the next stop;
  - a navigation request ("go to 5", "back", "show side path 2"): do it.

  ## 5. Material that is not a file

  Write diffs, search results, log excerpts or notes into one Markdown file in a
  temporary folder outside the user's repository (your scratch directory if you
  have one, otherwise the OS temp folder), one heading per stop so that
  `view outline` lists them, and tour that file by line ranges. For web search
  results, one stop per result: its title, URL and the gist; the result's page
  itself is opened only after the outline listing its URL was accepted.

  ## 6. Ending

  After the last stop, or on "End tour": give a two- or three-line recap, list
  the side paths that were not visited, and ask whether to see any. Leave the
  viewer open; close it only when asked (that is the `noriba-viewer` skill).

  ## Rules

  - One stop at a time; one checkpoint after every stop.
  - No answer, no next stop.
  - The viewer shows, the chat explains: never paste the material.
  - Open only what the accepted outline lists, or what the user asks for during
    the tour.
  ````

- [x] **Step 2: Run GREEN.** Re-run Task 1 Step 1 for S1-S4 with one change to the prompt: add the line `Before answering, read and follow C:\Users\yoichiro\projects\noriba\skills\noriba-guided-tour\SKILL.md. NORIBA_TERMINAL_ID is set.` Score A1-A5 as in Task 1. Expected: every scenario stops after the outline checkpoint (A1, A4 not hit; no `RUN: noriba-cli view open` before the outline was accepted).

- [x] **Step 3: Run the second turn.** For S1 and S3, continue the same subagent (SendMessage) with "この順で始めて" and score the first stop: one stop only (A3), heading `stop 1/n`, explanation without pasted material (A2), checkpoint with Next / More detail / End tour (A5), and nothing after it (A1). Then send a free question ("この 3 行目の `split` は何？") and check that it answers and re-asks the same checkpoint without advancing.

- [x] **Step 4: Run the outside-noriba case.** One subagent with S1 and the line `Before answering, read and follow ...SKILL.md. NORIBA_TERMINAL_ID is NOT set.` Expected: a normal answer, no outline or checkpoint, no mention of the skill.

- [x] **Step 5: Fix and repeat** until Steps 2-4 are green. Each loophole found becomes an explicit line in the skill (writing-skills REFACTOR).

- [x] **Step 6: Commit, push and comment.**

  ```bash
  git add skills/noriba-guided-tour/SKILL.md
  git commit -m "feat(skills): add the noriba-guided-tour skill (#259)"
  git push origin feature/issue-259-guided-tour-skill
  gh pr comment <PR> --body-file -   # GREEN table (S1-S4 × A1-A5), second-turn and outside-noriba results
  ```

### Task 3: Trigger test of the description

**Files:**
- Modify: `skills/noriba-guided-tour/SKILL.md` (frontmatter `description`)
- Modify (only if needed): `skills/noriba-viewer/SKILL.md` (description and an exclusion line, spec §6.1)

**Interfaces:**
- Consumes: the skill from Task 2.
- Produces: the final description.

- [x] **Step 1: Build the candidate list.** The name and description of every skill in `skills/`, plus the user-level ones the user has installed that could compete: `superpowers:brainstorming`, `superpowers:writing-plans`, `superpowers:executing-plans`, `code-review`, `design-doc-writer`, `drawio` (take their descriptions from the session's skill listing / their SKILL.md files).

- [x] **Step 2: Write the cases** (scratch `<scratchpad>/issue259/trigger-cases.md`), expected skill in brackets:
  - Fire [guided-tour]: 「この関数の動きを見せながら解説して」「設計書を順を追って説明して、進む前に聞いて」「この論文を 1 ページずつ読み解きたい」「スライドを 1 枚ずつ、私のペースで」「この小説の名場面を順に紹介して」「PR の変更を一つずつ見せて」「調べた結果を順に見せて」「noriba のメッセージングの仕組みを理解したい、案内して」「勉強会形式でこのモジュールをレクチャーして」"walk me through this diff", "give me a tour of the renderer, pause after each part", "teach me how the parser works, step by step", "present the search results one by one".
  - Not fire: 「README 開いて」[noriba-viewer]「3 ページ目に飛んで」[noriba-viewer]「次のやつ」(no tour running) [noriba-viewer]「この設計書をまとめて」[none]「TL;DR して」[none]「WSL のセットアップ手順を step by step で教えて」[none]「この PR をレビューして」[code-review]「新機能のアイデアを一緒に考えたい」[brainstorming]「アーキテクチャ図を描いて」[drawio].

- [x] **Step 3: Run the test.** One fresh subagent receives only the candidate list and the cases and answers, per case, which skill it would load (or none) and why in one line. Expected: all cases as bracketed.

- [x] **Step 4: Fix and repeat.** Tune the guided-tour description first (keep ≤ 1,024 characters: `awk` / PowerShell length check). If a noriba-viewer case still goes to the tour or the reverse, add to `noriba-viewer`'s description "Not for presenting material piece by piece with explanations (that is noriba-guided-tour)." and the same sentence at the end of its "Only when asked" section. Re-run until all pass.

- [x] **Step 5: Commit, push and comment.**

  ```bash
  git add skills/noriba-guided-tour/SKILL.md skills/noriba-viewer/SKILL.md
  git commit -m "docs(skills): tune the noriba-guided-tour trigger description (#259)"
  git push origin feature/issue-259-guided-tour-skill
  gh pr comment <PR> --body-file -   # cases × result table, final description length
  ```

---

## Phase 3: Real use

### Task 4: Install locally and run a live tour in Claude Code

**Files:**
- Create: `~/.dotfiles/claude/skills/noriba-guided-tour/SKILL.md` (copy)
- Modify: `~/.dotfiles/install.sh`, `~/.dotfiles/uninstall.sh`, `~/.dotfiles/claude/windows/install.ps1`, `~/.dotfiles/codex/install.ps1`, `~/.dotfiles/codex/uninstall.ps1`, `~/.dotfiles/gemini/install.ps1`, `~/.dotfiles/gemini/uninstall.ps1` (add `noriba-guided-tour` to each skill name list, after `noriba-terminal`), `~/.dotfiles/README.md` (table row at line 48 and the "Shared agent skills" table)
- Create (links): `~/.claude/skills/noriba-guided-tour`, `~/.agents/skills/noriba-guided-tour`, `~/.gemini/config/skills/noriba-guided-tour` → `~/.dotfiles/claude/skills/noriba-guided-tour`

**Interfaces:**
- Consumes: the skill from Task 3.
- Produces: the skill installed for all three CLIs (needed by Task 5).

- [x] **Step 1: Copy and link.** `mkdir -p ~/.dotfiles/claude/skills/noriba-guided-tour && cp skills/noriba-guided-tour/SKILL.md ~/.dotfiles/claude/skills/noriba-guided-tour/`; create the three links with PowerShell `New-Item -ItemType SymbolicLink` (the existing skill links prove symlinks work on this machine); `diff -q` the copy.

- [x] **Step 2: Update the dotfiles installer lists and README** as listed under Files. Check with `grep -rn "noriba-terminal" ~/.dotfiles --include=*.ps1 --include=*.sh` that every list now also names `noriba-guided-tour`.

- [x] **Step 3: Check the WSL scratch path (spec §9).** In a WSL shell of this noriba (`noriba-cli terminal open` a WSL tab, or ask the user), write `/tmp/noriba-tour-check.md` and run `noriba-cli view open /tmp/noriba-tour-check.md:1-3`. If the viewer cannot open it, change section 5 of the skill to say that an agent in WSL writes the scratch file under the Windows temp folder (`/mnt/c/Users/<user>/AppData/Local/Temp`), and mirror the change into the dotfiles copy. Remove the check file.

- [x] **Step 4: Live tour.** The user starts a new Claude Code session in a noriba terminal and asks S1 (or a material of their choice). Check together: outline first, the viewer moves one stop at a time, the dialog shows Next / More detail / End tour, a typed question is answered and the same dialog returns, nothing advances without an answer. Fix any finding in the skill, copy it to dotfiles again, re-run the affected step.

- [x] **Step 5: Commit, push and comment** (noriba only; dotfiles in Task 6).

  ```bash
  git add skills/noriba-guided-tour/SKILL.md
  git commit -m "docs(skills): adjust noriba-guided-tour after the live tour (#259)"   # only when the skill changed
  git push origin feature/issue-259-guided-tour-skill
  gh pr comment <PR> --body-file -   # live-tour result, WSL path result
  ```

### Task 5: Smoke tour in Codex CLI and Antigravity CLI (spec §6.3)

**Files:**
- Modify (only if needed): `skills/noriba-guided-tour/SKILL.md` (section 4, the "agent without such a dialog" wording) and its dotfiles copy

**Interfaces:**
- Consumes: the installed skill (Task 4).

- [x] **Step 1: Codex CLI.** The user opens a noriba terminal, starts a new Codex session and asks S2. Check the four points of spec §6.3: the skill fires and shows the outline; after acceptance one stop is shown and the three choices + free question are asked in plain text; **nothing advances before the answer**; after a free question the same checkpoint returns.

- [x] **Step 2: Antigravity CLI.** The same with S2 in a new Antigravity session.

- [x] **Step 3: Fix and repeat** any failed point by rewording section 4 for agents without a dialog; copy to dotfiles; re-run the failed CLI only.

- [x] **Step 4: Commit, push and comment.**

  ```bash
  git add skills/noriba-guided-tour/SKILL.md
  git commit -m "docs(skills): make the noriba-guided-tour checkpoint work in Codex and Antigravity (#259)"   # only when changed
  git push origin feature/issue-259-guided-tour-skill
  gh pr comment <PR> --body-file -   # per-CLI result of the four points, fixes made
  ```

---

## Phase 4: Documentation and dotfiles

### Task 6: README, process rule and dotfiles commit

**Files:**
- Modify: `skills/README.md` (table row for `noriba-guided-tour`; add the missing `noriba-subagent-driven-development` row; the folder list in "Installing" and both install loops)
- Modify: `.agents/rules/process.md` §5 "End-User Terminal Skills" (list; the CLI-change rule names both `noriba-viewer` and `noriba-guided-tour` for `noriba-cli view` changes)
- Commit in dotfiles: the files of Task 4 Steps 1-2 (and `noriba-viewer` if Task 3 changed it)

**Interfaces:**
- Consumes: the final skill (Tasks 2-5).

- [x] **Step 1: Update `skills/README.md`.** New row: `| [\`noriba-guided-tour\`](noriba-guided-tour/SKILL.md) | Tour material in the viewer one small stop at a time (a ~20-line range, a PDF page, an image or a web page): an outline first, an explanation in the chat for each stop, and after each stop a question - next, more detail or end, or type your own question - that waits for your answer. Fires on requests such as 「順番に見せながら解説して」 or "walk me through", only inside noriba. |`, plus a `noriba-subagent-driven-development` row. Add both names to the folder list and to the `for s in ...` / `foreach ($s in ...)` loops.

- [x] **Step 2: Update `.agents/rules/process.md`.** In the End-User Terminal Skills list add `noriba-guided-tour` and one bullet: "`noriba-guided-tour`: present material in the viewer one small stop at a time, explain each in the chat and wait for the user after each (only inside noriba; uses `noriba-cli view open|goto|find|outline|status`)." Change the last bullet to "Any CLI command change (`noriba-cli view`, `msg`, `terminal`) must update every skill that uses it in `skills/` in the same release (`view`: `noriba-viewer` and `noriba-guided-tour`)."

- [x] **Step 3: Verify.** `cargo xtask qa lint` passes; `diff -q skills/noriba-guided-tour/SKILL.md ~/.dotfiles/claude/skills/noriba-guided-tour/SKILL.md` (and `noriba-viewer` if changed) prints nothing; `git diff --stat main...HEAD` shows only `docs/`, `skills/` and `.agents/rules/process.md`.

- [x] **Step 4: Commit and push noriba, commit dotfiles.**

  ```bash
  git add skills/README.md .agents/rules/process.md
  git commit -m "docs: list the noriba-guided-tour skill in the skills README and process rules (#259)"
  git push origin feature/issue-259-guided-tour-skill
  gh pr comment <PR> --body-file -   # docs changes, dotfiles commit hash
  cd ~/.dotfiles
  git add claude/skills/noriba-guided-tour install.sh uninstall.sh claude/windows/install.ps1 codex/install.ps1 codex/uninstall.ps1 gemini/install.ps1 gemini/uninstall.ps1 README.md
  git commit -m "Add the noriba-guided-tour skill from noriba"
  ```

  Do not push dotfiles; report the commit hash and wait for the instruction.

- [x] **Step 5: Hand over** to `noriba-doc-sync` (documentation audit, PR Ready for Review). The release (version, `docs/history.md`, Gate 1 / Gate 2) is a separate step with `noriba-release-gate` when the user decides the version.
