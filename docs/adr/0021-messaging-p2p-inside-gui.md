# ADR 0021: Messaging runs P2P (mDNS / DNS-SD + TCP) inside each GUI process, `noriba-cli` is a thin IPC client, and local and remote go through the same path

**Status:** Accepted (partly narrowed by [ADR 0039](0039-authenticated-peer-directory-and-in-process-delivery.md): a destination in the same noriba no longer takes the TCP path; and by [ADR 0040](0040-named-peers-lookup-port-and-tunnel-scope.md): discovery is not mDNS only)
**Date:** 2026-10-11
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Antigravity (the v0.5.4 design spec draft, the spike), Claude Code (the v0.5.4 Gate 2 review)
**Supersedes:** —

## Context

Yoichiro develops with a Windows machine and a macOS machine side by side. He wanted a way for an agent on one machine to hand work to a terminal on the other (discussion memo [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) §1.2). Prior art either gathered things in the cloud (Warp) or stayed closed inside one vendor's CLI (such as Claude Code Agent Teams); none connected two local machines directly (§2).

It had to be decided whether terminals on the same machine and terminals across the LAN would be built differently. It also had to be decided who owns the network (the GUI, a daemon, or the CLI).

## Decision

**Messaging is a P2P network service running inside each noriba GUI process, and `noriba-cli` is a thin client that only asks the GUI over the existing local IPC. Peers on the same machine and on another machine are handled by the same mDNS registration / discovery and the same TCP path** (discussion memo §3.1 / §5.1 / §5.3 / §5.4, v0.5.4 design spec [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) §1.2 / §2).

- **Primitive (§3.1)**: no RPC for agents. The delivered text enters the receiving terminal as keyboard input. How it is delivered is [ADR 0023](0023-messages-arrive-as-keyboard-input.md).
- **Discovery (§5.1)**: mDNS / DNS-SD `_noriba._tcp.local.`. Each joined terminal is registered as one service instance. The OS picks the TCP port (Port 0). The naming is [ADR 0024](0024-mdns-without-probe-per-daemon-host.md).
- **Same path (§5.3)**: there is no local-only route or branch. With no Wi-Fi, "network features are unavailable", and there is no local fallback.
- **Owner (§5.4)**: the GUI process owns mDNS registration and browsing, TCP listening and sending, and input to the PTY. `noriba-cli` owns neither mDNS nor TCP; it makes a request over the IPC of [ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md) and is done.
- **Scope**: only terminals with the same project name and passcode are peers (§3.2 R1 / R2). The protection is [ADR 0022](0022-messaging-security-model.md).

## Alternatives considered

- **An agent-only RPC protocol**: not adopted, because the foundation should work even for shells and scripts with no agent running (discussion memo §3.1).
- **Register one service per PC or per project**: registering per terminal makes a discovered service directly the destination, so no relay or lookup layer is needed (§5.1).
- **A daemon, or the CLI, owns the network**: if the GUI owns it, no daemon is needed and it stays light. Agents inside WSL2 can also use it through the same local IPC (§5.4).
- **A local-only path (including an offline fallback)**: to avoid keeping two copies of the code (§5.3).
- **A fixed port**: with Port 0, no collisions happen (§5.1).
- **Gathering in the cloud**: this goes in a different direction from connecting two local machines P2P (the Warp evaluation in §2).

## Consequences

- **Good**: two machines on the same LAN connect with no server and no IP configuration (the v0.5.4 spike confirmed Windows <-> macOS in both directions). Agents use the same `noriba-cli msg send` without caring whether the peer is local or remote.
- **What changed in the implementation**: TCP listening ended up as one per project `MessagingHost`, not "one per process" as in discussion memo §5.5 (v0.5.4 §2.1, `messaging/host.rs`). For a peer on the same machine, loopback is tried first, but that also goes through the same TCP and handshake (`candidate_addrs`, `docs/history.md` v0.5.4; replaced by directory destinations in #357). The instance name and the TXT content also changed in v0.5.4 §3.1 ([ADR 0024](0024-mdns-without-probe-per-daemon-host.md)).
- **Silence is not kept**: "send no mDNS when zero terminals can receive" (discussion memo §5.5 item 5) was deferred in v0.5.4. Since v0.5.15, hosts for projects with a passcode are created at startup and a browse that never stops keeps running (`docs/history.md` v0.5.15, #74).
- **What was built on the GUI**: the display of terminals on another machine ([ADR 0003](0003-gui-shows-remote-terminals.md)) and replies to them ([ADR 0004](0004-gui-sends-replies-to-remote-terminals.md)) were added as other kinds of connections on the same port. How the protocol grows is [ADR 0025](0025-protocols-grow-additively.md).
- **Join is state owned by the GUI**: #65 (v0.5.35) saves joins as `TerminalSpec.messaging` in `workspace.toml` and re-applies them when the host is created (design spec [`2026-11-04-noriba-issue65-persist-messaging-joins-design.md`](../superpowers/specs/2026-11-04-noriba-issue65-persist-messaging-joins-design.md) D1-D5).
- **P2P discovery keeps stale records**: records of peers that are no longer alive remain. In #40 (v0.12.0), when a role send is not delivered, it waits again for records it has not tried, up to the same discovery deadline (design spec [`2026-12-02-noriba-issue40-role-send-stale-peer-design.md`](../superpowers/specs/2026-12-02-noriba-issue40-role-send-stale-peer-design.md)).
- **Rules**: `.agents/rules/invariants.md` §13 (MessagingHost Lifecycle, UI Thread Non-Blocking, Directory Destination Delivery (formerly "Candidate Address Delivery"), Join Persistence).

## Later changes (added 2026-12-11, Issue #357)

- **A destination in the same noriba no longer takes the same path.** "Local and remote go through the same path" held for the TCP route. A destination in the same noriba, that is, a terminal that joined the host of the sender's own project, is now put straight into that project's incoming queue, with no TCP and no encryption, because a loopback exception to the guess budgets would let other processes on the PC guess without limit ([ADR 0039](0039-authenticated-peer-directory-and-in-process-delivery.md)). Another noriba process on the same PC (another port) is still a normal peer, reached at `127.0.0.1`.
- **The list of other PCs' terminals comes from authenticated mirror connections, not from mDNS TXT records** ([ADR 0039](0039-authenticated-peer-directory-and-in-process-delivery.md)). The TXT record only says where to connect.

## Later changes (added 2026-12-13, Issue #375)

- **Discovery is no longer mDNS only.** A PC written by name in Settings > Network is found through a UDP lookup port, which only says where to connect; the connection, the handshake and the directory are unchanged ([ADR 0040](0040-named-peers-lookup-port-and-tunnel-scope.md)).

## References

- Discussion memo [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) (§2, §3.1, §5.1, §5.3, §5.4)
- Design spec [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) (§1.2, §2, §3.1)
- Spike [`2026-10-11-terminal-messaging-spike-findings.md`](../superpowers/spikes/2026-10-11-terminal-messaging-spike-findings.md)
- Design spec [`2026-11-04-noriba-issue65-persist-messaging-joins-design.md`](../superpowers/specs/2026-11-04-noriba-issue65-persist-messaging-joins-design.md)
- Design spec [`2026-12-02-noriba-issue40-role-send-stale-peer-design.md`](../superpowers/specs/2026-12-02-noriba-issue40-role-send-stale-peer-design.md)
- `docs/history.md` v0.5.4, v0.5.15, v0.12.0
