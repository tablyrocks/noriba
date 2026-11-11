# Terminal Color Scheme Expansion & Contrast Repairs Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Expand noriba's terminal color schemes from 15 to 27 presets by repairing all contrast defects across the 15 existing themes and adding 6 distinct conceptual themes plus 6 modern staple themes.

**Architecture:** Update `noriba-config::color_scheme::BUILTIN_SCHEMES` with repaired contrast-safe RGB values for existing schemes and 12 newly registered presets. Verify downstream consumers (`noriba-render` WCAG contrast calculations, `noriba-gui` modal settings list and scroll dynamics) follow the 27-scheme registry automatically.

**Tech Stack:** Rust (edition 2024), `noriba-config`, `noriba-render`, `noriba-gui`, Direct2D / Metal.

**Spec:** [`docs/superpowers/specs/2026-11-11-noriba-issue207-terminal-color-schemes-design.md`](../specs/2026-11-11-noriba-issue207-terminal-color-schemes-design.md)

**Security Review:** Not Required (No IPC, shell execution, crypto, or file viewing affected).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings (`-D warnings`).

---

## Phase 1: Repair Existing Schemes & Draft PR

### Task 1: Repair Contrast Defects in Existing 15 Presets

**Files:**
- Modify: `crates/noriba-config/src/color_scheme.rs`
- Test: `crates/noriba-config/src/color_scheme.rs`

**Interfaces:**
- Produces: Updated `BUILTIN_SCHEMES` array entries for the 15 existing presets with contrast ratio >= 2.0:1 against each scheme's `default_bg`.

- [ ] **Step 1: Write failing unit test for repaired contrast properties**
  Add unit tests asserting:
  - `One Half Light`: slot 7 and 15 are not white (`#fafafa` / `#ffffff`), but dark slate/charcoal with contrast >= 2.0:1.
  - `Solarized Light`: slot 0 and 8 are not cream (`#eee8d5` / `#fdf6e7`), but base00/base0 with contrast >= 2.0:1.
  - `Solarized Dark`: slot 8 is base01 (`#586e75`) instead of `#002b36`.
  - `Campbell PowerShell`: slot 4 is sky blue (`#389fff`) and slot 5 is magenta (`#c648d8`).
  - `noriba Dark`: slot 0 is dark gray (`#4e4e4e`) and slot 4 is clear blue (`#3b8eea`).
  - `Retro 8-Bit RGB`: slot 0 is cyan (`#00ffff`) while preserving pure digital RGB constraint.

- [ ] **Step 2: Run test to verify failure**
  ```powershell
  cargo test -p noriba-config --lib color_scheme::tests
  ```

- [ ] **Step 3: Implement repaired color scheme RGB definitions**
  Update the 15 existing presets in `BUILTIN_SCHEMES` in `crates/noriba-config/src/color_scheme.rs` to match the verified contrast-safe values.

- [ ] **Step 4: Run test and cross-target check**
  ```powershell
  cargo test -p noriba-config
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit and create Draft PR**
  Commit message:
  ```powershell
  git add crates/noriba-config/src/color_scheme.rs
  git commit -m "fix(config): repair contrast defects across 15 built-in color schemes (#207)"
  git push -u origin feature/issue-207-terminal-color-schemes
  gh pr create --draft --title "feat(config): expand terminal color schemes and repair contrast defects (#207)" --body "Closes #207.

  ### Summary
  - Repairs contrast defects across all 15 existing built-in color schemes in noriba-config.
  - Adds 6 extreme conceptual themes and 6 modern staple themes.
  - Updates documentation and visual previews."
  ```

---

## Phase 2: Add 12 New Color Scheme Presets

### Task 2: Register 6 Extreme Conceptual and 6 Modern Staple Presets

**Files:**
- Modify: `crates/noriba-config/src/color_scheme.rs`
- Test: `crates/noriba-config/src/color_scheme.rs`

**Interfaces:**
- Produces: `BUILTIN_SCHEMES: [ColorSchemePreset; 27]` containing all 27 schemes.
- Produces: `find_color_scheme` lookup for all 27 IDs.

- [ ] **Step 1: Write failing unit test for 27 presets**
  Update `builtin_color_schemes_count` assertion from 15 to 27.
  Add test verifying `find_color_scheme` resolves each of:
  - Conceptual: `sweet-sakura`, `clear-sky`, `deep-ocean`, `deep-forest`, `cosmic-nebula`, `uji-matcha`
  - Modern: `catppuccin-mocha`, `catppuccin-latte`, `rose-pine`, `tokyo-night`, `kanagawa-wave`, `synthwave-84`

- [ ] **Step 2: Run test to verify failure**
  ```powershell
  cargo test -p noriba-config --lib color_scheme::tests::builtin_color_schemes_count
  ```

- [ ] **Step 3: Implement 12 new color scheme presets**
  Add the 12 new `ColorSchemePreset` entries to `BUILTIN_SCHEMES` in `crates/noriba-config/src/color_scheme.rs`.
  Update array length to `[ColorSchemePreset; 27]`.

- [ ] **Step 4: Run test and cross-target check**
  ```powershell
  cargo test -p noriba-config
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit, push, and comment on PR**
  ```powershell
  git add crates/noriba-config/src/color_scheme.rs
  git commit -m "feat(config): add 12 conceptual and modern terminal color scheme presets (#207)"
  git push origin feature/issue-207-terminal-color-schemes
  gh pr comment 208 --body "Task 2 complete: Added 12 new presets (6 conceptual, 6 modern) to noriba-config. All 27 presets verified."
  ```

---

## Phase 3: Integration Verification Across Crates

### Task 3: Verify Downstream Integration in Render and GUI

**Files:**
- Test / Verify: `crates/noriba-render/src/grid/contrast.rs`
- Test / Verify: `crates/noriba-gui/tests/modal_terminal_settings.rs`
- Test / Verify: `crates/noriba-gui/src/viewer/surface.rs`

- [ ] **Step 1: Run noriba-render contrast tests**
  ```powershell
  cargo test -p noriba-render
  ```

- [ ] **Step 2: Run noriba-gui modal terminal settings tests**
  ```powershell
  cargo test -p noriba-gui --test modal_terminal_settings
  cargo test -p noriba-gui --lib state::modal::terminal_settings
  ```

- [ ] **Step 3: Run full workspace test suite**
  ```powershell
  cargo test --workspace
  cargo check-win
  cargo check-mac
  cargo clippy --workspace --all-targets -- -D warnings
  cargo fmt --all --check
  ```

- [ ] **Step 4: Commit any integration test adjustments, push, and comment on PR**
  ```powershell
  git commit -m "test(gui): verify modal settings and render contrast across 27 color schemes (#207)"
  git push origin feature/issue-207-terminal-color-schemes
  ```

---

## Phase 4: Documentation & QA Sync

### Task 4: Synchronize Documentation and QA Manifests

**Files:**
- Modify: `docs/guide/en/themes.md`
- Modify: `docs/guide/ja/themes.md`
- Modify: `docs/history.md`
- Verify: `cargo xtask qa lint`

- [ ] **Step 1: Update documentation guides**
  Add all 12 new themes and note repaired contrast properties in `docs/guide/en/themes.md` and `docs/guide/ja/themes.md`.

- [ ] **Step 2: Update changelog in docs/history.md**
  Add entry under next release section detailing the 27 terminal color schemes and contrast repairs.

- [ ] **Step 3: Run QA manifest linting**
  ```powershell
  cargo xtask qa lint
  ```

- [ ] **Step 4: Commit documentation, push, and comment on PR**
  ```powershell
  git add docs/
  git commit -m "docs: synchronize themes guide and history for 27 terminal color schemes (#207)"
  git push origin feature/issue-207-terminal-color-schemes
  ```
