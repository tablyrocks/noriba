# ADR 0025: Protocols grow only by adding (IPC adds `#[serde(default)]` fields; the mirror adds variants at the end and picks what to send by the peer's `app_version`; versions are not bumped, and required fields are not made `Option`)

**Status:** Accepted (one exception, the mirror `Hello` field `listen_port`, in [ADR 0037](0037-cpace-handshake-tickets-and-guess-budgets.md))
**Date:** 2026-10-27
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code, Antigravity (#177 design spec)
**Supersedes:** —

## Context

noriba has three protocols that talk to peers of different versions.

- The local IPC between `noriba-cli` and the GUI (newline-delimited JSON, `PROTOCOL_VERSION = 1`, [ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md)). The GUI rejects an unknown `v`.
- The one-round-trip `MessagePayload` of `msg send` (serde, `WIRE_VERSION = 1`).
- The mirror connection of the remote terminal view (postcard, `MIRROR_VERSION = 1`, [ADR 0003](0003-gui-shows-remote-terminals.md)).

Two machines, Windows and macOS, are used at the same time, so having only one of them on a newer noriba happens every day. Each time a new option or state is added, we needed a way of adding that does not break the connection with older peers.

The first example was `sender_role` in v0.5.7 (`#[serde(default)]`, `WIRE_VERSION` kept at 1, [`2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](../superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md) §1.1, §3); for the mirror, the first was `Input` in v0.5.17 ([ADR 0004](0004-gui-sends-replies-to-remote-terminals.md)). In #129 (2026-10-27), when carrying wait kinds, this approach was written down as a decision ([`2026-10-27-noriba-issue129-remote-wait-kind-design.md`](../superpowers/specs/2026-10-27-noriba-issue129-remote-wait-kind-design.md) D1 / D2).

## Decision

**Protocols grow only by adding. An older peer is never made to read something it does not know.**

- **JSON (IPC and `MessagePayload`)**: new fields are added with `#[serde(default)]`. serde ignores unknown fields, so an old receiver can read a new request and a new receiver can read an old request with defaults (v0.5.7 §1.1). A new flag is written only when true, so a default request stays byte-for-byte the same as before (#318, `skip_serializing_if` in [`2026-12-03-noriba-issue318-display-only-list-design.md`](../superpowers/specs/2026-12-03-noriba-issue318-display-only-list-design.md) §5).
- **Mirror (postcard)**: existing variants and types are not changed; new `MirrorFrame` variants (`Input`, `TerminalsV2`, `Seen`) and new `InputKey` values are added at the end. New things are sent only when the peer's `Hello.app_version` passes a gate (`supports_input` >= 0.5.17, `supports_wait_kind` >= 0.5.25, `supports_seen` >= 0.5.31, `supports_scroll_input` >= 0.5.35); other peers get the frames they got before (#129 D1 / D2, #155 [`2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md`](../superpowers/specs/2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md) §4.2, [`2026-11-05-noriba-remote-scrollback-design.md`](../superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md) §3.1). The bytes of old variants are pinned by tests.
- **Versions are not bumped**: `PROTOCOL_VERSION`, `WIRE_VERSION` and `MIRROR_VERSION` stay at 1, and `Hello` does not change. The gate uses the app version, so a branch that adds a gate bumps the workspace version in its first commit (#129 D3, v0.5.17 D16).
- **Required fields are not made `Option`**: a new meaning is expressed by a new field (#318 §3 option A).

## Alternatives considered

- **Adding fields to an existing variant**: postcard is not self-describing, so older versions would decode it wrongly (#129 §3, D1). For the same reason, no capability field is added to `Hello` either (v0.5.17 design spec [`2026-10-22-noriba-v0.5.17-remote-input-design.md`](../superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md) §2.1).
- **Sending new frames to everyone**: an old viewer / publisher drops the connection on a frame it cannot decode, which also stops screen sharing (#129 D2, #155 §4.2, v0.5.17 §2.1).
- **Bumping `MIRROR_VERSION`**: both sides compare `v == MIRROR_VERSION` strictly, so a bump would also cut screen sharing with older versions (v0.5.17 §2.1). #318 listed not bumping `PROTOCOL_VERSION` as a non-goal, but gave no reason (§2).
- **Making a required field `Option`** (#318 §3 option B, `insert` of a row): an old noriba cannot parse a row without `insert`, and the whole request fails. The impact on `check_row` and existing tests is also wide.

## Consequences

- **Good**: updating only one machine does not break messaging or screen sharing. With an older peer, the new feature just does not appear (for example, using `list set --display-only` with an old noriba shows the insert button, #318 §5).
- **Gate functions multiply**: the comparison is unified in a single `version_at_least` (#129 §4.1 left it to the builder, and the implementation unified it). It compares only numbers, ignores pre-release, and treats an unreadable version as "not supported" (v0.5.17 §2.1).
- **Exception: `WireStatus` values**: in #144 (2026-10-28, [`2026-10-28-noriba-issue144-tray-status-design.md`](../superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md) D10), Yoichiro decided: "Do not care about compatibility with older noriba (we are dogfooding). `WireStatus` may be changed freely." `AgentWorking` (#144) and `AgentIdle` (#177, [`2026-11-06-noriba-issue177-agent-standby-motion-design.md`](../superpowers/specs/2026-11-06-noriba-issue177-agent-standby-motion-design.md) D7) were added at the end, but there is no selection by `app_version`, and the current code (`app/mirror_publish.rs`) sends them to everyone.
- The same additive idea also applies to the TOML settings files ([ADR 0008](0008-per-kind-toml-additive-schema-background-save.md)).
- **Rules**: `.agents/rules/invariants.md` §13 Sender Header Formatting, Remote Input, Wait Kinds on the Wire, Seen, Remote Scrollback.

## Later changes (added 2026-12-11, Issue #357)

- **One exception to "grow only by adding".** The mirror `Hello` gained `listen_port` as its last field. `MirrorFrame` is postcard, a format decided by field order, so a field added to an existing variant cannot be made optional with `#[serde(default)]`, and an older reader would fail on the longer `Hello`. The handshake magic changed to `NRB2` in the same release, so an older version never reaches the new `Hello`: the two versions do not talk to each other at all ([ADR 0037](0037-cpace-handshake-tickets-and-guess-budgets.md)). The IPC side still grows only by additive fields (`IpcResponse.targets`, for example).

## References

- Design spec [`2026-10-27-noriba-issue129-remote-wait-kind-design.md`](../superpowers/specs/2026-10-27-noriba-issue129-remote-wait-kind-design.md) (§3, §4.1, D1-D3)
- Design spec [`2026-10-22-noriba-v0.5.17-remote-input-design.md`](../superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md) (§2.1, D10, D16)
- Design spec [`2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md`](../superpowers/specs/2026-10-30-noriba-issue154-155-remote-fresh-and-seen-design.md) (§4.2)
- Design spec [`2026-11-05-noriba-remote-scrollback-design.md`](../superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md) (§3.1)
- Design spec [`2026-11-06-noriba-issue177-agent-standby-motion-design.md`](../superpowers/specs/2026-11-06-noriba-issue177-agent-standby-motion-design.md) (D7)
- Design spec [`2026-12-03-noriba-issue318-display-only-list-design.md`](../superpowers/specs/2026-12-03-noriba-issue318-display-only-list-design.md) (§2, §3, §5)
- Design spec [`2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](../superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md) (§1.1, §3)
- Design spec [`2026-10-28-noriba-issue144-tray-status-design.md`](../superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md) (D10)
- [ADR 0003](0003-gui-shows-remote-terminals.md), [ADR 0004](0004-gui-sends-replies-to-remote-terminals.md), [ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md)
