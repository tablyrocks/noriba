# ADR 0041: `noriba-cli terminal peek` reads a local terminal's live screen as plain text over the local IPC, only inside the caller's project, and refuses a `--no-screen` terminal

**Status:** Accepted
**Date:** 2026-12-15
**Deciders:** Yoichiro
**Consulted:** Claude Code (design spec, fact-check subagent, implementation, per-task reviews)
**Supersedes:** D3 "Integrated Messaging Join" of the [#178 design spec](../superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md) (in part: `--no-screen` on `terminal open` now needs `--role`); the meaning of `--no-screen` in [ADR 0003](0003-gui-shows-remote-terminals.md) (widened, see "Later changes" there)

## Context

Issue #383: a program in a noriba terminal cannot know what another terminal shows. When a subagent stops silently (quota or credit used up, an unanswered prompt, an update dialog), the controller sees only silence, and up to about an hour was lost each time until a person looked at the tab. Scope: this PC, the caller's project (design spec §1, §2). It is the first local IPC request that takes terminal content out of the GUI process, which is why it is recorded here (design spec §7).

## Decision

- **Local IPC only.** `IpcRequest::TerminalPeek` is added at the end of the enum ([ADR 0025](0025-protocols-grow-additively.md)) and is answered on the UI thread by a `&self` handler, `answer_terminal_peek`. No messaging or mirror frame carries it.
- **Only the caller's project.** This is a courtesy boundary, not a defence: any process of the same user can claim any `NORIBA_TERMINAL_ID` ([ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md)). Another project's terminal, a remote one and an unknown ID all get the same `terminal not found: <TID>`.
- **Text of the live rows.** The live rows are printed as plain text, whatever the user's scroll position, after the blank rows at the bottom are dropped. Control characters (C0 / DEL / C1) and bidi / invisible format characters are stripped on the GUI side; nothing is logged; the handler changes no state.
- **`--no-screen` is honoured.** A terminal whose join says no screen (the live join table or the saved join) is refused. So `terminal open --no-screen` now needs `--role` (a usage error without it), because `--no-screen` is a mark of a join.

## Alternatives considered

- **Reuse the mirror's `snapshot_of`** (spec §3 option 2): rejected. It reads the visible rows while scrolled, against the goal of reading the live screen, clones every attribute, and ties peek to later mirror changes.
- **Send rows to the CLI and build the text there** (spec §3 option 3): rejected. The terminal's internal form would enter the IPC, the reply is larger, and colours and attributes are not printed anyway.
- **Read other PCs' screens over the mirror or messaging** (spec §2 non-goals): not done. A screen reaches this PC only while shown with `Wants`, so it needs another design. The spec records no further reason.
- **Include scrollback** (spec §2 non-goals): not done. The spec records no reason.
- **Ignore `--no-screen`, or record a no-screen mark without `--role`** (spec §2 goal 4, §8): rejected. The flag was silently ignored, a promise nothing kept; the brainstorming chose the usage error.

## Consequences

- A controller can tell a stopped agent from a long build, and #382 can build a watchdog on it.
- `--no-screen` now also means "no local peek", on top of ADR 0003's "no screen to other PCs".
- A tab that exited cleanly is closed at once, so its last screen cannot be peeked.
- ZWJ emoji print as separate parts (ZWJ is stripped); a peek during synchronized output may show a half-drawn screen; a wide glyph overwritten on its right half drops the narrow glyph, as selection copy does.
- Another process of the same user can still read any project's screen by claiming its ID (ADR 0017's trust model).

## References

- Issue #383, #382
- #178 design spec [`2026-11-06-noriba-issue178-terminal-open-close-design.md`](../superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md) (D3)
- Design spec [`2026-12-15-noriba-issue383-terminal-peek-design.md`](../superpowers/specs/2026-12-15-noriba-issue383-terminal-peek-design.md) (§1-§4, §7, §8)
- Plan [`2026-12-15-noriba-issue383-terminal-peek.md`](../superpowers/plans/2026-12-15-noriba-issue383-terminal-peek.md)
- [ADR 0003](0003-gui-shows-remote-terminals.md), [ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md), [ADR 0025](0025-protocols-grow-additively.md)
