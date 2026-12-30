# ADR 0023: Messages arrive as keyboard input (one bracketed paste); only the receiver decides Enter and the sender header, and delivery is owned by the receiver's per-terminal queue

**Status:** Accepted
**Date:** 2026-10-11
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Antigravity (draft of the v0.5.4 design spec), Claude Code (#288 design spec)
**Supersedes:** In the v0.5.4 design spec [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) §6 item 3, the injection "inject as one bracketed paste, with Enter placed after the closing bracket" (the implementation sent the paste and the Enter in one write, #288 §1.1): only the write of the Enter. #288 made it a separate write (in part)

## Context

Terminal-to-terminal messaging (v0.5.4) lets terminals on Windows and macOS, and the AI agents running in them, ask each other to do work. The first thing to decide was how a delivered message is handed to the receiving terminal, and who decides to execute it (Enter).

The discussion memo [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) §3.1 decided not to build an agent-only RPC, and to make delivery work even when no agent is running. §4.1 evaluates the form where the receiver decides Enter (receiver sovereignty).

Later, the receiving agents spread beyond Claude Code. On 2026-11-28 we found that on Windows, Codex treats an Enter sent in the same write as the paste as a newline, and Antigravity CLI (`agy`) loses a paste that arrives before it is ready (before `?2004h`) ([`2026-11-28-noriba-issue288-msg-agent-delivery-design.md`](../superpowers/specs/2026-11-28-noriba-issue288-msg-agent-delivery-design.md) §1.1 / §1.2).

## Decision

**A message arrives in the receiver's PTY as one bracketed paste, the same as a paste by a person. Only the receiver decides whether to press Enter and whether to add the sender header. The receiver's App owns the order and timing of delivery in a per-terminal queue.**

- **Arrives as keyboard input** (discussion memo §3.1, R8, v0.5.4 §1.2 item 4, §6): one `ESC[200~ … ESC[201~` is written with `paste_into`, the same path as a clipboard paste. The body goes through `sanitize_content` (removes ESC / C0 / DEL / C1) and removal of the closing sequence. For a delivery without Enter to a shell with no bracketed paste, CR / LF are collapsed to spaces.
- **The receiver decides Enter** (discussion memo R4, §4.1, v0.5.4 §6 item 2): Enter is pressed only when `the receiver has auto_enter and the sender did not pass --no-enter`. The sender's `--no-enter` can only move toward safety; it cannot force execution against the receiver's wishes.
- **The receiver also decides the sender header** (v0.5.7 design spec [`2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](../superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md) §0 decisions 1 / 2, §3, §4): one line `[noriba msg from <role>@<host> <id>]` is put before the body in the same paste. Only the receiver's `msg join --raw` removes it; there is no sender flag.
- **Delivery goes through the receiver's per-terminal queue** (#288 §3.1 option A, §3.2 option 2): both messages and replies to remote terminals ([ADR 0004](0004-gui-sends-replies-to-remote-terminals.md)) enter the per-terminal `TerminalQueue`. Enter is a separate write from the paste, 300 ms later as of #288. For a terminal opened with a command by `terminal open`, delivery is held until `?2004h` is enabled and output has been quiet for 1 second (30 seconds at most). The UI thread never sleeps; `DeadlineKind::Delivery` wakes the next step.
- **The target program is not identified** (#288 §2 non-goals, §3.3): behavior does not change for Codex or Claude Code.

## Alternatives considered

- **Structured RPC for agents**: not adopted, because the foundation is to work the same with any process, including plain shells and scripts (discussion memo §3.1, v0.5.4 §1.2 item 4).
- **The sender decides execution (Enter)**: the receiver decides, to prevent by structure a runaway agent from running a destructive command at once (discussion memo R4, §4.1).
- **A header flag on the sender side** (`msg send --raw` and so on): Yoichiro decided that only the receiver decides whether there is a header (v0.5.7 §0 decision 2, §4).
- **A CLI where the caller waits for readiness** (calling a wait-for-ready command before `msg send`): forgetting the call causes the same accident, and a person sending by hand is not protected. The worst problem is `msg send` replying "delivered" while the text is actually lost, so this was not adopted (#288 §3.1 option B).
- **Sleeping 300 ms on the UI thread before writing Enter**: not allowed, because it blocks the UI thread (#288 §3.2 option 1, invariants §13 UI Thread Non-Blocking).
- **Timed writes in the PTY writer thread**: this brings a notion of time into the PTY layer, and the hold decision (which looks at terminal state) is still needed in the App (#288 §3.2 option 3).
- **Per-engine behavior**: so that another CLI does not fall into the same hole, the delay applies equally to every auto-enter delivery and every reply to a remote terminal (#288 §3.3).

## Consequences

- **Good**: the same mechanism delivers not only to agents but also to plain shells and scripts. The receiver decides how text arrives and whether it runs, with `--auto-enter` / `--raw` / `msg leave`.
- **The header is self-declared**: the sender's host, role and ID are not verified. Anyone who knows the passcode could already inject a body, so this adds no new threat, but forging lines with control characters is blocked by sanitizing (v0.5.7 §2.3). The crypto and authentication boundary is [ADR 0022](0022-messaging-security-model.md), and the path between peers is [ADR 0021](0021-messaging-p2p-inside-gui.md).
- **Rule S2** (#288, `docs/history.md` v0.11.0): the Enter for a pasted body is always written. It is canceled only when the terminal died, ended or was closed.
- **Later changes**:
  - #310 (`docs/history.md` v0.12.0): the Enter delay became "300 ms plus 2 ms per character, 30 s at most". Codex CLI on Windows takes in a paste at about 0.8 ms per character, so with long bodies the Enter became a newline. We will not go back to a fixed time (invariants §13 Delivery Queue).
  - #42 ([`2026-12-02-noriba-issue42-msg-sanitizer-hidden-format-chars-design.md`](../superpowers/specs/2026-12-02-noriba-issue42-msg-sanitizer-hidden-format-chars-design.md) §3): `sanitize_content` also drops bidi control characters and zero-width characters, using the list in `noriba_viewer::link::is_hidden_format_char`.
  - #438 ([ADR 0051](0051-deliveries-wait-for-unfinished-input.md)): until then a paste was written also while a person was typing (not listed under the remaining limits below). In terminals that send OSC 7501, pastes now wait for unfinished input.
- **Remaining limits**: delivery is not held while the target is working or asking a question (#172, open issue in discussion memo §4.1). Characters a person types while the Enter is pending can get mixed in. Remote key input (`InputAction::Key`) does not go through the queue, so it can arrive before a pending Enter (#288 §2 non-goals). The reply of `msg send` only means "the receiver's noriba accepted it".
- **Rules**: `.agents/rules/invariants.md` §13 Message Routing & Injection, Delivery Queue, Sender Header Formatting, §3 Delivery Deadline, §17 Startup Gate.

## References

- Discussion memo [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) (§3.1, §3.2 R4 / R8, §4.1)
- Design spec [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) (§1.2, §6)
- Design spec [`2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](../superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md) (§0, §2, §3, §4)
- Design spec [`2026-11-28-noriba-issue288-msg-agent-delivery-design.md`](../superpowers/specs/2026-11-28-noriba-issue288-msg-agent-delivery-design.md) (§1, §2, §3)
- Design spec [`2026-12-02-noriba-issue42-msg-sanitizer-hidden-format-chars-design.md`](../superpowers/specs/2026-12-02-noriba-issue42-msg-sanitizer-hidden-format-chars-design.md) (§3)
- [ADR 0004](0004-gui-sends-replies-to-remote-terminals.md) (replies to remote terminals)
- `docs/history.md` v0.5.4, v0.5.7, v0.11.0 (#288), v0.12.0 (#310, #42)
