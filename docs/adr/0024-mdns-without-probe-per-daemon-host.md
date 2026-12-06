# ADR 0024: mDNS registers without probing, under a per-daemon `noriba-<hex8>.local.` (no fork of mdns-sd; the browse thread re-queries every 5 minutes and after a wake)

**Status:** Accepted
**Date:** 2026-11-19
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** —

## Context

Sometimes a terminal that had run `msg join` on another PC did not appear in `msg list` or in the remote terminal view. It happened when the watched noriba had been running for a long time and the Mac was on Wi-Fi, and it was fixed by joining again on the watched side (Issue #237).

On 2026-11-19 it reproduced every time by turning the Mac's Wi-Fi off and on, and we found the cause in the mdns-sd 0.21.5 source ([`2026-11-19-noriba-issue237-mdns-keep-name-design.md`](../superpowers/specs/2026-11-19-noriba-issue237-mdns-keep-name-design.md) §1.2).

- When an interface comes back, mdns-sd probes again for the new records. It does not ignore packets it sent itself (returned by multicast loopback or an access point echo), treats its own previous announcement, which lacks the new address, as a conflict, and renames the host name and instance name (`(2)`, `-6931` ...).
- On the watching side, the SRV under the old name expires after 120 seconds and disappears. The only chance to learn the new name is a browse re-query, and its interval doubles up to a maximum of 3600 seconds. noriba sent a browse only once per daemon.

The rename was the trigger for "disappears", and the re-query interval decided how long it "stays gone".

## Decision

**Terminals register without probing, under an SRV host name `noriba-<8 hex chars>.local.` generated randomly per daemon. mdns-sd is left untouched; the browse thread itself sends the browse again every 5 minutes and when it detects a wake from sleep** (design spec §3.1 option A2, §3.2 option B1, §3.3 option C1, §5).

- **Registration** (§5.1): `ServiceInfo::set_requires_probe(false)`. The SRV host name is `host_label`, decided when `DiscoveryService` is created, and all terminals of the same daemon use the same name. The display TXT `host` stays the OS host name, as before. The instance name contains the terminal UUID, so it does not collide even without probing (§3.1).
- **Re-query** (§5.2): every `REQUERY_EVERY` (5 minutes), or when the wall clock advances by `CLOCK_JUMP` (30 seconds) or more within one loop, the browse thread calls `daemon.browse` again and swaps in the new receiver. It does not call `stop_browse`, and there stays one browse per daemon (keeping the always-browsing premise of [ADR 0003](0003-gui-shows-remote-terminals.md)). The UI thread is not involved.
- The change is confined to `crates/noriba-messaging/src/discovery.rs`, and Windows and macOS use the same code (§5, §5.5).

## Alternatives considered

- **Keep the OS host name and only turn off probing** (§3.1 option A1): the rename stops, but nobody notices a collision with a PC of the same name or with the OS's own Bonjour.
- **Turn off multicast loopback or IPv6** (§3.1 option A3): our own packets still come back through the access point echo, so this does not stop it. Turning off IPv6 also loses IPv6 discovery.
- **Fork mdns-sd** (§3.2 option B2, §2 non-goals): lowering the 3600-second cap and making it ignore its own packets would keep queries minimal, but we would have to keep the fork and keep catching up with upstream.
- **Recreate `ServiceDaemon` periodically** (§3.2 option B3): the cache is lost so everyone briefly disappears, and registration must be redone.
- **Use OS wake notifications** (§3.3 option C2, Windows `PBT_APMRESUMEAUTOMATIC`, macOS `NSWorkspaceDidWakeNotification`): accurate, but adds per-OS code and a path from UI to host to the browse thread. On Windows Modern Standby the notification may not arrive.
- **Manual refresh in the CLI (`msg list --refresh`) or a query when shown** (§2 non-goals): left out, because re-sending every 5 minutes and on wake is enough as a safety net.

## Consequences

- **Good**: names do not change on Wi-Fi reconnect, wake from sleep or address changes, so joined peers are not lost. Even if one is missed, it is found within 5 minutes.
- **More queries**: each re-send restarts the mdns-sd interval from 1 second, giving about 9 queries per 5 minutes. We judged this harmless on a LAN with a few machines (§3.2).
- **A manual clock change also triggers a re-send**: it only adds one query and does no harm (§3.3).
- **Security does not change**: probing was never a defense against a malicious peer, and fake records can be sent as before (#41 / #67). There is one less place where the OS host name goes into the SRV (§4).
- **Points settled during implementation review** (§5.2): the replaced old receiver is drained with `try_recv` every loop until `SearchStarted` arrives on the new receiver, then dropped (so no `ServiceRemoved` is lost and the daemon is not stopped). The thread exits on a failed re-send only for `Error::DaemonShutdown`.
- **Related fix in the same release**: when the same peer was found again at a new endpoint (TXT `host` changed, same instance and port), the end of the old connection removed the live peer. This was fixed (#249, `docs/history.md` v0.7.1).
- Compatible with older noriba: peers only resolve the SRV host name with A / AAAA, and do not depend on the form of the name (§5.1).
- **Rules**: `.agents/rules/invariants.md` §13 Discovery Registration & Browsing.

## References

- Design spec [`2026-11-19-noriba-issue237-mdns-keep-name-design.md`](../superpowers/specs/2026-11-19-noriba-issue237-mdns-keep-name-design.md) (§1.2, §2, §3.1-§3.3, §4, §5)
- Design spec [`2026-10-20-noriba-remote-terminal-view-design.md`](../superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md) (D17: why browse always runs and `stop_browse` is not called)
- [ADR 0003](0003-gui-shows-remote-terminals.md), [ADR 0021](0021-messaging-p2p-inside-gui.md)
- `docs/history.md` v0.7.1 (#237, #249)
