# ADR 0040: A PC mDNS cannot find is found by a name in Settings and one UDP lookup port per PC, and only the IPs of those names get a tunnel-only exception to the subnet rule

**Status:** Accepted (see "Later changes": the default lookup port)
**Date:** 2026-12-13
**Deciders:** Yoichiro
**Consulted:** Claude Code (design spec, implementation, per-task reviews, security review); Antigravity CLI (second security review)
**Supersedes:** The "longest prefix" route rule and "candidates are limited to our own subnets" of [ADR 0038](0038-cpace-handshake-tickets-and-guess-budgets.md) (in part: for a named peer only; every other address keeps the old rule); the mDNS-only discovery of [ADR 0021](0021-messaging-p2p-inside-gui.md) (narrowed, see "Later changes" there)

## Context

Issue #375: over Tailscale (or any VPN) mDNS does not cross the tunnel, and the tunnel interface is a /32, so a peer's `100.x` address is outside every own subnet. Messaging could not reach such a PC at all: discovery found nothing, and the route check ([ADR 0038](0038-cpace-handshake-tickets-and-guess-budgets.md)) refuses an address outside the subnets (design spec §1).

## Decision

- **One UDP lookup port per PC** (default 41100, set in Settings > Network). A name written there is resolved to IPv4 addresses off the UI thread; an asker sends each of its projects' tags to those addresses and gets the project's TCP listening port back. The answer only says where to connect, the same role mDNS has in [ADR 0039](0039-authenticated-peer-directory-and-in-process-delivery.md); the directory still comes from authenticated mirror connections.
- **Protocol NRBL v1** (spec §5.2): a 96-byte query and a 48-byte answer, so the responder can never amplify. The **probe** (kind 0x03, answer 0x04) has the same sizes and carries no tag; its answer carries no tag and no port, so it only says that this PC's noriba is there. Datagrams of a wrong shape, length or version are dropped silently; later growth adds a `kind`, not a version (ADR 0025).
- **The responder answers only IPs resolved from its own names**, and only for a tag of a project this process has. It keeps a token bucket per source IP (burst 32, 8 per second) and the table holds only allowed IPs. A probe is answered only for a source IP in the `NamedScope`, after the same bucket and the same `named_send_ok` route check as a query, whether or not this PC has a project or a passcode; an out-of-scope probe is silence. With an empty name list no socket is bound. The asker accepts an answer only from the IP and port it asked, with its own nonce and tag.
- **CPace is unchanged.** `Named` reuses `CI_LAN`: the route check and the endpoint binding in the transcript do the job the LAN rule did, so no new channel id is needed.
- **Route rule** (`route::named_route`, spec §5.4, version 3; the 100.64.0.0/10 source rule is version 5). For an IP that came from a name:
  1. `NotUnicast`, `OwnPc` and `OwnListener` are decided first, as before. Then, when the OS picks a /32 interface address as the source (a tunnel), the dial is `Named`, whatever the subnets say. **When the named IP is in 100.64.0.0/10, that /32 source must itself be in 100.64.0.0/10** (Tailscale's range): with Tailscale down, a WARP (172.16.0.2/32), PPP, WWAN or full-tunnel VPN /32 would otherwise carry the query and a bare CPace dial to a stranger who holds the same `100.x` behind it. A named IP outside 100.64.0.0/10 keeps "any own /32" (plain WireGuard).
  2. An IP in 100.64.0.0/10 is tunnel-only even when it lies inside an own subnet: without a tunnel source it is `LeavesTunnel` (no guess, no stop, no notice).
  3. Any other named IP follows the LAN rule (`Lan` inside an own subnet, `LeavesTunnel` outside).
  4. A name that resolves to an own interface IP is neither asked nor given the exception (status "This PC").
  5. Addresses that did not come from a name (mDNS, hints, directory rows) keep the old rule.
- **Every send is judged by the same rule** (`named_send_ok`: `named_route` is `Named`, or `Lan` that also passes `check_route`). The responder checks it for the source IP right before it sends an answer (a PC whose Tailscale is down gives a stranger on the café Wi-Fi who holds the same `100.x` nothing, not even the listener port), and the asker checks it right before each query, with one interface read per turn, not only when the 500 ms target table is rebuilt (the table is older after a tunnel drop or a macOS sleep). An unreadable interface table sends nothing.
- **Lifecycle.** The resolve thread is the single writer of the scope; on a reconfigure it first publishes the scope of the names that remain (with their current addresses) and forgets what was proved under the removed ones, then resolves (a slow lookup cannot keep a removed name's address in the scope, nor show a stale `Connected` when the name comes back). An answer ages out after 2 unanswered asks, and 2 unanswered probes in a row make the PC `No answer`. The lookup service reads neither the directory nor the guards, so it never says anything about a connection. Status has two layers. The **PC layer** (the Network tab: Looking up, Name not found, This PC, Not through a tunnel, Checking, No answer, Reachable) comes from the probes alone and is never Connected. The **project layer** (the Edit project modal's "Other PCs" list and the sidebar ⚠ mark) is built on the UI thread by `peer_links` from short-locked copies of the hub states, the project's directory, the LAN snapshot and the per-project outcome records; a named PC and a LAN PC are merged into one row by the proved host (compared ignoring case), and Connected is decided by instance, never by IP. The outcome records hold kinds and counts only (no passcode, tag or payload), at most 256 per project, are dropped by a messaging epoch change, and ticket refusals are not recorded. A full table evicts the oldest entry whose verdict is not `BadTag` (the oldest overall only when every entry is one), so a flood of addresses cannot hide the passcode hint.

## Alternatives considered

- **A. A fixed port per project** (spec §3): rejected. Ports would be managed by hand per project and per PC, they collide, and every new project needs an edit on every PC.
- **C. One listener shared by all projects** (spec §3): rejected. It means rebuilding the handshake and admission control (a change to ADR 0038), the heaviest option.
- **Names in `config.toml`** (spec §3): rejected for Settings > Network, which applies a change at once and shows a state per name (looking up / name not found / not through a tunnel / checking / no answer / reachable), and the project layer shows what each project has with each PC, which together separate the causes of a failure.
- **TCP for the lookup** (spec §3): rejected. One round trip needs no connection state, and TCP would need a second set of limits and timeouts beside `admission.rs`.
- **Plain longest-prefix rule for named IPs** (found in review, spec §9): rejected. With Tailscale down, a Wi-Fi network that is itself in 100.64.0.0/10 (carrier-grade NAT) would be dialled at a stranger; with Tailscale up, the tunnel would be refused as `LeavesLan`. The /32 source test and the tunnel-only 100.64.0.0/10 rule close both.

## Consequences

- A name must be written on both PCs, including the PC itself (shown as "This PC"). A `NORIBA_DEV_PROFILE` build on another lookup port is not found by the other PCs.
- The lookup adds a source of dial candidates (`NAMED`) that is kept like the ticketed and directory candidates.
- Already authenticated mirror connections are not cut when a name is removed; later dials lose the exception.
- **Known limit (v5):** a WWAN (cellular) adapter that itself holds a `100.x/32` address passes the 100.64.0.0/10 source rule; interface data cannot tell it from Tailscale. Bounded by CPace and the send budget, and the guide's troubleshooting says so.
- **Accepted (v5, Claude A6):** a spoofed in-scope source can drain a real peer's token bucket, which only delays the lookup (answers go to the real peer).
- **Out of scope:** subnet routers and VPNs that terminate TCP (they fail the endpoint binding, as in ADR 0038); NAT traversal and relays (Issue #357). Discovering peers from `tailscale status --json` is a separate Issue.

## Later changes (added 2026-12-14, Issue #375)

The default lookup port was first 47100. On a Windows host with WSL `networkingMode=mirrored`, WSL reserves its Linux ephemeral range (measured 44620-48715) on the Windows side for TCP and UDP, so 47100 could not be bound although no Windows process held it. The default is now 41100, below that range and below the OS ephemeral range (49152-65535). A saved `lookup_port = 47100` is the user's value and is kept. The bind-failure text is now "Cannot use this port" because the cause is not always another program (`PortState::Unavailable`).

## References

- Issue #375, PR #378
- Design spec [`2026-12-13-noriba-issue375-named-peers-design.md`](../superpowers/specs/2026-12-13-noriba-issue375-named-peers-design.md) (§3, §4, §5.2-§5.5, §7, §9)
- Plan [`2026-12-13-noriba-issue375-named-peers.md`](../superpowers/plans/2026-12-13-noriba-issue375-named-peers.md)
- [ADR 0021](0021-messaging-p2p-inside-gui.md), [ADR 0025](0025-protocols-grow-additively.md), [ADR 0038](0038-cpace-handshake-tickets-and-guess-budgets.md), [ADR 0039](0039-authenticated-peer-directory-and-in-process-delivery.md)
