# ADR 0051: A delivery waits while a program that sends OSC 7501 may have unfinished input (a mitigation, not a guarantee)

**Status:** Accepted
**Date:** 2026-12-30
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** —

## Context

A message is pasted into the receiving terminal ([ADR 0023](0023-messages-arrive-as-keyboard-input.md)), also while a person is typing there. The half-typed text and the message end up on one input line, and with `--auto-enter` both are submitted as one input. The spike [`2026-12-30-issue-438-typing-hold-spike.md`](../superpowers/spikes/2026-12-30-issue-438-typing-hold-spike.md) reproduced this with Claude Code, Codex CLI and Antigravity CLI (`agy`) on Windows and macOS (§3.1, §3.7).

Only the receiving program knows whether its input line is empty. The spike found no single sign of it: Ctrl+C leaves the text in `agy`, an Enter may complete a command instead of submitting, and the cursor can sit at the empty position with text on the line (§3.2, §3.3, §3.5). All three CLIs send OSC 7501 `working` 15-110 ms after a submitting Enter (§3.4, §3.7).

## Decision

**A delivery waits while a program that sends OSC 7501 may have unfinished input.** Design: [`2026-12-30-noriba-issue438-hold-delivery-while-typing-design.md`](../superpowers/specs/2026-12-30-noriba-issue438-hold-delivery-while-typing-design.md) §5.

- Any input other than a bare CR sets "input present" (typed keys, IME commit, paste, drop, a delivery's own paste). An active IME composition counts too.
- Only a submit that OSC 7501 confirms clears it: `working` within 1 second of an Enter, or an Enter written while the program is working.
- The wait ends on that confirmation, 3 minutes after the last input, on the header's `Deliver` button, or when 8 deliveries or 128 KiB of text are waiting (half the queue's limits).
- The Enter of a written paste is never delayed (rule S2 of ADR 0023). Only pastes wait.
- What was held for a program that then goes away (OSC 7501 inactive) is parked: it is not written to what reads the terminal next, until a program that sends OSC 7501 is there again or a person presses `Deliver`. Neither the timeout nor the pile-up limit releases it. A dropped delivery would lose the message, and one written without its Enter would be submitted by the next delivery's Enter.
- A delivery refused by the queue's limits while others are held releases the hold and is tried once more.
- A viewer's own keys do not hold that viewer's reply: the ledger remembers whether all the unfinished input is keys of one viewer, and a text reply of that viewer resets it, because the reply panel sends no characters as keys. Any other writer makes the input mixed, and messages are never exempt. Chosen on 2026-12-30: "stop, then say what to do instead" is a main use of the panel, and the viewer can neither see nor end the wait.
- A remote reply ends the terminal's waiting mark when it is written, not when it is accepted. A viewer's page keys are not input.
- The program is not identified, as in ADR 0023.

## Alternatives considered

- **An inbox that agents pull from**: it would rule out mixing, but the way to wake a waiting agent without typing differs per CLI, and an agent in a sandbox cannot reach the IPC (#440). The scope is too large (spec §3.1 B).
- **Reading the screen or the cursor**: neither proves that the input is empty, and it would break when a CLI changes its screen (spec §3.1 C, spike §3.5).
- **Clearing on Enter alone**: in Codex CLI and `agy` an Enter can leave the text in place (spike §3.3).
- **Clearing on Ctrl+C**: `agy` keeps the text (spike §3.2).
- **A second gate inside `TerminalQueue`**: a queue exists only while there are deliveries, so every terminal would need an empty one (spec §3.2 option 2).
- **A separate place to park held deliveries**: the limits and the drops on exit or `msg leave` would exist twice (spec §3.2 option 3).

## Consequences

- **Good**: the ordinary flow (type, then submit) no longer mixes, and the hold ends within a fraction of a second of the submit. A person sees a count and can deliver at once. The hold ends 3 minutes after the input stops (unless its program goes away first, see parking), and what it can hold is limited (8 deliveries or 128 KiB).
- **No absolute time limit**: each input, a remote key included, starts the 3 minutes again, and an IME composition holds for as long as it lasts. A remote peer that keeps sending keys can therefore delay fewer than 8 deliveries until it stops, the pile-up limit is reached or someone presses `Deliver`.
- **A mitigation**: text still on the line when the wait times out, piles up or is released by hand is mixed with the message.
- **Too long a wait**: after the text is erased by hand, or when `working` comes later than 1 second, the hold lasts until the next confirmed submit or the 3 minutes. Keys that leave nothing on the input line hold too: after a dialog answered with one key (for example `1`) and no Enter, the next message waits until 3 minutes after that key.
- **A viewer's key can put text on the line**: Up (history), Tab (completion) or an interrupt that restores the previous prompt leave text that the viewer's reply is then appended to and submitted with (not measured per CLI). After the viewer reconnects, its earlier keys count as another writer's.
- **A false release**: `working` for another reason within 1 second of an Enter clears the hold although text remains.
- **Not covered**: programs that do not send OSC 7501 behave as before. Keys typed between a paste and its Enter can still mix in. Other PCs see no sign of the wait.
- **The record starts when OSC 7501 becomes active**: what was typed earlier was usually typed at the shell that started the program. So text typed ahead before the agent's first status report is not protected.
- **A parked delivery waits without a time limit**: it can fill the queue, and later deliveries are then refused. It is lost when noriba quits.
- **An exit can go unseen or come too late**: the Enter that submits an agent's exit command can release the hold just before the agent exits, and a program that ends without `state=clear` or OSC 133 marks leaves the hold running, so the held message is written to the shell 3 minutes after the last input.
- **Deliver on a parked queue types into what is there now**: the tooltip says that the program has ended.
- **The role is checked on arrival only**: a message held for input is still written after the terminal re-joins under another role.
- **A release covers only what waits**: the "stop holding" mark of a queue (piled up or `Deliver`) is dropped once nothing waits. A queue can live longer than that (the last paste's Enter is pending), and a later delivery must be held again.
- **Rules**: `.agents/rules/invariants.md` §13 Input Hold.

## References

- Design spec [`2026-12-30-noriba-issue438-hold-delivery-while-typing-design.md`](../superpowers/specs/2026-12-30-noriba-issue438-hold-delivery-while-typing-design.md) (§3, §5, §7)
- Spike [`2026-12-30-issue-438-typing-hold-spike.md`](../superpowers/spikes/2026-12-30-issue-438-typing-hold-spike.md) (§3, §4)
- [ADR 0023](0023-messages-arrive-as-keyboard-input.md) (delivery as keyboard input, the per-terminal queue)
- [ADR 0027](0027-osc7501-single-source-of-agent-status.md) (OSC 7501 as the source of agent status)
