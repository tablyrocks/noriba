# ADR 0053: The last PC that operated a remote terminal decides its size, within the host layout

**Status:** Accepted
**Date:** 2027-01-02
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** the "no remote resize" boundary in v0.5.17 design spec [`2026-10-22-noriba-v0.5.17-remote-input-design.md`](../superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md) D2 (noted in [ADR 0004](0004-gui-sends-replies-to-remote-terminals.md)); narrows the "read-only display" boundary of [ADR 0003](0003-gui-shows-remote-terminals.md)

## Context

A remote terminal stayed at the columns and rows chosen by its host PC. The viewing PC scaled the whole grid down to fit (`remote_scale`). A terminal maximized on a 4K display was too small to read on a laptop (Issue #479, design spec [`2027-01-02-noriba-issue479-remote-fit-size-design.md`](../superpowers/specs/2027-01-02-noriba-issue479-remote-fit-size-design.md) §1).

Agent TUIs draw to the full width of the terminal, so zooming in locally would force horizontal scrolling on every line. In normal use, the same terminal is rarely watched on two screens at once.

## Decision

**The PC that last operated a shared terminal decides its size, capped by the host PC's layout** (spec §3 A, §5).

- **Wire frame**: `MirrorFrame::Fit { target: Option<FitTarget>, operated: bool }` is appended as the last variant (tag 11). `MIRROR_VERSION` stays 1 ([ADR 0025](0025-protocols-grow-additively.md)). It is sent only to peers whose `Hello.app_version` is 1.2.0 or later (`FIT_MIN_VERSION`).
- **Host size rule**: the host tracks one layout size (from `resize_all_project_sessions_to_layout`) and, per terminal, the last operator (`Owner` or `Viewer(instance)`). A viewer's wish is clamped to at most the host layout and at least 40×10 (or the layout itself when smaller).
- **Taking over**: an `operated: true` `Fit` or any `Input` from a viewer hands control to that viewer; an `operated: false` `Fit` (such as a reconnect or layout change) never steals it. Local user actions on the host PC (key, IME commit, paste, drop, wheel, body click with first-press swallow, tab/project selection by the user, window focus regain) restore the host layout immediately.
- **Safety and rate limits**: only a joined, sharing, alive terminal in that subscriber's `Wants` can be resized. Resizes caused by a peer are capped at once per 200 ms per terminal. Connection loss keeps the slot for a 10 s grace before restoring (up to ~25 s with stale detection); stopping sharing or leaving restores at once.
- **Display**: the host header shows `Sized for <host>` when a terminal is fitted for a peer. Preview cards scale to fit both axes so nothing is clipped.

## Alternatives considered

- **B: trigger the same resize only from a header button.** It would avoid unexpected size changes on the host PC, but it adds a manual step every time a remote terminal is opened (spec §3).
- **C: zoom in locally and pan horizontally and vertically.** It would not touch the host PC or need a protocol update, but reading requires horizontal scrolling on every line and the wheel is already used for scrollback (spec §3).
- **Local re-wrapping.** Rejected because TUIs place characters at explicit coordinates, so re-wrapping locally breaks the layout (spec §3).

## Consequences

- **Good**: remote terminals are readable at normal font size without manual steps, and TUI reflow verified cleanly on Windows (4K) and macOS for both Claude Code and Antigravity CLI (spec §6).
- **A passcode holder can resize a shared terminal** within the host's layout and the 40×10 floor. `--no-screen` prevents it.
- **Both PCs need 1.2.0 or later.** Older peers keep the previous scaled-down view with no error.
- **Rules**: `.agents/rules/invariants.md` §13 (Fit Frame, Fit Publishing, Host Remote Fit Size, Owner Take-Back Hooks, Viewer Fit Sending, Fit Display).

## References

- Design spec [`2027-01-02-noriba-issue479-remote-fit-size-design.md`](../superpowers/specs/2027-01-02-noriba-issue479-remote-fit-size-design.md) (§2, §3, §4, §5, §6)
- [ADR 0003](0003-gui-shows-remote-terminals.md) (the GUI shows remote terminals)
- [ADR 0004](0004-gui-sends-replies-to-remote-terminals.md) (the GUI sends replies to remote terminals)
- [ADR 0025](0025-protocols-grow-additively.md) (new mirror variants go last, sent by the peer's version)
