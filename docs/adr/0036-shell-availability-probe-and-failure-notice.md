# ADR 0036: Windows probes which shells exist off the UI thread, the picker greys out missing ones, and every failed terminal start is shown in a Notice

**Status:** Accepted
**Date:** 2026-12-08
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** The consequence "Lost: ... detection that shows only shells that exist" of [ADR 0028](0028-agent-profiles-added-then-withdrawn.md) (in part; agent profiles stay removed)

## Context

Issue #359: noriba never checked whether `powershell.exe`, `pwsh.exe` or a WSL distribution exists (design spec §1). Today's behaviour:

- The Windows shell picker always lists PS 5 / PS 7 / WSL. Choosing PS 7 on a PC without it did nothing on screen, only a `tracing::warn!`. A WSL tab with no distribution opens and shows the `wsl.exe` message inside the tab.
- A terminal that fails to start from the picker, the `+` button or the menu is only logged.
- Restore at boot logs the failure and silently closes the tab.
- On a first run (no workspace) a failing shell made `App::new` fail, so noriba did not start at all.
- `noriba-cli terminal open` already returns the error, so it is unchanged.

v0.5.22 (#119) had detection that showed only existing shells, but ADR 0028 removed it together with the agent profiles (Consequences: "Lost: ... detection that shows only shells that exist"). Once noriba is used on other people's PCs, "PS 7 does nothing" is the first thing they hit.

## Decision

**Windows probes which shells exist, off the UI thread; the picker greys out a missing shell and says why; every failed terminal start is shown in a Notice modal.**

- **Probe (approach A, files and registry only, no process)**: PS 5 is looked for in `%SystemRoot%\System32\WindowsPowerShell\v1.0\`, then on the PATH the terminal spawn searches (rebuilt from the registry, system + user, so a PS 7 installed while noriba runs is seen at the next picker open); PS 7 is `pwsh.exe` on that PATH; WSL means at least one `Lxss` distribution with a non-empty `DistributionName`. `PATH` entries are checked with `symlink_metadata`, because the Microsoft Store `pwsh.exe` is an App Execution Alias (a reparse point) that `metadata` fails to follow. macOS and other OSes probe nothing: every shell counts as available.
- **Worker and cache**: a `noriba-shell-probe` thread runs the probe at boot and on every picker open, wakes the UI with `WakeFn`, and requests made while a probe runs collapse into at most one more. The answer is cached in `AppState` (`ShellAvailability`, `None` = not probed yet = available), so a picker opened later is built from it and an open picker updates when a result arrives. A probe that panics makes every shell count as available from then on.
- **Picker**: a missing shell keeps its button and its digit but is disabled, with a note line in the picker (`PS 7 (pwsh.exe) was not found on PATH.`). Digit keys, Enter and Tab skip it; initial focus goes to an available shell.
- **Notice**: a new `ModalForm::Notice` (title, wrapped body lines, one OK button). A failed start queues a Notice in a pending queue; the queue is flushed when no modal is open, one Notice at a time. This is the plan's refinement of spec §5.3, which said "show it only if the modal stack is empty, else log only": queueing loses nothing when the picker is still closing.
- **Restore and first run**: restore still drops a terminal whose shell fails, but reports all of them in one Notice once no modal is open. A first run whose configured shell fails falls back once to the platform default (PS 5), and says so in the same Notice; if the default also fails, `App::new` fails as before.

## Alternatives considered

- **Hide the missing shells**: the digits shift and the user cannot see why a shell is gone (§3).
- **Leave the picker unchanged**: the button can be pressed but does nothing (§3).
- **OS notification for a failure**: it is invisible when notifications are off in Windows settings (§3).
- **Keep a dead tab for a terminal that cannot be restored**: it needs a terminal state without a session, which is large (§3).
- **Reopen it in PS 5**: the Linux cwd of a WSL tab is unusable there, and the shell would change silently (§3).
- **Tell WSL 1 and WSL 2 apart**: noriba behaves the same for both (§3).
- **Probe on the UI thread**: a network drive on `PATH` can freeze the window (§3).
- **Probe once at boot**: installing PS 7 while noriba runs would go unnoticed (§3).
- **Approach B, start the shell to check**: reliable, but slow (hundreds of ms to seconds), brings back the UTF-16 and message-line traps of #121, and must avoid running the user's profile (§3).
- **Approach C, `SearchPathW`**: its search order includes noriba's own folder and the current directory, so it can disagree with the `PATH` search of the ConPTY spawn (§3).

## Consequences

- A new shell backend must also be added to the probe and to `ShellAvailability` (`.agents/rules/invariants.md` §16).
- The probe is a hint. The Notice raised by the real spawn is the authority, so a wrong probe costs one Notice, not a broken terminal. The probe searches the PATH the spawn searches, so a shell the spawn would find is not greyed out.
- An open picker grows or shrinks when a probe answer adds or removes note lines, so a live native modal window now follows its declared size in place (`SurfaceStep::Resize`: Windows `SetWindowPos` keeping the centre, macOS `setContentSize:`). Rejected: recreating the window at the new size (it flickers and takes the activation again) and reserving room for every note from the start (an empty band on most PCs).
- The Notice body is drawn in mono and wrapped at 44 cells, at spaces or after a wide character, with 6 lines per paragraph and 14 lines in total. Kinsoku (line-break prohibition rules) is not applied; this is a cosmetic follow-up.
- `test_support.rs` of the lifecycle module was split (`test_support_modal.rs`) to stay under the file size guideline.
- A WSL tab restored on a PC with no distribution still shows the `wsl.exe` message inside the tab (a non-goal of the spec).

## References

- Issue #359, PR #360
- Design spec [`2026-12-08-noriba-issue359-shell-availability-design.md`](../superpowers/specs/2026-12-08-noriba-issue359-shell-availability-design.md) (§1, §3, §5, §7)
- Plan [`2026-12-08-noriba-issue359-shell-availability.md`](../superpowers/plans/2026-12-08-noriba-issue359-shell-availability.md)
- [ADR 0028](0028-agent-profiles-added-then-withdrawn.md)
