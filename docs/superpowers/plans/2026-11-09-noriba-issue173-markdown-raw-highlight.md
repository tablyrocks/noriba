# Issue #173: Viewer: Highlight Markdown Syntax in the Raw View Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:noriba-subagent-driven-development to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Highlight Markdown source lines in the Raw view of `noriba-viewer` using `highlight.js`'s `markdown` grammar via `noribaCode.render`, maintaining line numbers, gutter spacing, citations, and themes.

**Architecture:** Update `viewer.js` to invoke `noribaCode.render($('raw'), raw, 'markdown', true)` instead of creating plain text spans. Unify `#raw` and `#code` CSS styles in `viewer.css` to share dynamic gutter padding, and add token color rules for Markdown classes (`.hljs-bullet`, `.hljs-quote`, `.hljs-strong`, `.hljs-emphasis`, `.hljs-link`, `.hljs-code`).

**Tech Stack:** JavaScript, CSS, HTML5, Rust, `noriba-viewer`, `noriba-gui`.

**Spec:** `docs/superpowers/specs/2026-11-09-noriba-issue173-markdown-raw-highlight-design.md`

## Global Constraints

- Pinned toolchain: Rust 1.98.1 (`cargo check-win` and `cargo check-mac` with zero Clippy warnings).
- Single-line English commits and English comments.
- Zero Bare Subagent Invariant: When executing tasks via subagents, always specify `--model <model>` and `--effort <level>`.

---

### Task 1: Update Viewer Assets & Viewer Unit Tests

**Files:**
- Modify: `crates/noriba-viewer/assets/viewer.js:136-137`
- Modify: `crates/noriba-viewer/assets/viewer.css:17-27`
- Modify: `crates/noriba-viewer/src/shell.rs`

- [x] **Step 1: Write failing asset/render unit tests in `noriba-viewer`**
- [x] **Step 2: Update `viewer.js` and `viewer.css`**
- [x] **Step 3: Run tests to verify pass**
- [x] **Step 4: Commit changes** (Commit `146fa7db feat(viewer): highlight markdown source in raw view using noribaCode.render (#173)`)

---

### Task 2: GUI Integration Tests for Highlighted Raw View

**Files:**
- Modify: `crates/noriba-gui/src/app/tests/viewer_documents.rs`

- [x] **Step 1: Write integration tests in `noriba-gui`**
- [x] **Step 2: Run tests to verify pass**
- [x] **Step 3: Commit changes** (Commit `5d8cb61b test(gui): verify markdown raw mode toggle and content preservation (#173)`)

---

### Task 3: Dual-Gate Verification & History Documentation

**Files:**
- Modify: `docs/history.md`

- [x] **Step 1: Run cross-platform checks and full test suite**
Run:
```powershell
cargo check-win
cargo check-mac
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo test --workspace
```

- [x] **Step 2: Update `docs/history.md`**
Record Issue #173 under Unreleased.

- [x] **Step 3: Commit documentation updates**
```powershell
git commit -am "docs: record markdown raw view syntax highlighting in history (#173)"
```
