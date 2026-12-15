# ADR 0033: SDD runs in visible noriba tabs over the messaging bus (the controller owns and closes the tabs, the model is specified every time, and merging is left to a person)

**Status:** Accepted (partly narrowed by [ADR 0042](0042-sdd-helpers-live-in-noriba-cli-and-wait-wakes-the-controller.md); see "Later changes")
**Date:** 2026-11-09
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Antigravity (the #189, #191, #198 and #204 design specs; the #196 design spec has no author field)
**Supersedes:** —

## Context

`superpowers:subagent-driven-development` runs implementation and review with subagents built into the harness (`Task` in Claude Code, `invoke_subagent` in Antigravity). Design spec [`2026-11-09-noriba-issue189-subagent-driven-development-design.md`](../superpowers/specs/2026-11-09-noriba-issue189-subagent-driven-development-design.md) §1 lists three problems. The subagents cannot be seen. Context is thrown away every turn, so each fix loop rereads everything. It only works inside one machine.

noriba already had `noriba-cli terminal open` / `close` to open and close tabs, and `noriba-cli msg send` for messages between terminals ([ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md), [ADR 0021](0021-messaging-p2p-inside-gui.md)). Two spikes confirmed that Claude Code in a tab can take a second-turn fix request while remembering the first (2026-11-08), and that work can be handed from Windows to a terminal on the Mac (2026-11-09) (#189 §2).

## Decision

**noriba's SDD skill `noriba-subagent-driven-development` runs the implementer and reviewer roles in visible noriba tabs. Every instruction is sent over the messaging bus.**

- **Visible tabs** (#189 §3.1): the implementer's tab stays open during the fix loop (1-3 rounds) to keep its context. The reviewer gets a new tab every time and brings in no context. Requests and their results are passed through files on disk (`.superpowers/sdd/<plan>/`) (#189 §5.1).
- **Instructions go over the bus** (#196 §2.1): the CLI is started without a prompt, and even the first instruction is sent with `msg send`.
- **Send to the terminal ID** (#204 §5.2): note the TID that `terminal open` prints, and send one-to-one with `msg send "$TID"`.
- **The controller owns the tabs** (#204 §5.1): the controller closes a reviewer's tab as soon as it receives the verdict, and the implementer's tab as soon as it passes the second-stage review. All helper tabs are closed before Phase 3.
- **Do not wait passively** (#204 §5.3): check the handoff files and `msg list` every 60 seconds. If a file has a final `Status:` line, move on even if no message arrived. If nothing changes for 5 minutes, tell the person.
- **The model is specified every time** (#191 D1, D4): the implementer uses a fast, cheap model at low effort, and the reviewer uses a strong model at high effort. The child CLI may be chosen separately from the controller's CLI (D3). Phase 0 asks whether this is work or not; if it is work, consumer plans that use input for training (agy on Google AI Pro) are not used (D2). The choices are written to `environment.md` (D5).
- **Never merge on its own** (#198 §2 goal 3, §4): after all tasks, Phase 2 reviews the whole branch, and Phase 3 gives the person 3 choices (merge locally / push and open a PR / leave as is) and waits for the answer indefinitely. It never runs `gh pr merge` on its own judgment.

## Alternatives considered

- **Subagents built into the harness** (#189 §1): invisible, context thrown away every turn, closed within one machine. They are not forbidden, and remain the second choice offered when a Plan is finished (#189 §7).
- **Pass the prompt as a CLI argument** (#196 §1; the launch example in #191 §4.3 still used this form): agy does not accept positional arguments. PowerShell and cmd break it through quoting and length. Only the first turn would bypass the bus, and it would not get the sender header `[noriba msg from ...]`.
- **Send by role name** (#204 §1.2, role names with round numbers in option B): when tabs of the same role were left over, messages reached an old tab or failed to reach the new one.
- **Subagents close themselves** (asking for `/exit` in #204 option B, relying on `--close-on-exit`): CLI agents stay at the prompt and do not exit, and in the #79 run more than ten tabs were left behind (#204 §1.2).
- **Wait passively** (#204 §1.2, option B): the result was written to a file but the notification did not arrive, and it stalled for over 6 minutes until a person spoke up.
- **Merge automatically after the review** (#198 §1): in #173, #180 and #196, the agent ran `gh pr merge --delete-branch` without a human review. This breaks the protected-branch rules and the superpowers completion contract.
- **Inherit the CLI's default model** (#191 §1, D1): in the first run (#107), cheap TDD work ran on the most expensive default model (Opus).

## Consequences

- **Good**: the person can see every subagent's screen. Context is kept through the fix loop. Work can be handed to another machine on the LAN (#189 §3.2). However, requests to another machine are still sent by role name (Remote Swarm Delegation in `SKILL.md`). The skill does not give the reason.
- **It relies on product features**: #196 §2.2 said "role registration finishes before `terminal open` returns, so a send right after it also arrives". But #288 found that a paste made before the receiving program starts reading input is lost. noriba was changed to hold deliveries itself (v0.11.0, [`2026-11-28-noriba-issue288-msg-agent-delivery-design.md`](../superpowers/specs/2026-11-28-noriba-issue288-msg-agent-delivery-design.md) §3.1). How messages arrive is in [ADR 0023](0023-messages-arrive-as-keyboard-input.md). Tabs are opened with `--background` so they do not steal focus (#210).
- **The permission flags changed**: the launch examples in #191 and #196 used flags that skip all approvals (`--dangerously-skip-permissions` and the like). When the controller is in auto mode, the classifier blocks such a launch. So Claude Code children were switched to `--permission-mode auto` (#245, PR #247, v0.7.1). The flags for Codex and agy were measured on 2026-11-28 (`references/model-catalog.md`). Model names are taken only from the launch rows of the Model Catalog, never written from memory (#295).
- **Record of open tabs**: `noriba-cli terminal` has no command that lists terminals, so the controller records opens and closes in `terminals.txt` (#231, v0.7.1).
- **Project-neutral** (#257, PR #258, v0.9.0): a Project Profile is built from the target project's rules. The skill lives in `skills/` and is used by installing it as a user skill ([ADR 0032](0032-agent-neutral-rules-and-skills.md)). #257 has no design spec; the only records are `docs/history.md` and the commits.
- **Unattended mode** (#302, 2026-12-01): with `--unattended <answers-file>`, every place that would ask the person is decided by the answers file or a fixed rule, or the run aborts. It aborts even if the answers file has `finish: merge`. It does not hand work to other machines. Unresponsiveness is judged not at 5 minutes but as "the tab is not seen 3 times in a row / no change for 60 minutes / 240 minutes in total" (#302 §5.6, D15, D18; [ADR 0034](0034-bugfix-autopilot-narrow-exception.md)).
- Progress is shown in a display-only sidebar list (#318).
- **Rules**: `.agents/rules/process.md` §5.

## References

- Design spec [`2026-11-09-noriba-issue189-subagent-driven-development-design.md`](../superpowers/specs/2026-11-09-noriba-issue189-subagent-driven-development-design.md) (§1, §2, §3, §5, §7)
- Design spec [`2026-11-09-noriba-issue191-sdd-model-selection-privacy-design.md`](../superpowers/specs/2026-11-09-noriba-issue191-sdd-model-selection-privacy-design.md) (§1, D1-D5)
- Design spec [`2026-11-09-noriba-issue196-sdd-pure-msg-dispatch-design.md`](../superpowers/specs/2026-11-09-noriba-issue196-sdd-pure-msg-dispatch-design.md) (§1, §2)
- Design spec [`2026-11-09-noriba-issue198-sdd-completion-contract-design.md`](../superpowers/specs/2026-11-09-noriba-issue198-sdd-completion-contract-design.md) (§1, §2, §3.3, §4)
- Design spec [`2026-11-10-noriba-sdd-lifecycle-teardown-watchdog-design.md`](../superpowers/specs/2026-11-10-noriba-sdd-lifecycle-teardown-watchdog-design.md) (§1.2, §3, §5)
- Spikes [`2026-11-08-noriba-subagent-driven-development-spike.md`](../superpowers/spikes/2026-11-08-noriba-subagent-driven-development-spike.md), [`2026-11-09-cross-machine-subagent-spike.md`](../superpowers/spikes/2026-11-09-cross-machine-subagent-spike.md)
- Design spec [`2026-12-01-noriba-issue302-bugfix-autopilot-design.md`](../superpowers/specs/2026-12-01-noriba-issue302-bugfix-autopilot-design.md) (§5.6, D15, D18)
- `skills/noriba-subagent-driven-development/` (`SKILL.md`, `references/model-catalog.md`), v0.5.37, v0.5.38, v0.7.1 and v0.9.0 in `docs/history.md`

## Later changes

- [ADR 0042](0042-sdd-helpers-live-in-noriba-cli-and-wait-wakes-the-controller.md) (#382) replaced the 60-second / 5-minute watchdog with `noriba-cli sdd wait` (a change of the handoff file or of the tab's screen counts as activity) and, under `wake: wait`, the child's message as the way to wake the controller. The rest of this decision stands.
