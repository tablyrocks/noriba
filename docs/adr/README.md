# Architecture Decision Records (ADR)

Records of why noriba's structure and conventions are what they are. Each file holds one decision: the context when it was made,
the alternatives that were rejected, and what happened to it later. The detailed design lives in the design specs under
`docs/superpowers/specs/`; an ADR keeps only the links to them and the reasons.

ADRs 0005-0034 were recorded after the fact on 2026-12-06 in Issue #349, from the specs written until then (they carry a `Recorded`
line). The candidates that were not written up, and why, are kept in [`candidates.md`](candidates.md).

## When a decision needs an ADR

Write an ADR for a decision that matches one of the following **and** had a real alternative that was considered and rejected:

- a structure that crosses crate, thread or process boundaries
- adopting or dropping a dependency, an OS API, a bundled component or a toolchain
- a wire protocol, storage format or security model that is hard to change later
- a project-wide rule or process
- reversing or narrowing an earlier decision (an ADR or a spec)

A choice inside one feature, or a decision with no alternative, belongs in the spec alone. When unsure, follow the ADR check of
the `noriba-spec` skill while writing the spec.

## How to write one

- Number: four digits, the next free one. File name: `NNNN-<short-english-kebab-case>.md`.
- Language: **English**, plain and short sentences, about 30-60 lines. Header in this form, then the sections
  Context / Decision / Alternatives considered / Consequences / References:

```
# ADR NNNN: <the decision as one sentence>

**Status:** Accepted
**Date:** YYYY-MM-DD (the day it was decided: the date of the source spec)
**Deciders:** Yoichiro
**Consulted:** <the agents that actually took part>
**Supersedes:** <the earlier decision and the section it reverses or narrows, or —>
```

- For each rejected alternative, give the reason it was rejected and the spec section that says so. If no reason was recorded,
  write that it was not recorded; never fill it in by guessing.
- When a later decision changes an ADR, name the old one in the new ADR's `Supersedes`, set the old ADR's Status to
  `Accepted (partly narrowed by ADR NNNN)` or `Superseded by ADR NNNN`, and add a "Later changes" section at its end.
  Do not rewrite the old body.
- Link specs with relative links (`../superpowers/specs/<file>`).

## Index

| ADR | Decision | Date | Status |
|---|---|---|---|
| [0001](0001-ui-framework-not-adopted.md) | Adopt no UI framework; build on a single Direct2D render path and our own widget layer | 2026-09-11 | Accepted (partly narrowed by [ADR 0009](0009-macos-native-objc2-metal-coretext.md) / 0010 / 0011 / 0016 / 0018; see "Later changes" below) |
| [0002](0002-msrv-pin-removed-toolchain-file-adopted.md) | Drop the MSRV declaration and pin the toolchain with `rust-toolchain.toml` instead | 2026-09-11 | Accepted (later changes noted below, 2026-12-06) |
| [0003](0003-gui-shows-remote-terminals.md) | The GUI shows terminals on other machines (widening messaging's "the GUI only shows read-only status") | 2026-10-20 | Accepted (later changes noted below, 2026-12-06 / 2026-12-15 / 2027-01-01 / 2027-01-02) |
| [0004](0004-gui-sends-replies-to-remote-terminals.md) | The GUI sends replies to terminals on other machines (widening v0.5.15's "read-only", but from the GUI only) | 2026-10-22 | Accepted (later changes noted below, 2026-12-06 / 2026-12-29 / 2027-01-02) |
| [0005](0005-single-process-no-session-daemon.md) | One process: terminals live and die with the GUI, and there is no session daemon (noribasvc) | 2026-09-05 | Accepted |
| [0006](0006-own-vt-engine-single-buffer-cluster-width.md) | Keep our own VT engine (one `VecDeque<Row>` + a live viewport, widths from our own grapheme cluster width) | 2026-09-30 | Accepted |
| [0007](0007-render-on-demand-on-ui-thread.md) | Draw on the UI thread, only when something asks for it (no render thread) | 2026-09-11 | Accepted |
| [0008](0008-per-kind-toml-additive-schema-background-save.md) | Save one TOML file per kind, each with its own schema_version, grow it only by adding fields, and write it atomically on a background thread | 2026-09-15 | Accepted |
| [0009](0009-macos-native-objc2-metal-coretext.md) | On macOS, use AppKit directly through objc2 and draw with Metal + CoreText (no winit / wgpu; Apple Silicon + macOS 14 or later) | 2026-09-25 | Accepted |
| [0010](0010-shared-os-neutral-core-thin-platform-layer.md) | Split the code into a shared OS-neutral core and a thin OS layer (`Canvas` trait, shared `App` + `InputRouter`) | 2026-09-26 (rendering, mac.1b; sharing of `App` and input came with mac.3 Rev.2 on 2026-09-28) | Accepted |
| [0011](0011-modals-are-separate-os-windows.md) | Modals are separate OS windows (an owned window on Windows, a sheet on macOS), created later, outside the `&mut App` borrow | 2026-10-02 | Accepted |
| [0012](0012-bundle-modern-conpty-host.md) | Bundle the modern ConPTY host (conpty.dll + OpenConsole.exe) and load it by full path | 2026-10-26 | Accepted |
| [0013](0013-shell-integration-via-startup-files.md) | Load bash / zsh shell integration from startup files written to disk, not by typing into the PTY | 2026-09-23 | Accepted |
| [0014](0014-local-in-process-crash-diagnostics.md) | Crash diagnostics are local and in-process (JSON report + OS standard dump, opt-in snapshots, nothing sent) | 2026-09-24 | Accepted (narrowed by [ADR 0050](0050-panic-hook-records-only-static-messages.md); see "Later changes") |
| [0015](0015-macos-distribution-adhoc-signed-bundle.md) | macOS is distributed as a `.app` built by `cargo xtask bundle` (ad-hoc signed with Hardened Runtime by default, no Sandbox, no entitlements; Developer ID and notarization deferred to v1.0) | 2026-10-06 | Accepted (v1.0.0 no longer includes Developer ID and notarization; see "Later changes") |
| [0016](0016-viewer-shares-one-os-webview.md) | The file viewer shows content in one shared OS WebView, built by the pure-Rust `noriba-viewer` and bundled JS (no network, strict CSP, no raw HTML) | 2026-10-04 | Accepted |
| [0017](0017-noriba-cli-drives-gui-over-local-ipc.md) | A separate console binary, `noriba-cli`, drives the GUI over per-instance, same-user-only local IPC (newline-delimited JSON v1, one round trip per connection) | 2026-10-06 | Accepted (partly narrowed by [ADR 0044](0044-windows-msix-distribution.md); see "Later changes") |
| [0018](0018-in-app-browser-separate-subsystem.md) | The in-app browser is a subsystem separate from the document viewer (trust boundary = code boundary) | 2026-11-13 | Accepted |
| [0019](0019-links-deny-by-default.md) | Links are denied by default (anything leaving noriba is confirmed, other files only from an allowlist, nothing is executed, clicks are not passed to the app, no links on remote terminals) | 2026-10-23 | Accepted (partly narrowed by the #169 design) |
| [0020](0020-os-notifications-no-in-app-toasts.md) | Notices outside the window are OS-native notifications (terminal notices decided by one OS-independent planner; since #357 two project-scoped passcode notices are posted by the UI thread outside it); in-app toasts are removed and notices inside the window go in the header | 2026-10-09 (toasts removed on 2026-11-12) | Accepted (partly narrowed by [ADR 0044](0044-windows-msix-distribution.md); see "Later changes") |
| [0021](0021-messaging-p2p-inside-gui.md) | Messaging runs P2P (mDNS / DNS-SD + TCP) inside each GUI process, `noriba-cli` is a thin IPC client, and local and remote go through the same path | 2026-10-11 | Accepted (partly narrowed by [ADR 0039](0039-authenticated-peer-directory-and-in-process-delivery.md) and [ADR 0040](0040-named-peers-lookup-port-and-tunnel-scope.md); see "Later changes") |
| [0022](0022-messaging-security-model.md) | Messaging is protected by a master key derived from the passcode with Argon2id (mutual HMAC challenge, HKDF session key, ChaCha20-Poly1305, no passcode given to the CLI) | 2026-10-11 | Accepted (partly narrowed by [ADR 0026](0026-passcode-in-os-credential-store.md), [ADR 0038](0038-cpace-handshake-tickets-and-guess-budgets.md) and [ADR 0039](0039-authenticated-peer-directory-and-in-process-delivery.md)) |
| [0023](0023-messages-arrive-as-keyboard-input.md) | Messages arrive as keyboard input (one bracketed paste); only the receiver decides Enter and the sender header, and delivery is owned by the receiver's per-terminal queue | 2026-10-11 | Accepted |
| [0024](0024-mdns-without-probe-per-daemon-host.md) | mDNS registers without probing, under a per-daemon `noriba-<hex8>.local.` (no fork of mdns-sd; the browse thread re-queries every 5 minutes and after a wake) | 2026-11-19 | Accepted |
| [0025](0025-protocols-grow-additively.md) | Protocols grow only by adding (IPC adds `#[serde(default)]` fields; the mirror adds variants at the end and picks what to send by the peer's `app_version`; versions are not bumped, and required fields are not made `Option`) | 2026-10-27 | Accepted (one exception, `Hello.listen_port`, in [ADR 0038](0038-cpace-handshake-tickets-and-guess-budgets.md)) |
| [0026](0026-passcode-in-os-credential-store.md) | Project passcodes are kept in the OS credential store, with a dedicated worker calling the OS APIs directly (no plain-text fallback, no boot cleanup) | 2026-12-04 | Accepted |
| [0027](0027-osc7501-single-source-of-agent-status.md) | In a session that has sent OSC 7501 (Program Status Protocol) once, agent status is decided by it alone (no more guessing from the title / bell) | 2026-10-24 | Accepted (later changes noted below, 2026-12-30) |
| [0028](0028-agent-profiles-added-then-withdrawn.md) | Agent profiles were added (v0.5.22) and removed (v0.5.24): the working directory is decided per launch and is not kept in a profile | 2026-10-27 (the #119 decision to add them was 2026-10-26) | Accepted (partly narrowed by [ADR 0036](0036-shell-availability-probe-and-failure-notice.md)) |
| [0029](0029-source-files-about-1000-lines.md) | Keep source files to about 1,000 lines (the v0.4.5 hard limit was relaxed into a guideline tracked in #77) | 2026-09-21 | Accepted (the v0.4.5 rule "under 1,000 lines without exception" has been run as a guideline since 2026-09-30) |
| [0030](0030-manifest-driven-local-qa-dual-gate.md) | QA is driven by manifests, and `cargo xtask qa` runs locally on both OSes (the OS layer is tested in-process by sending synthetic events to the real OS, and releases pass the Dual-Gate) | 2026-09-30 | Accepted (manual QA was removed from the gates on 2026-10-05) |
| [0031](0031-github-issues-tracking-roadmap-frozen.md) | Planned work is tracked in GitHub Issues and the project board, the roadmap is frozen, and the long-term vision lives in `docs/vision.md` | 2026-10-18 | Accepted |
| [0032](0032-agent-neutral-rules-and-skills.md) | Rules and skills live in agent-neutral places (rules are authoritative in `.agents/rules/`, development skills in `.agents/skills/`; `CLAUDE.md` / `AGENTS.md` are entry points, and `.claude/skills/` / `.codex/skills/` are only links) | 2026-10-26 | Accepted |
| [0033](0033-sdd-on-visible-noriba-tabs.md) | SDD runs in visible noriba tabs over the messaging bus (the controller owns and closes the tabs, the model is specified every time, and merging is left to a person) | 2026-11-09 | Accepted (partly narrowed by [ADR 0042](0042-sdd-helpers-live-in-noriba-cli-and-wait-wakes-the-controller.md)) |
| [0034](0034-bugfix-autopilot-narrow-exception.md) | The unattended bug-fix autopilot is the one narrow exception to the human approval gates (including verification by a peer on the other OS and launch from three CLIs) | 2026-12-01 | Accepted (widened by #304 and #309, described in the body) |
| [0035](0035-masked-field-turns-the-ime-off.md) | A masked field (the project modal's passcode field) turns the OS IME off while it has the focus, as a Win32 `ES_PASSWORD` edit or an `NSSecureTextField` does | 2026-12-07 | Accepted |
| [0036](0036-shell-availability-probe-and-failure-notice.md) | Windows probes which shells exist off the UI thread (files and registry only), the picker greys out missing ones, and every failed terminal start is shown in a Notice | 2026-12-08 | Accepted |
| [0037](0037-noriba-cli-ships-an-sdd-rehearsal.md) | `noriba-cli` ships a self-contained SDD rehearsal (`demo sdd`): a controller in its own tab and scripted fake agents, joined only by the run directory and messaging (no new IPC op) | 2026-12-11 | Accepted |
| [0038](0038-cpace-handshake-tickets-and-guess-budgets.md) | Messaging authenticates with our own CPace plus key confirmation, tickets take known peers out of the guess budget, and the passcode has a policy (no per-device pairing; the relay waits) | 2026-12-09 | Accepted (partly narrowed by [ADR 0040](0040-named-peers-lookup-port-and-tunnel-scope.md)) |
| [0039](0039-authenticated-peer-directory-and-in-process-delivery.md) | The list of other PCs' terminals comes from authenticated mirror connections (mDNS only finds where to connect), and a destination in the same noriba is delivered in-process | 2026-12-09 | Accepted (see "Later changes": [ADR 0040](0040-named-peers-lookup-port-and-tunnel-scope.md)) |
| [0040](0040-named-peers-lookup-port-and-tunnel-scope.md) | A PC mDNS cannot find is found by a name in Settings and one UDP lookup port per PC, and only the IPs of those names get a tunnel-only exception to the subnet rule | 2026-12-13 | Accepted |
| [0041](0041-terminal-peek-reads-local-screens-over-ipc.md) | `noriba-cli terminal peek` reads a local terminal's live screen as plain text over the local IPC, only inside the caller's project, and refuses a `--no-screen` terminal | 2026-12-15 | Accepted |
| [0042](0042-sdd-helpers-live-in-noriba-cli-and-wait-wakes-the-controller.md) | The SDD helpers are `noriba-cli sdd` commands (Rust, no shell scripts), a stall is judged from the handoff file and the tab's screen, and under `wake: wait` only `sdd wait` wakes the controller | 2026-12-15 | Accepted |
| [0043](0043-dcomp-independent-of-d3d-backend-recovers-device-loss.md) | The DirectComposition device is independent of the D3D device, and D2dBackend recovers from GPU device loss itself (WebView tree kept, WARP fallback) | 2026-12-17 | Accepted |
| [0044](0044-windows-msix-distribution.md) | Windows is distributed as a full-trust MSIX built by `cargo xtask bundle` (write virtualization disabled, package firewall rules for all profiles, package-identity keys, self-signed by default; Store submission deferred) | 2026-12-18 | Accepted |
| [0045](0045-apache-2-0-alone-copyright-tably.md) | noriba is licensed under Apache-2.0 alone (not `MIT OR Apache-2.0`, not GPL-3.0), with Tably Inc. as the copyright holder and contributions under the same license | 2026-12-18 | Accepted |
| [0046](0046-noriba-dirs-resolves-per-user-folders.md) | A new crate, `noriba-dirs`, resolves the per-user folders from the OS, and the `dirs` crate is not used | 2026-12-22 | Accepted |
| [0047](0047-license-allow-list-and-third-party-notices.md) | Dependency licenses are checked against an allow list with no exceptions (cargo-deny), and third-party notices made with cargo-about and a hand-written asset list ship with the binaries | 2026-12-22 | Accepted |
| [0048](0048-vulnerability-reports-through-github-only.md) | Vulnerabilities are reported only through GitHub private vulnerability reporting (no e-mail address, a 7-day target and no promised deadline), and only the latest release is fixed | 2026-12-22 | Accepted |
| [0049](0049-secret-scan-gate-and-allow-list.md) | Every release QA scans the history for secrets with gitleaks (the `secrets` gate), with an exact-match allow list in `.gitleaks.toml` and a canary check; pushes are left to GitHub Secret Protection | 2026-12-23 | Accepted |
| [0050](0050-panic-hook-records-only-static-messages.md) | The panic hook records a panic message only when it is a compile-time text; a message built at run time is withheld from the log, the crash report and the fatal-error dialog | 2026-12-23 | Accepted |
| [0051](0051-deliveries-wait-for-unfinished-input.md) | A delivery waits while a program that sends OSC 7501 may have unfinished input (cleared only by a confirmed submit, ended also 3 minutes after the input stops, by `Deliver` or by a pile-up limit; a mitigation, not a guarantee) | 2026-12-30 | Accepted |
| [0052](0052-mirror-sidebar-lists-view-only.md) | A terminal's sidebar list is mirrored view-only: only its title and shown row text, only while the terminal shares its screen, only to 1.2.0+ subscribers that want the terminal | 2027-01-01 | Accepted |
| [0053](0053-last-operating-pc-sizes-a-terminal.md) | The last PC that operated a remote terminal decides its size, within the host layout | 2027-01-02 | Accepted |
