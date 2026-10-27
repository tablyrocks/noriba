# Design Spec: Contributor & AI Agent Workflow Architecture

- **Date**: 2026-10-26
- **Status**: Draft
- **Authors**: yoichiro, Antigravity
- **Target**: `CONTRIBUTING.md`, `AGENTS.md`, `CLAUDE.md`, `.agents/rules/*.md`

---

## 1. Background & Motivation

noriba is a high-performance, native terminal for Windows and macOS, developed primarily through human-AI pair programming using tools like Claude Code and Antigravity CLI (`agy`).

Over time, project knowledge, architectural constraints, platform invariants, and testing standards grew into a comprehensive ~40,000-character monolithic instruction file (`CLAUDE.md`). While effective, this structure has several limitations:
1. **Context Window Saturation**: Injecting ~40k characters on every interaction strains the context window of AI coding assistants, risking "Lost in the Middle" syndrome where specific rules or invariants are inadvertently skipped.
2. **Tool Specialization Gap**: Emerging AI coding agents (such as Antigravity CLI and Linux Foundation standard initiatives) look for `AGENTS.md` and `.agents/rules/` rather than `CLAUDE.md`.
3. **Human Contributor Onboarding**: New human contributors lack an approachable `CONTRIBUTING.md` entry point. The existing documentation is optimized for Claude Code rather than human developers seeking a quick setup guide and an overview of the dual-gate development process.

This design introduces a modular, multi-tier documentation architecture that serves both human contributors and AI coding agents equally, establishing a single source of truth without duplication.

---

## 2. Goals & Non-Goals

### Goals
- **Single Source of Truth**: All architectural invariants and development rules are centralized in `.agents/rules/` as Markdown documents, eliminating copy-paste drift.
- **Context Efficiency for AI Agents**: Rules are partitioned into 4 focused categories (`process`, `architecture`, `cross-platform`, `invariants`), allowing agents to load or refer to only what is needed.
- **Agent Interoperability**: Provide clean entry points for both Antigravity CLI (`AGENTS.md`) and Claude Code (`CLAUDE.md`), both referencing the unified `.agents/rules/` suite.
- **Welcoming Human Onboarding**: Provide a clean, friendly `CONTRIBUTING.md` that guides human developers through setup, daily commands, workflows, and PR requirements.
- **Zero Invariant Loss**: Preserve 100% of the existing technical invariants, platform patterns, and testing conventions currently in `CLAUDE.md`.

### Non-Goals
- Adding mechanical CI / pre-commit validation scripts (e.g. automated 1,000-line limit git hooks) in this phase. That remains a future enhancement.
- Altering any existing code, crates, or runtime behavior of noriba.

---

## 3. Directory & File Architecture

```
noriba/
├── CONTRIBUTING.md           # Entry point for human developers
├── AGENTS.md                 # Entry point for Antigravity CLI & universal AI agents
├── CLAUDE.md                 # Slimmed entry point for Claude Code, delegating to .agents/rules/
└── .agents/
    └── rules/
        ├── process.md        # Spec/Plan First, QA manifests, Dual-Gate, release history
        ├── architecture.md   # 9-crate hierarchy, downward dependency, WakeFn, 1,000-line rule
        ├── cross-platform.md # Windows/macOS constraints, pinned toolchains, hermetic tests
        └── invariants.md     # Comprehensive domain invariants (Terminal, Render, Viewer, etc.)
```

---

## 4. Component Design

### 4.1. `CONTRIBUTING.md` (Human Developer Guide)
Target audience: Human engineers wishing to build or contribute to noriba.

Contents:
- **Welcome & Philosophy**: Building a world-class native terminal with pair-programming AI agents.
- **Prerequisites & Toolchain**:
  - Rust 1.98.1 (`rust-toolchain.toml`)
  - MSVC C++ Build Tools (Windows) / Xcode CLI Tools (macOS Apple Silicon)
  - Pinned `windows` crate `=0.62.2`
- **Getting Started**:
  - Running the app (`cargo run -p noriba-gui`)
  - Running the gallery (`cargo run -p noriba-gallery`)
- **Daily Verification Commands**:
  - `cargo test --workspace`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo check-win` & `cargo check-mac`
  - `cargo xtask qa lint`
- **Development Lifecycle**:
  - Step 1: Specs & Plans for non-trivial features (`docs/superpowers/specs/`, `plans/`)
  - Step 2: Implementation & TDD (1,000-line guideline, single-line English commits)
  - Step 3: QA Manifest updates (`docs/qa/<area>.toml`)
  - Step 4: Verification (Gate 1 automation & Gate 2 review)
- **Reference**: Pointer to `.agents/rules/` for in-depth rules.

### 4.2. `AGENTS.md` (Universal AI Agent Entry Point)
Target audience: Antigravity CLI (`agy`), autonomous agents, and future AI assistants.

Contents:
- **System Identity**: You are pair-programming on noriba, a native Rust terminal for Windows and macOS.
- **Core Directives**:
  1. Always consult `.agents/rules/` before modifying code or planning architecture.
  2. Never delete, bypass, or weaken existing invariants and docstrings.
  3. Git commits and PR descriptions must be concise, single-line English.
  4. Enforce the ~1,000-line rule (#77): split oversized files behavior-neutrally.
  5. Cross-platform validity: any changes must compile on both Windows and macOS (`cargo check-win` and `cargo check-mac`).
- **Rule Navigation Index**:
  - Lifecycle, QA manifests, Gate 1 / Gate 2: `.agents/rules/process.md`
  - Crates, thread model, UI WakeFn, layout: `.agents/rules/architecture.md`
  - Toolchain, OS targets, test harnesses: `.agents/rules/cross-platform.md`
  - Behavioral invariants by subsystem: `.agents/rules/invariants.md`

### 4.3. `CLAUDE.md` (Claude Code Entry Point)
Target audience: Claude Code (`claude.ai/code`).

Contents:
- **Project Overview & Release Status**: Noriba version, vision, high-level architecture.
- **Common Commands**: Running, testing, gallery, QA xtasks.
- **Strict Delegation**: Directs Claude Code to read the corresponding `.agents/rules/*.md` files when designing, coding, or testing.
- **Essential Workspace Guardrails**: Retains immediate quick-look instructions for workspace crate boundaries, memory models, and key constraints.

### 4.4. Modular Rules (`.agents/rules/*.md`)

#### 1. `process.md`
- **Spec & Plan First**: Architectural vs bounded tasks, design specs in `docs/superpowers/specs/`, plans in `plans/`, ADRs in `docs/adr/`.
- **Manifest-Driven QA**: Structure of `docs/qa/*.toml` manifests. Rule of proof for `auto` items (claims in title must be rigorously proven by linked tests). Criteria for `manual` items. `cargo xtask qa lint`.
- **Dual-Gate Release Process**:
  - Gate 1: `cargo xtask qa run --record <ver>` clean run on both Windows and macOS (0 failures among ~3,500 tests); `qa merge` and `qa status`.
  - Gate 2: Whole-branch review (`docs/superpowers/reviews/`).
- **History Documentation**: Recording decisions, commit hashes, and rationale in `docs/history.md`.

#### 2. `architecture.md`
- **9 Product Crates Hierarchy**:
  - `noriba-gui` -> `noriba-gallery`, `noriba-render`, `noriba-viewer`, `noriba-messaging`, `noriba-pty`, `noriba-input`, `noriba-terminal`, `noriba-config`.
  - Downward-only dependencies; pure Rust crates never depend on `windows-rs` or platform crates.
- **Runtime Key Patterns**:
  - Threading & `WakeFn` (`WM_NORIBA_WAKE`, never block UI thread).
  - Geometry Single Source of Truth (`App::viewport_rect_dip` -> taffy widget tree).
  - Grid painting & centering calculations.
- **Source File Size Guideline**: ~1,000-line limit per file (#77), neutral module splits.

#### 3. `cross-platform.md`
- **Platform Targets**: Windows 10 22H2 / 11 and macOS Apple Silicon (`aarch64-apple-darwin`).
- **Toolchain Pinning**: Rust 1.98.1 (`rust-toolchain.toml`), `windows` crate `=0.62.2`.
- **Cross-Target Verification**: `cargo check-win` and `cargo check-mac` commands. Prohibitions on cfg-gating enum variants.
- **Hermetic Testing Constraints**: No real `%APPDATA%` or `~/Library` modifications; PowerShell `-NoProfile` + `SaveNothing`; FakePty usage.
- **Platform Test Seams**: Windows test harness (`Window::create_test`), macOS AppKit harness (`MacHarness`).

#### 4. `invariants.md`
Comprehensive domain invariants preserved from `CLAUDE.md`:
- Terminal / VT (`noriba-terminal`, selection buffer, cursor clamp, wide glyphs)
- PTY, sessions, shell launch (reap grace period, Win32 input mode, env propagation)
- Rendering & frames (Phase A/B, D2D / Metal, partial frame policies)
- Input & shortcuts (Ctrl+Shift vs Cmd 1:1 scheme, mouse routing)
- Modal windows & sheets (Win32 HWND management, macOS sheets borrow safety)
- macOS AppKit hosting (borrow management, event loops, termination)
- File viewer (IPC DACL, thread locals, WebView2/WKWebView life cycle)
- Viewer navigation & PDF (PageSync, PDFDigest, ES2020 constraint)
- Sidebar, notifications, OS notifications (OsNotifyPlanner, HKCU AUMID)
- Themes & palettes (WCAG 4.5:1, 3-bit Digital RGB 8-Bit constraint)
- Terminal messaging & Remote terminal view (MasterKey Argon2id, AEAD frames)
- Terminal links & paths (canonical verification, Bidi_Control refusal)
- Crash diagnostics, single instance, bundle

---

## 5. Migration & Verification Strategy

1. **Verify No Content Loss**:
   - Every single invariant line currently in `CLAUDE.md` must be accounted for in `.agents/rules/invariants.md` or its sibling files.
2. **Linter & Build Validation**:
   - `cargo xtask qa lint` must pass cleanly.
   - `cargo check-win` and `cargo check-mac` must pass without regressions.
3. **Commit & Review**:
   - Commit the design specification to `docs/superpowers/specs/2026-10-26-noriba-contributor-and-agent-workflow-design.md`.
