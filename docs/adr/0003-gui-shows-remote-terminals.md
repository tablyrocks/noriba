# ADR 0003: The GUI shows terminals on other machines (widening messaging's "the GUI only shows read-only status")

**Status:** Accepted (later changes noted below, 2026-12-06 / 2026-12-15 / 2027-01-01 / 2027-01-02)
**Date:** 2026-10-20
**Deciders:** Yoichiro
**Consulted:** Claude Code (brainstorming, code research, fact check / builder check subagents)
**Supersedes:** "the GUI's role is only a read-only status display" in §6.1 of the terminal messaging discussion memo [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) (only the part about what the GUI shows)

## Context

The v0.5.4 terminal messaging was built on the **CLI-first / GUI-less** policy of discussion memo §6.1. All operations (join / leave / role / auto-enter) are done with `noriba-cli`, and the GUI only shows the join state of its own terminal with a small badge (`⚡ role` / `⏸️ role`).

As of 2026-10-20, Yoichiro could ask Claude Code on the mac for work from Windows with `noriba-cli msg send`. But to know whether the mac terminal "has stopped, or is waiting for input asking for permission", he walked over to the mac, **read the screen**, then went back to Windows and sent the instruction again. One bit of state is not enough; he needs to read the screen contents with his own eyes (Issue #87, design spec [`2026-10-20-noriba-remote-terminal-view-design.md`](../superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md) §0, D1 / D2).

This use does not fit inside "the GUI only shows a small status". The screen, the wait for input and the notifications of a terminal on another machine need to be lined up as terminals in the local GUI.

## Decision

**The GUI shows, read-only, the terminals on other machines that did `msg join` in the same project (the same passcode), in the same rows as local terminals (sidebar, PreviewCarousel, main area)** (design spec D19).

- What is shown: the screen (only the rows currently visible; scrollback is not carried), the state (running / idle / exited, waiting for input), the peer's OS icon (🍎 / 🪟 / 🐧) and disconnection (🔌). A remote wait for input also shows as a local OS notification.
- **Operations stay CLI-only**: join / leave / role / auto-enter / `--no-screen` are done with `noriba-cli`. No toggles or settings forms are added to the GUI. Key input, pastes and drops aimed at a remote terminal are discarded (instructions are sent with `msg send` as before).
- Sharing starts together with join (D7). A terminal that should not show its screen sends only its state with `msg join --no-screen`.

## Consequences

- **Good**: development can be done entirely from one machine, without going back and forth between Windows and the mac. A wait for input is noticed earlier, at the moment of the notification.
- **What can be seen grows** (design spec R1): anyone with the passcode can not only "write" to a joined terminal but also "read" it. This visibility is made explicit with `--no-screen`, `skills/noriba-messaging/SKILL.md`, and `Screen:` / `Viewers:` in `msg status`. It is sent only over authenticated mirror connections, and is not put in the mDNS TXT.
- **The messaging base changes**: discovery is unified into a non-stopping browse per host and the `PeerTable`, and `msg list` / `send` also answer from there (D17). The mirror is a different kind of long-lived connection arriving on the same TCP port (a separate label, per-direction keys and counter nonces, its own limit of 8); the existing one-round-trip `msg send` path is unchanged (D13 / D14).
- **Boundary of the state model**: remote terminals live in `AppState.remote` (`RemoteHub`, which has no Session), and their ids are assigned locally (D18 / D21). Nothing is written to `workspace.toml`. The existing assumption "a terminal = a `TerminalSpec` that has a Session" is not broken.
- The aim of discussion memo §6.1, "lower the complexity of the GUI implementation", is still kept by leaving operations in the CLI. Only "display" was widened.

## Later changes (added 2026-12-06, Issue #349)

The decision to widen display into the GUI itself has not changed. The contents moved in the following 5 points.

- **Carry the kind of wait (v0.5.25, #129)**: the mirror gained a trailing variant `TerminalsV2` that carries the OSC 7501 kind of wait. It is sent only when the peer's `app_version` is 0.5.25 or later; older peers get the old `Terminals` (design spec [`2026-10-27-noriba-issue129-remote-wait-kind-design.md`](../superpowers/specs/2026-10-27-noriba-issue129-remote-wait-kind-design.md) D1 / D2). This way of growing the protocol is summarized in [ADR 0025](0025-protocols-grow-additively.md).
- **Viewing also clears the wait on the other side (v0.5.31, #155)**: design spec D10 said "viewing locally does not clear the peer's wait for input". #155 changed this: viewing locally sends `Seen`, and the sharing side clears the wait by the same rule as locally. Permission / Question / Auth waits are still not cleared by just viewing ([`2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md`](../superpowers/specs/2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md) G3 and non-goals). `Seen` is also sent only from the GUI.
- **Save joins and keep sharing after a restart (v0.5.35, #65)**: join settings (including `share_screen`) are saved to `workspace.toml` and rejoined at startup ([`2026-11-04-noriba-issue65-persist-messaging-joins-design.md`](../superpowers/specs/2026-11-04-noriba-issue65-persist-messaging-joins-design.md)). "Sharing starts together with join" (D7) also applies when rejoining from a saved join.
- **Scrollback can be scrolled back (v0.5.35, #174)**: scrollback is still not carried. Instead, the viewing side sends PgUp / PgDn, Shift+PgUp / PgDn and the wheel from the main area, and the sharing side moves its own scrollback and sends the visible rows ([`2026-11-05-noriba-remote-scrollback-design.md`](../superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md) D2 / D9). These 4 are the only exceptions to "key input to a remote terminal is discarded" (`.agents/rules/invariants.md` §13 RemoteHub & Input Isolation).
- **A peer found at another address is not forgotten (v0.7.1, #249)**: when the same peer is reconnected at a new address, the screen is not removed and not marked Stale when the old connection ends (v0.7.1 in `docs/history.md`). How mDNS names are chosen is in [ADR 0024](0024-mdns-without-probe-per-daemon-host.md).

## Later changes (added 2026-12-15, Issue #383)

`--no-screen` now also keeps the terminal's screen from `noriba-cli terminal peek` on the same PC, and `terminal open --no-screen` needs `--role` ([ADR 0041](0041-terminal-peek-reads-local-screens-over-ipc.md)). The decision of this ADR is unchanged.

## Later changes (added 2027-01-01, Issue #474)

A viewer now also sees the title and the row text of the sidebar list of a terminal that shares its screen, view-only ([ADR 0052](0052-mirror-sidebar-lists-view-only.md)). `--no-screen` keeps the list on its PC. The decision of this ADR is unchanged.

## Later changes (added 2027-01-02, Issue #479)

The viewing PC that last operated a shared terminal now also sizes it, capped by the host layout and with a 40×10 floor ([ADR 0053](0053-last-operating-pc-sizes-a-terminal.md)). `--no-screen` prevents resizing. The display decision of this ADR is unchanged.
