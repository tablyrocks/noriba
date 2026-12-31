# CLAUDE.md

Guidance for Claude Code (`claude.ai/code`) when working with code in this repository.

## Project Overview

**noriba** — a native Windows & macOS terminal in Rust + `windows-rs` / `objc2`. Currently at **v1.1.0** (a delivery to a terminal that speaks OSC 7501 waits while a person has unfinished input: an input ledger in `Session`, a 3-minute timeout, a pile-up release, a held delivery stays parked after its program ends, an hourglass and a `Deliver` button in the header, and a viewer's own keys do not hold that viewer's reply, #438 / ADR 0051; Backspace, Delete, Home and End in the remote reply panel, sent only to a peer at 1.1.0 or later, #452; noriba-cli says a sandbox may be the reason when it cannot reach noriba, and a guide for sandboxed agents, #444 / #445 / #450; noriba-cli in WSL returns when stdin is a terminal, #442; PDF viewer: a reload keeps the page and zoom of an open in flight, a `TypeError` from `getDocument` is reported, a popup pinned with Enter takes pointer events, #31 / #32 / #33; README text on Shift+drag inside mouse-tracking apps, #439; previous v1.0.0: the first open-source release: Apache-2.0 alone, Tably Inc., ADR 0045; license allow list, THIRD-PARTY-NOTICES.md and the noriba-dirs crate, #363 / ADR 0046 / 0047; SECURITY.md and a threat model, #366 / ADR 0048; the secrets QA gate, #364 / ADR 0049; panic messages built at run time kept out of crash reports, #337 / ADR 0050; D2dBackend recovers from GPU device loss, #397 / ADR 0043; Windows MSIX through cargo xtask bundle, #399 / ADR 0044; a project cycle restarts after a create or delete, #97; a first page held for a profile clear loads only when no clear is in flight and the reload after a clear never leaves the old document, #282; bounded test message pumps, #389; issues welcome, outside pull requests not accepted at present, #424; older releases: `docs/history.md`).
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
