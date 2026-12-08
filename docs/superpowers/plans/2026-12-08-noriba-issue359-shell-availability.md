# Windows Shell Availability Detection Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** On Windows, probe whether PS 5 / PS 7 / WSL are available off the UI thread, grey out missing shells in the picker with a reason, and show every failed terminal start (picker, restore, first run) in a new Notice modal instead of only logging it.

**Architecture:** A pure `ShellAvailability` value lives in `state::shell_choice` and is carried by the ShellPicker modal form. A `ShellProbe` trait (Windows: PATH + `Lxss` registry, never starting a process; other OSes: nothing) runs on a `noriba-shell-probe` worker thread modelled on `passcode_store::StoreWorker`; the App asks for a probe at boot and on each picker open and applies results once per frame. A new `ModalForm::Notice` (one OK button, wrapped body) is queued in `App.pending_notices` and pushed when no modal is open.

**Tech Stack:** Rust 1.98.1, `noriba-gui`, `windows =0.62.2` (`Win32_System_Registry`, already enabled), `noriba-gallery::target_wrap`.

**Spec:** [`docs/superpowers/specs/2026-12-08-noriba-issue359-shell-availability-design.md`](../specs/2026-12-08-noriba-issue359-shell-availability-design.md)

**Security Review:** Not Required (the probe starts no process and reads only PATH and HKCU; launch argv and environment are unchanged).

**Issue:** #359 — commit messages end with `(#359)`, the PR body starts with `Closes #359.`

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages and English comments; keep existing comments and doc comments.
- Source file size limit: ~1,000 lines (#77). `state/modal/mod.rs` is 980 lines today: new modal code goes into `state/modal/notice.rs` and `state/modal/shell_picker.rs`, never into `mod.rs` beyond match arms; if `mod.rs` still passes 1,000, move the ShellPicker arm of `build_form_view` into `shell_picker.rs` (behaviour-neutral).
- Both `cargo check-win` and `cargo check-mac` pass with zero warnings; `cargo fmt --all --check`.
- Hermetic tests: no test reads the real PATH or registry through the App (the App gets a `FakeProbe`); no real shell is started by a new test (fake spawn seam).
- No `#[allow(dead_code)]` to silence new code: wire each piece in the task that adds it or test it.
- Spec refinement (recorded here, tell 洋一郎さん in the PR): spec §5.3 says "when a modal is open, only log". This plan queues the Notice and shows it as soon as the modal stack is empty instead, which is strictly more visible and uses one code path for spawn and boot failures.

---

## Phase 1: Pure core

### Task 1: `ShellAvailability` value + Draft PR

**Files:**
- Create: `crates/noriba-gui/src/state/shell_choice/availability.rs`
- Modify: `crates/noriba-gui/src/state/shell_choice/mod.rs` (`mod availability; pub use availability::ShellAvailability;`)
- Test: `crates/noriba-gui/src/state/shell_choice/tests/shell_availability_tests.rs` (+ `mod` line in `tests/mod.rs`)

**Interfaces:**
- Produces:
```rust
/// Which shells this PC can start, from the last probe (#359). `None` = not
/// probed yet, treated as available. Not the same as
/// `ShellChoice::is_available`, which is per OS (settings carried between
/// OSes); this one is per machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ShellAvailability {
    pub ps5: Option<bool>,
    pub ps7: Option<bool>,
    /// At least one WSL distribution is registered.
    pub wsl: Option<bool>,
}
impl ShellAvailability {
    pub fn is_available(&self, shell: NewTerminalShell) -> bool;   // LoginShell: always true
    pub fn is_known_missing(&self, shell: NewTerminalShell) -> bool; // Some(false) only
    /// One picker note per missing shell, in picker order.
    pub fn picker_notes(&self) -> Vec<&'static str>;
}
pub const PS5_MISSING_NOTE: &str = "PS 5 (powershell.exe) was not found.";
pub const PS7_MISSING_NOTE: &str = "PS 7 (pwsh.exe) was not found on PATH.";
pub const WSL_MISSING_NOTE: &str = "WSL has no Linux distribution installed.";
```

- [ ] **Step 1: Write failing tests**: default is available for all four `NewTerminalShell`s; `ps7: Some(false)` makes only Ps7 unavailable and `is_known_missing`; `ps7: None` is available and not known missing; `picker_notes` with ps7 + wsl missing returns `[PS7_MISSING_NOTE, WSL_MISSING_NOTE]` in that order; all `Some(true)` gives no notes; `LoginShell` is always available.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib shell_availability` and see it fail to compile.
- [ ] **Step 3: Implement** the struct and methods (match on `NewTerminalShell`, `unwrap_or(true)`).
- [ ] **Step 4: Run** the tests, then `cargo check-win` and `cargo check-mac`. Until Task 5 uses it, the type is only used by tests: make it `pub` (library surface) so no dead-code warning arises.
- [ ] **Step 5: Commit and create the Draft PR**
  Commit: `feat(gui): add ShellAvailability for per-machine shell presence (#359)`
  Push: `git push -u origin feature/issue-359-shell-availability`
  Draft PR: `gh pr create --draft --title "Windows: detect installed shells and show a shell that cannot start (#359)" --body "Closes #359. ..."` (body: spec link, plan link, task checklist, the spec refinement from Global Constraints).

### Task 2: Windows probe (PATH search + WSL registry)

**Files:**
- Create: `crates/noriba-gui/src/shell_probe/mod.rs` (trait, `FakeProbe`, `NullProbe`, `pub mod worker;` in Task 3)
- Create: `crates/noriba-gui/src/shell_probe/path_search.rs` (pure, all OSes)
- Create: `crates/noriba-gui/src/platform/windows/shell_probe.rs` (`WindowsShellProbe`)
- Modify: `crates/noriba-gui/src/platform/windows/wsl_registry.rs` (`count_distributions`), `platform/windows/mod.rs` (module + `pub use`), `src/lib.rs` (`pub mod shell_probe; // #359`)

**Interfaces:**
- Produces:
```rust
pub trait ShellProbe: Send {
    fn probe(&mut self) -> ShellAvailability;
}
/// Tests: returns `answer`, counts calls, optionally panics on call N.
pub struct FakeProbe { pub answer: ShellAvailability, pub calls: Arc<AtomicUsize>, pub panic_on_call: Option<usize> }
/// macOS / other OSes: nothing to probe.
pub struct NullProbe;
/// `exe` found in one of the `;`-separated `path_var` folders, by `exists`.
pub fn find_on_path(exe: &str, path_var: &OsStr, exists: &dyn Fn(&Path) -> bool) -> bool;
#[cfg(windows)] pub struct WindowsShellProbe;
#[cfg(windows)] pub(crate) fn count_distributions() -> usize; // in wsl_registry.rs
```

- [ ] **Step 1: Write failing tests** for `find_on_path` (pure, run on both OSes; build `path_var` with `;` explicitly, not `std::env::join_paths`): finds `pwsh.exe` in the second folder; ignores empty entries (`"C:\\a;;C:\\b"`); strips surrounding `"` from a folder (`"\"C:\\Program Files\\PowerShell\\7\""`); returns false for an empty PATH; `exists` is called with `<dir>\pwsh.exe` (record calls). For `NullProbe` / `FakeProbe`: `NullProbe.probe() == ShellAvailability::default()`; `FakeProbe` returns its answer and bumps `calls`.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib shell_probe` and see it fail.
- [ ] **Step 3: Implement**
  - `find_on_path`: `path_var.to_string_lossy().split(';')`, trim, trim `"`, skip empty, `Path::new(dir).join(exe)`, `exists(&p)`.
  - `WindowsShellProbe::probe`: `let exists = |p: &Path| std::fs::symlink_metadata(p).is_ok();` — **not** `Path::exists`/`metadata`: the Store PS 7 `pwsh.exe` is an App Execution Alias reparse point that `metadata` cannot follow (comment this). PS 5: `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe` (`std::env::var_os("SystemRoot")`, default `C:\Windows`) or `find_on_path("powershell.exe", ..)`. PS 7: `find_on_path("pwsh.exe", ..)`. WSL: `count_distributions() > 0`. All three `Some(..)`.
  - `count_distributions`: `RegOpenKeyExW(HKEY_CURRENT_USER, LXSS, 0, KEY_READ)`, loop `RegEnumKeyExW` until `ERROR_NO_MORE_ITEMS`, for each subkey name call the existing `read_string(&format!(r"{LXSS}\{name}"), "DistributionName")` and count non-empty; `RegCloseKey`. Missing `Lxss` key → 0. Keep the pure part testable: `count_named(names: impl IntoIterator<Item = String>, name_of: impl Fn(&str) -> Option<String>) -> usize` with a unit test (empty name and `None` are not counted), mirroring `parse_lxss`.
- [ ] **Step 4: Run** tests, `cargo check-win`, `cargo check-mac`. Quick manual sanity on this Windows host (not a test): a throwaway `#[test] #[ignore]` is NOT added; instead run `cargo test -p noriba-gui --lib shell_probe` only. Real-machine checks happen in Task 9.
- [ ] **Step 5: Commit, push, post review comment**
  Commit: `feat(gui): probe PS 5 / PS 7 on PATH and WSL distributions in the registry (#359)`
  Push and `gh pr comment <PR> --body "<task 2 review verdict>"`.

### Task 3: Probe worker thread

**Files:**
- Create: `crates/noriba-gui/src/shell_probe/worker.rs`

**Interfaces:**
- Consumes: `ShellProbe`, `ShellAvailability`.
- Produces:
```rust
pub struct ProbeWorker { /* jobs: Option<Sender<()>>, rx: Receiver<ShellAvailability>, in_flight: Arc<AtomicBool>, queued: Arc<AtomicBool> */ }
impl ProbeWorker {
    /// Spawn thread "noriba-shell-probe"; `wake` after every result.
    pub fn spawn(probe: Box<dyn ShellProbe>, wake: WakeFn) -> Self;
    /// Ask for a probe. While one is running, at most one more is queued.
    pub fn request(&self);
    /// Newest finished result, if any (drains older ones; non-blocking).
    pub fn try_latest(&self) -> Option<ShellAvailability>;
    /// No probe running or queued (tests).
    pub fn is_idle(&self) -> bool;
}
```

- [ ] **Step 1: Write failing tests** (with `FakeProbe`, a counting `wake`, and a bounded poll loop on `is_idle()` with a 5 s deadline, like `passcode_store` worker tests): one `request` → `try_latest() == Some(answer)` and wake called once; 10 rapid `request`s → probe called at most 2 times; after a probe panics (`panic_on_call: Some(1)`) a later `request` still yields a result (`ShellAvailability::default()` once broken) and `is_idle()` returns to true; a worker whose thread could not start never panics on `request` (construct via an internal `without_thread` constructor used only by the test).
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib shell_probe::worker` → fail.
- [ ] **Step 3: Implement**: mpsc job channel of `()`; `request`: if `in_flight` was false set it and send; else set `queued`. Thread loop: `recv`, run `catch_unwind(AssertUnwindSafe(|| probe.probe()))` (after a panic set `broken` and answer `default()` from then on; log `tracing::warn!("the shell probe panicked; shells now count as available")`), send, `wake()`, then if `queued.swap(false)` run again, else clear `in_flight`. `try_latest` loops `try_recv` and keeps the last. Dropping never joins.
- [ ] **Step 4: Run** tests (repeat 5×: `for i in 1 2 3 4 5; do cargo test -p noriba-gui --lib shell_probe::worker -q || break; done`), `cargo check-win`, `cargo check-mac`.
- [ ] **Step 5: Commit, push, post review comment**
  Commit: `feat(gui): run the shell probe on its own worker thread (#359)`

### Task 4: `ModalForm::Notice`

**Files:**
- Create: `crates/noriba-gui/src/state/modal/notice.rs` (constructor, body wrap, height, tests)
- Modify: `crates/noriba-gui/src/state/modal/mod.rs` (variant + match arms only: `kind_name` "Notice", `initial_focus`/`focused_widget_id` → `ModalPrimaryButton`, `focusable_count` 1, `build_form_view` like About with label "OK", `desired_size` via `notice::desired_height`, `title` from the form, `body_lines` from the form)
- Modify: `crates/noriba-gui/src/app/modal_ops.rs` (the two `ModalForm::About { .. } => self.close_top_modal_cancel()` arms gain `| ModalForm::Notice { .. }`)

**Interfaces:**
- Produces:
```rust
// ModalForm
Notice { title: String, lines: Vec<String> },
impl Modal {
    /// One OK button; Esc / Enter / OK / scrim close it.
    pub fn notice(title: impl Into<String>, paragraphs: &[String]) -> Self;
}
/// Body width in cells: the Notice body is drawn in mono (`mono_from: Some(0)`), like the open-target lines.
pub const NOTICE_LINE_CELLS: usize = noriba_gallery::target_wrap::TARGET_LINE_CELLS; // 44
pub const NOTICE_MAX_LINES: usize = 14;
```
`Modal::notice` wraps each paragraph with a Notice-local word-aware `wrap_paragraph` (break at the last space or after a wide character within `NOTICE_LINE_CELLS`, cell cut for a longer token, more than 6 lines → first 3, `…`, last 2; amended in Task 4 review rounds, see the SDD ledger) and caps the total at `NOTICE_MAX_LINES` (last kept line becomes `…`); height = `confirm_height(lines.len())`.

- [ ] **Step 1: Write failing tests** in `notice.rs`: a short paragraph is one line; a 200-char error wraps to ≤ 6 lines each ≤ `NOTICE_LINE_CELLS` cells; a full line of cells fits the body width in mono; 20 paragraphs cap at 14 lines ending in `…`; `kind_name() == "Notice"`; `scrim_close_ok`; `focusable_count() == 1`; `handle_modal_key` Esc → `Cancel`, Enter → `Confirm`; the built view has exactly one button labelled `OK` with `WidgetId::ModalPrimaryButton`; desired height grows with line count and is ≥ 200.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib modal::notice` → fail.
- [ ] **Step 3: Implement**; in `modal_ops.rs` make `confirm_top_modal` (Enter / OK, line ~576) and the primary-click path (line ~688) close a Notice the same way they close About. Check the Windows native modal window and macOS sheet code need no per-form arm (`grep -rn "ModalForm::About" crates/noriba-gui/src/platform` must stay empty); if an exhaustive match elsewhere fails to compile, add the Notice arm next to About.
- [ ] **Step 4: Run** tests, `wc -l crates/noriba-gui/src/state/modal/mod.rs` (≤ ~1,000, else apply the split from Global Constraints), `cargo check-win`, `cargo check-mac`.
- [ ] **Step 5: Commit, push, post review comment**
  Commit: `feat(gui): add a Notice modal with one OK button (#359)`

### Task 5: Picker greys out missing shells

**Files:**
- Modify: `crates/noriba-gui/src/state/modal/mod.rs` (`ShellPicker { last_spawned, availability: ShellAvailability }`; `focus_next`/`focus_prev` call a skip helper; `desired_size` ShellPicker arm uses `shell_picker::desired_height`; view arm delegates to `shell_picker::form_view`)
- Modify: `crates/noriba-gui/src/state/modal/shell_picker.rs`
- Modify: `crates/noriba-gui/src/widget_tree/node.rs` (`ModalFormView::ShellPicker` gains `notes: Vec<String>`), `crates/noriba-gui/src/widget_tree/draw/modal.rs` (draw notes)

**Interfaces:**
- Consumes: `ShellAvailability` (Task 1).
- Produces:
```rust
impl Modal {
    pub fn shell_picker(last_spawned: Option<NewTerminalShell>) -> Self; // unchanged: default availability
    pub fn shell_picker_with(last_spawned: Option<NewTerminalShell>, availability: ShellAvailability) -> Self;
    /// New probe result while open; moves focus off a now-disabled button.
    pub fn set_shell_availability(&mut self, availability: ShellAvailability);
    /// The availability of an open ShellPicker, `None` for other forms.
    pub fn shell_availability(&self) -> Option<ShellAvailability>;
}
pub(super) fn picker_focusable(modal: &Modal, ordinal: usize) -> bool; // Cancel always
pub(super) fn desired_height(notes: usize) -> f32; // 200 + notes * (BodyMd line + 4)
```

- [ ] **Step 1: Write failing tests** (`#[cfg(all(test, target_os = "windows"))]` in `shell_picker.rs`, next to the existing ones):
  - initial focus with `ps7: Some(false)` and `last_spawned: None` → first available (PS 5, ordinal 0); all three missing → Cancel (ordinal 3); `last_spawned: Some(Wsl)` with WSL missing → PS 7.
  - `handle_shell_picker_key` digit `2` with PS 7 missing → `Ignore`; Enter on a disabled ordinal → `Ignore`.
  - `focus_next` from PS 5 with PS 7 missing lands on WSL; `focus_prev` from WSL lands on PS 5.
  - `set_shell_availability` with the focused PS 7 now missing moves focus to the next available.
  - `build_form_view`: the PS 7 button has `enabled: false`, label `2. PS 7` unchanged, `notes == [PS7_MISSING_NOTE]`; the Cancel button's `y` is lower by one note line than without notes; `desired_size().1` grows by one line.
  - Existing tests (`shell_picker_initial_focus_*`) still pass with default availability.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib shell_picker` → fail.
- [ ] **Step 3: Implement**: the skip loop in `focus_next`/`focus_prev` steps up to `n` times while `!picker_focusable`; `form_view` sets `enabled: availability.is_available(entry.shell)` and places Cancel at `row_y + button_height + 20 + notes * (line_h + 4)`; draw each note with `Text` in `TextStyle::BodyMd`, `palette.on_surface_variant`, starting at `row_y + button_height + 8`, centred in the body width (use the rect passed in the view: add `notes_rect: Rect` to the view instead of recomputing geometry in draw). Hit-testing a disabled button still returns its `WidgetId`; the App ignores it (Task 6).
- [ ] **Step 4: Run** tests, `cargo test -p noriba-gui --test new_terminal_request`, `cargo check-win`, `cargo check-mac`, line counts.
- [ ] **Step 5: Commit, push, post review comment**
  Commit: `feat(gui): grey out shells this PC cannot start in the shell picker (#359)`

---

## Phase 2: App wiring

### Task 6: App runs the probe and feeds the picker

**Files:**
- Modify: `crates/noriba-gui/src/app/lifecycle/mod.rs` (`AppParts.shell_probe: Box<dyn ShellProbe>`; spawn `ProbeWorker` next to `passcode_worker`; first `request()` at the end of `from_parts`; Windows `new` passes `WindowsShellProbe`, macOS `NullProbe`), `app/lifecycle/test_support.rs` (every `AppParts` gets `FakeProbe::available()` — a constructor returning all `Some(true)`; add `#[doc(hidden)] pub fn test_set_shell_probe_answer(&mut self, a: ShellAvailability)` that replaces the worker with one over a `FakeProbe` answering `a`, and `pub fn test_wait_shell_probe(&mut self)` that polls `is_idle` (5 s cap) then calls `sync_shell_probe`)
- Modify: `crates/noriba-gui/src/app/mod.rs` (fields `shell_probe: ProbeWorker`, `state.shell_availability` lives in `AppState`)
- Create: `crates/noriba-gui/src/app/shell_probe.rs` (`impl App { fn sync_shell_probe(&mut self) }`)
- Modify: `crates/noriba-gui/src/state/app_state.rs` (`pub shell_availability: ShellAvailability`)
- Modify: `crates/noriba-gui/src/app/modal_ops.rs` (`push_shell_picker_modal` uses `Modal::shell_picker_with(last, self.state.shell_availability)` then `self.shell_probe.request()`; `confirm_shell_picker` returns early when the top modal's `shell_availability()` says the shell is unavailable)
- Modify: `crates/noriba-gui/src/app/render.rs` (call `self.sync_shell_probe()` next to `self.sync_passcode_store()`)
- Test: `crates/noriba-gui/tests/shell_availability_picker.rs` (Windows-only file: `#![cfg(target_os = "windows")]`)

**Interfaces:**
- Consumes: Tasks 1–5.
- Produces: `App::sync_shell_probe(&mut self)` — takes `try_latest`, stores it in `state.shell_availability`, calls `set_shell_availability` on any open ShellPicker in `modal_stack`, `invalidate()` when it changed.

- [ ] **Step 1: Write failing integration tests**: with `test_set_shell_probe_answer(ps7: Some(false))` + `test_wait_shell_probe`, `request_new_terminal_from(&WINDOWS_THREE)` opens a picker whose `shell_availability()` has `ps7 == Some(false)`; a result arriving while the picker is open (open first, then set answer + wait) updates the open modal; `confirm_shell_picker(Ps7)` with PS 7 missing leaves the picker open and spawns nothing (`enable_fake_spawn_for_test` + `test_fake_spawns().is_empty()`); opening the picker issues a new probe (FakeProbe `calls` grows by 1).
- [ ] **Step 2: Run** `cargo test -p noriba-gui --test shell_availability_picker` → fail.
- [ ] **Step 3: Implement** as listed.
- [ ] **Step 4: Run** the new test, `cargo test -p noriba-gui --test new_terminal_request`, `cargo test -p noriba-gui --lib`, `cargo check-win`, `cargo check-mac`.
- [ ] **Step 5: Commit, push, post review comment**
  Commit: `feat(gui): probe shells at boot and on each picker open and feed the picker (#359)`

### Task 7: A failed terminal start shows a Notice

**Files:**
- Modify: `crates/noriba-gui/src/app/mod.rs` (`pending_notices: Vec<Modal>`; test seam `fail_next_spawn: Option<String>`)
- Modify: `crates/noriba-gui/src/app/terminal_ops.rs` (`fake_session` path: when `fail_next_spawn` is `Some(msg)`, take it and return `Err(AppError::Pty(PtyError::Io(msg)))` before pushing a fake spawn; `#[doc(hidden)] pub fn test_fail_next_spawn(&mut self, msg: &str)`)
- Create: `crates/noriba-gui/src/app/notices.rs` (`queue_notice`, `flush_pending_notices`, `spawn_failure_notice`)
- Modify: `crates/noriba-gui/src/app/modal_ops.rs` (`confirm_shell_picker`'s on_complete and `request_new_terminal_from`'s `SpawnNow` call `self.report_spawn_failure(shell, &err)` in addition to the existing `warn!`)
- Modify: `crates/noriba-gui/src/app/render.rs` (call `self.flush_pending_notices()` after `sync_shell_probe`)

**Interfaces:**
- Produces:
```rust
/// Pure: the Notice for `shell` failing with `error`.
pub(crate) fn spawn_failure_notice(shell: NewTerminalShell, known_missing: bool, error: &str) -> Modal;
impl App {
    pub(crate) fn queue_notice(&mut self, notice: Modal);
    /// Push the oldest queued Notice when no modal is open (once per frame).
    #[doc(hidden)] pub fn flush_pending_notices(&mut self);
    fn report_spawn_failure(&mut self, shell: NewTerminalShell, err: &AppError);
}
pub(crate) const SPAWN_FAILED_TITLE: &str = "Could not open a terminal";
```
Body paragraphs: `"<display> (<exe>) could not be started."` (`PowerShell 5 (powershell.exe)`, `PowerShell 7 (pwsh.exe)`, `WSL (wsl.exe)`, macOS: `shell_display_name(&ShellChoice::LoginShell)` with no exe), then `"It was not found on PATH."` only when `known_missing` (for WSL: `"No Linux distribution is installed."`), then the error text.

- [ ] **Step 1: Write failing tests**: pure `spawn_failure_notice` texts for Ps7 known-missing / not-known; integration (Windows test file from Task 6, plus a cross-OS case using `LOGIN_ONLY` on macOS in `tests/new_terminal_request.rs` style): `test_fail_next_spawn("os error 2")`, `confirm_shell_picker(Ps5)`, finish the picker's close with a new `#[doc(hidden)] pub fn test_finish_modal_close(&mut self)` in `test_support.rs` (moves the top modal's `Closing { started_at }` 1 s into the past and calls `drive_modal_animation`, which runs `on_complete`), then `flush_pending_notices()` → top modal is `Notice` with the title and a line containing `os error 2`; a queued Notice is not pushed while another modal is open and is pushed after it closes; two failures show two Notices one after the other.
- [ ] **Step 2: Run** → fail.
- [ ] **Step 3: Implement**.
- [ ] **Step 4: Run** tests, `cargo test -p noriba-gui`, `cargo check-win`, `cargo check-mac`.
- [ ] **Step 5: Commit, push, post review comment**
  Commit: `feat(gui): show a Notice when a terminal cannot be started (#359)`

### Task 8: Restore and first-run failures

**Files:**
- Modify: `crates/noriba-gui/src/app/lifecycle/boot_spawn.rs`:
  - `restore_from_workspace` and `first_run` take `spawn: &mut dyn FnMut(PtySpec, ShellInit) -> Result<Session, AppError>` instead of calling `spawn_session` directly (the caller in `from_parts` passes a closure over `spawn_session` with the same arguments as today); they return `(AppState, HashMap<TerminalId, Session>, bool, Vec<BootIssue>)`.
  - `first_run`: on `Err` from the requested shell, when `ShellChoice::platform_default()` is a different shell, retry once with it and record `BootIssue::FellBack`; when the default itself fails, return the error as today.
- Create: `crates/noriba-gui/src/app/lifecycle/boot_issue.rs` (the enum and the pure Notice builder)
- Modify: `crates/noriba-gui/src/app/lifecycle/mod.rs` (queue `boot_notice(&issues)` with `queue_notice` after the App is built)

**Interfaces:**
- Produces:
```rust
pub(crate) enum BootIssue {
    Dropped { project: String, terminal: String, shell: String, error: String },
    FellBack { requested: String, used: String, error: String },
}
pub(crate) const BOOT_NOTICE_TITLE: &str = "Some terminals could not be reopened";
pub(crate) const BOOT_NOTICE_MAX_ITEMS: usize = 8;
/// `None` when `issues` is empty.
pub(crate) fn boot_notice(issues: &[BootIssue]) -> Option<Modal>;
```
Dropped line: `"<project> / <terminal> — <shell>: <error>"` (`terminal` = `TerminalSpec::display_name()`, captured before `close_terminal`); FellBack line: `"<requested> could not be started, so <used> was opened instead: <error>"`; more than 8 items → 8 lines then `"…and N more."`.

- [ ] **Step 1: Write failing tests** (unit, in `boot_spawn.rs`'s test module / `boot_issue.rs`; sessions built with `Session::with_defaults(crate::session::fake_pty_box(..), ..)`): a workspace with a PS 5 and a PS 7 terminal and a spawn closure failing for `pwsh.exe` keeps the PS 5 terminal, drops the PS 7 one, and returns one `Dropped` with the project name, terminal display name and error; `first_run` with a PS 7 config and a closure failing for `pwsh.exe` returns one PS 5 terminal and one `FellBack`; `first_run` with the default shell failing returns `Err`; `boot_notice(&[])` is `None`; 10 Dropped → 8 lines + `…and 2 more.`; macOS: `first_run` with `LoginShell` failing returns `Err` (no different default) — run that one on both OSes by asserting through `platform_default()`.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib boot_` → fail.
- [ ] **Step 3: Implement**; keep the existing `warn!` (with `console_host`) on each failure.
- [ ] **Step 4: Run** tests, `cargo test -p noriba-gui`, `cargo test --workspace`, `cargo check-win`, `cargo check-mac`.
- [ ] **Step 5: Commit, push, post review comment**
  Commit: `feat(gui): report terminals that could not be reopened at boot in one Notice (#359)`

### Task 9: QA manifests, ADR, real-machine check

**Files:**
- Modify: `docs/qa/session-lifecycle.toml` (new `auto` items, `introduced = "v0.14.0"` provisional: SESS-0xx picker greys out a missing shell with its note + keys / Tab skip it; probe result updates an open picker; a failed start shows the Notice; restore failures produce one Notice and first run falls back to PS 5; the probe worker coalesces and survives a panic — use `noriba-gui[test:<file>]::<name>` / `noriba-gui[lib]::<path>` refs as the existing items do)
- Modify: `docs/qa/modal-window.toml` (MODAL-003 title adds "Notice")
- Create: `docs/adr/0036-shell-availability-probe-and-failure-notice.md` (English, README format; Supersedes: none; narrows ADR 0028's "Lost: detection" consequence; alternatives: hide, sync probe, start-to-check, OS notification)
- Modify: `docs/adr/0028-agent-profiles-added-then-withdrawn.md` (Status `Accepted (partly narrowed by ADR 0036)` + "Later changes"), `docs/adr/README.md` (index row, 0028 status)

- [ ] **Step 1: Run** `cargo xtask qa lint` after editing the manifests; fix every reference.
- [ ] **Step 2: Real-machine check on Windows** (not a gate, recorded in the PR): build `cargo build -p noriba-gui`; launch the built exe with a PATH that drops the PowerShell 7 folder and `WindowsApps` (`$env:PATH = ($env:PATH -split ';' | ? { $_ -notmatch 'PowerShell\\7|WindowsApps' }) -join ';'` in a child PowerShell, then `Start-Process`); check: PS 7 greyed with its note, digit 2 does nothing, PS 5 works. noriba is single-instance and has no config-dir override, so a dev build cannot run beside 洋一郎さん's `noriba.exe`: never stop it; ask 洋一郎さん to run this check (or to close noriba and let the agent run it). workspace.toml may be reset during dev, settings.toml must not be. Also confirm the normal PATH (Store or MSI PS 7) shows PS 7 enabled.
- [ ] **Step 3: Run** `cargo xtask qa run --gates lint,build,test,link`.
- [ ] **Step 4: Commit, push, post review comment**
  Commit: `docs: add QA items and ADR 0036 for shell availability (#359)`
- [ ] **Step 5: Hand off** to `noriba-doc-sync` (rules: invariants §2 failure → Notice, §5 Notice modal, §16 "add the new shell to the probe and `ShellAvailability`"; user docs) and then `noriba-release-gate` when 洋一郎さん decides the release.
