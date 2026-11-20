# Christmas Theme Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a Christmas UI theme (`ThemeConcept::Christmas` with Light & Dark palettes) and two terminal color schemes (`christmas-dark` & `christmas-light`), and update Appearance tab 4-column grid navigation, docs, and QA manifests.

**Architecture:** Extend `ThemeConcept` and `BUILTIN_SCHEMES` in `noriba-config`, define `christmas::LIGHT` / `DARK` `ThemeCore` in `noriba-gallery`, fix partial-row arrow navigation in `noriba-gui`, and keep `status_colors.json`, `docs/qa/appearance.toml`, and `.agents/rules/invariants.md` synchronized.

**Tech Stack:** Rust, `noriba-config`, `noriba-gallery`, `noriba-gui`, `xtask qa`

**Spec:** [`docs/superpowers/specs/2026-11-20-noriba-christmas-theme-design.md`](../specs/2026-11-20-noriba-christmas-theme-design.md)

**Security Review:** Not Required

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.

---

## Phase 1: Config & Color Schemes

### Task 1: Add `ThemeConcept::Christmas` and `christmas-dark` / `christmas-light` in `noriba-config`

**Files:**
- Modify: `crates/noriba-config/src/appearance.rs`
- Modify: `crates/noriba-config/src/color_scheme.rs`

**Interfaces:**
- Produces: `ThemeConcept::Christmas`, `BUILTIN_SCHEMES` entries `"christmas-dark"` and `"christmas-light"`

- [x] **Step 1: Update unit tests for `ThemeConcept::ALL` order (13 items) and `BUILTIN_SCHEMES` count/lookup (29 items)**
- [x] **Step 2: Add `ThemeConcept::Christmas` and the two `ColorSchemePreset` entries**
- [x] **Step 3: Run `cargo test -p noriba-config` (including `color_scheme_contrast`)**

---

## Phase 2: Gallery Palette & Status Colors Sync

### Task 2: Add `themes/christmas.rs` and sync `status_colors.json`

**Files:**
- Create: `crates/noriba-gallery/src/tokens/themes/christmas.rs`
- Modify: `crates/noriba-gallery/src/tokens/themes/mod.rs`
- Modify: `crates/noriba-gallery/tests/guide_status_colors.rs`
- Modify: `docs/guide/tools/status_colors.json`

**Interfaces:**
- Produces: `Palette::for_concrete_theme(ThemeConcept::Christmas, ConcreteThemeMode::{Light, Dark})`

- [x] **Step 1: Create `christmas::LIGHT` and `christmas::DARK` `ThemeCore` and wire into `themes/mod.rs`**
- [x] **Step 2: Update `status_colors.json` and theme count assertions (24 -> 26)**
- [x] **Step 3: Run `cargo test -p noriba-gallery` (all 22 WCAG contrast checks + guide sync)**

---

## Phase 3: Appearance Grid Navigation & GUI Tests

### Task 3: Fix 4-column partial-row arrow navigation and update `noriba-gui` tests

**Files:**
- Modify: `crates/noriba-gui/src/state/modal/terminal_settings/input.rs`
- Modify: `crates/noriba-gui/tests/settings_tabs.rs`
- Modify: `crates/noriba-gui/tests/modal_terminal_settings.rs`

- [x] **Step 1: Update `VK_RIGHT` and `VK_DOWN` bounds checks in `input.rs` for partial row 3**
- [x] **Step 2: Add `arrows_reach_partial_fourth_row_christmas_tile_without_overflow` and update tile/scheme counts**
- [x] **Step 3: Run `cargo test -p noriba-gui --test settings_tabs --test app_themes --test theme_system_mode --test modal_terminal_settings`**

---

## Phase 4: QA Manifest, Invariants & Verification

### Task 4: Update `docs/qa/appearance.toml`, `.agents/rules/invariants.md`, and run full verification

**Files:**
- Modify: `docs/qa/appearance.toml`
- Modify: `.agents/rules/invariants.md`

- [x] **Step 1: Update theme/scheme counts and register new navigation test in `docs/qa/appearance.toml` and `.agents/rules/invariants.md`**
- [x] **Step 2: Run `cargo fmt --all --check` and `cargo xtask qa lint`**
- [x] **Step 3: Verify `cargo check-win`, `cargo check-mac`, and `cargo test --workspace`**
- [x] **Step 4: Commit changes (`(#254)`), push `feat/christmas-theme`, and open Draft PR (`Closes #254.`)**
