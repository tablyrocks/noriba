# Split router.rs, wnd_proc.rs and macos_events/modal.rs under 1,000 lines (#108) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Decompose `crates/noriba-gui/tests/macos_events/modal.rs`, `crates/noriba-gui/src/app/input/router.rs`, and `crates/noriba-gui/src/platform/windows/wnd_proc.rs` strictly under 1,000 lines behavior-neutrally.

**Architecture:** Preserve all public entry point paths and QA manifest test references. Decompose coherent helper logic into child/sibling modules (`modal/open_external.rs`, `app/input/project_cycle.rs` + `links.rs` helpers, `platform/windows/wnd_proc/dispatcher.rs`).

**Tech Stack:** Rust 1.98.1, `noriba-gui` crate, Win32 API (`windows =0.62.2`), AppKit test harness (`objc2`).

**Spec:** `docs/superpowers/specs/2026-11-01-noriba-split-router-wndproc-108-design.md`

## Global Constraints

- Branch: `feat/split-router-wndproc-108`; commits end with `(#108)`.
- English single-line commit messages and source comments (Directive 3); preserve all existing comments.
- Zero behavior changes: all tests must pass before and after each task.
- `cargo check-win` and `cargo check-mac` pass without warnings.
- `cargo xtask qa lint` passes without errors.
- Line counts of target files strictly < 1,000 lines.

---

### Task 1: Split `tests/macos_events/modal.rs`

**Files:**
- Create: `crates/noriba-gui/tests/macos_events/modal/open_external.rs`
- Modify: `crates/noriba-gui/tests/macos_events/modal.rs`

- [x] **Step 1: Verify extraction of OpenExternal tests into `modal/open_external.rs`**
  Ensure `open_external_sheet`, `open_external_enter_is_cancel_and_opens_nothing`, and `open_external_open_button_opens_the_url` are cleanly isolated in `open_external.rs`.
  Re-export them in `modal.rs` via `mod open_external; pub use open_external::*;`.
  Make `sheet_key`, `sheet_widget_point`, `top_modal_kind` visible as `pub(super)` for `open_external.rs`.

- [x] **Step 2: Verify line count and QA link integrity**
  Check line count of `modal.rs` (< 1,000 lines).
  Run `cargo xtask qa lint` to verify that `docs/qa/links.toml` test paths resolve cleanly.

- [x] **Step 3: Type-check and run tests**
  Run `cargo check-win`
  Run `cargo check-mac`

- [x] **Step 4: Commit changes**
  Commit with message: `test(gui): split OpenExternal sheet tests into modal/open_external.rs (#108)`

---

### Task 2: Split `crates/noriba-gui/src/app/input/router.rs`

**Files:**
- Create: `crates/noriba-gui/src/app/input/project_cycle.rs`
- Create: `crates/noriba-gui/src/app/input/char_input.rs`
- Modify: `crates/noriba-gui/src/app/input/links.rs`
- Modify: `crates/noriba-gui/src/app/input/router.rs`
- Modify: `crates/noriba-gui/src/app/input/mod.rs`

- [x] **Step 1: Extract project cycling logic into `app/input/project_cycle.rs`**
  Move `CycleDirection`, `ProjectCycle`, and cycling state management methods (`step`, `on_key_up`) into `project_cycle.rs`.
  Integrate with `InputRouter` so `self.cycling_project` delegates smoothly.

- [x] **Step 2: Streamline link press bookkeeping into `app/input/links.rs`**
  Provide helper methods in `links.rs` to encapsulate link click / release state handling so `router.rs` does not repeat redundant boilerplate.

- [x] **Step 3: Verify line count and tests**
  Check `router.rs` line count (< 1,000 lines, target ~950 lines).
  Run `cargo check-win` and `cargo check-mac`.
  Run `cargo test -p noriba-gui --test input_router`.

- [x] **Step 4: Commit changes**
  Commit with message: `refactor(gui): extract project cycling and link press helpers from router.rs (#108)`

---

### Task 3: Split `crates/noriba-gui/src/platform/windows/wnd_proc.rs`

**Files:**
- Create: `crates/noriba-gui/src/platform/windows/wnd_proc/dispatcher.rs` (or sibling module)
- Modify: `crates/noriba-gui/src/platform/windows/wnd_proc.rs`
- Modify: `crates/noriba-gui/src/platform/windows/mod.rs` (if necessary)

- [ ] **Step 1: Extract `DispatchOp` and `set_dispatcher` into `dispatcher.rs`**
  Move `DispatchOp` enum and the dispatcher trampoline `set_dispatcher<H: WindowHandler>` into `crates/noriba-gui/src/platform/windows/wnd_proc/dispatcher.rs` (or `crates/noriba-gui/src/platform/windows/dispatcher.rs`).
  Re-export public items in `wnd_proc.rs` so callers see no change.

- [ ] **Step 2: Verify line count and tests**
  Check `wnd_proc.rs` line count (< 1,000 lines, target ~800 lines).
  Run `cargo check-win`.
  Run `cargo test -p noriba-gui --test window_events_windows`.

- [ ] **Step 3: Commit changes**
  Commit with message: `refactor(gui): extract DispatchOp and dispatcher trampoline from wnd_proc.rs (#108)`

---

### Task 4: Full cross-platform verification and manifest lint

- [ ] **Step 1: Verify all file line counts**
  Verify that `router.rs`, `wnd_proc.rs`, and `macos_events/modal.rs` are all strictly < 1,000 lines.

- [ ] **Step 2: Run all checks and tests**
  Run `cargo fmt --all --check`
  Run `cargo check-win`
  Run `cargo check-mac`
  Run `cargo xtask qa lint`
  Run `cargo test --workspace`
