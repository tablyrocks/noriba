# ADR 0004: The GUI sends replies to terminals on other machines (widening v0.5.15's "read-only", but from the GUI only)

**Status:** Accepted (later changes noted below, 2026-12-06 / 2026-12-29 / 2027-01-02)
**Date:** 2026-10-22
**Deciders:** Yoichiro
**Consulted:** Claude Code (brainstorming, code research, fact check / builder check subagents)
**Supersedes:** D3 "read-only; direct key input is the next step" of the v0.5.15 design spec [`2026-10-20-noriba-remote-terminal-view-design.md`](../superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md) (only the read-only part; the display decision of [ADR 0003](0003-gui-shows-remote-terminals.md) is unchanged)

## Context

In v0.5.15, the screen of a terminal on another machine started to show in the local GUI ([ADR 0003](0003-gui-shows-remote-terminals.md)). Key input, pastes and drops aimed at a remote terminal were discarded, and the only way to reply was `msg send`.

As of 2026-10-22, there are still **times when one must walk to the distant terminal and type directly**. Yoichiro's CLAUDE.md says "a human gives the instruction to push to GitHub directly", so when Claude Code stops with "Please instruct the push directly", a human has to type at that terminal. When it stops after offering choices, the up/down arrows and Enter can only be pressed at that terminal. What is wanted is **a short reply** to a peer that is waiting, not full remote control like SSH (design spec [`2026-10-22-noriba-v0.5.17-remote-input-design.md`](../superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md) §0, D1 / D2).

Where the entry point for sending replies is built changes safety. If it is built into `noriba-cli` / IPC, Claude Code in one terminal can send "please push" to Claude Code in another terminal, and agents could get around "a human gives the push instruction directly" between themselves.

## Decision

**Replies to a remote terminal (text, and the keys Enter / up / down / left / right / Esc / Tab / Ctrl+C) can be sent only from a panel in the noriba GUI. No entry point for sending is built into `noriba-cli` or IPC requests** (design spec D5 / D6).

- **D5 (GUI only)**: the only entry point is the floating panel opened from `"⌨ 返事"` ("Reply"; the label at the time; `⌨ Type` in the current code) in the remote terminal's header. The `noriba-cli` argument table has nothing that sends a reply, and there is a regression test for that.
- **D6 (reason)**: so as not to create a path that does not go through a human hand. Even if it works technically, it is a failure if an agent can send a reply (anti-goal). SKILL.md does not describe how to send one either.
- **The path (D13)**: new frames (`Input` / `InputResult`) are added to the v0.5.15 mirror connection (viewing side -> sharing side). `MIRROR_VERSION` stays 1, and `Hello` is unchanged. The viewing side sends `Input` only when the peer's `app_version` is 0.5.17 or later (D10 / D16).
- **The receiving side (D7 / D8 / D14 / D15 / D20)**: any terminal that has done `msg join` with the same passcode accepts it. A `--no-screen` terminal, and a terminal that its subscriber is not currently watching with `Wants`, do not accept it. Keys are carried as logical keys, and the receiving side encodes them in that terminal's mode. Text is made a single line and checked against `MAX_INPUT_TEXT` before it goes in.
- The v0.5.15 invariant was restated as "except while the reply field has focus, keys / text / IME aimed at a remote terminal go nowhere".

## Consequences

- **Good**: you can approve a push or pick a choice without walking to the distant machine. That a human pressed it is left as a GUI action.
- **What can be typed grows** (design spec R3): anyone who knows the same passcode can, in addition to "writing" to and "reading" a joined terminal, also "type into" it. No per-terminal permission (opt-in) is built (D7); this is stated in `--no-screen`, `skills/noriba-messaging/SKILL.md` and the README. The sharing side's log keeps the sender's host, not the contents.
- **There is no reply entry point for agents**: people who want automation use `msg send` as before (with a sender header, following the receiving side's `--auto-enter`). A request to send replies from the CLI is handled as a decision that reverses this ADR.
- **Nothing is sent to old peers**: not a single `Input` frame is written to a sharing side of v0.5.16 or earlier, so the connection is not dropped.
- "Operations are CLI" in discussion memo §6.1 moved to the GUI for human replies. join / leave / role / `--no-screen` stay CLI-only.

## Later changes (added 2026-12-06, Issue #349)

"Replies come only from the GUI; no entry point in `noriba-cli` / IPC" (D5 / D6) has not changed. The following 3 points were added.

- **Reply text also goes through the delivery queue (#288, v0.11.0)**: reply text enters the same per-terminal queue as messages, and is not pasted before the Enter of the previous delivery. The Enter is written `enter_delay` (300 ms + 2 ms per character, 30 s at most, #310, v0.12.0) after the paste. If the queue is full, `InputResult` becomes `Refused` ([`2026-11-28-noriba-issue288-msg-agent-delivery-design.md`](../superpowers/specs/2026-11-28-noriba-issue288-msg-agent-delivery-design.md), `.agents/rules/invariants.md` §13 Remote Input). The delivery decision is [ADR 0023](0023-messages-arrive-as-keyboard-input.md). Key actions (`InputAction::Key`) do not go through the queue, so they can arrive before text or an Enter waiting in the queue. This was accepted in #288.
- **More keys are sent from outside the panel (v0.5.35, #174)**: PgUp / PgDn, Shift+PgUp / PgDn and the wheel for scrolling are sent as `Input` frames from the main area without opening the panel. They are sent only when the peer's `app_version` is 0.5.35 or later ([`2026-11-05-noriba-remote-scrollback-design.md`](../superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md) D2 / D9). All of them are sent only when a human presses them in the GUI, as in D5 / D6, and they do not clear a wait.
- **`Seen` (v0.5.31, #155)**: not input, but added as another mirror frame sent only from the GUI. It does not reach the PTY ("Later changes" of [ADR 0003](0003-gui-shows-remote-terminals.md)).

## Later changes (added 2026-12-29, Issue #452)

- **Backspace, Delete, Home and End (added 2026-12-29, v1.1.0, #452)**: the panel's logical keys grow from twelve to sixteen, appended to `InputKey`; `MIRROR_VERSION` is unchanged. The four are sent only to a peer whose `app_version` is 1.1.0 or later, and only from the GUI, as in D5 / D6. Like the arrows and Enter, a delivered one acknowledges a wait ([`2026-12-29-noriba-issue452-remote-edit-keys-design.md`](../superpowers/specs/2026-12-29-noriba-issue452-remote-edit-keys-design.md)).
- **A text reply can wait for unfinished input (added 2026-12-30, v1.1.0, #438)**: reply text is held like any other delivery while the destination terminal has unfinished input, a viewer's own keys do not hold that viewer's reply, and the wait is acknowledged when the paste is written, not when the reply is accepted ([ADR 0051](0051-deliveries-wait-for-unfinished-input.md)).

## Later changes (added 2027-01-02, Issue #479)

The v0.5.17 design boundary "no remote resize" (D2) is reversed: a viewing PC (1.2.0+) sends `MirrorFrame::Fit` so the last operating PC sizes the shared terminal within the host layout ([ADR 0053](0053-last-operating-pc-sizes-a-terminal.md)). Any `Input` from a viewer also counts as operating that terminal. Like replies, `Fit` is sent only from the GUI, never from `noriba-cli` / IPC.
