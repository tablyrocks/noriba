# Issue #50: System Theme Mode (v0.5.37) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement OS Light/Dark appearance auto-following (`ThemeMode::System`) in noriba and release it under version **v0.5.37**, starting with verification in `noriba-gallery` followed by full integration in `noriba-gui`, version bumping, and Dual-Gate QA.

**Architecture:** Extend `ThemeMode` in `noriba-config` with `System` (as default) and a resolution helper (`resolve`) to determine concrete mode (`Light`/`Dark`). In Phase 1, wire `noriba-gallery` to support OS appearance detection and `system` mode preview. In Phase 2, connect Windows (`WM_SETTINGCHANGE`) and macOS appearance change signals to trigger dynamic theme swaps via `App::apply_theme`, and update the Terminal Settings modal UI with `[☀ Light] [☾ Dark] [💻 System]` buttons. In Phase 3, bump crate versions to `v0.5.37` and document release notes. In Phase 4, run cross-target verification and Dual-Gate QA.

**Tech Stack:** Rust 1.98.1, `windows-rs =0.62.2`, AppKit / Metal, `noriba-config`, `noriba-gallery`, `noriba-gui`, `xtask`.

**Spec:** [`docs/superpowers/specs/2026-11-10-issue50-system-theme-mode-design.md`](file:///C:/Users/yoichiro/projects/noriba/docs/superpowers/specs/2026-11-10-issue50-system-theme-mode-design.md)

## Global Constraints
- Target platforms: Windows 10/11 (`x86_64-pc-windows-msvc`) and macOS Apple Silicon (`aarch64-apple-darwin`).
- Both `cargo check-win` and `cargo check-mac` must pass with zero Clippy warnings (`-D warnings`).
- Single-line English git commit messages and English comments.
- File size guideline: Maintain ~1,000-line limit per file (#77).
- Version consistency: `noriba-gui`, `noriba-messaging`, and `noriba-viewer` bump from `0.5.36` to `0.5.37`.
- Hermetic testing: Zero network calls, no mutation of real user profile/settings during automated tests.

---

## Phase 1: `noriba-config` & `noriba-gallery` Preview

### Task 1: Extend `ThemeMode` in `noriba-config`

**Files:**
- Modify: `crates/noriba-config/src/appearance.rs`
- Modify: `crates/noriba-config/src/lib.rs` (if new types exported)
- Test: `crates/noriba-config/src/appearance.rs` (inline tests)

**Interfaces:**
- Produces:
  ```rust
  pub enum ThemeMode {
      System,
      Light,
      Dark,
  }
  pub enum ConcreteThemeMode {
      Light,
      Dark,
  }
  impl ThemeMode {
      pub fn resolve(self, os_is_dark: bool) -> ConcreteThemeMode;
      pub fn id(self) -> &'static str;
      pub fn from_id(id: &str) -> Option<Self>;
  }
  ```

- [ ] **Step 1: Write failing unit tests for `ThemeMode::System` and `resolve`**
  Add unit tests in `crates/noriba-config/src/appearance.rs` testing `ThemeMode::default() == ThemeMode::System`, `ThemeMode::from_id("system")`, serialization/deserialization of `"system"`, fallback to `System` on unknown string, and `ThemeMode::resolve(true/false)`.
- [ ] **Step 2: Run tests to verify failure**
  Run `cargo test -p noriba-config` and verify compilation/test failure.
- [ ] **Step 3: Implement `ThemeMode::System`, `ConcreteThemeMode`, and `resolve`**
  Update `ThemeMode` enum, `Default`, `from_id`, `id`, `resolve`, and custom `Deserialize` / `Serialize`. Update `AppearanceSettings::default()` so default mode is `ThemeMode::System`.
- [ ] **Step 4: Run tests to verify they pass**
  Run `cargo test -p noriba-config` and verify all tests pass.
- [ ] **Step 5: Verify cross-platform checks**
  Run `cargo check-win` and `cargo check-mac`.
- [ ] **Step 6: Commit**
  Commit as `feat(config): add ThemeMode::System with OS appearance resolution`.

---

### Task 2: Support `System` Theme Mode in `noriba-gallery`

**Files:**
- Modify: `crates/noriba-gallery/src/tokens/themes/mod.rs`
- Modify: `crates/noriba-gallery/src/main.rs`
- Test: `crates/noriba-gallery/src/tokens/themes/mod.rs` (unit tests)

**Interfaces:**
- Consumes: `noriba_config::ThemeMode`, `noriba_config::ConcreteThemeMode`
- Produces: `Palette::for_concrete_theme(concept: ThemeConcept, mode: ConcreteThemeMode)` and `Palette::for_theme(theme: AppTheme, os_is_dark: bool)`

- [ ] **Step 1: Write failing unit test for resolving theme with OS appearance in `noriba-gallery`**
  Add test asserting that `ThemeMode::System` produces a dark palette when `os_is_dark` is true, and a light palette when false.
- [ ] **Step 2: Run tests to verify failure**
  Run `cargo test -p noriba-gallery` and verify failure.
- [ ] **Step 3: Update `noriba-gallery` theme palette builder and CLI parser**
  Update `tokens/themes/mod.rs` so palette construction works with concrete modes and handles `ThemeMode::System` using detected or passed `os_is_dark`. Update `main.rs` to allow `--theme <concept>-system` (and default without args) reading OS appearance.
- [ ] **Step 4: Run tests to verify they pass**
  Run `cargo test -p noriba-gallery`.
- [ ] **Step 5: Verify cross-platform checks**
  Run `cargo check-win` and `cargo check-mac`.
- [ ] **Step 6: Commit**
  Commit as `feat(gallery): support system theme mode and OS appearance detection`.

---

### Task 3: [Checkpoint] Review in `noriba-gallery`

- [ ] **Step 1: Launch `noriba-gallery` on Windows**
  Execute `cargo run -p noriba-gallery` to demonstrate automatic pickup of current Windows light/dark mode.
- [ ] **Step 2: Present to 洋一郎さん for visual & interaction sign-off**
  Confirm the appearance with 洋一郎さん before proceeding to Phase 2.

---

## Phase 2: `noriba-gui` Integration

### Task 4: Platform OS Appearance Detection Functions

**Files:**
- Modify/Create: `crates/noriba-gui/src/platform/windows/os_theme.rs` (or extend `taskbar_theme.rs`)
- Modify/Create: `crates/noriba-gui/src/platform/macos/os_theme.rs`
- Modify: `crates/noriba-gui/src/platform/mod.rs`
- Test: Unit tests for reading/parsing appearance values

**Interfaces:**
- Produces: `pub fn os_apps_use_dark() -> bool` (platform-specific and test-seam friendly)

- [ ] **Step 1: Write test for OS app dark mode query helper**
  Add unit test for helper parsing DWORD/registry value to dark mode boolean.
- [ ] **Step 2: Implement Windows `os_apps_use_dark`**
  Read `AppsUseLightTheme` from `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`.
- [ ] **Step 3: Implement macOS `os_apps_use_dark`**
  Query `NSApp.effectiveAppearance()` using Dark Aqua comparison.
- [ ] **Step 4: Add test seam fallback**
  Allow test harness (`Window::create_test`) to supply a mock or deterministic value.
- [ ] **Step 5: Run tests and cross-platform checks**
  Run `cargo test -p noriba-gui`, `cargo check-win`, `cargo check-mac`.
- [ ] **Step 6: Commit**
  Commit as `feat(gui): implement cross-platform OS app appearance detection`.

---

### Task 5: OS Appearance Event Handling & Dynamic Theme Switching

**Files:**
- Modify: `crates/noriba-gui/src/platform/windows/wnd_proc.rs`
- Modify: `crates/noriba-gui/src/platform/windows/dispatcher.rs`
- Modify: `crates/noriba-gui/src/platform/macos/event_loop/` (or notification listener)
- Modify: `crates/noriba-gui/src/app/appearance.rs`
- Modify: `crates/noriba-gui/src/app/lifecycle/mod.rs`
- Test: `crates/noriba-gui/tests/theme_system_mode.rs` (or integrated test)

**Interfaces:**
- Produces: `App::on_os_theme_changed(&mut self, is_dark: bool)`

- [ ] **Step 1: Write failing integration test for dynamic OS theme switch**
  Write a test in `noriba-gui` asserting that when `settings.appearance.mode == ThemeMode::System`, calling `app.on_os_theme_changed(true)` switches palette to dark and updates window chrome, and calling `app.on_os_theme_changed(false)` switches to light. When mode is explicit `Light` or `Dark`, OS changes are ignored.
- [ ] **Step 2: Run test to verify failure**
  Run `cargo test -p noriba-gui --test theme_system_mode` to confirm failure.
- [ ] **Step 3: Implement `App::on_os_theme_changed` and wire Windows `WM_SETTINGCHANGE`**
  Store current `os_is_dark` in `App`. In `wnd_proc.rs`, when `names_immersive_color_set` is received, query `os_apps_use_dark()`, and if changed dispatch to `App::on_os_theme_changed`.
- [ ] **Step 4: Wire macOS appearance notification**
  Listen to effective appearance change notifications and dispatch to `App::on_os_theme_changed`.
- [ ] **Step 5: Run tests to verify they pass**
  Run `cargo test -p noriba-gui`.
- [ ] **Step 6: Verify cross-platform checks**
  Run `cargo check-win` and `cargo check-mac`.
- [ ] **Step 7: Commit**
  Commit as `feat(gui): wire OS appearance change events to dynamic theme updates`.

---

### Task 6: Terminal Settings Appearance Tab UI (3-Way Toggle & Preview)

**Files:**
- Modify: `crates/noriba-gui/src/state/modal/view_build.rs`
- Modify: `crates/noriba-gui/src/state/modal/terminal_settings/input.rs`
- Modify: `crates/noriba-gui/src/state/modal/terminal_settings/mod.rs`
- Test: `crates/noriba-gui/tests/modal_terminal_settings.rs`

**Interfaces:**
- Updates UI to display `[☀ Light] [☾ Dark] [💻 System]`.
- Left/Right keyboard navigation cycles `Light ⇄ Dark ⇄ System`.
- `ThemeTiles` preview renders according to current resolved OS mode when `System` is selected.

- [ ] **Step 1: Write failing UI test for Terminal Settings modal ThemeMode 3-way navigation**
  Add test asserting that pressing Left/Right on `ThemeMode` cycles through `Light`, `Dark`, and `System`, and that selecting `System` commits `ThemeMode::System`.
- [ ] **Step 2: Run test to verify failure**
  Run `cargo test -p noriba-gui` on modal tests to confirm failure.
- [ ] **Step 3: Update `view_build.rs` with `[💻 System]` button and preview resolution**
  Add the 3rd button with `\u{1F4BB} System` label. Resolve preview palette tiles with `os_is_dark` when `System` is active.
- [ ] **Step 4: Update `input.rs` to cycle 3 modes**
  Update arrow key handlers and button click handlers to handle `System`.
- [ ] **Step 5: Run tests to verify they pass**
  Run `cargo test -p noriba-gui`.
- [ ] **Step 6: Verify cross-platform checks**
  Run `cargo check-win` and `cargo check-mac`.
- [ ] **Step 7: Commit**
  Commit as `feat(gui): add 3-way System mode toggle and preview in Settings modal`.

---

## Phase 3: Version Bump to v0.5.37 & Release Notes

### Task 7: Version Bump to 0.5.37

**Files:**
- Modify: `crates/noriba-gui/Cargo.toml` (`version = "0.5.37"`)
- Modify: `crates/noriba-messaging/Cargo.toml` (`version = "0.5.37"`)
- Modify: `crates/noriba-viewer/Cargo.toml` (`version = "0.5.37"`)
- Modify: `Cargo.lock`
- Modify: `CLAUDE.md` (version references)

- [ ] **Step 1: Update Cargo.toml files to 0.5.37**
  Update `version = "0.5.37"` in `crates/noriba-gui/Cargo.toml`, `crates/noriba-messaging/Cargo.toml`, and `crates/noriba-viewer/Cargo.toml`.
- [ ] **Step 2: Update Cargo.lock and CLAUDE.md**
  Run `cargo check` to update `Cargo.lock`. Update version strings in `CLAUDE.md`.
- [ ] **Step 3: Commit version bump**
  Commit as `chore(release): bump version to 0.5.37`.

---

### Task 8: Release Notes in docs/history.md

**Files:**
- Modify: `docs/history.md`

- [ ] **Step 1: Document v0.5.37 release notes**
  Add section for `v0.5.37` detailing Issue #50 (OS Light/Dark theme auto-following, `ThemeMode::System` as default, Appearance tab 3-way toggle).
- [ ] **Step 2: Commit release notes**
  Commit as `docs(history): record v0.5.37 release notes for issue #50 system theme mode`.

---

## Phase 4: Verification & Quality Gate

### Task 9: Comprehensive Quality Assurance & Dual-Gate Verification

- [ ] **Step 1: Run formatting check**
  Run `cargo fmt --all --check`.
- [ ] **Step 2: Run Clippy on Windows and macOS targets**
  Run `cargo check-win` and `cargo check-mac`.
  Run `cargo clippy --workspace --all-targets -- -D warnings`.
- [ ] **Step 3: Run all workspace tests**
  Run `cargo test --workspace`.
- [ ] **Step 4: Run QA lint**
  Run `cargo xtask qa lint`.
- [ ] **Step 5: Run xtask qa gates**
  Run `cargo xtask qa run --gates lint,build,test,link`.
- [ ] **Step 6: Commit any remaining adjustments**
  Commit as `chore: verify formatting, clippy, and cross-platform quality gates`.
