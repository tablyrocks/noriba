# Issue #107: Links: Expand `~/` in Clicked Paths Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Expand a leading `~/` (and `~` alone) in clicked terminal links to the session's home directory across Windows, macOS, and WSL, allowing paths output by Claude Code and shells to be opened directly in noriba's viewer or external apps.

**Architecture:** Extend `resolve_link_path` in `noriba-viewer` to accept an optional `home: Option<&str>` parameter and perform lexical tilde expansion before existing path normalization and security shape checks. In `noriba-gui`, pass the terminal's cached home directory (`App::home_dir`) for native sessions and `None` for WSL sessions until WSL home discovery is implemented.

**Tech Stack:** Rust 1.98.1, `noriba-viewer`, `noriba-gui`, Windows ConPTY / macOS AppKit.

**Spec:** `docs/superpowers/specs/2026-11-09-noriba-issue107-expand-home-link-design.md`

## Global Constraints

- Pinned toolchain: Rust 1.98.1 (`cargo check-win` and `cargo check-mac` must pass with zero Clippy warnings).
- English conventions: All commit messages (single line) and code comments must be in English.
- Security boundary: Must maintain all shape rules (`link_path_shape_ok`: no UNC shares, no NT `\??\`, no `/net` / `/Network`), no bidi / invisible format characters (`has_hidden_format_char`), safe symlinks only.
- Unknown home handling: For WSL sessions where Linux home is unknown, tilde expansion returns `None` (`unknown → not a link`).

---

### Task 1: Tilde Expansion in `noriba-viewer::link`

**Files:**
- Modify: `crates/noriba-viewer/src/link.rs:27-45,250-272,435-475`
- Create: `crates/noriba-viewer/src/link/tilde_tests.rs`

**Interfaces:**
- Consumes: `text: &str`, `cwd: Option<&str>`, `home: Option<&str>`, `wsl_distro: Option<&str>`, `is_wsl: bool`
- Produces: `pub fn resolve_link_path(text: &str, cwd: Option<&str>, home: Option<&str>, wsl_distro: Option<&str>, is_wsl: bool) -> Option<PathBuf>`

- [x] **Step 1: Write failing unit tests for tilde expansion**
- [x] **Step 2: Run the tests to confirm failure**
- [x] **Step 3: Implement `expand_tilde` and update `resolve_link_path`**
- [x] **Step 4: Run tests to verify they pass**
- [x] **Step 5: Commit changes** (Commit `99d37e69 feat(viewer): support tilde expansion in resolve_link_path (#107)`)

---

### Task 2: GUI Link Target Resolution Wiring & Integration Tests

**Files:**
- Modify: `crates/noriba-gui/src/app/links.rs:72-87`
- Modify: `crates/noriba-gui/src/app/tests/links.rs`

**Interfaces:**
- Consumes: `App::home_dir`, `resolve_link_path`
- Produces: `App::resolve_link_target_path` passing `home` to `resolve_link_path`

- [x] **Step 1: Write integration tests in `noriba-gui`**
- [x] **Step 2: Run tests to confirm failure**
- [x] **Step 3: Wire `home` in `resolve_link_target_path`**
- [x] **Step 4: Run tests to verify pass**
- [x] **Step 5: Commit changes** (Commit `00cc17b8 feat(gui): wire session home directory to link resolver (#107)`)

---

### Task 3: Dual-Gate Verification & History Documentation

**Files:**
- Modify: `docs/history.md` (add entry under unreleased / next release)

- [x] **Step 1: Run cross-target type checks and lints**
- [x] **Step 2: Run full workspace test suite**
- [x] **Step 3: Add release note entry in `docs/history.md`**
- [x] **Step 4: Commit verification updates**
