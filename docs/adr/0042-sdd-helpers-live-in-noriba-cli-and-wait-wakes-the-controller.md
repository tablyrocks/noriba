# ADR 0042: The SDD helpers are `noriba-cli sdd` commands (Rust, no shell scripts), a stall is judged from the handoff file and the tab's screen, and under `wake: wait` only `sdd wait` wakes the controller

**Status:** Accepted
**Date:** 2026-12-15
**Deciders:** Yoichiro
**Consulted:** Claude Code (controller, workers and reviewers of this run)
**Supersedes:** [ADR 0033](0033-sdd-on-visible-noriba-tabs.md) in part (the "check every 60 seconds, tell the person after 5 minutes" watchdog, and waking the controller by the child's message)

## Context

Issue #382: in 28 past SDD runs (2026-11-12 to 12-12) the controller rebuilt the dispatch, review, close and wait scripts every time. The 5-minute rule gave false alarms in long cargo runs, while an 80-minute reviewer stall and a 4.6-hour controller idle went unnoticed. A child's message and a watchdog's exit both woke the controller, which cost 7 to 28 turns a run. Workers reported before they committed ([design spec](../superpowers/specs/2026-12-15-noriba-issue382-sdd-helpers-and-peer-selection-design.md) §1). Stage 1 of 4 needs a helper and a watchdog that work in every shell, and `terminal peek` ([ADR 0041](0041-terminal-peek-reads-local-screens-over-ipc.md)) makes a tab's screen readable.

## Decision

- **Helpers are `noriba-cli sdd` subcommands** (spec §3.1): `open`, `send`, `close`, `wait`, `plan`, `progress`, `hosts`. They reuse the `demo sdd` parts ([ADR 0037](0037-noriba-cli-ships-an-sdd-rehearsal.md)) by `use`, and add no IPC op.
- **State lives in `--dir`** (spec §3.3): every command reads and writes the run directory itself, so registration, handoff baseline and progress list cannot be forgotten. Writes are a temp file plus rename under a lock.
- **Activity is a change of the handoff file or of `terminal peek` text** (spec §3.2): a stall prints its reason and the last 20 lines. A tab with `--no-screen` is judged by the file alone. A TUI that keeps redrawing is caught by `--max-minutes`.
- **`wake: wait | message`** (spec §3.4): under `wait` the worker only writes its Status line and `sdd wait`, run in the background, is the only wake, so one handoff wakes the controller once. Under `message` the child still sends a message. The default is `message` when the controller cannot run a command in the background.
- **`sdd wait` never calls git** (spec §3.5): after exit 0 the controller checks `git log -1` and a porcelain snapshot in its own shell, and a worker commits before it writes Status.
- **Ruling of this run:** under `wake: message` the controller runs `sdd wait` in the foreground in slices below its shell's call limit and carries idle across slices itself.

## Alternatives considered

- **`.sh` plus `.ps1`** (spec §3.1 option 2): rejected. Twice the code and tests, and the two drift apart.
- **bash only** (spec §3.1 option 3): rejected. Windows often has no bash.
- **A status IPC with the spinner state** (spec §3.2 option 2): rejected. It needs a GUI change and a security review, which would make stage 1 too large.
- **Git inside `sdd wait`** (spec §3.5): rejected. In WSL the shim runs the Windows `git`, which is slow on `\\wsl.localhost\...`, refused by safe.directory, and sees every file as changed through line endings. It also mistakes unrelated untracked files for dirt.
- **Wake by message, then silence the waits** (spec §3.4): rejected. The notification itself cannot be silenced, so the turns shrink but never reach zero.

## Consequences

- A skill change that needs a new `sdd` behaviour waits for a noriba release. An older noriba prints "update noriba".
- A stuck agent is reported with its last screen (quota, an unanswered prompt) instead of after a fixed 5 minutes.
- `sdd wait` sees only this PC's tabs; a remote worker is waited for by message (spec §5.2).
- The commit check cannot see a re-edit of a file that was already modified at dispatch (known limit, in the skill).

## References

- Issue #382
- Design spec [`2026-12-15-noriba-issue382-sdd-helpers-and-peer-selection-design.md`](../superpowers/specs/2026-12-15-noriba-issue382-sdd-helpers-and-peer-selection-design.md) (§3.1-§3.5, §5.1-§5.3, §7)
- Plan [`2026-12-15-noriba-issue382-sdd-helpers-stage1.md`](../superpowers/plans/2026-12-15-noriba-issue382-sdd-helpers-stage1.md)
- [ADR 0033](0033-sdd-on-visible-noriba-tabs.md), [ADR 0037](0037-noriba-cli-ships-an-sdd-rehearsal.md), [ADR 0041](0041-terminal-peek-reads-local-screens-over-ipc.md)
