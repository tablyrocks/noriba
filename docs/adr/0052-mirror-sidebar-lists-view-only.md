# ADR 0052: A terminal's sidebar list is mirrored view-only: its shown text, while the terminal shares its screen, to the PCs that want it

**Status:** Accepted
**Date:** 2027-01-01
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** the non-goal "send lists to the remote terminal view" of the #298 design spec [`2026-11-30-noriba-issue298-sidebar-terminal-list-design.md`](../superpowers/specs/2026-11-30-noriba-issue298-sidebar-terminal-list-design.md)

## Context

A terminal's sidebar list (`noriba-cli list set`, #298) was shown only on the PC the terminal runs on. The progress of a job, such as an SDD run, is shown there. A person who watches that terminal from another PC ([ADR 0003](0003-gui-shows-remote-terminals.md)) saw its screen but had to walk over to read the progress (Issue #474, design spec [`2027-01-01-noriba-issue474-remote-sidebar-list-design.md`](../superpowers/specs/2027-01-01-noriba-issue474-remote-sidebar-list-design.md) §1).

A list is filled through a pipe, so its text need not be on the screen. Sending it widens what a holder of the passcode can read (spec §4).

## Decision

**A new mirror frame, `List`, carries a terminal's list when it changes, and only to the subscribers that want the terminal** (spec §3 A, §5).

- **What is sent**: the title and the shown text of each row. A row's target (the path or URL a click opens) and its inserted text are never sent: the wire type has no field for them. A row written without a tab is shown whole, so a path or URL written in it is sent as text.
- **When**: only while the terminal is joined and shares its screen. `--no-screen` keeps the list on its PC. The publisher checks this itself.
- **To whom**: a subscriber whose `Hello.app_version` is 1.2.0 or later that wants the terminal. `MIRROR_VERSION` stays 1 and `List` is appended as the last variant ([ADR 0025](0025-protocols-grow-additively.md)). A viewer wants the selected terminal and, while the preview row is shown, every sharing terminal of the active project, so it also receives lists it does not display.
- **The viewing side** checks every list itself (the caps of `list set`, no control or hidden format character) and takes it whole or not at all, only for a terminal the peer listed and that shares its screen. It shows it view-only: scrolling and the tooltip with a row's full text. There is no close button, no insert button, and a click does nothing.
- **Order**: a `List` is written only after the terminal list that names its terminal as sharing, because the viewing side drops a list of a terminal it does not know as sharing. For the same reason a terminal's list is owed again when a terminal list stops naming it as sharing, and when the terminal is gone. (Spec §5.2 says "named in the last list"; the code is stricter.)

## Alternatives considered

- **B: carry the lists inside the terminal list frame.** It would reuse the existing flow, but every state change would send every list (up to 200 rows each) to every subscriber again, and lists would reach PCs that do not look at the terminal (spec §3).
- **C: let the viewing PC fetch a list when it selects the terminal.** It would send the least, but following progress would need polling, which does not serve the purpose of glancing at the progress (spec §3).

## Consequences

- **Good**: the progress of a job is read from the other PC, and it follows every replacement and removal, also while the window on the terminal's PC is minimized.
- **More can be read**: anyone who holds the project passcode and can reach the PC can read the list title and row text of a terminal that shares its screen. Terminals that already joined are covered after the update.
- **Both PCs need 1.2.0 or later.** With an older one no list appears, and no message says why.
- **Only lists of the selected terminal are shown.** Nothing can be done to the list from the viewing PC, and `noriba-cli` cannot read another PC's list.
- **Rules**: `.agents/rules/invariants.md` §13 (List Frame, List Publishing, List Viewing) and §19.

## References

- Design spec [`2027-01-01-noriba-issue474-remote-sidebar-list-design.md`](../superpowers/specs/2027-01-01-noriba-issue474-remote-sidebar-list-design.md) (§3, §4, §5)
- [ADR 0003](0003-gui-shows-remote-terminals.md) (the GUI shows remote terminals)
- [ADR 0025](0025-protocols-grow-additively.md) (new mirror variants go last, sent by the peer's version)
