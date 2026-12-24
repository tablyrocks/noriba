# CLAUDE.md

Guidance for Claude Code (`claude.ai/code`) when working with code in this repository.

## Project Overview

**noriba** — a native Windows & macOS terminal in Rust + `windows-rs` / `objc2`. Currently at **v1.0.0** (the first open-source release: Apache-2.0 alone, Tably Inc., ADR 0045; license allow list, THIRD-PARTY-NOTICES.md and the noriba-dirs crate, #363 / ADR 0046 / 0047; SECURITY.md and a threat model, #366 / ADR 0048; the secrets QA gate, #364 / ADR 0049; panic messages built at run time kept out of crash reports, #337 / ADR 0050; D2dBackend recovers from GPU device loss, #397 / ADR 0043; Windows MSIX through cargo xtask bundle, #399 / ADR 0044; a project cycle restarts after a create or delete, #97; a first page held for a profile clear loads only when no clear is in flight and the reload after a clear never leaves the old document, #282; bounded test message pumps, #389; issues welcome, outside pull requests not accepted at present, #424; previous v0.14.0: messaging authenticates with a CPace handshake + key confirmation, tickets, send / receive guess budgets and a passcode policy of 10+ chars, blocklist, NFC; NRB2 does not talk to older versions, #357 / ADR 0038; other PCs' terminals come only from authenticated mirror connections, mDNS / TXT only say where to connect, same-noriba destinations are delivered in-process, ADR 0039; named peers in Settings > Network over a per-PC UDP lookup port, default 41100, with a tunnel-only exception for named 100.64/10 IPs, #375 / ADR 0040; noriba-cli terminal peek reads a local same-project screen and refuses --no-screen, #383 / ADR 0041; noriba-cli sdd helpers, only sdd wait wakes the controller, #382 / ADR 0042; noriba-cli demo sdd rehearsal, #370 / ADR 0037; Windows shell availability probed off the UI thread, missing shells greyed out, a failed start shows a Notice, #359 / ADR 0036; the passcode field turns the IME off, #354 / ADR 0035; a pending project cycle is committed on focus loss / deactivate, #15 / #352; macOS Info.plist declares local network use and _noriba._tcp, #373; NORIBA_DEV_PROFILE for debug builds; ADRs 0005-0034 backfilled, #349; previous v0.13.0: project passcodes kept in the OS credential store — Windows Credential Manager `noriba/passcode/<uuid>`, one macOS login-keychain item — through the `noriba-passcode-store` worker, migrated from plain text at boot, no boot cleanup, #332; AltGr+Shift+C / V are not the clipboard chords on Windows, #11; WM_SYSCHAR honours its repeat count up to 64, #12; a press on a widget with no action sends nothing to a mouse-tracking app, #13; previous v0.12.0: noriba-cli list set --display-only: rows with no insert button, the flag written only when true, #318; the Enter of a delivery waits 300 ms plus 2 ms per pasted character, 30 s at most, #310; a role send looks past a stale peer, #40; delivered text loses bidi / zero-width format characters, #42; a link click while its confirmation closes asks again, #105; OSC 99 chunks of one id are appended up to 4 KB, #38; the exit label drops at 3 s in an unfocused window on a StatusLabel deadline, #160; CRASH_ONCE guarded against same-thread SEH re-entry, #23; the D2D bake context reset when a draw closure panics, #45; noriba-bugfix-autopilot skill, #302 / #304 / #309; previous v0.11.0: a per-terminal list in the lower part of the sidebar panel, filled by noriba-cli list set / list clear, checked again by noriba and never saved, #298; RIS (ESC c) full reset through an exhaustive Terminal destructure, #5; XTVERSION answers with the noriba-gui release version, #7; reflow keeps the cursor on a wide character's continuation cell, #9; every delivery goes through a per-terminal queue, the paste first and its Enter 300 ms later, held for a terminal opened with a command, on DeadlineKind::Delivery, #288; noriba-cli msg send bounds its stdin wait to 5 s, #294; previous v0.10.0: a working agent's status dot spins as a ring with a 90° arc at 15 fps on DeadlineKind::Spin, not ambient, while a wait still bounces, #272; the Windows in-app browser keeps a page with no background on white, DefaultBackgroundColor set once at view creation, #270; older releases: `docs/history.md`).
- Historical release notes: `docs/history.md`.
- Architecture decisions and why: `docs/adr/` (index `docs/adr/README.md`). Read the ADRs of an area before changing its structure.
- Authoritative rules: `.agents/rules/`. Always consult these rules before modifying code or architecture.

---

## Core Directives

1. **Directive 1: Read the rules first** — Always consult relevant rules in `.agents/rules/` before designing features, drafting plans, or writing code.
2. **Directive 2: Invariant integrity** — Never defeat, bypass, silence (`#[allow(dead_code)]`), or weaken safety checks or subsystem invariants. Preserve all comments and docstrings.
3. **Directive 3: English convention** — Strictly single-line English for commit messages, PRs, and source comments.
4. **Directive 4: File size guideline (~1,000 lines)** — Keep source files under ~1,000 lines (#77); split oversized files behavior-neutrally.
5. **Directive 5: Cross-platform rigor** — Code must compile and pass type checks on both Windows and macOS (`cargo check-win` and `cargo check-mac`).

---

## Rule Navigation Index

Consult the modular rule files under `.agents/rules/` for authoritative guidelines:

| Domain / Task Scope | Rule File | Key Areas Covered |
| :--- | :--- | :--- |
| **Process & Quality Gates** | [`.agents/rules/process.md`](.agents/rules/process.md) | Spec & Plan First, Issue tracking on the project board (ToDo at outline, In Progress at branch), QA manifests (`docs/qa/*.toml`), Dual-Gate release (Gate 1 & Gate 2), history in `docs/history.md`, ADRs in `docs/adr/`. |
| **Crate Architecture & Concurrency** | [`.agents/rules/architecture.md`](.agents/rules/architecture.md) | 10 product crates hierarchy, downward-only dependency, UI thread `WakeFn`, geometry single source of truth, 1,000-line rule. |
| **Cross-Platform & Toolchains** | [`.agents/rules/cross-platform.md`](.agents/rules/cross-platform.md) | Target OS (Win/Mac), pinned toolchain (Rust 1.98.1, `windows =0.62.2`), cross-target verification, hermetic test conventions. |
| **Subsystem Invariants** | [`.agents/rules/invariants.md`](.agents/rules/invariants.md) | Invariants across 19 sections: Terminal/VT, PTY, Render, Input, Modals, AppKit, Viewer, Viewer navigation, PDF, Sidebar, Notifications, Themes, Messaging & Remote view, Links, Crash diagnostics, Shell backends, CLI terminal lifecycle, In-app browser, Sidebar list. |

---

## Common Commands Cheat Sheet

Shell-neutral (developers use both Windows and macOS hosts).

```sh
# Run app / gallery
cargo run -p noriba-gui [-- --shell wsl [-d Ubuntu]]
cargo run -p noriba-gallery
NORIBA_DEV_PROFILE=<absolute dir> cargo run -p noriba-gui  # debug build beside an installed noriba: own config / local data / passcode names
cargo run -p noriba-gui --bin noriba-cli -- open README.md  # CLI bin (open / close / view / msg / terminal / list / sdd / demo); needs a running noriba

# Type checking & linting
cargo check-win                                     # Windows clippy (-D warnings)
cargo check-mac                                     # macOS clippy (-D warnings)
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check

# Testing
cargo test --workspace                              # all unit & integration tests
cargo test -p <crate-name>
cargo test -p noriba-gui --test viewer_exit_windows  # viewer exit + leak checks (Windows)
cargo test -p noriba-gui --test macos_events -- keys::  # AppKit main-thread tests (macOS; libtest-style filters)

# Quality Assurance & Release (xtask)
cargo xtask qa lint                                 # validate docs/qa/*.toml
cargo xtask notices [--check]                       # write / check THIRD-PARTY-NOTICES.md (cargo-about 0.9.3)
cargo xtask qa run [--record <version>]             # full QA run (--record needs clean tree)
cargo xtask qa run --gates lint,build,test,link     # fast selective check
cargo xtask qa bless                                # bless pixel baselines
cargo xtask qa merge <version>                      # merge Win + Mac verdicts
cargo xtask qa status <version>                     # check Dual-Gate release readiness
cargo xtask bundle [--install] [--sign <identity>]  # build macOS noriba.app bundle / signed Windows MSIX (Windows SDK)
cargo xtask screenshot prepare|launch|clean         # stage the README screenshot (docs/readme-screenshot.md)
```

---

## Crate Architecture & Dependency Quick-Reference

Ten product crates (plus dev-only `xtask`). Dependencies point strictly downward:

```
noriba-gui          (bin: `noriba`, Windows + macOS; shared App + InputRouter, per-OS platform layer)
  ├── noriba-gallery (design tokens, primitives, widgets, showcase binary)
  │     └── noriba-render, noriba-terminal, noriba-config
  ├── noriba-render  (Canvas / FontLoader / RenderBackend traits; Direct2D / Metal)
  │     └── noriba-terminal
  ├── noriba-viewer  (pure Rust: viewer IPC protocol, Markdown resolve / quote, web URL parser + link URL gate, sidebar list rows)
  ├── noriba-messaging (pure Rust: Argon2id master key, CPace handshake, AEAD frames)
  ├── noriba-pty     (portable-pty: ConPTY on Windows, openpty on macOS; FakePty)
  ├── noriba-input   (pure Rust: key encoding, mouse decoding, shortcuts)
  ├── noriba-terminal (pure Rust: VT parser, screen buffer, selection, cursor clamp)
  ├── noriba-config  (pure Rust: TOML schema + CLI overrides)
  │     └── noriba-terminal, noriba-dirs
  └── noriba-dirs    (per-user folders: config, local data, home, downloads)
```

- **Pure-Rust Isolation**: `noriba-terminal`, `noriba-input`, `noriba-config`, `noriba-viewer`, `noriba-messaging` have NO direct `windows-rs` or `objc2` dependencies and compile everywhere; the OS calls for the per-user folders live only in `noriba-dirs` (ADR 0046).
- **UI Non-Blocking**: Background threads wake the UI via `WakeFn` (`WM_NORIBA_WAKE` / macOS wake) and never block the UI thread.
