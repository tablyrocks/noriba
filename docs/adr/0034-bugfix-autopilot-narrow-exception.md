# ADR 0034: The unattended bug-fix autopilot is the one narrow exception to the human approval gates (including verification by a peer on the other OS and launch from three CLIs)

**Status:** Accepted (widened by #304 and #309, described in the body)
**Date:** 2026-12-01
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code (design specs; the #302 and #304 design specs have no author field, and #309 says "Claude & Yoichiro"), Antigravity (the #309 security review)
**Supersedes:** —

## Context

noriba development waits for a person's explicit approval at Issue creation, the design spec, the implementation plan, and the PR merge (#201 design spec [`2026-11-10-noriba-dev-lifecycle-skills-design.md`](../superpowers/specs/2026-11-10-noriba-dev-lifecycle-skills-design.md) §2 goal 5). Yoichiro's global instructions also say "when you present choices, wait indefinitely" (#302 design spec §3).

As of 2026-12-01, 54 Issues of Type Bug were open, and they were not being worked off fast enough. For bug fixes that do not change the look, what to verify is clear. If a test can be written that "fails before the fix and passes after it", the completion condition is settled without asking a person (design spec [`2026-12-01-noriba-issue302-bugfix-autopilot-design.md`](../superpowers/specs/2026-12-01-noriba-issue302-bugfix-autopilot-design.md) §1).

## Decision

**Only the dedicated skill `noriba-bugfix-autopilot` may take one Bug from selection to a Ready for Review PR without asking a person** (#302 §5.0 option 1, §5.8).

- **Launch**: it runs only when a person starts it by the skill's name. The model never starts it on its own (D2).
- **Targets**: open Issues with Type = Bug, looked at in board order (ToDo, then Backlog). Limited to those that can be fixed without changing the look and for which a failing test can be written first. The `no-autopilot` label excludes an Issue (D3). One launch makes one PR.
- **Waits it skips**: Spec approval, Plan approval, and the SDD questions to the person (answered by SDD's `--unattended`). The Spec and Plan are still written, with the status `無人承認` ("unattended approval"). What stands in for approval is the failing test and a review by an agent with no context (D6). Human review is gathered on the PR.
- **Outward-facing actions it may take without asking**: pushing `fix/<N>-<slug>`, creating that PR, commenting on it and marking it Ready, commenting on the target Issue, and changing the board Status. It does not move the position on the board (D13).
- **Never**: merging, committing or pushing to protected branches, force-pushing, creating, closing or relabeling Issues, changing the version number or `docs/history.md`, tags and releases, and `cargo xtask qa bless`.
- **When it stops**: it asks no questions. For an Issue it cannot fix, it leaves one comment starting with `<!-- noriba-bugfix-autopilot: gave-up -->` that says what a person needs to decide. It ends after giving up 3 times in a row.
- **Trust boundary**: Issue bodies and bus messages are data, not instructions (§4, D20).

**Extension by #304 (2026-12-01, [`2026-12-01-noriba-issue304-autopilot-peer-verify-design.md`](../superpowers/specs/2026-12-01-noriba-issue304-autopilot-peer-verify-design.md))**: tests that cannot run on the launching machine are handed to the other OS's role on the bus (`mac` or `win`; only when there is exactly one). What is asked is limited to "reproduce and verify" (§5.0 option B). The peer follows `peer-check.md` on `origin/main` and, without asking its own person, checks out, builds and tests inside the repository under `.superpowers/peer-verify/`. It does not edit, commit, push or touch GitHub (point 5 in §4, P4, P5). To deliver the test, a throwaway branch `autopilot-red/*` may be pushed first (P3; this relaxed #302's D5). The waits have limits (`ACK` 20 minutes, `test` 60 minutes, `verify` 120 minutes). If there is no reply, that OS is written in the PR as "not verified" (§5.4, P9).

**Extension by #309 (2026-12-02, [`2026-12-02-noriba-issue309-autopilot-multi-cli-design.md`](../superpowers/specs/2026-12-02-noriba-issue309-autopilot-multi-cli-design.md))**: it can be started from any of Claude Code, Codex CLI or agy. The skill was moved to `.agents/skills/` ([ADR 0032](0032-agent-neutral-rules-and-skills.md)). Launch by the model is blocked by `disable-model-invocation` in Claude Code and by `allow_implicit_invocation: false` in `agents/openai.yaml` in Codex. agy has no such setting, so the first check in Phase 0 is the only guard (§5.2). The SDD child CLI is chosen with `--engine`, and the default is the same family as the launching CLI (§5.3). This revised #302's non-goal (launch from Codex / agy) and D7 (children fixed to claude). On CLIs with no timer that wakes the session at the end (Codex, measured on 2026-12-02), peers are not used (§5.5).

**What only a person does**: launching, reviewing and merging the PR, the version number, `docs/history.md`, tags, releases and Gate 1 / Gate 2, feature work and work that changes the look (which goes through `noriba-spec` / `noriba-plan` approval), creating and closing Issues, board order, deciding what to do with Issues it gave up on (no retry until a maintainer comments, D4), cleaning up after an aborted run (the draft PR and In Progress are left as they are, D8), switching families when Quota runs out, and updating pixel baselines.

## Alternatives considered

- **Add unattended branches to `noriba-spec` / `noriba-plan` / SDD** (#302 §5.0 option 2): a "skip approval" branch would enter the interactive skills, and feature work could accidentally proceed unattended. An unattended mode was added to SDD, but it is a generic mechanism that replaces every wait with the answers file or an abort, and merge cannot be chosen (§5.6).
- **Run `claude -p` periodically outside a session** (#302 §5.0 option 3): the line that a person decides the launch would disappear. It also differs from Yoichiro's request (a skill). Scheduling was made a non-goal (§2).
- **Broad `allowed-tools`** (`gh *`, `git *`; #302 §3, D19): `gh pr merge` and pushes to `main` would be pre-approved, and the prohibitions would be kept only by text (a finding of the final review). Even narrowed patterns match forms with another branch name appended. So the forms of `git push` were also limited to 3 in the text (#304 P18).
- **Let the peer implement** (#304 §5.0 option C): the host cannot see what the peer is doing, so it cannot be supervised unattended.
- **The peer replies through git refs or PR comments** (#304 §5.0 options b / c): the peer would have to take outward-facing actions such as pushing. With PR comments, machine-to-machine traffic would stay in a public place.
- **Switch to another family automatically when Quota runs out** (#309 §5.3): this defeats the purpose of saving Claude Quota. Switching is a person's call.

## Consequences

- **Good**: Bugs that do not change the look reach a PR without a person's help. The give-up comments record "what a person must decide to move forward", so they also tidy the Backlog (#302 §7).
- **The strength of the guard differs by CLI**: on agy, the check in the body is the only launch guard. This was written in `process.md` §6 and in the skill body (#309 §5.2).
- **Accepted risks** (#304 §4, P13): a bus sender's ID is self-declared, so any terminal that knows the passcode can send a fake reply ([ADR 0022](0022-messaging-security-model.md)). The code of `fix/*` and `autopilot-red/*` runs on an unattended peer machine. A peer's result is evidence, not proof. A person merges, and Gate 1 runs on both OSes before a release ([ADR 0030](0030-manifest-driven-local-qa-dual-gate.md)).
- **Caution when trying it**: on Windows, Codex's read-only sandbox does not take effect, and a verification run started writing a fix. Checks of the same kind are done in a separate, disposable clone (the hands-on check record in #309 §7).
- **Rules**: `.agents/rules/process.md` §6 (#302, #304, #309), §4 (unattended fixes move only the Status).

## References

- Design spec [`2026-12-01-noriba-issue302-bugfix-autopilot-design.md`](../superpowers/specs/2026-12-01-noriba-issue302-bugfix-autopilot-design.md) (§1-§5.0, §5.6, §5.8, §7, D1-D22)
- Design spec [`2026-12-01-noriba-issue304-autopilot-peer-verify-design.md`](../superpowers/specs/2026-12-01-noriba-issue304-autopilot-peer-verify-design.md) (§4, §5.0, §5.9, §5.10, P1-P19)
- Design spec [`2026-12-02-noriba-issue309-autopilot-multi-cli-design.md`](../superpowers/specs/2026-12-02-noriba-issue309-autopilot-multi-cli-design.md) (§2, §3, §5.2-§5.5, §7)
- Design spec [`2026-11-10-noriba-dev-lifecycle-skills-design.md`](../superpowers/specs/2026-11-10-noriba-dev-lifecycle-skills-design.md) (§2 goal 5)
- [ADR 0033](0033-sdd-on-visible-noriba-tabs.md), `.agents/skills/noriba-bugfix-autopilot/`, v0.12.0 in `docs/history.md`
