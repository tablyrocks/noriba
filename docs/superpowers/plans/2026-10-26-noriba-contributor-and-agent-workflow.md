# Contributor & AI Agent Workflow Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Modularize `CLAUDE.md` into domain-specific rules under `.agents/rules/`, and introduce welcoming entry points for both human contributors (`CONTRIBUTING.md`) and AI coding agents (`AGENTS.md`).

**Architecture:** Decompose the ~40,000-character monolithic `CLAUDE.md` into 4 focused rules (`process.md`, `architecture.md`, `cross-platform.md`, `invariants.md`) under `.agents/rules/`. Provide `AGENTS.md` (universal agent entry point), slim down `CLAUDE.md` (Claude Code entry point), and create `CONTRIBUTING.md` (human developer guide) without losing a single invariant.

**Tech Stack:** Markdown, Git, Rust / Cargo toolchain validation (`cargo check-win`, `cargo check-mac`, `cargo xtask qa lint`).

**Spec:** `docs/superpowers/specs/2026-10-26-noriba-contributor-and-agent-workflow-design.md`

## Global Constraints

- Preserve 100% of existing technical invariants, platform patterns, and testing conventions currently in `CLAUDE.md`.
- File size guideline: Keep all generated rule and guide files focused and structured.
- Git commit messages must be single-line English.
- All code comments and documentation must be written in English.
- `cargo check-win`, `cargo check-mac`, and `cargo xtask qa lint` must pass with zero errors.

---

### Task 1: Create `.agents/rules/architecture.md` and `.agents/rules/cross-platform.md`

**Files:**
- Create: `.agents/rules/architecture.md`
- Create: `.agents/rules/cross-platform.md`

**Interfaces:**
- Consumes: Crate dependency rules, threading model, geometry rules, 1,000-line guideline, toolchain constraints, and OS target specifications from `CLAUDE.md`.
- Produces: Focused reference documents for architectural boundaries and cross-platform compilation rules.

- [ ] **Step 1: Create `.agents/rules/architecture.md`**
  Write `.agents/rules/architecture.md` covering:
  - 9 product crates hierarchy diagram and downward-only dependency rules.
  - OS-independent crates (`noriba-terminal`, `noriba-input`, `noriba-config`, `noriba-viewer`, `noriba-messaging`) carrying zero `windows-rs` / `objc2` dependencies.
  - Runtime key patterns: `WakeFn` (`WM_NORIBA_WAKE`), session polling (`is_alive`), taffy widget tree as single source of truth for geometry, grid painter origin math, Windows DPI handling.
  - Source file guideline: Keep files under ~1,000 lines (#77); split oversized ones behaviour-neutrally.

- [ ] **Step 2: Create `.agents/rules/cross-platform.md`**
  Write `.agents/rules/cross-platform.md` covering:
  - Target OS: Windows 10 22H2 / 11 and macOS Apple Silicon (`aarch64-apple-darwin`).
  - Pinned toolchains: Rust 1.98.1 (`rust-toolchain.toml`, Edition 2024, resolver 3, ADR 0002), `windows = "=0.62.2"`.
  - Type-check gates: `cargo check-mac` (pinned `aarch64-apple-darwin`) and `cargo check-win` (`x86_64-pc-windows-msvc`, `-D warnings`).
  - Strict cross-target rules: gate at module level, never silence with `#[allow(dead_code)]`, never cfg-gate enum variants.
  - Hermetic testing conventions: PowerShell `-NoProfile` + `HistorySaveStyle SaveNothing`, temp `HOME` / `ZDOTDIR`, never running the real `noriba` binary on Windows in tests, in-memory clipboards and seams.

- [ ] **Step 3: Verify formatting and syntax**
  Check that Markdown formatting is clean and all paths are exact.

- [ ] **Step 4: Commit**
  ```bash
  git add .agents/rules/architecture.md .agents/rules/cross-platform.md
  git commit -m "docs(rules): add architecture and cross-platform rules in .agents/rules"
  ```

---

### Task 2: Create `.agents/rules/process.md`

**Files:**
- Create: `.agents/rules/process.md`

**Interfaces:**
- Consumes: Development methodology, Spec/Plan first guidelines, QA manifest structure (`docs/qa/*.toml`), Dual-Gate release standards, and `history.md` recording rules.
- Produces: Authoritative process rulebook for both human contributors and AI agents.

- [ ] **Step 1: Create `.agents/rules/process.md`**
  Write `.agents/rules/process.md` covering:
  - Spec & Plan First: Architectural vs bounded changes, design specs in `docs/superpowers/specs/`, plans in `plans/`, ADRs in `docs/adr/`.
  - Manifest-Driven QA: Structure of `docs/qa/<area>.toml`. The rigorous rule of proof for `auto` items (title claims must be fully proven by linked tests; otherwise narrow title or demote to `manual`). `cargo xtask qa lint` pre-commit requirement.
  - Dual-Gate Release Process:
    - Gate 1: `cargo xtask qa run --record <ver>` clean exit 0 on both Windows and macOS (~3,500 tests, 0 failures), verified by `qa merge` and `qa status`.
    - Gate 2: Whole-branch review (`docs/superpowers/reviews/`) before merge.
  - History & Release Recording: Documenting Gate 1/2 completion, commit hashes, test metrics, and architectural decisions in `docs/history.md`.

- [ ] **Step 2: Commit**
  ```bash
  git add .agents/rules/process.md
  git commit -m "docs(rules): add development process and QA dual-gate rules"
  ```

---

### Task 3: Create `.agents/rules/invariants.md`

**Files:**
- Create: `.agents/rules/invariants.md`

**Interfaces:**
- Consumes: Subsystem-specific behavioral invariants from lines 127-417 of `CLAUDE.md`.
- Produces: Complete, exhaustive invariants reference for terminal VT, PTY, render, input, modals, viewer, PDF, sidebar, notifications, themes, messaging, links, and crash handling.

- [ ] **Step 1: Extract and organize all subsystem invariants**
  Write `.agents/rules/invariants.md` with zero content loss across:
  - Terminal / VT (`noriba-terminal`: selection buffer rows, cursor clamping, wide/enclosed glyphs, WCAG IME contrast).
  - PTY & Shell Launch (`exit_status` grace period, Win32 input mode, trailing ESC handling, hook dir & env inheritance).
  - Rendering & Frames (Phase A pump/reap vs Phase B GPU, D2D / Metal, partial frame rules, glyph cache).
  - Input & Shortcuts (`Ctrl+Shift+X` on Windows vs `Cmd+X` on macOS, mouse drag routing, C0 character drop).
  - Modal Windows & Sheets (HWND destruction depth 0, macOS AppKit borrow safety, inline vs native modal testing).
  - macOS AppKit Hosting (never hold `RefCell<App>` across AppKit/WebKit calls, quit cancellation protocol).
  - File Viewer (IPC DACL, thread locals, WebView2/WKWebView life cycle, document kind sniffing).
  - Viewer Navigation & PDF (PageSync, PDFDigest, ES2020 limit, canvas virtualization).
  - Sidebar & Project Cycling (selection order, ELSEWHERE ordering, badge rendering).
  - Notifications & OS Notifications (OsNotifyPlanner, HKCU AUMID, UNUserNotificationCenter).
  - App Themes (WCAG contrast checks, pure 3-bit Digital RGB 8-Bit constraint, palette switching).
  - Terminal Messaging (`MasterKey` Argon2id, AEAD frames, non-blocking UI worker, IPv4 discovery).
  - Remote Terminal View (mirror stream caps, reply injection restrictions).
  - Terminal Links (probe canonicalization, Bidi_Control & UNC refusal, external confirmation).
  - Crash Diagnostics, Single Instance, App Bundle (panic hook, FNV-1a single instance, DbgHelp lock).
  - Shell Backend Extension guide (`ShellChoice`, `NewTerminalShell`, `PtySpec`).

- [ ] **Step 2: Cross-check against `CLAUDE.md`**
  Verify line by line that every technical condition in `CLAUDE.md` is present in `invariants.md`.

- [ ] **Step 3: Commit**
  ```bash
  git add .agents/rules/invariants.md
  git commit -m "docs(rules): add comprehensive subsystem invariants to .agents/rules"
  ```

---

### Task 4: Create `AGENTS.md`

**Files:**
- Create: `AGENTS.md`

**Interfaces:**
- Consumes: The modular rules in `.agents/rules/*.md`.
- Produces: The root entry point for Antigravity CLI and modern autonomous AI coding assistants.

- [ ] **Step 1: Write `AGENTS.md`**
  Include:
  - Role definition: High-performance pair programmer on noriba.
  - Core Directives:
    1. Always read the relevant rules under `.agents/rules/` before modifying code or planning architecture.
    2. Maintain documentation and invariant integrity: never delete or weaken existing constraints.
    3. English-only for git commits, PR descriptions, and code comments.
    4. Strict ~1,000-line source file limit (#77).
    5. Always verify cross-platform compilation (`cargo check-win` and `cargo check-mac`).
  - Navigation Index:
    - Planning & QA: `.agents/rules/process.md`
    - Crate architecture & threading: `.agents/rules/architecture.md`
    - Target OS & toolchains: `.agents/rules/cross-platform.md`
    - Subsystem invariants: `.agents/rules/invariants.md`
  - Quick command reference table.

- [ ] **Step 2: Commit**
  ```bash
  git add AGENTS.md
  git commit -m "docs(agent): add AGENTS.md as universal AI coding agent entry point"
  ```

---

### Task 5: Restructure and Slim Down `CLAUDE.md`

**Files:**
- Modify: `CLAUDE.md`

**Interfaces:**
- Consumes: Modular rules in `.agents/rules/` and `AGENTS.md`.
- Produces: High-efficiency, slimmed entry point for Claude Code that delegates to `.agents/rules/`.

- [ ] **Step 1: Rewrite `CLAUDE.md`**
  Structure `CLAUDE.md`:
  - Project summary & current version.
  - Common command cheat sheet (running, testing, gallery, QA xtasks).
  - Explicit instruction to consult `.agents/rules/` for all architectural, process, and subsystem invariants.
  - Concise index of `.agents/rules/*.md`.
  - Retain critical workspace layout summary for immediate orientation.
  - Ensure total length is reduced from ~40k chars to under ~5k chars for optimal context efficiency.

- [ ] **Step 2: Verify `CLAUDE.md`**
  Ensure it contains no broken references and clearly directs Claude Code to the modular rules.

- [ ] **Step 3: Commit**
  ```bash
  git add CLAUDE.md
  git commit -m "docs(claude): slim down CLAUDE.md and delegate to .agents/rules"
  ```

---

### Task 6: Create `CONTRIBUTING.md`

**Files:**
- Create: `CONTRIBUTING.md`

**Interfaces:**
- Consumes: Onboarding requirements, toolchain setup, daily workflow, and pointers to `.agents/rules/`.
- Produces: Welcoming, complete contribution guide for human software engineers.

- [ ] **Step 1: Write `CONTRIBUTING.md`**
  Include:
  - Welcome and mission statement: Building a next-generation native terminal in human-AI collaboration.
  - Prerequisites:
    - Rust 1.98.1 (`rust-toolchain.toml`)
    - Windows: Visual Studio 2022 C++ Build Tools (MSVC)
    - macOS: Apple Silicon (`aarch64-apple-darwin`), Xcode Command Line Tools
  - Quickstart:
    - Building and launching: `cargo run -p noriba-gui`
    - Running the widget showcase: `cargo run -p noriba-gallery`
  - Daily Development Commands:
    - `cargo test --workspace`
    - `cargo clippy --workspace --all-targets -- -D warnings`
    - `cargo check-win` & `cargo check-mac`
    - `cargo xtask qa lint`
  - Development Workflow:
    - Step 1: Spec & Plan for non-trivial work (`docs/superpowers/specs/`, `plans/`)
    - Step 2: Implementation & TDD (1,000-line guideline, single-line English commits)
    - Step 3: Updating QA Manifests (`docs/qa/<area>.toml`)
    - Step 4: Verification (Dual-Gate: Gate 1 automation & Gate 2 review)
  - Code & Contribution Rules:
    - English only for comments, commits, and PRs.
    - Preserving invariants (link to `.agents/rules/invariants.md`).
  - Submitting Pull Requests: PR checklist and expectations.

- [ ] **Step 2: Commit**
  ```bash
  git add CONTRIBUTING.md
  git commit -m "docs(contributing): add CONTRIBUTING.md for human developer onboarding"
  ```

---

### Task 7: Comprehensive Verification & QA Check

**Files:**
- Verify: All touched and created files
- Run: `cargo xtask qa lint`
- Run: `cargo check-win`
- Run: `cargo check-mac`

- [ ] **Step 1: Run QA manifest linter**
  Run: `cargo xtask qa lint`
  Expected: Success with 0 manifest errors.

- [ ] **Step 2: Run Windows type-check gate**
  Run: `cargo check-win`
  Expected: Clean compilation with 0 warnings.

- [ ] **Step 3: Run macOS cross-compilation gate**
  Run: `cargo check-mac`
  Expected: Clean compilation with 0 warnings.

- [ ] **Step 4: Verify complete invariant preservation**
  Verify that all sections originally in `CLAUDE.md` are completely preserved across `.agents/rules/invariants.md`, `architecture.md`, `cross-platform.md`, and `process.md`.
