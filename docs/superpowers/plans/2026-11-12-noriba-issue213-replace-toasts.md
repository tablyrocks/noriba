# Issue #213: Replace In-App Toasts with OS Notifications and Inline Terminal State Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Decommission noriba's floating in-app toast stack (`ToastOverlay`, `toast.rs`) by routing long-running command completions to native OS notifications (`os_notify`), migrating session crash recovery and link refusal notices to inline header actions/labels, and converting startup crash detection to OS notifications.

**Architecture:** Extend `crates/noriba-gui/src/os_notify` to handle command completion posts and clicks. In `noriba-gallery/src/widgets/main_terminal.rs` and `noriba-gui/src/widget_tree`, render `[ Reconnect ]` and `[ Close ]` inline buttons on the header when the active terminal is in `TerminalStatus::Dead`. Route `LinkAction::Refuse` notices to `AppState.active_notice` with a self-expiring header label deadline. Finally, purge `noriba-gallery::widgets::toast`, `widget_tree::draw::toast`, `WidgetNode::ToastOverlay`, and toast-related state fields, updating all test suites and QA manifests.

**Tech Stack:** Rust 1.98.1, `noriba-gallery`, `noriba-gui`, `os_notify` (WinRT & AppKit UNUserNotificationCenter), Direct2D / Metal render passes.

**Spec:** [`docs/superpowers/specs/2026-11-12-noriba-issue213-replace-toasts-design.md`](../specs/2026-11-12-noriba-issue213-replace-toasts-design.md)

**Security Review:** Not Required (Internal UI presentation and notification routing changes only).

## Global Constraints
- Target platforms: Windows 10/11 and macOS Apple Silicon (`cargo check-win` and `cargo check-mac`).
- Single-line English commit messages and English comments.
- Source file size limit: ~1,000 lines (#77).
- Both `cargo check-win` and `cargo check-mac` must pass with zero warnings.
- Adhere to early PR transparency and TDD (failing test -> pass -> commit).

---

## Phase 1: Long-Running Command Completion via OS Notifications

### Task 1: Route Command Completion to `os_notify`

**Files:**
- Modify: `crates/noriba-gui/src/os_notify/planner.rs`
- Modify: `crates/noriba-gui/src/app/sync.rs`
- Modify: `crates/noriba-gui/src/app/os_notify.rs`
- Test: `crates/noriba-gui/src/os_notify/planner.rs` (unit tests)
- Integration Test: `crates/noriba-gui/tests/notification_pipeline.rs`

**Interfaces:**
- Produces:
  - `OsNotifyCommand::Post { tid, title, body, group }` for completed commands exceeding `long_command_threshold_secs` when unfocused or inactive.

- [ ] **Step 1: Write failing tests for command completion in `os_notify`**
  - In `crates/noriba-gui/src/os_notify/planner.rs`: add unit test `test_command_completion_posts_os_notification` verifying that finished command records exceeding threshold trigger an `OsNotifyCommand::Post`.
  - In `crates/noriba-gui/tests/notification_pipeline.rs`: assert that background command finish dispatches OS notification command instead of pushing to `completion_toasts`.

- [ ] **Step 2: Run test to verify failure**
  ```powershell
  cargo test -p noriba-gui -- test_command_completion_posts_os_notification
  ```
  Expected: FAIL.

- [ ] **Step 3: Implement command completion routing in `os_notify` and `app/sync.rs`**
  - In `crates/noriba-gui/src/app/sync.rs`: when `over_threshold && notify_context` and not suppressed by OSC 7501, queue an OS notification command (or feed finished command into `os_notify` frame input) formatted as `<command> finished (<code>) in <duration>`.
  - In `crates/noriba-gui/src/app/os_notify.rs`: pass completion notifications to `Window::apply_os_notifications`.
  - Ensure activating the terminal removes the completion notification via `OsNotifyCommand::Remove`.

- [ ] **Step 4: Verify tests pass and run cross-target checks**
  ```powershell
  cargo test -p noriba-gui --test notification_pipeline
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit and create Draft PR**
  ```powershell
  git add crates/noriba-gui/src/os_notify/ crates/noriba-gui/src/app/ crates/noriba-gui/tests/
  git commit -m "feat(notify): route long-running command completion to os_notify"
  git push -u origin feature/issue-213-replace-in-app-toasts-with-os-notifications
  gh pr create --draft --title "UI: replace in-app toasts with OS notifications and inline terminal state" --body "Closes #213`n`nReplaces in-app floating toasts with native OS notifications for command completion and inline terminal header state for crash recovery."
  ```

---

## Phase 2: Main Terminal Header Inline Session Crash Recovery

### Task 2: Header Inline Reconnect & Close Buttons for Dead Terminals

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/main_terminal.rs`
- Modify: `crates/noriba-gui/src/widget_tree/build.rs`
- Modify: `crates/noriba-gui/src/widget_tree/draw/main_terminal.rs`
- Modify: `crates/noriba-gui/src/widget_id.rs`
- Modify: `crates/noriba-gui/src/dispatch.rs`
- Modify: `crates/noriba-gui/src/app/modal_ops.rs`
- Modify: `crates/noriba-gui/src/app/terminal_ops.rs`
- Test: `crates/noriba-gui/tests/session_exit_race.rs`
- Test: `crates/noriba-gui/tests/state_semantics.rs`

**Interfaces:**
- Produces:
  - `WidgetId::HeaderReconnectButton(TerminalId)`
  - `WidgetId::HeaderCloseTerminalButton(TerminalId)`
  - `WidgetAction::TerminalReconnect(TerminalId)`
  - `WidgetAction::TerminalClose(TerminalId)`

- [ ] **Step 1: Write failing tests for dead terminal header actions**
  - In `crates/noriba-gui/tests/state_semantics.rs`: test that when terminal status is `TerminalStatus::Dead`, the widget tree contains `HeaderReconnectButton(tid)` and `HeaderCloseTerminalButton(tid)`.
  - Test that clicking `HeaderReconnectButton` triggers reconnect and transitions status back to alive.

- [ ] **Step 2: Run test to verify failure**
  ```powershell
  cargo test -p noriba-gui -- test_dead_terminal_header_actions
  ```
  Expected: FAIL.

- [ ] **Step 3: Implement header inline recovery buttons**
  - In `crates/noriba-gallery/src/widgets/main_terminal.rs`: add dead status subtitle and button bounds for `[ Reconnect ]` and `[ Close ]`.
  - In `crates/noriba-gui/src/widget_tree/build.rs`: when `spec.status` is `TerminalStatus::Dead { exit_code, signal }`, populate the header dead view with subtitle and buttons.
  - In `crates/noriba-gui/src/dispatch.rs` and `app/terminal_ops.rs`: handle `WidgetAction::TerminalReconnect` and `TerminalClose`.
  - In `crates/noriba-gui/src/app/terminal_ops.rs`: stop pushing `ToastItem::SessionCrash` on dead exit (leave terminal dead for header display).

- [ ] **Step 4: Verify tests pass and run cross-target checks**
  ```powershell
  cargo test -p noriba-gui --test session_exit_race
  cargo test -p noriba-gui --test state_semantics
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit, push, and post review comment to PR**
  ```powershell
  git add crates/noriba-gallery/ crates/noriba-gui/
  git commit -m "feat(gui): show inline reconnect and close buttons on dead terminal header"
  git push origin feature/issue-213-replace-in-app-toasts-with-os-notifications
  ```

---

## Phase 3: Link Refusal Error Temporary Inline Notice in Header

### Task 3: Header Temporary Status Notice for Link Errors

**Files:**
- Modify: `crates/noriba-gui/src/state/app_state.rs`
- Modify: `crates/noriba-gui/src/state/notice.rs`
- Modify: `crates/noriba-gui/src/app/links.rs`
- Modify: `crates/noriba-gui/src/widget_tree/build.rs`
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs`
- Test: `crates/noriba-gui/tests/toast_notice.rs` (rename to `header_notice.rs` or adapt)

**Interfaces:**
- Produces:
  - `AppState.active_notice: Option<ActiveNotice>` where `ActiveNotice { text: String, expires_at: Instant }`
  - `AppState::push_notice(text: String)`

- [ ] **Step 1: Write failing tests for header notice display and expiration**
  - Add test verifying `AppState::push_notice` sets `active_notice`, header displays the error text with `StatusTone::Error`, and frame deadlines clear it upon `expires_at`.

- [ ] **Step 2: Run test to verify failure**
  ```powershell
  cargo test -p noriba-gui -- test_header_notice
  ```
  Expected: FAIL.

- [ ] **Step 3: Implement header notice and deadline expiration**
  - In `crates/noriba-gui/src/state/notice.rs`: update `push_notice` to set `self.active_notice = Some(ActiveNotice { text, expires_at: Instant::now() + Duration::from_secs(4) })`.
  - In `crates/noriba-gui/src/widget_tree/build.rs`: if `active_notice` is valid, render it in place of the normal header status label.
  - In `crates/noriba-gui/src/app/frame_deadlines.rs`: arm `DeadlineKind::StatusLabel` to `active_notice.expires_at` so a frame is scheduled to clear it.

- [ ] **Step 4: Verify tests pass and run cross-target checks**
  ```powershell
  cargo test -p noriba-gui -- test_header_notice
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit, push, and post review comment to PR**
  ```powershell
  git add crates/noriba-gui/src/state/ crates/noriba-gui/src/app/ crates/noriba-gui/src/widget_tree/
  git commit -m "feat(gui): display link refusal notices as temporary header status labels"
  git push origin feature/issue-213-replace-in-app-toasts-with-os-notifications
  ```

---

## Phase 4: Startup Crash Detection via OS Notification

### Task 4: Surface Startup Crash Reports via OS Notification

**Files:**
- Modify: `crates/noriba-gui/src/app/lifecycle/mod.rs`
- Modify: `crates/noriba-gui/src/os_notify/planner.rs`
- Test: `crates/noriba-gui/tests/toast_startup.rs` (adapt to startup notification)

- [ ] **Step 1: Write failing test for startup crash notification**
  - Verify that when `previous_crashes` is non-empty at launch, an OS notification is posted referencing crash report detection.

- [ ] **Step 2: Run test to verify failure**
  ```powershell
  cargo test -p noriba-gui -- test_startup_crash_notification
  ```
  Expected: FAIL.

- [ ] **Step 3: Implement startup crash notification**
  - In `crates/noriba-gui/src/app/lifecycle/mod.rs`: replace `push_toast(ToastItem::StartupCrash)` with posting an OS notification (or setting a pending startup notification).
  - Clicking the notification opens `reports_dir`.

- [ ] **Step 4: Verify tests pass and run cross-target checks**
  ```powershell
  cargo test -p noriba-gui --test toast_startup
  cargo check-win
  cargo check-mac
  ```

- [ ] **Step 5: Commit, push, and post review comment to PR**
  ```powershell
  git add crates/noriba-gui/src/app/lifecycle/ crates/noriba-gui/tests/
  git commit -m "feat(app): notify startup crash reports via os_notify instead of in-app toast"
  git push origin feature/issue-213-replace-in-app-toasts-with-os-notifications
  ```

---

## Phase 5: Complete Decommissioning of In-App Toast Subsystem

### Task 5: Purge Toast Files, Widgets, Overlays, and Action Handlers

**Files:**
- Delete: `crates/noriba-gallery/src/widgets/toast.rs`
- Delete: `crates/noriba-gui/src/widget_tree/draw/toast.rs`
- Modify: `crates/noriba-gallery/src/lib.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs`
- Modify: `crates/noriba-gallery/src/viewer/widget_sections.rs`
- Modify: `crates/noriba-gui/src/widget_tree/node.rs`
- Modify: `crates/noriba-gui/src/widget_tree/build.rs`
- Modify: `crates/noriba-gui/src/widget_tree/draw/mod.rs`
- Modify: `crates/noriba-gui/src/widget_id.rs`
- Modify: `crates/noriba-gui/src/dispatch.rs`
- Modify: `crates/noriba-gui/src/state/app_state.rs`
- Modify: `crates/noriba-gui/src/app/overlay.rs`
- Modify: `crates/noriba-gui/src/app/modal_ops.rs`

- [ ] **Step 1: Delete `toast.rs` files and remove exports**
  - Delete `crates/noriba-gallery/src/widgets/toast.rs` and `crates/noriba-gui/src/widget_tree/draw/toast.rs`.
  - Remove `pub mod toast;` and `pub use toast::*;` from gallery.
  - Remove `WidgetNode::ToastOverlay` and `ToastNodeView` from `widget_tree::node`.
  - Remove `AppState.toasts` and `AppState.completion_toasts`.
  - Remove all obsolete `Toast*` variants from `WidgetId` and `WidgetAction`.

- [ ] **Step 2: Clean up remaining references and compile checks**
  - Clean up `app/overlay.rs`, `app/modal_ops.rs`, and gallery showcase `widget_sections.rs`.
  - Run compiler check to verify zero compile errors:
    ```powershell
    cargo check-win
    cargo check-mac
    ```

- [ ] **Step 3: Commit, push, and post review comment to PR**
  ```powershell
  git add -u crates/noriba-gallery/ crates/noriba-gui/
  git commit -m "refactor(ui): purge in-app toast subsystem and overlay layers"
  git push origin feature/issue-213-replace-in-app-toasts-with-os-notifications
  ```

---

## Phase 6: Test Suite Alignment, QA Manifest Audit & Final Verification

### Task 6: Audit Tests, QA Manifests, and Dual-Target Verification

**Files:**
- Modify: `crates/noriba-gui/tests/mouse_clipboard_router.rs`
- Modify: `crates/noriba-gui/tests/pixel_snapshots.rs`
- Modify: `crates/noriba-gui/tests/session_exit_race.rs`
- Modify: `crates/noriba-gui/tests/state_semantics.rs`
- Modify: `crates/noriba-gui/tests/dead_signal.rs`
- Modify: `docs/qa/ui.toml`
- Modify: `docs/qa/notifications.toml`
- Modify: `docs/history.md`

- [ ] **Step 1: Align test assertions across all integration test files**
  - Update `mouse_clipboard_router.rs`, `pixel_snapshots.rs`, `session_exit_race.rs`, etc. to assert on header dead actions and `os_notify` rather than toast widgets.
  - Run all workspace tests:
    ```powershell
    cargo test --workspace
    ```

- [ ] **Step 2: Update QA manifests and run `cargo xtask qa lint`**
  - Update `docs/qa/ui.toml` and `docs/qa/notifications.toml` to reflect OS notification completion and inline header dead recovery.
  - Run lint:
    ```powershell
    cargo xtask qa lint
    ```

- [ ] **Step 3: Run cross-target checks and clippy**
  ```powershell
  cargo check-win
  cargo check-mac
  cargo clippy --workspace --all-targets -- -D warnings
  cargo fmt --all --check
  ```

- [ ] **Step 4: Commit, push, and report completion**
  ```powershell
  git add crates/noriba-gui/tests/ docs/qa/ docs/history.md
  git commit -m "test: align integration tests and QA manifests for toast removal"
  git push origin feature/issue-213-replace-in-app-toasts-with-os-notifications
  ```
