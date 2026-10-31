# Split router.rs, wnd_proc.rs and macos_events/modal.rs under 1,000 lines (#108) — design

Date: 2026-11-01 · Issue: #108 · Branch: `feat/split-router-wndproc-108`

## 1. Why

As tracked in Issue #77, noriba maintains an architectural guideline keeping source files under ~1,000 lines ([#77](https://github.com/tablyrocks/noriba/issues/77)). Following v0.5.19 (#3 clickable links), three files crossed the 1,000-line threshold:

1. `crates/noriba-gui/src/app/input/router.rs`: grew from 1,040 to 1,091 lines.
2. `crates/noriba-gui/src/platform/windows/wnd_proc.rs`: grew from 1,054 to 1,121 lines.
3. `crates/noriba-gui/tests/macos_events/modal.rs`: grew from 984 to 1,038 lines.

Each oversized file must be decomposed behavior-neutrally without altering public entry points, invariants, or QA test reference paths.

## 2. Goals, Non-goals, and Invariants

### Goals
1. Reduce `router.rs`, `wnd_proc.rs`, and `macos_events/modal.rs` strictly under 1,000 lines (target ~850-950 lines each).
2. Maintain 100% behavioral neutrality: no runtime behavior, semantics, or public API paths may change.
3. Preserve all QA manifest item links (`docs/qa/*.toml`) and ensure `cargo xtask qa lint` passes cleanly.
4. Pass `cargo check-win`, `cargo check-mac`, and all workspace tests (`cargo test --workspace`).

### Non-goals
- Adding new user-facing features or shortcuts.
- Changing event handling or dispatch timing.
- Rewriting unrelated test files or modules that are tracked in separate items under #77.

### Invariants
- **Directive 3 & 5**: Single-line English commit messages, English comments, cross-platform compilation without broken `cfg` barriers.
- **Path stability**: `noriba_gui::app::input::router::InputRouter` and `WindowHandler` dispatcher paths remain identical from caller perspectives.
- **QA reference integrity**: Test paths cited by `docs/qa/links.toml` (`noriba-gui[test:macos_events]::modal::open_external_*`) remain valid via re-export.

## 3. Structural Decomposition Design

### 3.1 `tests/macos_events/modal.rs` (1,038 lines -> ~985 lines)
- **Problem**: Added `OpenExternal` modal sheet tests (v0.5.19 link dialogs) pushed the file over 1,000 lines.
- **Solution**:
  - Extract `OpenExternal` tests into child module `crates/noriba-gui/tests/macos_events/modal/open_external.rs`.
  - In `crates/noriba-gui/tests/macos_events/modal.rs`:
    - Declare `mod open_external; pub use open_external::*;`.
    - Expose necessary test helpers (`sheet_key`, `sheet_widget_point`, `top_modal_kind`) as `pub(super)`.
  - Result: `modal.rs` drops to ~987 lines; `links.toml` references remain completely intact.

### 3.2 `crates/noriba-gui/src/app/input/router.rs` (1,091 lines -> ~950 lines)
- **Problem**: Router handles mouse gestures, dragging, project cycling, keyboard routing, and link-click/hover bookkeeping.
- **Solution**:
  1. **Link Press Bookkeeping in `links.rs`**:
     - Move link press state machine helper methods into `crates/noriba-gui/src/app/input/links.rs` (e.g., handling link click consumption, link press state tracking, and cursor transition).
  2. **Project Cycling Extraction**:
     - Move `enum CycleDirection` and `struct ProjectCycle` along with cycle stepping / committing helpers into `crates/noriba-gui/src/app/input/project_cycle.rs` (or `router/project_cycle.rs`).
     - `InputRouter` delegates cycle state management to this helper.
  - Result: `router.rs` sheds ~140 lines, falling comfortably to ~950 lines with cohesive component boundaries.

### 3.3 `crates/noriba-gui/src/platform/windows/wnd_proc.rs` (1,121 lines -> ~850 lines)
- **Problem**: `wnd_proc.rs` contains the message loop, the `DispatchOp` enum (~95 lines), the monomorphized `set_dispatcher<H>` match (~280 lines), and the Win32 `wnd_proc` callback (~560 lines).
- **Solution**:
  - Extract `DispatchOp` and `set_dispatcher` into a sibling module `crates/noriba-gui/src/platform/windows/wnd_proc/dispatcher.rs` (or `crates/noriba-gui/src/platform/windows/dispatcher.rs`).
  - Alternatively, extract message handling arms (such as `WM_MOUSELEAVE`, `WM_KEYUP`, `WM_SYSKEYUP`, or IME query handlers) into helper functions within a sibling module `crates/noriba-gui/src/platform/windows/wnd_proc/handlers.rs`.
  - Extracting `DispatchOp` and `set_dispatcher` alone removes ~370 lines from `wnd_proc.rs`, cleanly separating the Win32 raw message decoding from the handler dispatch shim, bringing `wnd_proc.rs` to ~750-800 lines.
  - Re-export all necessary items (`DispatchOp`, `run_event_loop`, `register_handler`, `unregister_handler`, etc.) so `wnd_proc`'s callers in `platform/windows/mod.rs` experience zero API breakage.

## 4. Verification Strategy

1. **Static Analysis & Linting**:
   - `cargo xtask qa lint`: verifies QA manifest item references.
   - `cargo check-win`: ensures Windows MSVC target compiles without warnings.
   - `cargo check-mac`: ensures macOS Apple Silicon target compiles without warnings.
   - `cargo fmt --all --check`: ensures formatting compliance.
2. **Automated Testing**:
   - `cargo test -p noriba-gui --test input_router`: verify input router behavior.
   - `cargo test -p noriba-gui --test window_events_windows`: verify Windows window proc message routing.
   - `cargo test -p noriba-gui`: verify overall GUI unit and integration tests.
