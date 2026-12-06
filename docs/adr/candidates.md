# ADR candidate list (Issue #349)

> **What this file is (2026-12-06)**: the list of candidates used when ADRs 0005-0034 were written in Issue #349. The list of written ADRs is in [`README.md`](README.md). This file is kept as the record of **candidates that did not become ADRs, and why**. New candidates are not added here; they are judged in the "is an ADR needed" part of the design spec.

The result of splitting the 144 files in `docs/superpowers/specs/` (and the 1 file in `docs/superpowers/decisions/`) among 8 groups, reading them, and picking out decisions that qualify as ADRs under the Issue #349 criteria.

- **Verdict**: keep = write it / skip = do not write it / fold = absorb into another row
- **Criteria**: it matches one of the 5 below, **and there is an alternative that was actually considered and rejected**: structure that crosses crates / threads / processes; adopting or not adopting a dependency, OS API, bundled component or toolchain; a wire protocol, storage format or security model that is hard to change later; project-wide rules or processes; anything that reverses / narrows an earlier decision
- **Numbers**: provisional numbers. Written per area in batches A-D, and each batch is reviewed before moving to the next (review gate 2)
- **"Narrows"**: a later decision changed part of an existing ADR / spec. The new ADR says `Supersedes (in part)`, and an `Amended by` note is added to the old ADR

## Re-checking existing ADRs

| ADR | Verdict | Note to add |
|---|---|---|
| 0001 UI framework not adopted | Stays Accepted + note | No framework, custom widgets and taffy still hold. Three parts no longer hold: "single Direct2D" was narrowed by Metal / CoreText on macOS and the `Canvas` trait (-> 0009 / 0010). "Modals are not separate HWNDs" (spec v2 §3-6) was reversed in v0.4.19 (-> 0011). "WebView2 rejected" was reversed by the viewer and the in-app browser (-> 0016 / 0018) |
| 0002 MSRV removed + toolchain pinned | Stays Accepted + note | 1.98.1, no `rust-version`, edition 2024 and `windows =0.62.2` still hold. There are 4 gaps: (1) `aarch64-apple-darwin` was added, and both OSes are now type-checked on either host (mac.1a D2 / D3, mac.3 D18, `check-mac` / `check-win`). (2) The CI it describes was never built (no `.github/`; local xtask QA instead). (3) The 6-weekly bump has not been done even once. (4) The `unicode-segmentation =1.11.0` pin remains |
| 0003 GUI shows terminals on other machines | Stays Accepted + note | (1) Since #174 (v0.5.35), PgUp / PgDn / Shift+PgUp / wheel in the main area reach the remote. (2) Spec D10 was reversed by `Seen` in #155. (3) In #65, joins (including `share_screen`) are saved, and sharing resumes automatically after a restart |
| 0004 GUI replies to remote terminals | Stays Accepted + note | (1) In #174, `InputKey` grew to 12, and input is also sent from outside the reply panel (the main area). (2) In #288 / #310, replies also go through the delivery queue, and `Delivered` now means "queued" |

**Found along the way**: in `invariants.md` §13, "RemoteHub & Input Isolation" (input goes nowhere unless the reply field has focus) and "Remote Scrollback" (scroll keys in the main area are sent) contradict each other. When the notes are added to ADR 0003 / 0004, fix the rule text too.

## New ADR candidates

### Batch A: foundation and OS layer

| # | Provisional title | Source spec | Rejected alternatives (gist) | Verdict |
|---|---|---|---|---|
| 0005 | One process: terminals live and die with the GUI, and no session daemon (noribasvc) is built | 2026-09-05 design §3.3 / §4 / §5, ui-reset §9 | tmux-style independent sessions, a Named Pipe + grid-diff daemon (designed in detail, then deferred and never built) | keep |
| 0006 | Own VT engine: one `VecDeque<Row>` + live viewport, width from our own grapheme cluster width | v0.4.14 §1.2, feature4 §4 / §11.5, #4 §3 | replace with `alacritty_terminal`, replace with `vte`, split live ring and scrollback (a design dropped in v0.2), follow the shell's wcwidth | keep |
| 0007 | Draw on the UI thread only on demand: WM_PAINT / wake, no render thread, time-driven things on `FrameDeadlines` + the ambient grid | ui-arch §3-2 / §6, render-perf §2.2, v0.4.7 §4 / §9, #140 D8, #148 | WaitMessage loop, SetTimer, an AtlasEngine-style render thread, a 16 ms tick thread, partial Present with FLIP_SEQUENTIAL (added once and reverted) | keep (approved 2026-12-06, was borderline) |
| 0008 | Storage is one TOML per kind + its own `schema_version`, grown only by adding, written atomically on a background thread | P4 persist §2.3 / §2.6-2.8, v0.3.4 §1.2 | a file per workspace + 30-second autosave, saving on the UI thread, overwriting a broken file | keep (approved 2026-12-06, was borderline) |
| 0009 | macOS base: objc2 directly, drawing with Metal + CoreText, no winit / wgpu, Apple Silicon + macOS 14 or later | macos-support §1.2 / §2 / §6, mac.0 §2 A3, mac.1b D14, `decisions/2026-09-25-macos-poc-gate-decision.md` | winit, wgpu / Skia / metal-rs, MTKView, servo `core-text`, Intel / Universal, CVDisplayLink | keep (narrows 0001 in part) |
| 0010 | A shared OS-neutral core + a thin OS layer: the `Canvas` trait and `PlatformBackend`, a shared `App` + `InputRouter` (VK + MOD_* as the common vocabulary) | mac.1b D3 / D15, mac.3 D1 / D3 / D7 / D13, mac.4 Q10, v0.4.5 §3 | display list, `Canvas<B>` / `App<B>` generics, reimplementing input per OS (actually failed in mac.3 v1), a new `noriba-input::Key`, NSMenu as the only entry point | keep |
| 0011 | Modals are separate OS windows (owned windows on Windows, sheets on macOS), created lazily outside `&mut App` | v0.4.19, v0.4.20 | modals drawn inside the window (airspace with the WebView), nested modal loops / `runModalForWindow:`, NSPanel, creating them synchronously inside the handler | keep (reverses §3-6 of 0001) |
| 0012 | Bundle the new ConPTY host (conpty.dll + OpenConsole.exe) and load it by full path | #124 | keep the inbox conhost (drops OSC replies), fetch at build time / run time, a config key, a patch to portable-pty | keep |
| 0013 | Shell integration is loaded from startup files written to disk, not typed into the PTY | v0.4.6 wsl-rcfile §1.2, mac.5a §1 | typing it with `ShellInit::SendBytes` (pollutes history), typing + deleting history, keeping both methods behind a toggle | keep |
| 0014 | Crash diagnostics are local and in-process: a JSON report + the OS-standard dump, snapshots opt-in, nothing sent | v0.4.8 §1.2 / §1.3, mac.5a §3 | an out-of-process helper (Crashpad-style, still a candidate in Backlog #22), zip / base64, snapshots on by default, sending to an external service | keep |
| 0015 | macOS distribution: `cargo xtask bundle`, ad-hoc signing by default, no Sandbox, no entitlements, notarization deferred to v1.0 | macos-support §3.3, mac.6 §1.4 | App Sandbox / App Store (incompatible with PTY), Developer ID + notarization right away, 6-key entitlements, cargo-bundle | keep (approved 2026-12-06, was borderline) |

### Batch B: viewer, CLI, links, notifications

| # | Provisional title | Source spec | Rejected alternatives (gist) | Verdict |
|---|---|---|---|---|
| 0016 | The viewer shares one OS WebView (WebView2 visual hosting / WKWebView), with content built by the pure-Rust `noriba-viewer` and bundled JS (pdf.js / highlight.js / mermaid) | v0.5.0 viewer D2 / D5 / D7, viewer discussion §2.2, v0.5.8 D3 / D6, v0.5.13 D6 | own Canvas + PDFium (roadmap-v2 §5.5 (1): decided once and reversed), windowed hosting, wry, CEF OSR, a WebView per terminal, a PDF-only page | keep (reverses roadmap §5.5 (1), narrows Alt 6 of 0001) |
| 0017 | A separate console binary `noriba-cli` drives the GUI over per-instance, same-user-only local IPC (newline-delimited JSON v1, one round trip) | v0.5.0 viewer D3 / D12-D14 / §6, v0.4.21, #221, #178 | a subcommand of the GUI exe (GUI subsystem, so it cannot wait), a fixed global endpoint, WSL shell functions, a global lock, clap, terminal open over the messaging bus | keep (also absorbs instance key = hash of the exe path, the hand-written parser, and local-only terminal open / close) |
| 0018 | The in-app browser is a subsystem separate from the document viewer (trust boundary = code boundary) | #169 §3 / §4.1 / §5.1 | extend the viewer, switch between the shell page and web pages in one WebView (a spike confirmed web pages can reach the bridge) | keep (limited invariants §7 / §8 / §14 to the viewer) |
| 0019 | Links are deny-by-default: anything leaving noriba is confirmed, other files only by allowlist, nothing is executed, clicks are not passed to the app | #3 §4 / §5.2 / §5.4 / §6.1 | a denylist, passing clicks to apps that track the mouse, showing a confirmation even for denied kinds | keep (narrowed by #169 / #105 / #107) |
| 0020 | Notices outside the window are OS-native notifications (decided by one OS-neutral planner), in-app toasts are removed, and inside the window they go in the header | v0.5.2 D4 / D10, v0.5.2 discussion §4, #213 §3 | notify-rust, tray balloons, `removeAllDeliveredNotifications`, keeping toasts and also sending OS notifications, a bottom snackbar | keep (reverses the toasts of v0.4.2 / v0.4.8 / v0.5.19) |

### Batch C: messaging and agents

| # | Provisional title | Source spec | Rejected alternatives (gist) | Verdict |
|---|---|---|---|---|
| 0021 | Messaging is P2P (mDNS / DNS-SD + TCP) and runs inside each GUI process, `noriba-cli` is a thin IPC client, and local and remote use the same path | msg discussion §3.1 / §5.1 / §5.3 / §5.4, v0.5.4 §1.2 / §2 | an agent-only RPC, a service per PC / project, a daemon or the CLI owning the network, a local-only path, a fixed port | keep |
| 0022 | Messaging security model: passcode -> Argon2id master key, HMAC mutual challenge, HKDF session keys, ChaCha20-Poly1305, no passcode passed to the CLI | msg discussion §5.5, v0.5.4 §3.2 / §3.3 | public keys / certificates, using `HMAC(Passcode, Project)` as both hash and key (found in Gate 2 C1), a `--passcode` argument (CWE-214), plaintext after authentication | keep |
| 0023 | Messages arrive as keyboard input (one bracketed paste), only the receiver decides the Enter and the header, and delivery is held by a per-terminal queue on the receiver | msg discussion §4.1, v0.5.4 §6, v0.5.7 §0 / §4, #288 §3 | structured RPC, the sender deciding execution, a sender-side header flag, a CLI that the caller waits on, sleeping on the UI thread, timed writes at the PTY layer, per-engine behavior | keep (0004 D17 and #310 as notes) |
| 0024 | mDNS registers without probing under a per-daemon `noriba-<hex8>.local.`, without forking mdns-sd, re-querying from the browse thread | #237 §3.1-§3.3 | keep the OS hostname and turn off probing, turn off loopback / IPv6, fork mdns-sd, recreate the `ServiceDaemon`, OS wake notifications | keep |
| 0025 | Protocols grow only by adding: IPC adds `#[serde(default)]` fields, mirror adds variants at the end and picks what to send by the peer's `app_version`. No version bump, and required fields are not made `Option` | #129 D1 / D2, #155 §4.2, remote scrollback, #177 D7, #318, v0.5.7 | adding fields to existing variants, sending new frames to everyone, bumping `MIRROR_VERSION` / `PROTOCOL_VERSION`, making required fields `Option` | keep (approved 2026-12-06, was borderline) |
| 0026 | The passcode is kept in the OS credential store, the OS API is called directly from a dedicated worker, with no plaintext fallback and no boot cleanup | #332 §2 / §3 / §5 | the `keyring` crate, a key in the store + an encrypted file, one item per project on macOS, the data protection keychain, a plaintext bypass for development, deleting orphans at boot | keep (narrows the storage part of 0022) |
| 0027 | In a session that has sent OSC 7501 (Program Status Protocol) once, agent status is decided by it alone | #112 D1 / D2, v0.4.23 §0, #114 | guessing only from the title / bell (the v0.4.23 approach), having users configure each agent, mixing it with guessing | keep (approved 2026-12-06, was borderline) |
| 0028 | Agent profiles were added (v0.5.22) and removed (v0.5.24): the working directory is decided per launch and not held in a profile | #119, #127 §1 / §2 / §4.3 | keeping profiles and choosing the directory per launch, inheriting the cwd of the working terminal, launching in noriba's own cwd (home enters the trust boundary) | keep (the #119 decision is described in the body as Superseded) |

### Batch D: process and rules

| # | Provisional title | Source spec | Rejected alternatives (gist) | Verdict |
|---|---|---|---|---|
| 0029 | Source files up to ~1,000 lines (the v0.4.5 limit -> relaxed into a guideline tracked in #77) | v0.4.5 §2, roadmap-to-issues §2.8, contributor-workflow | let huge files keep growing, enforce mechanically with a hook / CI (deferred) | keep |
| 0030 | QA is driven by manifests, and `cargo xtask qa` runs locally on both OSes. The OS layer is tested in-process by sending synthetic events to the real OS. Releases pass the Dual-Gate | v0.4.16 §1.2 / §5, v0.4.17, v0.4.18, history.md "Release gates (2026-10-05)" | system-wide SendInput / CGEventPost E2E, PowerShell + zsh scripts, nextest + JUnit, CI, baselines in the repo, `translate()` against a fake OS, libtest-mimic, manual QA as a gate | keep |
| 0031 | Planned work is tracked in GitHub Issues (Issue Type + `area:` / `os:` labels) and the board, the roadmap is frozen, and the long-term vision lives in `docs/vision.md` | roadmap-to-issues §1 / §2, #136 | keep maintaining the roadmap, delete / rewrite it, type / priority labels | keep |
| 0032 | Agent-neutral places: rules are authoritative in `.agents/rules/`, skills in `.agents/skills/`. `CLAUDE.md` / `AGENTS.md` / `.claude/skills/` / `.codex/skills/` are only entry points or links | contributor-workflow §1 / §2, dev-lifecycle-skills, #309 §3 | one large `CLAUDE.md`, a copy per entry point, a skill per CLI, a shared body + thin entry points | keep |
| 0033 | SDD runs in visible noriba tabs over the messaging bus. The controller owns the tabs, the model is specified every time, and it never merges | #189, #196, #198, teardown-watchdog, #191 | the harness's built-in subagents, passing the prompt as a CLI argument, sending by role name, subagents closing themselves, waiting passively, auto-merging after review, inheriting the CLI's default model | keep |
| 0034 | The unattended bug-fix autopilot is the one narrow exception to the human approval gates (including verification by a peer on the other OS and launch from several CLIs) | #302 §3 / §5.0, #304 §5.0, #309 §5 | unattended branches in spec / plan / SDD, a scheduled `claude -p`, broad `allowed-tools`, letting the peer implement, the peer replying through git refs / PR comments, switching engines automatically when quota runs out | keep (#304 / #309 described in the body as amendments) |
| 0035 | First-class shells and platforms are limited to the ones the maintainer uses (PS5 / PS7 / WSL + the macOS login shell). Others stay in the Backlog and come back at 3 or more requests | roadmap-v2 §1.2 / §5.1 / §5.4, mac.1a D6 | making SSH the axis of v0.4.0, adding fish / nushell / cmd.exe to `ShellChoice`, Linux / Intel Mac, letting users choose bash / zsh on macOS | skip (approved 2026-12-06: it is product scope, and having it in `docs/vision.md` is enough) |

**Review gate 1 (2026-12-06)**: Yoichiro approved as recommended. Of the borderline ones, 0007 / 0008 / 0015 / 0025 / 0027 are keep and 0035 is skip, so 30 ADRs, 0005-0034, are written. `decisions/` is retired as recommended.

## Not written (skip) / absorbed into another row (fold)

| Candidate | Source spec | Verdict | Reason |
|---|---|---|---|
| Rebuild the UI from the mockup + `noriba-gallery` | ui-reset | skip | Mostly product scope. That the gallery crate exists is in architecture.md |
| Split into `platform/{windows,macos}` | v0.4.5 §3 | fold -> 0010 | The spec gives no alternatives |
| Type-check both OSes (`check-mac` / `check-win`) | mac.1a, mac.3 D18 | fold -> note on 0002 | An extension of 0002 |
| Shortcut scheme (Ctrl+Shift+X / Cmd+X) | v0.4.10, mac.4 | skip | A UX convention. It is in invariants |
| Windows GUI subsystem + `AttachConsole` | v0.4.9 | skip | Small and cheap to change. It is in invariants |
| macOS uses only the login shell | mac.1a D6 | fold -> 0035 | |
| Zero-tolerance pixel snapshots | mac.1b D2 | fold -> 0030 | |
| No stubs that silently succeed | mac.3 D17 | skip | No alternatives. A one-line rule would be a separate matter |
| Drops from Explorer use `WM_DROPFILES` | v0.3.5 | skip | The input API of one feature, and cheap to change |
| macOS partial redraw (blit) / SDF shadows / Menlo | mac.5b | skip | Techniques inside one backend |
| GUI themes are fixed palettes in Rust | v0.5.3 | skip | The data model of one feature |
| The v0.5.10 glyph cache | v0.5.10 | skip / fold -> 0007 | Performance tuning |
| A subset font of FA Brands for OS badges | v0.5.16 | skip | An asset of one widget. A NOTICES matter |
| Status display in the tray / menu bar | #144 | skip | The form of one feature |
| Unified status marks (dot + bounce) | #158 | skip | A UI design choice |
| The startup lock uses a hash of the exe path | v0.4.21 | fold -> 0017 | |
| noriba-cli does not use clap | #221 | fold -> 0017 | |
| `terminal open` / `close` are local only | #178 | fold -> 0017 | The alternative appears only as a non-goal |
| Not using `vte` | #4 | fold -> 0006 | The only reason for rejecting it is "too large for #4" |
| The roadmap's viewer = Canvas + PDFium | roadmap-v2 §5.5 (1) | fold -> 0016 | Written in 0016 as a reversed decision |
| Guessing agent waits (v0.4.23) | v0.4.23 | fold -> 0027 | Written in 0027 as the earlier approach |
| Model specification + the question of whether it is work | #191 | fold -> 0033 | |
| Verification by a peer / several CLIs | #304, #309 | fold -> 0034 | |
| Consolidating into `.agents/skills/` | #309, dev-lifecycle-skills | fold -> 0032 | |
| IPC `#[serde(default)]` | #318 | fold -> 0025 | |
| The remaining specs that did not lead to the candidates above | (all the rest) | skip | Bug fixes, the behavior of one feature or widget, tuning, file splits, and so on. Each group's report gives a per-file reason |

## Handling `docs/superpowers/decisions/` (item 5 of the Issue)

It holds only one file, `2026-09-25-macos-poc-gate-decision.md`. Its content is a spike's go / no-go record (a pass table, commit SHAs, a checklist of next work), and it is not in ADR form. Its lasting content (objc2 directly, Metal + CoreText, no winit / wgpu, the PIVOT alternatives) is written in 0009, which refers to this file.

**Decision (2026-12-06)**: the file is moved to `docs/superpowers/spikes/`, and the `decisions/` folder is retired. The "Feature Decisions" item in `process.md` is replaced with "decisions are written in ADRs".

## Confirming how to proceed

- ADRs are written in Japanese (changed on 2026-12-06: all ADRs, this file and the README were translated into English, and new ADRs are written in English) in the format of ADR 0003 / 0004, 30-60 lines each, leaving details to links to the source specs. Before marking one Accepted, check against the current code and `invariants.md` that the decision still holds
- Notes on existing ADRs (0001-0004) go in with the related batch (0001 / 0002 with batch A, 0003 / 0004 with batch C)
- What to do with this file in the end (keep it as the record of skipped decisions, or fold it into the README) is decided at item 4 (index and process)
  - -> Decided on 2026-12-06: keep it as the record of skipped candidates, linked from [`README.md`](README.md) (the note at the top)
