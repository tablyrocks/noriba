# Issue #156 macOS Viewer Surface Flaky Tests Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eliminate intermittent viewer surface and mouse test failures on macOS Apple Silicon during parallel `cargo test -p noriba-gui --lib` runs, achieving 20/20 clean passes on macOS.

**Architecture:** Deterministic Rust-side size tracking for `MetalBackend` (eliminating CoreAnimation property query timing jitter), hermetic watcher suppression during unit tests (avoiding `fseventsd` contention), test synchronization lock (`VIEWER_TEST_LOCK`) for headless surface tests, and platform-specific path separator fix in `cwd_sync`.

**Tech Stack:** Rust, `noriba-render` (Metal, `CAMetalLayer`, `objc2_quartz_core`), `noriba-gui` (`App`, `ViewerHub`, AppKit headless testing seam).

**Spec:** [`docs/superpowers/specs/2026-11-11-noriba-issue-156-macos-viewer-surface-flaky-tests-design.md`](file:///C:/Users/yoichiro/projects/noriba/docs/superpowers/specs/2026-11-11-noriba-issue-156-macos-viewer-surface-flaky-tests-design.md)

**Security Review:** Not Required

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.

---

## Phase 1: Baseline Test Hygiene & Early PR

### Task 1: Fix `cwd_sync` cross-platform separator test failure & Create Draft PR

**Files:**
- Modify: `crates/noriba-gui/src/cwd_sync.rs`

**Interfaces:**
- Produces: Clean passing test on both Windows and macOS for `display_cwd_path_abbreviates_the_home_and_keeps_the_separators`

- [ ] **Step 1: Inspect failing test case on Unix/macOS**
  Identify that `Path::new(r"C:\Users\y\projects\noriba")` contains backslashes which are valid path characters (not directory separators) on Unix.
- [ ] **Step 2: Gate Windows-style backslash test case**
  Guard the Windows drive letter & backslash assertion with `#[cfg(windows)]`, and provide equivalent POSIX separator assertions for all platforms.
- [ ] **Step 3: Run unit test locally**
  `cargo test -p noriba-gui --lib cwd_sync`
- [ ] **Step 4: Verify cross-target checks**
  `cargo check-win` and `cargo check-mac`
- [ ] **Step 5: Commit and create Draft PR**
  Commit: `fix(gui): gate windows backslash path assertions in cwd_sync test (#156)`
  Push branch: `git push -u origin feature/issue-156-macos-viewer-surface-flaky-tests`
  Create draft PR: `gh pr create --draft --title "macOS: viewer surface tests are flaky when the noriba-gui lib tests run in parallel (#156)" --body "Closes #156 ..."`

---

## Phase 2: Core Render Determinism & Hermetic Watcher

### Task 2: Deterministic size tracking in `MetalBackend`

**Files:**
- Modify: `crates/noriba-render/src/metal/mod.rs`

**Interfaces:**
- Produces: `MetalBackend.size_px: (u32, u32)`, instant deterministic return from `MetalBackend::size(&self)`.

- [ ] **Step 1: Write unit test for `MetalBackend::size` and `resize`**
  Verify that `size()` immediately reflects the dimensions passed to `resize()` without relying on asynchronous layer properties.
- [ ] **Step 2: Add `size_px` field to `MetalBackend`**
  Initialize `size_px: (0, 0)` in `new_with_fonts`.
- [ ] **Step 3: Update `resize` and `size`**
  In `resize(&mut self, width_px: u32, height_px: u32)`:
  - Update `self.size_px = (width_px, height_px);`
  - Disable CoreAnimation implicit actions via `CATransaction` around `self.layer.setDrawableSize(...)`.
  In `size(&self) -> (u32, u32)`:
  - Return `self.size_px` directly.
- [ ] **Step 4: Verify cross-target checks and render tests**
  `cargo check-win` and `cargo check-mac`
- [ ] **Step 5: Commit and push**
  Commit: `fix(render): store deterministic size in MetalBackend rather than querying CAMetalLayer (#156)`
  Push: `git push origin feature/issue-156-macos-viewer-surface-flaky-tests`

---

### Task 3: Hermetic Watcher Suppression in Unit Tests

**Files:**
- Modify: `crates/noriba-gui/src/app/viewer.rs`
- Modify: `crates/noriba-gui/src/app/tests/viewer_mouse.rs`
- Modify: `crates/noriba-gui/src/app/tests/viewer_surface.rs`

**Interfaces:**
- Produces: `App::test_disable_viewer_watch(&mut self)`

- [ ] **Step 1: Add `viewer_watch_disabled` to `App`**
  In `crates/noriba-gui/src/app/viewer.rs`, add field `viewer_watch_disabled: bool` and helper `pub fn test_disable_viewer_watch(&mut self)`.
- [ ] **Step 2: Suppress background watch thread in `viewer_watch`**
  If `self.viewer_watch_disabled` is true, record the generation in `viewer_watched` but skip `self.viewer_loader().watch(key, path)`.
- [ ] **Step 3: Apply helper to test setups**
  In `viewer_mouse::setup()` and `viewer_surface::app_with_viewer()`, call `app.test_disable_viewer_watch()`.
- [ ] **Step 4: Verify tests pass**
  `cargo test -p noriba-gui --lib viewer_mouse`
  `cargo test -p noriba-gui --lib viewer_surface`
- [ ] **Step 5: Commit and push**
  Commit: `fix(gui): suppress background viewer loader threads in headless unit tests (#156)`
  Push: `git push origin feature/issue-156-macos-viewer-surface-flaky-tests`

---

## Phase 3: Test Synchronization & Real Device Verification

### Task 4: Headless Surface Test Synchronization Lock

**Files:**
- Modify: `crates/noriba-gui/src/app/tests/viewer_surface.rs`
- Modify: `crates/noriba-gui/src/app/tests/viewer_mouse.rs`
- Modify: `crates/noriba-gui/src/app/tests/viewer_pdf.rs`

**Interfaces:**
- Produces: `VIEWER_TEST_LOCK: std::sync::Mutex<()>` guarding headless surface integration tests.

- [ ] **Step 1: Declare shared `VIEWER_TEST_LOCK`**
  Define `pub(crate) static VIEWER_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());` in test modules.
- [ ] **Step 2: Acquire lock in `viewer_surface`, `viewer_mouse`, and `viewer_pdf` tests**
  Insert `let _guard = VIEWER_TEST_LOCK.lock().unwrap();` at the entry of the headless surface tests.
- [ ] **Step 3: Run all gui unit tests locally**
  `cargo test -p noriba-gui --lib`
- [ ] **Step 4: Verify cross-platform type checks and clippy**
  `cargo check-win`
  `cargo check-mac`
  `cargo clippy --workspace --all-targets -- -D warnings`
  `cargo fmt --all --check`
- [ ] **Step 5: Commit and push**
  Commit: `test(gui): synchronize headless viewer surface and mouse tests (#156)`
  Push: `git push origin feature/issue-156-macos-viewer-surface-flaky-tests`

---

### Task 5: 20-Run macOS Stress Test Verification via `mac` Agent

**Files:**
- None (verification task)

- [ ] **Step 1: Dispatch verification message to `mac` agent**
  Send `noriba-cli msg send --role mac` instructing the agent to checkout `feature/issue-156-macos-viewer-surface-flaky-tests` and run `cargo test -p noriba-gui --lib` 20 times.
- [ ] **Step 2: Await report from `mac`**
  Confirm all 20 runs complete with 0 failures (20/20 clean).
- [ ] **Step 3: Verify QA Lint**
  `cargo xtask qa lint`
