# ADR 0039: The list of other PCs' terminals comes from authenticated mirror connections, and a destination in the same noriba is delivered in-process

**Status:** Accepted (see "Later changes": a lookup answer joins mDNS as a finder of where to connect, [ADR 0040](0040-named-peers-lookup-port-and-tunnel-scope.md))
**Date:** 2026-12-09
**Deciders:** Yoichiro
**Consulted:** Claude Code (design spec, security reviews, implementation), Antigravity and Codex (ten rounds of security review of the design spec)
**Supersedes:** The "Broadcast value" of [ADR 0022](0022-messaging-security-model.md) (the TXT `project` value made from the master key); the "local and remote go through the same path" rule of [ADR 0021](0021-messaging-p2p-inside-gui.md) (narrowed, see "Later changes" there)

## Context

`msg list` and `msg send` used the mDNS TXT records of other PCs as the list of terminals. The TXT value `project` was derived from the master key, so only a peer that knew the passcode matched, and that was the only protection of the list. ADR 0038 changes that value to something that does not depend on the passcode (otherwise it is an offline oracle for the passcode), and then anybody on the LAN could add a row to the list or take a message by announcing a record (design spec §1 item 6).

Separately, a message to a terminal of the same noriba went through a TCP connection to the PC's own listener. With the guess budgets of ADR 0038 that path has no good place: making loopback an exception lets any other process on the PC guess without limit, and not making it one lets a network attack stop messages inside one PC (spec §3.6).

## Decision

**mDNS only finds where to connect. The terminals of other PCs, and the addresses to send to, come from the mirror connections that completed CPace. A destination in the same noriba is queued in-process.**

- **TXT tag**: `project_tag = hex(SHA-256("noriba-project-tag/v1" || nfc(trim(project name))))` (the name is trimmed, then normalized: `normalize_secret_input`) replaces `MasterKey::project_hash` in the TXT record and the DNS-SD subtype. It narrows discovery to the project and nothing else; the `id` / `role` / `desc` tags are still registered but never trusted.
- **Authenticated directory** (`noriba-gui/src/messaging/directory.rs`): one entry per authenticated peer instance with a session generation, a state (connecting / usable / stale), the address that passed CPace, the host name from its hello and its terminal list. Only the connection (generation) that made an entry may change, mark stale or remove it. mDNS results, a failed `msg send` and the end of another connection never remove a live entry or cut a live mirror. A usable entry needs the peer's hello and first list within 10 seconds. An ended connection leaves a stale entry for 150 seconds, and `msg send` still tries stale entries (it checks the instance id before the body). `*` rows and a footer line mark terminals whose UUID is also a terminal of this noriba, and a footer counts unauthenticated candidates.
- **Limits**: 256 terminals per entry, 64 connecting and stale entries, 8 pending or provisional mirror connections, and `MAX_MIRROR_PEERS` raised from 8 to 32 (a subscriber that does not watch the screen only gets the list, which is light). At most 32 PCs are in one project's roster at a time; this is a documented limit.
- **`msg send` destinations** come only from directory rows. It connects to the row's address with `expect = that instance`, and closes before writing the body if the peer's instance id differs.
- **Verified listener address**: the only address remembered as a peer's listener is one where we connected and CPace passed with the expected instance (or, for a watcher with no expectation, where CPace passed and the hello carried that instance). The mirror `Hello` carries `listen_port` (the ADR 0025 exception in ADR 0038); the source IP of an incoming mirror plus that port is only a hint for reconnecting with a ticket. It never unpauses an address, and a relayed hint (a source IP of another machine) cannot overwrite another peer's verified address.
- **In-process delivery (an exception to the "same path" rule of ADR 0021)**: "the same noriba" means the host of the sender's own project. A destination there is put straight into that project's incoming queue (`IncomingQueue`, 256 entries, a counter for drops), with no TCP and no encryption. A full UUID is delivered on the UI thread (it checks the deadline taken at IPC acceptance, then only enqueues, so a slow remote send cannot delay it); a prefix, a role and `--all` go through the worker, which delivers local targets before it dials. Terminals of other projects of the same process do not appear and are not reached. A full queue is `NotSent`. This path grants no new authority: the IPC permissions are unchanged. The receiver's invariant stays: a message is delivered only when `target_id` equals the terminal and the requested role matches.
- **Delivery result**: `send_to` / `send_over` return a `SendOutcome` of `NotSent` (it ended before the body frame was started), `Unknown` (it failed after writing began; it may have arrived) or `Written` (the body frame was written; the receiver's delivery is not confirmed, as before). A single-target send goes on to another candidate or the #40 retry only on `NotSent`; on `Unknown` it stops and answers "delivery uncertain" (CLI exit code 3). `--all` goes on to the other destinations and answers a mixed result with exit code 3. The IPC answer gains per-target results as additive fields (ADR 0025).
- **A UUID held in two places**: a restarted peer keeps its terminal UUIDs, so a UUID can be both a terminal of this noriba and a row of a remote PC, or a live row and a stale one. For a single-target send the same-noriba terminal wins and a live row wins over a stale copy. `--all` with a full UUID reaches both the same-noriba terminal and the remote row.

## Alternatives considered

- **Filter the TXT records by `(host, port)` checked through the mirror** (spec §3.2, option 1): rejected. `(host, port)` can be claimed by anyone.
- **Filter the TXT records by an authenticated `(instance id, address)`** (spec §3.2, option 2): rejected. A fake row that copies a real address can stay.
- **A random project id in the TXT record** (spec §3.3): rejected. Copying it to the other PCs is one more step for the user.
- **Keep the master-key value in the TXT record** (spec §3.3): rejected. It leaves an offline guess for anyone on the LAN.
- **Keep sending through loopback TCP** (spec §3.6): rejected for the reason in the Context.

## Consequences

- A person without the passcode cannot add a row to `msg list` or take a destination; the cost is that a PC shows up only after the first authenticated mirror connection (with the first connection waiting on the guess budget when no ticket exists yet).
- The tag still lets an observer confirm a guessed project name and follow a laptop across networks (a remaining risk in ADR 0038).
- `msg list` has the footer lines above and a `Route-Refused` section in `msg status` (`route leaves the LAN`, `network interface list unavailable`, `connection source address changed`).
- The rows come from the mirror watcher, so a PC with 0 terminals is a live peer with an empty list and needs no redial every 6 seconds.

## Later changes (added 2026-12-13, Issue #375)

- **A lookup answer plays the same role as an mDNS record.** For a PC written by name, a UDP lookup answer says where to connect, nothing more; the directory is still built only from authenticated mirror connections, and an answer never makes a row ([ADR 0040](0040-named-peers-lookup-port-and-tunnel-scope.md)).

## References

- Issue #357, PR #369
- Design spec [`2026-12-09-noriba-issue357-cpace-handshake-design.md`](../superpowers/specs/2026-12-09-noriba-issue357-cpace-handshake-design.md) (§3.2, §3.3, §3.6, §5.3, §5.4, §5.5, §5.6, §7)
- Plan [`2026-12-09-noriba-issue357-cpace-handshake.md`](../superpowers/plans/2026-12-09-noriba-issue357-cpace-handshake.md) ("As built" notes of Tasks 21-25)
- [ADR 0021](0021-messaging-p2p-inside-gui.md), [ADR 0022](0022-messaging-security-model.md), [ADR 0025](0025-protocols-grow-additively.md), [ADR 0038](0038-cpace-handshake-tickets-and-guess-budgets.md)
