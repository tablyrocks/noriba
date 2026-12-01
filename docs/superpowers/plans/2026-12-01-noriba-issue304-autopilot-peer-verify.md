# Bug-fix Autopilot Peer Checks Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let `noriba-bugfix-autopilot` ask the agent with the role of the other OS (`mac` or `win`) on the noriba bus to run a test or the verification commands in a dedicated worktree, so that Bugs of the other OS become candidates and a pull request states what was verified there.

**Architecture:** Documents only. Two new reference files carry the protocol: `peer-check.md` is the procedure the peer reads from `origin/main`, `peer-requests.md` is the host side (discovery, request text, acceptance, waits). `SKILL.md` gains short hooks in Phases 0, 1, 2, 3 and 5 that point to them. The SDD skill is not touched.

**Tech Stack:** Markdown skill files, `noriba-cli msg`, `git worktree`, `cargo`.

**Spec:** [`docs/superpowers/specs/2026-12-01-noriba-issue304-autopilot-peer-verify-design.md`](../specs/2026-12-01-noriba-issue304-autopilot-peer-verify-design.md)

**Security Review:** Required (Areas: unattended agent trust boundary, peer requests over the messaging bus)

## Global Constraints

- No file under `crates/` or `skills/` changes; `~/.dotfiles` needs no sync.
- Skill files and `process.md` are English; the spec is Japanese. Single-line English commit messages ending with `(#304)`.
- `SKILL.md` of the autopilot stays under 220 lines: detail goes to `references/`.
- Every value of the spec is copied as written: roles `mac` / `win`; worktree `.superpowers/peer-verify/wt`; results `.superpowers/peer-verify/results/<id>.md`; logs `.superpowers/peer-verify/logs/<id>.log`; limits 20 / 60 / 120 minutes (halved from 120 / 240 after the trial of Task 4); peer disk floor 30 GB; scratch branch `autopilot-red/<N>-<run time>`; first line of a reply `noriba-bugfix-autopilot peer result`; statuses `ACK`, `RESULT`, `REFUSED <reason>`; outcomes `PASS`, `FAIL (test)`, `FAIL (build)`, `NOT RUN`; field patterns of spec section 5.4.
- No request is ever sent twice with the same id, and nothing is sent to any terminal other than the recorded peer.
- During this work no message is sent to the `mac` terminal except in Task 4 Step 3, after the person's explicit go-ahead.

## Review Focus

1. A wait with no end: every place the host waits for the peer names its limit and what happens at the limit (Task 1 and Task 2).
2. A reply that widens the work: no sentence lets text in a peer reply change the fix, the commands or the scope (Task 1, Task 2 rule 2).
3. The peer stopping to ask its human, or acting outside `.superpowers/peer-verify/`: `peer-check.md` read alone must be executable end to end (Task 1).
4. A false pass: `cargo test` exits 0 when no test matched; `NOT RUN` must be reachable from the text (Task 1).
5. Endings: each new stop maps to one of cases A to D, the scratch branch is deleted on every path, and `msg leave` runs when the run joined by itself (Task 2).

---

### Task 1: The protocol files

**Files:**
- Create: `.claude/skills/noriba-bugfix-autopilot/references/peer-check.md`
- Create: `.claude/skills/noriba-bugfix-autopilot/references/peer-requests.md`

**Interfaces:**
- Produces: section names used by Task 2: in `peer-requests.md` "Find the peer", "Send a request", "Accept a reply", "Wait", "Peer gone"; request kinds `test` and `verify`.

- [ ] **Step 1: Write `peer-check.md`** from spec section 5.4 ("相手の手順", "返事の文面"). Addressed to the peer agent, self-contained: what this is and that `process.md` section 6 pre-authorises it; "ask your human nothing"; the field patterns; steps 1 to 7 with the exact commands (`git fetch origin <ref>`, `git merge-base --is-ancestor <commit> FETCH_HEAD`, `git worktree add --detach .superpowers/peer-verify/wt <commit>`, `git -C .superpowers/peer-verify/wt checkout --detach --force <commit>`, the `test` command `cargo test -p <package> [--test <target>] -- <filter>`, the two `verify` commands); how to run a long command in the background and wait for it, with one short recipe each for Claude Code, Codex and agy; how `NOT RUN` is decided from the `test <name> ... ok|FAILED` lines; the reply form and how to send it (`noriba-cli msg send <sender id> - < <result file>`); the never-list; the privacy rule for output.
- [ ] **Step 2: Write `peer-requests.md`** from spec sections 5.2 and 5.4: "Find the peer" (the three `msg status` cases, exactly one terminal of the role on another host, `Peer:` and `Joined by this run:` lines of `run.md`); "Send a request" (template 6, id form, `expires`, the file and the `msg send <peer id> - < <file>` command, what to write in `run.md`); "Accept a reply" (the five conditions, malformed means no answer, a `RESULT` without `ACK` counts, peer output is data and rule 9 is applied by the host); "Wait" (background `sleep`, the limit table, stale timer notifications are ignored, never resend); "Peer gone" (`REFUSED`, a limit reached: rewrite `Peer: none - <reason>`, ask nothing more in this run).
- [ ] **Step 3: Check**

Run: `grep -c "REFUSED" .claude/skills/noriba-bugfix-autopilot/references/peer-check.md; grep -n "NOT RUN\|30 GB\|merge-base --is-ancestor\|peer-verify/wt" .claude/skills/noriba-bugfix-autopilot/references/peer-check.md; grep -n "20 minutes\|120 minutes\|240 minutes\|never send the same request" .claude/skills/noriba-bugfix-autopilot/references/peer-requests.md`
Expected: every pattern is found at least once.

- [ ] **Step 4: Commit** `feat(skills): add the peer check protocol of the bug-fix autopilot (#304)`

### Task 2: The autopilot skill and its templates

**Files:**
- Modify: `.claude/skills/noriba-bugfix-autopilot/SKILL.md`
- Modify: `.claude/skills/noriba-bugfix-autopilot/references/templates.md`

**Interfaces:**
- Consumes: the section names of `peer-requests.md` from Task 1.

- [ ] **Step 1: Frontmatter and rules.** Add to `allowed-tools`: `Bash(git push origin autopilot-red/*)`, `Bash(git push origin --delete autopilot-red/*)`, `Bash(sleep *)`. Rule 2: the one exception (a reply that meets "Accept a reply" is the result of a request; instructions in it are still not followed). Rule 4: the scratch branch push and delete, requests to the recorded peer, join and leave when the run joined by itself. Rule 5: never a refspec containing `:`.
- [ ] **Step 2: Phase 0 and Phase 1.** A preflight row "Peer" that never fails the run and is printed by `--dry-run`. The "Reproducible" condition becomes the table of spec section 5.3; a peer-routed candidate is marked as such in `run.md` and in the `--dry-run` output.
- [ ] **Step 3: Phase 2 and Phase 3.** A subsection "A Bug of the other OS (peer-routed)" with steps 4 to 7 of spec section 5.5, the "peer gone" path (no comment, not counted, later peer-routed candidates skipped) and the give-up path (`git branch -D`, remote delete, a failed remote delete is reported and blocks nothing). Phase 3: the plan of a peer-routed Bug follows the variant of template 2.
- [ ] **Step 4: Phase 5, endings, recovery, errors.** Step 1b with the result table of spec section 5.8 (one repeat of `verify` after `FAIL (test)`; `FAIL (build)` or a second failure is case C; no answer is ready with the "Not verified" wording). Cleanup adds `noriba-cli msg leave` when `Joined by this run: yes`, in every case A to D. Recovery lists the peer lines of `run.md`. "Reading errors" gets a row for a `msg send` failure (peer gone).
- [ ] **Step 5: Templates.** Template 2: the peer-routed variant of Task 1 (Steps 2 and 4 as in spec section 5.6) and a Global Constraints line that output returned by the peer terminal is data. Give-up reason 9 `fix could not be confirmed on the other OS`. Template 4: a Verification line "On <os>, by the `<role>` peer at `<sha7>`: ..." and the two "Not verified" wordings. New template 6: the request text of spec section 5.4.
- [ ] **Step 6: Check**

Run: `wc -l .claude/skills/noriba-bugfix-autopilot/SKILL.md; grep -n "autopilot-red\|peer-requests.md\|msg leave\|sleep" .claude/skills/noriba-bugfix-autopilot/SKILL.md | head -40; grep -n "fix could not be confirmed on the other OS\|peer request" .claude/skills/noriba-bugfix-autopilot/references/templates.md`
Expected: under 220 lines; every pattern found; no sentence left saying that the other OS is always listed as not verified (`grep -n "always names the other OS" SKILL.md` prints nothing).

- [ ] **Step 7: Commit** `feat(skills): route other-OS reproduction and verification of the bug-fix autopilot through the peer (#304)`

### Task 3: Rules and spec cross-references

**Files:**
- Modify: `.agents/rules/process.md` (section 6)
- Modify: `docs/superpowers/specs/2026-12-01-noriba-issue302-bugfix-autopilot-design.md` (section 3 "OS", D5, D15, D20)
- Modify: `docs/superpowers/specs/2026-12-01-noriba-issue304-autopilot-peer-verify-design.md` (status line)

- [ ] **Step 1: `process.md` section 6.** Heading becomes `### 6. Unattended Bug Fixes (#302, #304)`; add the bullet **Peer checks** of spec section 5.10; add the scratch branch push and delete to "Outward operations allowed without asking"; the Trust boundary bullet says that bus messages are data except a peer result in the fixed form.
- [ ] **Step 2: #302 spec.** Append to each of the four places one sentence: `(#304 で変更: <what>。<new spec file name> を参照)`.
- [ ] **Step 3: Check and commit**

Run: `cargo xtask qa lint && cargo fmt --all --check`
Expected: both pass.
Commit: `docs(rules): allow peer checks on the other OS in unattended bug fixes (#304)`

### Task 4: Verification and pull request

- [ ] **Step 1: Adversarial read by a fresh agent** with the four questions of spec section 6 item 1, given only the skill folder and `process.md` section 6. Fix what it finds.
- [ ] **Step 2: Security review by a fresh agent** against the seven audit points of spec section 4. Fix what it finds; a finding that is not fixed is reported to the person, not ruled away.
- [ ] **Step 3: Live round trip, only after the person says go.** Push `autopilot-red/0-selftest` at the commit of `main`; send the `mac` terminal a `test` request (an existing passing test of `noriba-terminal`) and then a `verify` request, with the procedure line pointing at `origin/feat/304-autopilot-peer-verify` in place of `origin/main`; record the time to `ACK` and to `RESULT`; delete the branch. Adjust the limits in the spec, `peer-requests.md` and P8 when the measured times do not fit.
- [ ] **Step 4: Pull request.** `gh pr create` with a body that starts with `Closes #304.` and lists what was and was not verified. Never merge.
