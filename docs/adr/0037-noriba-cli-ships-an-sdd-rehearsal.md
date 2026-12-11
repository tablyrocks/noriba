# ADR 0037: `noriba-cli` ships a self-contained SDD rehearsal (`demo sdd`): a controller in its own tab and scripted fake agents, joined only by the run directory and messaging

**Status:** Accepted
**Date:** 2026-12-11
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** —

## Context

SDD runs on visible noriba tabs over the messaging bus ([ADR 0033](0033-sdd-on-visible-noriba-tabs.md)). When that path breaks (a delivery that is lost, a tab that does not close, a role that cannot be reached), the first sign is a worker that stays silent in the middle of a long run. There was no cheap way to exercise the whole path (several tabs open at once, a second message to a tab that is already open, a tab closed and its ID gone from `msg list`) without real AI agents ([spec](../superpowers/specs/2026-12-11-noriba-issue370-sdd-rehearsal-design.md) §1).

## Decision

**`noriba-cli demo sdd [--check] [--json] [--timeout <secs>]` plays a mini SDD story (12 steps) with scripted agents and reports the result. It lives in `noriba-cli`, so the installed product can run it.**

- **Self-contained** (§3): the same executable runs three roles. The entry command (`demo sdd`) makes a run directory `<temp>/noriba-demo-<uuid>` and opens a controller tab with `terminal open --role demo-controller --close-on-exit --shell <native> [--background] -- <this exe> demo controller ...`. The controller opens a fake worker and fake reviewers in their own tabs (`demo agent`), talks to them with `msg send`, and closes them. The entry waits for `result.json` in the run directory and turns it into the summary, the JSON and the exit code. The agents are programs, not AI, and the tab commands are built from the executable's own path and fixed arguments.
- **The controller has a tab of its own** (§3, §5.3): replies come back through the real delivery path into the controller's terminal. The terminal that ran the command is never joined, so its messaging state, sidebar list and viewer are left alone.
- **The controller watches the entry** (§5.2, found in the Task 14 live runs): the entry can die without cleaning up (its tab is closed, or it is killed). The controller gets `--origin-pid`, checks the process at its waits and sends, and on its loss fails the current step, closes the agent tabs, writes a failed `result.json` and ends without the Enter wait.
- **The tab commands exit 0** (§5.1): noriba closes a `--close-on-exit` tab only when the program exits 0 (#213). A non-zero exit would leave a Dead tab that also stays in `msg list`, and in demo mode the entry's wait for the controller to leave would never end. So `demo controller` and `demo agent` exit 0 whenever they finish on their own; the outcome is in `result.json`, `controller.log` and on the screen. Only a usage error from a hand-typed launch exits 2.
- **The entry does not wait out a vanished controller** (§5.2): while `result.json` is missing it looks at `msg list` about once a second, and a controller tab that was listed (or 15 s after the open) and is then missing three times in a row fails the run (exit 1, directory kept). A failing `msg list` is not counted as absence.
- **No new IPC op**: the rehearsal calls only existing commands (`terminal open` / `close`, `msg status` / `list` / `send`, `list set`, `view open` / `view find`). It does not narrow [ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md): `noriba-cli` stays a thin IPC client, and the GUI gains no code for it.
- **Independent of the delivery path**: it checks the behaviour a user sees through the CLI (a message arrives as bracketed paste and Enter, [ADR 0023](0023-messages-arrive-as-keyboard-input.md), over the P2P messaging of [ADR 0021](0021-messaging-p2p-inside-gui.md)). It does not assume how a message travels, so a change to the delivery path (the reworked messaging of #357 included) does not change the rehearsal.
- **Same PC only**: the LAN mode, which needs two machines and its own QA, was left for a later Issue (§3).

## Alternatives considered

- **Put it in `cargo xtask`** (§3): cannot be shown from an installed noriba.
- **Have Claude run the scenario from a skill** (§3): not deterministic and costs tokens. It can still be layered on top of this command later.
- **Join the invoking terminal temporarily as the controller** (§3): rewrites that terminal's messaging state, which stays in the workspace if Ctrl+C comes at the wrong moment, and the shell's line editing competes with the pasted replies.
- **Receive the replies through files** (§3): skips the reply delivery, which is the part the rehearsal exists to check.
- **A single round trip** (§3): does not cover several tabs open at once, a second message to an open tab, or a tab opened right after another was closed.
- **Rely on the entry's own cleanup alone** (the Task 14 ruling, spec §5.2): a hard-killed entry runs no cleanup, so the controller, which survives in its own tab, watches the entry instead. Letting a failed tab command exit non-zero was rejected for the Dead-tab reason in §5.1.

## Consequences

- **Good**: a one-command check of the SDD terminal flow (`--check` takes about 15 seconds and `--json` is machine-readable). The SDD skill runs it in Phase 0, and `docs/qa/messaging.toml` has manual items that name it as the quick check after a change to delivery or messaging.
- **Cost**: a second role of `noriba-cli` (about 3,800 lines of source in `bin/noriba-cli/demo/` (about 9,700 with their tests)), run-directory files in the temp folder, and OS-specific code for raw input, interrupts and the process watch.
- **Limits**: macOS has been checked by `cargo check-mac` and the cross-platform tests only; the Unix-only tests and a live macOS run were not done when it was written (#370).
- **Rules**: `.agents/rules/invariants.md` §17 (the rehearsal leaves the caller's terminal alone; the tab commands exit 0).

## References

- Design spec [`2026-12-11-noriba-issue370-sdd-rehearsal-design.md`](../superpowers/specs/2026-12-11-noriba-issue370-sdd-rehearsal-design.md) (§1, §3, §4, §5.1, §5.2, §6)
- [ADR 0033](0033-sdd-on-visible-noriba-tabs.md), [ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md), [ADR 0021](0021-messaging-p2p-inside-gui.md), [ADR 0023](0023-messages-arrive-as-keyboard-input.md)
- Guide: [`docs/guide/en/messaging.md`](../guide/en/messaging.md) §6.3
