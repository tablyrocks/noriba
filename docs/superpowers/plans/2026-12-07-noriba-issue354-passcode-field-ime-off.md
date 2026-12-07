# Passcode Field IME Off Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** While the passcode field of the New Project / Rename Project modal has the focus (reached by click, Tab or Shift+Tab), the OS IME is off on both OS. Keys typed in Japanese mode go in as direct (ASCII) input and are masked, and no preedit or candidate window ever shows the passcode.

**Architecture:** A pure predicate `Modal::wants_ime_off` (form is NewProject / RenameProject and `focused_ordinal == 1`) decides. `App::sync_ime_off` compares it with the value last applied (`App::ime_off_applied`) and calls the new `Window::set_ime_allowed(bool)` only on a change. On Windows that call is `ImmAssociateContextEx` on the top native modal window; on macOS it sets `allowedInputSourceLocales` on the top sheet's input context. Every focus change point calls the sync, plus a safety-net call before each render. As a guard, the IME routing drops any composition or commit while the predicate holds.

**Tech Stack:** Rust 1.98.1, `noriba-gui`, `windows =0.62.2` (`Win32_UI_Input_Ime`, already enabled), `objc2-app-kit 0.3.2` (`NSTextInputContext`, `NSAllRomanInputSourcesLocaleIdentifier`, default features).

**Spec:** [`docs/superpowers/specs/2026-12-07-noriba-issue354-passcode-field-ime-off-design.md`](../specs/2026-12-07-noriba-issue354-passcode-field-ime-off-design.md)

**Security Review:** Not Required. Review still checks two points: an IME event received while the IME is off reaches neither the passcode field nor the PTY, and no path draws a preedit in the passcode field.

**Issue / branch:** #354, `fix/354-passcode-field-ime` (already created, Issue In Progress).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages ending with `(#354)`, English comments.
- Source file size limit: ~1,000 lines (#77). `state/modal/mod.rs` (980), `platform/macos/window.rs` (984), `tests/macos_events/modal.rs` (987) and `platform/windows/mod.rs` (1,630, already over) take no new bodies: new code goes to the files named below.
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings. macOS-only steps are run by the `mac` role over the noriba bus (`noriba-messaging`), following the peer-check style: build the pushed commit and run the named tests.
- Tests are hermetic: `App::new_test_app`, hidden test windows, `FakePty`. No real IME is needed by any automated test.
- Preserve every existing comment and docstring (Directive 2).

---

## Phase 1: Foundation

### Task 1: `Modal::wants_ime_off` predicate + draft PR

**Files:**
- Modify: `crates/noriba-gui/src/state/modal/project_crud.rs` (85 lines; the `impl Modal` with the project constructors)
- Create: `crates/noriba-gui/src/app/tests/passcode_ime.rs`
- Modify: `crates/noriba-gui/src/app/tests/mod.rs` (add `mod passcode_ime;` in alphabetical order)

**Interfaces:**
- Produces: `impl Modal { pub fn wants_ime_off(&self) -> bool }`. True only for `ModalForm::NewProject` / `ModalForm::RenameProject` with `focused_ordinal == 1`. It never reads `AppState::focused_widget`.

- [x] **Step 1: Write failing unit tests** in `passcode_ime.rs`:
  - `new_project_wants_the_ime_off_only_on_the_passcode_field`: `Modal::new_project()`; false at ordinal 0; after `focus_next()` (ordinal 1) true; after another `focus_next()` (Create button) false; after `focus_prev()` back to 1 true.
  - `rename_project_wants_the_ime_off_on_the_passcode_field`: `Modal::rename_project(pid, "p", &ProjectPasscode::None)` (use the variant the constructor accepts for "no passcode"; check `state/project.rs`), same checks.
  - `other_modals_never_want_the_ime_off`: `Modal::delete_project(..)` / `Modal::exit_app(1)` with `focused_ordinal = 1` are false.
- [x] **Step 2: Run to verify failure**: `cargo test -p noriba-gui --lib passcode_ime` (compile error: no method `wants_ime_off`).
- [x] **Step 3: Implement** `wants_ime_off` in `project_crud.rs` with a doc comment: `/// #354: the passcode field is focused, so the OS IME must be off (as in a Win32 ES_PASSWORD edit or an NSSecureTextField).`
- [x] **Step 4: Run the tests and the cross-target check**: `cargo test -p noriba-gui --lib passcode_ime`, `cargo check-win`, `cargo fmt --all --check`.
- [x] **Step 5: Commit, push and create the draft PR**
  Commit: `feat(gui): tell when the project modal's passcode field wants the IME off (#354)`
  Push: `git push -u origin fix/354-passcode-field-ime`
  Draft PR: `gh pr create --draft --title "UI: turn the IME off while the project modal's passcode field has the focus" --body-file -` with a body starting `Closes #354.`, then one paragraph on the cause (click → `ModalPasscodeField` is no IME target; Tab → plain-text preedit in a masked field), then links to the spec and this plan.

---

## Phase 2: Platform

### Task 2: `Window::set_ime_allowed` on Windows

**Files:**
- Create: `crates/noriba-gui/src/platform/windows/ime_gate.rs`
- Modify: `crates/noriba-gui/src/platform/windows/mod.rs` (only `mod ime_gate;` and a 4-line `Window::set_ime_allowed` that forwards to it with `self.ime_hwnd()`)
- Test: `crates/noriba-gui/tests/modal_window_lifecycle.rs` (198 lines)

**Interfaces:**
- Produces: `impl Window { pub fn set_ime_allowed(&self, allowed: bool) }` (Windows), and `pub(super) fn set_ime_allowed(hwnd: HWND, allowed: bool)` in `ime_gate.rs`. Off: `ImmAssociateContextEx(hwnd, HIMC::default(), 0)`. On: `ImmAssociateContextEx(hwnd, HIMC::default(), IACE_DEFAULT)`. A failed call is logged at `debug` and ignored.

- [x] **Step 1: Write the failing test** `the_ime_is_off_on_the_modal_window_until_allowed_again`: `Window::create_test()`, `set_modal_surfaces(vec![spec(1, 400.0, 300.0)], None)`, `let modal = main.modal_surface_hwnd(0)`. Assert that `ImmGetContext(modal)` is valid (release it). `main.set_ime_allowed(false)` → `ImmGetContext(modal).is_invalid()`. `main.set_ime_allowed(true)` → valid again. Release every context obtained and close the surfaces at the end.
- [x] **Step 2: Run to verify failure**: `cargo test -p noriba-gui --test modal_window_lifecycle the_ime_is_off` (no method).
- [x] **Step 3: Implement** `ime_gate.rs` (module doc: `//! #354: turning the IMM32 IME off for a window while a masked field has the focus.`) and the `Window` wrapper.
- [x] **Step 4: Run the test and the checks**: the test above, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push and comment on the PR**
  Commit: `feat(gui): let a Windows window turn its IME off and on (#354)`
  Push: `git push origin fix/354-passcode-field-ime`, then `gh pr comment` with the test result.

### Task 3: `Window::set_ime_allowed` on macOS (run by the `mac` role)

**Files:**
- Create: `crates/noriba-gui/src/platform/macos/ime_gate.rs` (an `impl Window` block)
- Modify: `crates/noriba-gui/src/platform/macos/mod.rs` (`mod ime_gate;`), and `platform/macos/window.rs` only to widen `fn view` to `pub(super) fn view` if the new file needs it
- Create: `crates/noriba-gui/tests/macos_events/modal_passcode.rs`
- Modify: `crates/noriba-gui/tests/macos_events/main.rs` (register `mod modal_passcode;` and its test in the same table as the other modules)

**Interfaces:**
- Produces: `impl Window { pub fn set_ime_allowed(&self, allowed: bool) }` (macOS). It targets `top_sheet_view()`, or else `view()`, the same view as `cancel_ime_composition`. Off: `discardMarkedText()`, then `setAllowedInputSourceLocales(Some(&NSArray::from_retained_slice(&[NSAllRomanInputSourcesLocaleIdentifier.copy()])))`. On: `setAllowedInputSourceLocales(None)`. A headless window does nothing.

- [x] **Step 1: Write the failing test** `mev047_the_passcode_sheet_allows_only_roman_input_sources`: open New Project with Cmd+N (`open_new_project` style helper copied locally), then `h.with_app(|app| app.window().set_ime_allowed(false))`. The sheet view's `inputContext().allowedInputSourceLocales()` must equal `[NSAllRomanInputSourcesLocaleIdentifier]`. After `set_ime_allowed(true)` it must be `None`.
- [x] **Step 2: Ask the `mac` role** (`noriba-cli msg send --to mac`) to pull the pushed commit, run `cargo test -p noriba-gui --test macos_events -- modal_passcode::` and confirm the failure (no method). Also ask it to check, by hand with ATOK / Kotoeri in Japanese mode, whether typing into the sheet switches to Roman input at once after the call. Spec §5.3 leaves this open; if the switch is not immediate, add `context.deactivate(); context.activate();` after the setter in Step 3.
- [x] **Step 3: Implement** `ime_gate.rs` (module doc as in Task 2, naming `allowedInputSourceLocales` and `NSSecureTextField`).
- [x] **Step 4: The `mac` role runs** the test, `cargo check-mac` and `cargo clippy` for macOS. Windows host: `cargo check-mac`.
- [x] **Step 5: Commit, push and comment on the PR**
  Commit: `feat(gui): let a macOS window limit its sheet to Roman input sources (#354)`
  Push, then `gh pr comment` with the `mac` role's result.

---

## Phase 3: App wiring

### Task 4: `App::sync_ime_off` at every focus change

**Files:**
- Create: `crates/noriba-gui/src/app/input/ime_gate.rs` (`impl App`; register in `app/input/mod.rs`)
- Modify: `crates/noriba-gui/src/app/mod.rs` (field `ime_off_applied: bool`, initialised `false` in every constructor, including `lifecycle/test_support.rs`)
- Modify: `crates/noriba-gui/src/app/input/keyboard.rs` (`set_focused_widget`: call the sync on both the early-return path and the end)
- Modify: `crates/noriba-gui/src/app/modal_ops.rs` (after `focus_prev` / `focus_next` in `route_key_to_modal`; at the end of `push_modal`, `pop_modal` and the non-top branch of `remove_modal_at`)
- Modify: `crates/noriba-gui/src/app/render.rs` (one call at the start of `render`)
- Test: `crates/noriba-gui/src/app/tests/passcode_ime.rs`

**Interfaces:**
- Consumes: `Modal::wants_ime_off` (Task 1), `Window::set_ime_allowed` (Tasks 2, 3).
- Produces:
  - `pub(in crate::app) fn ime_should_be_off(&self) -> bool`: true when `modal_stack.last()` exists and `wants_ime_off()`.
  - `pub(in crate::app) fn sync_ime_off(&mut self)`. On a change to off, it first drops the field's preedit (`TextField::on_composition_cancel` on the focused modal field), sets `self.composition = None` and calls `cancel_imm32_composition()`. It then calls `self.window().set_ime_allowed(!off)` and stores the new value.
  - `#[doc(hidden)] pub fn test_ime_off_applied(&self) -> bool`.

- [x] **Step 1: Write failing tests** (`App::new_test_app()`):
  - `clicking_the_passcode_field_turns_the_ime_off_and_the_name_field_back_on`: `push_modal(Modal::new_project())`, `dispatch(WidgetAction::ModalFocusPasscodeField)` → `test_ime_off_applied()`; `dispatch(WidgetAction::ModalFocusTextField)` → not.
  - `tab_and_shift_tab_turn_the_ime_off_and_on`: route `VK_TAB` through `dispatch_key_maybe_modal(VK_TAB, KeyMods::default(), None)` → off; again (Create button) → on; Shift+Tab back → off.
  - `closing_the_modal_on_the_passcode_field_turns_the_ime_back_on`: focus the passcode field, `close_top_modal_cancel()`, then drive the closing animation to the end as the existing modal tests do (find the helper in `app/tests/`, e.g. the one used by `passcode_dialog.rs::confirm_and_settle`) → not off.
  - `the_rename_modal_behaves_the_same`: `Modal::rename_project(..)` + click → off.
- [x] **Step 2: Run to verify failure**: `cargo test -p noriba-gui --lib passcode_ime`.
- [x] **Step 3: Implement** the field, `ime_gate.rs`, and the calls listed under Files. Comment each call site with one line naming #354.
- [x] **Step 4: Run** `cargo test -p noriba-gui --lib passcode_ime`, `cargo test -p noriba-gui --lib`, the modal integration tests `cargo test -p noriba-gui --test modal_input_routing --test modal_focus_trap --test modal_lifecycle --test modal_project_crud`, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push and comment on the PR**
  Commit: `fix(gui): turn the IME off while the project modal's passcode field has the focus (#354)`

### Task 5: Drop IME input that arrives while the IME should be off

**Files:**
- Modify: `crates/noriba-gui/src/app/input/keyboard.rs` (`on_widget_ime_composition_with_clauses`, `on_widget_ime_result`, `on_widget_ime_end`, `update_composition_with_clauses`, `commit_composition`)
- Modify: `crates/noriba-gui/src/app/input/remote_input_ime.rs` only if the macOS path enters through `text_field_ime_update` without passing the functions above (check `platform/macos/event_loop/host.rs:273-316`)
- Test: `crates/noriba-gui/src/app/tests/passcode_ime.rs`

**Interfaces:**
- Consumes: `App::ime_should_be_off` (Task 4).
- Produces: at the top of each listed entry point, `if self.ime_should_be_off() { self.cancel_imm32_composition(); return; }`. `on_widget_ime_end` only cancels the field's preedit.

- [x] **Step 1: Write failing tests**:
  - `an_ime_composition_on_the_passcode_field_is_dropped`: after a click on the passcode field (and, in a second case, after Tab), `on_widget_ime_composition("あ".into(), vec![], 1)` leaves the passcode field's `ime` as `None` and its `text` empty.
  - `an_ime_commit_on_the_passcode_field_is_dropped_and_reaches_no_terminal`: `on_widget_ime_result("あ".into())` leaves the field empty, and the active terminal's `FakePty` outgoing bytes are unchanged (use the FakePty helpers of `app/tests/`).
  - `direct_typing_still_fills_the_passcode_field`: `dispatch_key_maybe_modal(0, KeyMods::default(), Some('a'))` and `Some('b')` → the passcode field's `text == "ab"`.
  - `the_name_field_still_takes_ime_input`: ordinal 0, `on_widget_ime_result("あ")` → the name field's `text == "あ"`.
- [x] **Step 2: Run to verify failure** (the Tab case of the first test fails today: the preedit lands in the field).
- [x] **Step 3: Implement** the guards with a one-line comment each (`// #354: the IME is off on the passcode field; nothing composed may land or show there.`).
- [x] **Step 4: Run** `cargo test -p noriba-gui --lib`, `cargo test -p noriba-gui --test ime_modal_smoke --test ime_marked_state`, `cargo check-win`, `cargo check-mac`. Ask the `mac` role to run `cargo test -p noriba-gui --test macos_events -- modal::` (the existing sheet IME tests MEV-020 and others must still pass).
- [x] **Step 5: Commit, push and comment on the PR**
  Commit: `fix(gui): drop IME input that reaches the passcode field while the IME is off (#354)`

---

## Phase 4: Records and verification

### Task 6: QA manifest, invariant, ADR

**Files:**
- Modify: `docs/qa/ime.toml` (IME-013 automated: the App tests of Tasks 4-5 and the Windows test of Task 2; IME-014 manual, `reason = "real-ime"`, both OS: ATOK in Japanese mode, click / Tab into the passcode field, type `abc` → `•••` with no preedit or candidates, the name field still converts)
- Modify: `docs/qa/macos-events.toml` (MEV-047 → `noriba-gui[test:macos_events]::modal_passcode::mev047_the_passcode_sheet_allows_only_roman_input_sources`)
- Modify: `.agents/rules/invariants.md` (Modals or Input section: one bullet saying the OS IME is off while a masked modal field has the focus, decided by `Modal::wants_ime_off` and applied only through `App::sync_ime_off`)
- Create: `docs/adr/0035-masked-field-turns-the-ime-off.md` (English, README format, linking the spec; Alternatives = spec §3 A / C / D)
- Modify: `docs/adr/README.md` (index row for 0035)

- [x] **Step 1: Write the rows**, copying the field layout of the neighbouring items (`introduced = "v0.13.1"`, provisional like WEV-024).
- [x] **Step 2: Run** `cargo xtask qa lint` and fix every complaint.
- [x] **Step 3: Write the invariant bullet, the ADR and its index row.**
- [x] **Step 4: Ask 洋一郎さん to approve the rewritten Issue #354 body** (Items for approach B), then `gh issue edit 354 --body-file -`.
- [x] **Step 5: Commit, push and comment on the PR**
  Commit: `docs: record the passcode field IME rule in QA, invariants and ADR 0035 (#354)`

### Task 7: Whole-branch verification and Ready for review

- [x] **Step 1: Windows**: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`, `cargo test --workspace` (aggregate with the awk one-liner from memory; compare with the last baseline), `cargo xtask qa run --gates lint,build,test,link`.
- [x] **Step 2: macOS (`mac` role)**: `cargo check-mac`, `cargo test -p noriba-gui --test macos_events`, `cargo test -p noriba-gui --lib passcode_ime`.
- [x] **Step 3: Real-machine check by 洋一郎さん on Windows** (IME-014): click into the passcode field with ATOK in Japanese mode and type. A manual check is not a completion gate, but this bug was found by hand, so the PR records the result. Done 2026-12-07 on Windows (ATOK) and on macOS (the input source switches to Roman at once; no `deactivate()` / `activate()` needed).
- [x] **Step 4: Whole-branch code review** (`superpowers:requesting-code-review`), with the two Security Review points in the header, then fix the findings.
- [x] **Step 5: `noriba-doc-sync`**: update the docs that change, then mark the PR Ready for review and wait for 洋一郎さん's merge. Clean up the subagents and stray test processes (never touch 洋一郎さん's `noriba.exe`).
