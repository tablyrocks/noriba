# ADR 0005: One process: terminals live and die with the GUI, and there is no session daemon (noribasvc)

**Status:** Accepted
**Date:** 2026-09-05
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** the two-process GUI + `noribasvc` setup in §1 / §5.1-§5.5 / §6.1-§6.3 / §9.3 of the first design spec [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) (moved to §3.3 "not in v0.1" of the same spec by the 2026-09-06 revision)

## Context

The first design spec was written with the GUI (`noriba.exe`) separate from a daemon that holds the sessions (`noribasvc.exe`). The daemon holds the PTY, VT parsing and the workspace, and the GUI is a view that connects over a Named Pipe (§5.1 / §5.4). IPC is MessagePack, and output is pushed as grid diffs (§5.5 / §6.2 / §6.3). Even the reconnect and re-spawn flows on disconnect were decided (§9.3).

In the 2026-09-04 brainstorming, Yoichiro decided "it is fine to end all sessions when the GUI closes". We do not aim for session independence as strong as tmux, and we give up resilience to GUI crashes (§4). The daemon's lifetime was also tied to the GUI: after the last GUI disconnects, it ends itself after a 3-second grace period (§5.2). The daemon was still kept for multiple windows, cooperation with other machines, and testability (this reason exists only in the session logs).

On 2026-09-06, when the v0.1 goal was narrowed to "make a single session as good as other modern terminals", the daemon split was taken out of v0.1 and became "re-evaluate the need before v1.0" (§3.3, the table in §11). Nothing beyond this rescoping is written as the reason for taking it out. The UI reset ([`2026-09-11-noriba-ui-reset-design.md`](../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) §9) wrote "with the design after this reset, the need becomes even thinner", but did not write why it becomes thinner.

## Decision

**noriba runs as one process. The PTY, VT parsing, screen buffer, drawing and state are all inside `noriba`, and the shells run as children of `noriba`. There is no daemon that holds sessions.**

- When the GUI closes or crashes, all terminals end. Resilience to GUI crashes is given up (§4, the "lifecycle that follows the GUI" in §9.3).
- "Restore" after a restart means starting shells fresh from the `TerminalSpec` (shell, name, cwd and so on) in `workspace.toml` ([P4 persist](../superpowers/specs/2026-09-15-noriba-ui-reset-p4-persist-design.md) §2.1). Scrollback and running processes do not come back (design spec §6.4).
- One process has one main window. A second launch brings the already running window to the front and exits ([v0.4.21](../superpowers/specs/2026-10-05-noriba-v0.4.21-single-instance-design.md) §1 / §1.2).

None of the following, added later, is a resident process that holds sessions.

- **`noriba-cli`**: a separate console binary. It is a client that sends one round-trip request per connection to the local IPC the GUI opens (Named Pipe / unix socket, current user only), and it holds no terminals. If the GUI is not running, it can do nothing.
- **Terminal messaging**: the `MessagingHost` worker and mDNS (`mdns-sd`'s `ServiceDaemon`) are threads inside the GUI process; even though the name contains "daemon", it is not a session daemon. A peer on another machine is the noriba on that machine, and the remote view of [ADR 0003](0003-gui-shows-remote-terminals.md) also works only while the peer's noriba is running.
- **`noriba-passcode-store`**: a worker thread inside the GUI that calls the OS credential store (#332).
- **The bundled `OpenConsole.exe`** (#124): the console host that ConPTY starts for each terminal. It ends together with the pseudo console when noriba closes it, and it does not keep a session alive longer than noriba.

## Alternatives considered

- **tmux-style independent sessions** (shells stay when the GUI closes or crashes, and you attach later): rejected by Yoichiro's judgment "it is fine to end all sessions when the GUI closes". It is a conscious compromise that puts simple implementation and an easy-to-understand experience first (design spec §4). Along with this, detach / attach was also taken out of the MVP.
- **`noribasvc` + Named Pipe + grid diff** (design spec §5.1-§5.5 / §6.3 / §9.3): with its lifetime tied to the GUI, it aimed at connections from multiple GUIs, central VT parsing, and future attach over the network. It had a detailed design, but on 2026-09-06 it was taken out of v0.1 and sent to re-evaluation before v1.0, and it has not been built since. The reason is recorded only to the extent written in Context above.
- **Hybrid** (one process normally, split off to a backend only with `--detach`): it came up as a third option in the 2026-09-04 brainstorming, but was not chosen. The reason it was not chosen was not recorded (session logs only).

## Consequences

- **Good**: no IPC layer, no protocol versioning, and no reconnect and re-spawn handling are needed. Key input is written directly to the PTY from the same process, with no IPC in between.
- **What we lose**: a GUI crash or forced exit loses all shells and running commands. Countermeasures go in the direction of "losing less": the 500 ms debounced save of `workspace.toml` ([ADR 0008](0008-per-kind-toml-additive-schema-background-save.md)), and local crash diagnostics ([ADR 0014](0014-local-in-process-crash-diagnostics.md)).
- Design spec §5.4's "the source of truth is `noribasvc`; the GUI is a stateless view" is not adopted; state lives in the GUI's `AppState` (UI reset §5.1). The `noriba-daemon` / `noriba-ipc` / `noriba-core` crates in §5.3 were never created, and the current layout is 9 crates (`.agents/rules/architecture.md`). `noriba-cli` became the second binary of `noriba-gui`.
- The 3 reasons for keeping the daemon took other forms. Cooperation with other machines was achieved with P2P between GUIs (v0.5.4 messaging, the mirror connection of [ADR 0003](0003-gui-shows-remote-terminals.md) / 0004). Multiple windows remain out of scope (v0.4.21 §1.2). Tests are written by calling `AppState` directly.
- The re-evaluation items still remain: v1.0.0 "re-evaluate a resident service (`noribasvc` / LaunchAgent)" in [`docs/vision.md`](../vision.md), v1.0.0 in roadmap v2 §4, and §6 of the macOS support design (LaunchAgent is out of scope for the first release). Building a resident session process is handled as a decision that reverses this ADR.

## References

- [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) §1 / §3.3 / §4 / §5.1-§5.5 / §6.1-§6.4 / §9.3 / §11
- [`2026-09-11-noriba-ui-reset-design.md`](../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) §5.1 / §9
- [`2026-09-15-noriba-ui-reset-p4-persist-design.md`](../superpowers/specs/2026-09-15-noriba-ui-reset-p4-persist-design.md) §2.1
- [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) §4 (v1.0.0)
- [`2026-09-23-noriba-macos-support-design.md`](../superpowers/specs/2026-09-23-noriba-macos-support-design.md) §6
- [`2026-10-05-noriba-v0.4.21-single-instance-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.21-single-instance-design.md) §1 / §1.2
- [`docs/vision.md`](../vision.md) v1.0.0
