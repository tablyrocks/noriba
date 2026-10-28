# Tray / Menu Bar Status (Issue #144) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Tell an agent at work (OSC 7501 Working) apart from a plain running process (OSC 133) everywhere noriba shows "running", and show noriba's state in the Windows notification area / macOS menu bar with a noriba-drawn popup listing what needs the user, what agents are working, and everything else, across projects and machines.

**Architecture:** `SessionStatus::Running` gains `by: RunBy`; `WireStatus` gains `AgentWorking`; the sidebar and preview cards draw a static ⚙️ (`BadgeKind::Process`) and a grey tile dot for processes. A pure `StatusSummary` is built in **Phase A** of `App::render` (so it keeps working while the window is minimized or on another Space) and pushed to the platform through `Window::set_status_item(Option<StatusItemView>)` only when it changes. The popup's layout, drawing and hit test are a pure `noriba-gallery` widget (`StatusPopup`) drawn on a second render surface that shares App's font loader (`new_with_fonts`), like the native modals. Popup input reaches App as `StatusItemInput` through the existing dispatch paths (Windows `DispatchOp` / macOS `PendingInput`), and a row click goes through the same path as an OS-notification click.

**Tech Stack:** Rust 1.98.1, `windows =0.62.2` (`Shell_NotifyIconW`, Win32 popup HWND, `D2dBackend::new_with_fonts`), `objc2-app-kit 0.3.2` (`NSStatusItem`, `NSPanel`, `CAMetalLayer`, `MetalBackend::new_with_fonts`), `noriba-gallery` widgets, `noriba-messaging` postcard wire, `noriba-gui` `FrameDeadlines`.

**Spec:** `docs/superpowers/specs/2026-10-28-noriba-issue144-tray-status-design.md`

## Global Constraints

- Comments, commit messages, PR and Issue text are single-line English (Directive 3). Commit subjects end with `(#144)`. Branch: `feat/tray-status` (already created; Issue #144 is In Progress).
- Every source file stays under ~1,000 lines (Directive 4). Already near or over: `state/app_state.rs` 997 (add nothing), `session.rs` 1215, `terminal_list_item.rs` 1126, `render.rs` 972 (one call line only), `badges.rs` 826, `project_rail.rs` 836. New logic goes to new files.
- Both `cargo check-win` and `cargo check-mac` pass (Directive 5); `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` clean.
- "Agent working" = `SessionStatus::Running { by: RunBy::Agent, .. }` (local) or `WireStatus::AgentWorking` (remote), with no `Attention`. "Process" = `Running { by: RunBy::Process, .. }` / `WireStatus::Running`, with no `Attention` (spec §3.1).
- Everything that today looks at `Running` keeps its meaning regardless of `by` (OS completion toasts, main terminal header label, `any_running` spinner tick, shared state, jump) — spec §8-6. Only the sidebar badge / tile / motion, preview card badge, wire status and tray change.
- Process visuals (spec D8): static ⚙️ (`BadgeKind::Process`, glyph `"⚙️"`) regardless of `[sidebar] motion`; tile dot `RailStatusIndicator::Process` in `palette.on_surface_variant`, never breathes; a process never arms `DeadlineKind::SidebarMotion`.
- Tile indicator priority: `Waiting(n) > Error > Done > Running (agent) > Process`. The tile's number stays ✋ ❓ 🔑 only (spec D19).
- Tray "needs you" = every entry of `AppState::attention` (local and remote, all kinds incl. ✅ ❌; spec D11). Other = Failed, Dead, Bell, Stale (in `NotableKind` order) then Process; idle shells are never listed (D12).
- Tray icon states (spec §4.2): `Calm` (no needs-you, no agent working), `Working` (no needs-you, ≥1 agent working), `NeedsYou(n)`; count label `"1"`…`"9"`, `"9+"` for ≥10. Other rows never change the icon state. The icon is static (no animation).
- Tooltip: `"noriba"` when calm; otherwise `"noriba — {n} need you · {m} agent working"` omitting a zero part (`"noriba — 2 need you"`, `"noriba — 1 agent working"`).
- Popup copy (English, spec D16): section headers `"Needs you · {n}"`, `"Agent working · {n}"`, `"Other · {n}"` (empty sections omitted); footer `"Open noriba"`; empty state `"All quiet"`. Width 360 DIP; max height 70% of the work area, then wheel scroll.
- Row: badge emoji, `"{project} / {terminal}"` (bold), remote host tag, second line `detail`, right-aligned age (`elsewhere::age_text`) on needs-you rows only. Detail: waits → `os_notify::text::body_for(text, kind, hide_body)`; failed → `"exited {code}"`; others none.
- Popup keys: Up / Down move the selection, Enter activates, Esc closes. Closing: click outside / deactivation / icon click again / Esc. Opening the popup never acknowledges a wait (spec §4.3).
- Row activation = `App::activate_from_outside(tid)` (renamed body of `on_os_notification_clicked`): `bring_to_front()`, then `set_active_terminal` unless a modal is open. "Open noriba" = `bring_to_front()` only. Never call `SetForegroundWindow` while App is borrowed.
- Always on, no setting (D13). One tray icon per running exe path (D18): Windows `guidItem` derived from `instance_key_for_exe`; on `NIM_ADD` failure retry once without GUID, then continue without a tray and log. Test windows (`Window::create_test*`, macOS headless / `WindowOpts::test()`) never create a real tray icon or panel; they record calls.
- The status item is built and pushed in Phase A (before the hidden gate in `render.rs`); the popup draws whether or not the main window is hidden.
- Wire compatibility with older peers is not needed (D10): append `AgentWorking` as the last `WireStatus` variant, keep `MIRROR_VERSION = 1`.
- Never set the Issue to Done by hand; the PR body starts with `Closes #144.`. Version v0.5.28 (bump `Cargo.toml` before the tag).

## Review Focus

1. **Window minimized or on another virtual desktop / Space while a wait arrives**: the tray must update anyway (Phase A). Task 8 test `status_item_updates_while_the_window_is_hidden`.
2. **A terminal closed (or a remote that vanished) while its row is in the open popup, then clicked**: no panic; the popup closes; the window is not activated for a terminal that no longer exists, and no other terminal gets activated. Task 8 test `activating_a_vanished_terminal_only_closes_the_popup`.
3. **Claude Code started as a shell command (OSC 133 C) that is idle at its prompt (OSC 7501 idle)**: the terminal is neither Agent nor Process (status `Idle`) — no ⚙️, no tray "Other" row. Task 2 test `osc7501_idle_inside_a_shell_command_is_idle_not_process`.
4. **More rows than fit (e.g. 30 waits across projects)**: the popup caps its height at 70% of the work area, scrolls by wheel, and keyboard selection scrolls the selected row into view. Task 7 tests `content_taller_than_the_cap_scrolls` and `selection_moves_scroll_to_reveal`.
5. **Age text going stale while nothing else happens** (waits keep aging while the user is away): a `DeadlineKind::StatusItemAge` frame at the next minute boundary refreshes the popup / view while any needs-you row exists, even when the window is hidden. Task 8 test `status_item_age_deadline_is_armed_while_something_waits`.

---

### Task 1: Spikes (throwaway) and their findings

**Files:**
- Create: `docs/superpowers/spikes/2026-10-28-tray-status-spike.md`
- Throwaway code lives on a local branch `spike/tray-status` (from `feat/tray-status`) and is not merged.

**Interfaces:**
- Produces: findings Task 10–12 rely on: (a) whether a GUID-registered `Shell_NotifyIconW` from a second exe path with the same GUID fails `NIM_ADD` (confirms D18's per-path GUID); (b) an unowned `WS_POPUP` HWND drawn with `D2dBackend::new_with_fonts` opens on the current virtual desktop while noriba's main window lives on another, and `bring_to_front` from there switches desktops; (c) on macOS, an `NSStatusItem` + `NSPanel` hosting a `CAMetalLayer` view drawn with `MetalBackend::new_with_fonts` renders while the main window is minimized and while it is on another Space.

- [ ] **Step 1: Windows spike on this machine** — hard-code a tray icon and a 360×300 popup that draws a filled rect and one `Text` with App's fonts; run `cargo run -p noriba-gui`; move noriba to desktop 2, click the icon from desktop 1. Record (a) and (b) with exact `GetLastError` / HRESULT values.
- [ ] **Step 2: macOS spike** — ask the `mac` terminal via `noriba-cli msg send --role mac` to run the same experiment on `spike/tray-status` (push the spike branch first after asking 洋一郎さん) and reply with (c).
- [ ] **Step 3: Write the findings** (one section per question: what was tried, result, consequence for Tasks 10–12). If any answer contradicts the spec, stop and bring it to 洋一郎さん before Task 10.
- [ ] **Step 4: Commit the plan and the findings on `feat/tray-status`**

```bash
git add docs/superpowers/plans/2026-10-28-noriba-issue144-tray-status.md docs/superpowers/spikes/2026-10-28-tray-status-spike.md
git commit -m "docs(plan): tray status plan and spike findings (#144)"
```

---

### Task 2: `RunBy` in the session status model

**Files:**
- Modify: `crates/noriba-gui/src/state/session_status.rs` (`RunBy`, `Running.by`, tests)
- Modify: `crates/noriba-gui/src/session.rs:464-484` (`recompute_status`), tests at `:1172-1215`
- Modify: `crates/noriba-gui/src/app/sync.rs:264,274` (construct with `by: RunBy::Process`; destructure with `..`)
- Modify every other constructor listed in the recon: `app/badges.rs:483,610` (tests), `state/session_status.rs` tests, `tests/notification_pipeline.rs:45`, `tests/partial_redraw_macos.rs:285`, `tests/render_gate.rs:91`, `tests/state_semantics.rs:716`, `tests/win_runner_e2e.rs:160` (all `by: RunBy::Process` unless the test is about an agent).

**Interfaces:**
- Produces: `pub enum RunBy { Agent, Process }` (`#[derive(Clone, Copy, Debug, PartialEq, Eq)]`) in `state/session_status.rs`, re-exported next to `SessionStatus`; `SessionStatus::Running { command: Option<String>, start: Instant, by: RunBy }`.

- [ ] **Step 1: Write the failing tests** in `session.rs` tests (use the existing `session_with_fake(80, 24)` + `push_incoming` + `pump` + `sync_program_status` pattern from `session_osc7501_pump_and_status_derivation`):

```rust
#[test]
fn osc7501_working_is_running_by_agent() {
    // push b"\x1b]7501;state=working\x07"
    assert!(matches!(s.status(), SessionStatus::Running { by: RunBy::Agent, .. }));
}
#[test]
fn osc133_command_is_running_by_process() {
    // s.set_status(SessionStatus::Running { command: Some("python".into()), start: Instant::now(), by: RunBy::Process })
    assert!(matches!(s.status(), SessionStatus::Running { by: RunBy::Process, .. }));
}
#[test]
fn osc7501_working_inside_a_shell_command_is_agent() {
    // set_status(Running{Process}) then push 7501 working
    assert!(matches!(s.status(), SessionStatus::Running { by: RunBy::Agent, command: Some(_), .. }));
}
#[test]
fn osc7501_idle_inside_a_shell_command_is_idle_not_process() {
    // set_status(Running{Process}) then push b"\x1b]7501;state=idle\x07"
    assert!(matches!(s.status(), SessionStatus::Idle));
}
```

- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib session::` — Expected: compile errors (`RunBy` undefined).
- [ ] **Step 3: Implement** `RunBy` and the field; in `recompute_status` the Working branch builds `by: RunBy::Agent` (keeping command/start from `shell_status` when it is Running), the non-7501 branch clones `shell_status` (already `Process`). `sync.rs` `CommandExec` constructs `by: RunBy::Process`. Fix every listed constructor; matches that use `{ .. }` need no change.
- [ ] **Step 4: Run** `cargo test --workspace` — Expected: PASS (counts as before plus 4). `cargo check-win` and `cargo check-mac` clean.
- [ ] **Step 5: Commit** — `git commit -m "feat(session): tell agent work apart from a plain running process in SessionStatus (#144)"`

---

### Task 3: Run kind for local and remote terminals, `WireStatus::AgentWorking`

**Files:**
- Modify: `crates/noriba-messaging/src/mirror/wire.rs:18-25` (append `AgentWorking`), test near `:258`
- Create: `crates/noriba-gui/src/state/run_kind.rs` (+ `pub mod run_kind;` in `state/mod.rs`)
- Modify: `crates/noriba-gui/src/app/mirror_publish.rs:55-62` (`wire_status`)
- Modify: `crates/noriba-gui/src/app/badges.rs:21-28` (replace private `running()` with `run_kind`)

**Interfaces:**
- Consumes: `RunBy` (Task 2).
- Produces: `WireStatus::AgentWorking`; `pub fn run_kind(sessions: &HashMap<TerminalId, Session>, remote: &RemoteHub, tid: TerminalId) -> Option<RunBy>` — local: `Running { by, .. }` → `Some(by)`; remote: `AgentWorking` → `Some(Agent)`, `Running` → `Some(Process)`; else `None`.

- [ ] **Step 1: Failing tests**
  - `wire.rs`: `agent_working_round_trips` (postcard encode/decode of a frame with `WireStatus::AgentWorking` equals the input).
  - `run_kind.rs`: `local_agent_and_process_and_idle`, `remote_agent_working_and_running_map_to_agent_and_process`, `unknown_terminal_is_none`.
  - `mirror_publish.rs` tests: `wire_status_maps_agent_to_agent_working` (`Running{by: Agent}` → `AgentWorking`, `Running{by: Process}` → `Running`).
- [ ] **Step 2: Run** `cargo test -p noriba-messaging -p noriba-gui run_kind wire_status agent_working` — Expected: FAIL.
- [ ] **Step 3: Implement.** In `badges.rs`, replace the old `running(..)` calls with `run_kind(..).is_some()` so this commit changes no visible behaviour; Task 5 splits them into agent / process.
- [ ] **Step 4: Run** `cargo test --workspace` — Expected: PASS.
- [ ] **Step 5: Commit** — `git commit -m "feat(messaging): carry agent work as WireStatus::AgentWorking and add run_kind (#144)"`

---

### Task 4: Gallery: ⚙️ badge and the grey process dot

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/status_badges.rs` (`BadgeKind::Process`, glyph `"⚙️"`, tests `badge_kinds_render_correct_glyphs` / `brand_glyph_maps_only_windows_and_apple` list it)
- Modify: `crates/noriba-gallery/src/widgets/terminal_list_item.rs` (`TerminalBadges.process: bool`; `stack()` pushes `BadgeKind::Process` right after the `Running` line, when `self.process && self.attention.is_none() && !self.running`) — keep the file from growing beyond the field + 3 lines; tests go to `status_badges.rs`.
- Modify: `crates/noriba-gallery/src/widgets/project_rail.rs` (`RailTile.process: bool`; `RailStatusIndicator::Process`; `status_indicator` adds `else if self.process { Some(Process) }` last; `color` → `palette.on_surface_variant`; the breathe branch matches `Running` only)
- Modify: gallery showcase literals (`viewer/widget_sections.rs:318,785,815`) for the new fields; add one ⚙️ row and one process tile to the showcase.

**Interfaces:**
- Produces: `BadgeKind::Process`, `TerminalBadges::process`, `RailTile::process`, `RailStatusIndicator::Process`.

- [ ] **Step 1: Failing tests** (in `status_badges.rs` / `project_rail.rs` test modules):

```rust
#[test] fn process_badge_is_a_gear() { assert_eq!(BadgeKind::Process.glyph(), "⚙️"); }
#[test] fn stack_puts_process_where_running_would_be_and_hides_it_while_waiting() {
    let b = TerminalBadges { process: true, ..Default::default() };
    assert_eq!(b.stack(), vec![BadgeKind::Process]);
    let w = TerminalBadges { process: true, attention: Some(WaitKind::Question), ..Default::default() };
    assert_eq!(w.stack(), vec![BadgeKind::AttentionQuestion]);
}
#[test] fn process_dot_ranks_below_running_and_never_breathes() {
    let t = RailTile { process: true, ..Default::default() };
    assert_eq!(t.status_indicator(), Some(RailStatusIndicator::Process));
    let both = RailTile { process: true, running: true, ..Default::default() };
    assert_eq!(both.status_indicator(), Some(RailStatusIndicator::Running));
    // RecordingCanvas: draw_tile with motion.breathe = Some(phase 0.5) on a process tile -> dot diameter == RUN_DOT_PX
}
```

- [ ] **Step 2: Run** `cargo test -p noriba-gallery` — Expected: FAIL.
- [ ] **Step 3: Implement** as listed under Files.
- [ ] **Step 4: Run** `cargo test -p noriba-gallery` and `cargo check-win` / `check-mac` — Expected: PASS (fix `noriba-gui` literal constructions with `process: false` so the workspace builds).
- [ ] **Step 5: Commit** — `git commit -m "feat(gallery): static gear badge and grey rail dot for a plain running process (#144)"`

---

### Task 5: Sidebar, preview cards and motion use agent vs process

**Files:**
- Modify: `crates/noriba-gui/src/widget_tree/node.rs` (`RailTileRow.process`, `TerminalRow.is_process`, `PreviewCardLayout.is_process`)
- Modify: `crates/noriba-gui/src/app/badges.rs` (`is_running` = agent, `is_process` = process, both only without attention; tiles: `running` if any agent, `process` if any process)
- Modify: `crates/noriba-gui/src/widget_tree/draw/sidebar.rs:58-66,249` and `draw/preview.rs:146-156` (pass `process`)
- Modify literal sites: `widget_tree/build.rs:384,458,575,604,670`, `draw/tests.rs:21,38`, `build_sidebar_tests.rs:102`, `tests/layout_tree.rs:210`, `badges.rs::make_test_tree`
- Modify: `crates/noriba-gui/src/app/tests/sidebar_motion.rs` (`RUN` becomes OSC 133 C **plus** `b"\x1b]7501;state=working\x07"`; add process tests), `app/tests/remote_tree.rs:117-129` (`AgentWorking` for the spinning case)
- Modify: `crates/noriba-gui/tests/pixel_snapshots.rs:151-160` (`scene_sidebar_expanded`: the running terminal also gets 7501 working; add a third terminal with only OSC 133 C) and re-bless.

**Interfaces:**
- Consumes: `run_kind` (Task 3), gallery fields (Task 4).
- Produces: `TerminalRow::is_process`, `RailTileRow::process`, `PreviewCardLayout::is_process`. `tree_has_sidebar_motion` stays as it is (it reads `is_running`, which now means agent only).

- [ ] **Step 1: Failing tests** in `app/tests/sidebar_motion.rs`:
  - `a_plain_process_shows_a_gear_and_does_not_arm_motion` — seed, push only OSC 133 C, pump; tree row `is_process && !is_running`; tile `process && !running`; `app.test_motion_deadline() == None`.
  - `an_agent_still_spins_and_arms_motion` — the existing test, now with 7501 working.
  - In `badges.rs` tests: `preview_card_marks_process_and_agent_apart`.
  - `remote_tree.rs`: `remote_running_is_a_process_and_agent_working_spins`.
- [ ] **Step 2: Run** `cargo test -p noriba-gui sidebar_motion remote_tree badges` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace`; then bless and compare per `.agents/rules/process.md` "Pixel Baseline Blessing": `cargo xtask qa bless` — Expected: only `sidebar-expanded` (and `sidebar-collapsed` if it shares the seed) change; inspect the new PNG: ring on the agent row, ⚙️ on the process row, breathing dot vs grey dot on tiles.
- [ ] **Step 5: Commit** — `git commit -m "feat(sidebar): spin and breathe only for agent work, gear and grey dot for processes (#144)"`

---

### Task 6: `StatusSummary` (pure)

**Files:**
- Create: `crates/noriba-gui/src/status_item/mod.rs` (`pub mod summary; pub mod icon;` + `StatusItemView`), `crates/noriba-gui/src/status_item/summary.rs` (+ tests), register `pub mod status_item;` in `lib.rs`.

**Interfaces:**
- Consumes: `AppState` (`projects`, `terminal_rows`, `attention`, `unread_failures`, `remote`), `run_kind` (Task 3), `widget_tree::elsewhere::{state_badges, notable_kind, NotableKind, age_text}`, `os_notify::text::body_for`, `os_notify::NotificationText`.
- Produces:

```rust
pub struct SummaryInput<'a> {
    pub state: &'a AppState,
    pub sessions: &'a HashMap<TerminalId, Session>,
    pub wait_texts: &'a HashMap<TerminalId, String>, // App::last_wait_text
    pub hide_body: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct StatusRow { pub tid: TerminalId, pub badge: BadgeKind, pub title: String, pub host: Option<String>, pub detail: Option<String>, pub age: Option<String> }
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusSummary { pub needs_you: Vec<StatusRow>, pub agent_working: Vec<StatusRow>, pub other: Vec<StatusRow> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayState { Calm, Working, NeedsYou(usize) }
pub fn build_status_summary(input: &SummaryInput<'_>, now: Instant) -> StatusSummary;
impl StatusSummary { pub fn tray_state(&self) -> TrayState; pub fn tooltip(&self) -> String; pub fn rows(&self) -> impl Iterator<Item = &StatusRow>; }
pub fn count_label(n: usize) -> String;
```

Rules: iterate `for p in &state.projects { for tid in state.terminal_rows(p.id) }` (that `order` breaks ties). `title` = `"{project.name} / {terminal}"` with terminal = local `display_name()` or remote `name`; `host` = remote `host`. needs_you: `state.attention` entries, badge from the wait kind (as `TerminalBadges::stack` maps it), sorted by `since` ascending then order, `age = age_text(now - since)`, `detail = body_for(text, Some(kind), hide_body)` where `text` is `wait_texts.get(tid)` (local) or the remote `wait_text`, wrapped as `NotificationText { title: None, body: Some(..) }`. agent_working: `run_kind == Some(Agent)` and not waiting, badge `BadgeKind::Running`. other: `notable_kind(&state_badges(state, tid))` in `{Failed, Dead, Bell, Stale}` sorted by kind then order (badges `Failed`, `Dead`, `Bell`, `RemoteStale`; failed detail `"exited {exit_code}"` from `unread_failures`), then `run_kind == Some(Process)` and not waiting, badge `BadgeKind::Process`.

- [ ] **Step 1: Failing tests** (build `AppState` with two projects, local fake sessions via the same constructors `badges.rs` tests use, and a `RemoteTerminal` inserted in `state.remote`):
  - `waits_from_all_projects_and_remotes_are_needs_you_oldest_first` — titles and order exact, remote row `host == Some("penkichi")`.
  - `done_and_error_waits_count_as_needs_you` — `tray_state() == NeedsYou(2)` for one ✅ and one ❌.
  - `agent_working_excludes_processes_and_waiting_terminals`.
  - `other_lists_failed_dead_bell_stale_then_processes_and_never_idle_shells`.
  - `hide_body_uses_the_fallback_text` — `detail == Some("Question")` for a ❓ with text when `hide_body`.
  - `failed_detail_names_the_exit_code` — `"exited 1"`.
  - `processes_alone_are_calm` — only a process → `TrayState::Calm`, `tooltip() == "noriba"`.
  - `tooltip_and_count_label` — `"noriba — 2 need you · 1 agent working"`, `"noriba — 1 agent working"`; `count_label(9) == "9"`, `count_label(10) == "9+"`.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib status_item::summary` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the same — Expected: PASS.
- [ ] **Step 5: Commit** — `git commit -m "feat(status-item): build the cross-project status summary for the tray (#144)"`

---

### Task 7: Gallery `StatusPopup` widget

**Files:**
- Create: `crates/noriba-gallery/src/widgets/status_popup.rs` (+ tests; split `status_popup/` into `layout.rs` / `draw.rs` if it nears 1,000 lines), export in `widgets/mod.rs`
- Modify: gallery showcase (`src/main.rs` / `viewer/widget_sections.rs`): one popup with all three sections and one `All quiet`.

**Interfaces:**
- Produces (no `TerminalId` here — rows are addressed by flat index):

```rust
pub const POPUP_WIDTH_DIP: f32 = 360.0;
pub const POPUP_MAX_HEIGHT_RATIO: f32 = 0.7;
#[derive(Clone, Debug, PartialEq)] pub struct StatusPopupRow { pub badge: BadgeKind, pub title: String, pub host: Option<String>, pub detail: Option<String>, pub age: Option<String> }
#[derive(Clone, Debug, PartialEq)] pub struct StatusPopupSection { pub header: String, pub rows: Vec<StatusPopupRow> }
#[derive(Clone, Debug, Default, PartialEq)] pub struct StatusPopup { pub sections: Vec<StatusPopupSection> }
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum PopupItem { Row(usize), OpenNoriba }
#[derive(Clone, Copy, Debug, Default, PartialEq)] pub struct PopupInteraction { pub hover: Option<PopupItem>, pub selected: Option<PopupItem>, pub scroll: f32 }
impl StatusPopup {
    pub fn content_height(&self) -> f32;                 // full height before the cap
    pub fn row_count(&self) -> usize;
    pub fn item_rects(&self, width: f32, scroll: f32) -> Vec<(PopupItem, Rect)>;
    pub fn hit_test(&self, size: (f32, f32), scroll: f32, x: f32, y: f32) -> Option<PopupItem>;
    pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette, size: (f32, f32), ui: &PopupInteraction);
}
pub fn move_selection(current: Option<PopupItem>, row_count: usize, delta: i32) -> Option<PopupItem>; // Row(0)..Row(n-1), then OpenNoriba; clamps
pub fn scroll_to_reveal(popup: &StatusPopup, size: (f32, f32), scroll: f32, item: PopupItem) -> f32;
pub fn clamp_scroll(popup: &StatusPopup, viewport_h: f32, scroll: f32) -> f32;
```

Geometry: padding 10, section header 26, one-line row 34, two-line row 48, separator 9, footer 36, `All quiet` row 34. Row look = `TerminalListItem` Hover / Active fills; badge via `draw_badge`; title `TextStyle` bold body, detail `BodySm` in `on_surface_variant`, host tag a `surface_secondary_subtle` pill, age right-aligned `BodySm`; long text `TruncateMode::End`. Canvas clip to the viewport when scrolled.

- [ ] **Step 1: Failing tests:** `empty_popup_shows_all_quiet_and_open_noriba`, `sections_stack_with_headers_and_two_line_rows` (exact y of each rect for a 2/1/2 popup), `hit_test_finds_rows_footer_and_outside` (outside → `None`), `move_selection_walks_rows_then_footer_and_clamps`, `content_taller_than_the_cap_scrolls` (30 rows, viewport 400 → `clamp_scroll` max = content − 400, hit test honours scroll), `selection_moves_scroll_to_reveal`, `draw_uses_theme_tokens_and_truncates` (`RecordingCanvas`: one text per title, ellipsis on a 200-char title).
- [ ] **Step 2: Run** `cargo test -p noriba-gallery status_popup` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — Expected: PASS; `cargo run -p noriba-gallery` shows the popup in both a light and a dark theme (look at it).
- [ ] **Step 5: Commit** — `git commit -m "feat(gallery): status popup widget with sections, scrolling and keyboard selection (#144)"`

---

### Task 8: App wiring (OS-neutral) and the platform contract

**Files:**
- Create: `crates/noriba-gui/src/app/status_item.rs` (App methods + tests in `app/tests/status_item.rs`)
- Modify: `crates/noriba-gui/src/status_item/mod.rs` (`StatusItemView`, `StatusItemInput`, `PopupKey`, `to_popup(&StatusSummary) -> StatusPopup`)
- Modify: `crates/noriba-gui/src/app/os_notify.rs:68-80` (body moves to `activate_from_outside`, the old name calls it)
- Modify: `crates/noriba-gui/src/app/render.rs` (one line after `sync_link_probes()` at `:392`: `self.sync_status_item(Instant::now());`)
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs` (`DeadlineKind::StatusItemAge`)
- Modify: `crates/noriba-gui/src/app/mod.rs` (fields `status_item_last: Option<StatusItemView>`, `status_popup: Option<PopupInteraction>`)
- Modify: platform `Window` on both OS with the contract below, implemented for test / headless windows only in this task (record calls); real Windows / macOS in Tasks 10–12. Windows: `platform/windows/status_item.rs` (new, test recorder now); macOS: `platform/macos/status_item.rs` (new, headless recorder now).

**Interfaces:**
- Consumes: Tasks 6–7.
- Produces:

```rust
// crate::status_item
#[derive(Clone, Debug, PartialEq)] pub struct StatusItemView { pub state: TrayState, pub tooltip: String, pub popup: StatusPopup }
#[derive(Clone, Copy, Debug, PartialEq)] pub enum PopupKey { Up, Down, Enter, Esc }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StatusItemInput { IconClicked, Hover { x: f32, y: f32 }, Leave, Click { x: f32, y: f32 }, Wheel { dy: f32 }, Key(PopupKey), Dismissed }
// painting is not an input: the platform calls App::render_status_popup() from its paint / redraw path
// crate::platform::Window (both OS)
pub fn set_status_item(&self, view: Option<StatusItemView>);   // None removes; deferred off the App borrow
pub fn show_status_popup(&self, content_height_dip: f32);      // opens or resizes; platform caps by work area
pub fn hide_status_popup(&self);
pub fn draw_status_popup(&self, f: impl FnOnce(&mut dyn Canvas, (f32, f32))) -> bool; // false when no surface
// test-only on test/headless windows
pub fn test_status_item(&self) -> Option<StatusItemView>;
pub fn test_status_item_pushes(&self) -> usize;
pub fn test_status_popup_open(&self) -> bool;
// App
pub fn sync_status_item(&mut self, now: Instant);        // Phase A; push only when the view changed; arm/disarm StatusItemAge
pub fn on_status_item_input(&mut self, input: StatusItemInput);
pub fn render_status_popup(&mut self);
pub fn activate_from_outside(&mut self, tid: TerminalId);
```

Behaviour: `IconClicked` toggles (open → `show_status_popup(content_height)`, `PopupInteraction::default()`, `selected = None`; open again → hide). `Click`/`Enter` on `Row(i)` → hide, then `activate_from_outside(tid_of_row(i))` if that terminal still exists (`project_of_any` is `Some`), otherwise only hide; `OpenNoriba` → hide + `bring_to_front()`. `Esc`/`Dismissed` → hide. `Wheel`/`Hover`/`Up`/`Down` update `PopupInteraction` and `invalidate` the popup (call `render_status_popup`). When the view changes while open, re-`show_status_popup` with the new height and clamp scroll. `StatusItemAge` is armed at the next whole minute after the oldest needs-you `since` while needs-you is non-empty, disarmed otherwise; its due frame just runs Phase A.

- [ ] **Step 1: Failing tests** (`app/tests/status_item.rs`, `App::new_test_app()` + `test_seed_fake_session*`; use the existing OSC 7501 byte strings and `test_run_notification_syncs`):
  - `status_item_pushes_only_when_the_view_changes` — two frames with no change → `test_status_item_pushes() == 1`.
  - `status_item_updates_while_the_window_is_hidden` — set `window_state` minimized, push a 7501 question on an inactive session, render → `test_status_item().unwrap().state == TrayState::NeedsYou(1)`.
  - `icon_click_toggles_the_popup` and `escape_and_dismiss_close_it`.
  - `clicking_a_row_activates_that_terminal_across_projects` — `active_terminal == Some(tid)`, `test_bring_to_front_requests() == 1`, popup closed.
  - `a_row_click_with_a_modal_open_only_brings_noriba_forward` (same rule as OS notifications).
  - `activating_a_vanished_terminal_only_closes_the_popup` — remove the session/terminal after opening; click → popup closed, `test_bring_to_front_requests() == 0`, active terminal unchanged.
  - `opening_the_popup_does_not_end_a_wait` — attention entry still present after `IconClicked`.
  - `status_item_age_deadline_is_armed_while_something_waits` and disarmed when the wait ends.
  - `os_notification_click_still_activates` (existing behaviour through the renamed path).
- [ ] **Step 2: Run** `cargo test -p noriba-gui status_item` — Expected: FAIL.
- [ ] **Step 3: Implement.** On test windows / headless, `set_status_item` stores the view and counts, `show/hide` flip a flag, `draw_status_popup` runs `f` on a `RecordingCanvas` sized `(360, min(h, 600))`.
- [ ] **Step 4: Run** `cargo test --workspace`, `cargo check-win`, `cargo check-mac` — Expected: PASS.
- [ ] **Step 5: Commit** — `git commit -m "feat(status-item): drive the tray view and popup from App in phase A (#144)"`

---

### Task 9: Tray icon image (pure compositor)

**Files:**
- Create: `crates/noriba-gui/src/status_item/icon.rs` (+ tests)

**Interfaces:**
- Produces:

```rust
#[derive(Clone, Debug, PartialEq)] pub struct IconImage { pub size: u32, pub bgra: Vec<u8> } // straight alpha, row-major, size*size*4
pub struct IconColors { pub working: Rgb, pub needs_you: Rgb, pub on_needs_you: Rgb }
pub fn compose_tray_icon(base: &IconImage, state: TrayState, colors: &IconColors) -> IconImage;
```

Decision: the base is noriba's own app icon at the tray size (the platform supplies it); state is an overlay, not a recolour, so the mark stays recognisable. `Calm` → base unchanged. `Working` → filled disc, diameter `round(size * 0.44)`, bottom-right corner, `working` colour, 1-px `size/16`-scaled transparent ring cut around it. `NeedsYou(n)` → filled disc, diameter `round(size * 0.62)`, top-right corner, `needs_you` colour, with `count_label(n)` drawn in `on_needs_you` using a built-in 3×5 pixel digit font (glyphs `0-9` and `+`) scaled by `max(1, size / 16)`, centred. Colours come from the default theme's `status_running` / `attention` / `on_primary` (the tray is not themed).

- [ ] **Step 1: Failing tests:** `calm_returns_the_base`, `working_paints_the_bottom_right_disc_only` (pixel at the disc centre == working colour, top-right pixel == base), `needs_you_paints_count_digits` (for `NeedsYou(3)` at 16 px the 3×5 "3" pattern appears in `on_needs_you` at the expected pixels), `ten_or_more_shows_nine_plus`, `scales_to_32px` (disc diameters 14 / 20).
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib status_item::icon` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — Expected: PASS.
- [ ] **Step 5: Commit** — `git commit -m "feat(status-item): compose the tray icon states over the app icon (#144)"`

---

### Task 10: Windows: notification-area icon

**Files:**
- Modify: `crates/noriba-gui/src/platform/windows/status_item.rs` (real implementation behind the Task 8 contract)
- Modify: `platform/windows/timer.rs` (`pub const WM_NORIBA_TRAY: u32 = WM_APP + 7;`) and the re-export list in `platform/windows/mod.rs:259-263`
- Modify: `platform/windows/wnd_proc.rs` (arm for `WM_NORIBA_TRAY` → `DispatchOp::StatusItem(StatusItemInput::IconClicked)`; arm for the registered `"TaskbarCreated"` message → `status_item::recreate()`; `status_item::flush()` added to the post-dispatch flush list at `:491-498`; `DispatchOp::StatusItem` + dispatch arm + `WindowHandler::on_status_item_input` default no-op)
- Modify: `platform/windows/runner.rs` (`on_status_item_input` → `self.app.on_status_item_input(input); self.invalidate();`)
- Modify: `crates/noriba-gui/src/main_windows.rs:288-292` (`shutdown_status_item()` after `shutdown_os_notifications()`), `crash/panic_hook.rs` before `exit(1)` (`remove_status_item_for_crash()`)
- Test: `crates/noriba-gui/tests/status_item_windows.rs`

**Interfaces:**
- Consumes: Task 8 contract, Task 9 `compose_tray_icon`, `single_instance::instance_key_for_exe`.
- Produces: `pub fn tray_guid(instance_key: &str) -> GUID` (fixed 64-bit namespace in the high half, the 16-hex key in the low half); `pub fn shutdown_status_item()`; `pub fn remove_status_item_for_crash()` (reads a process-global `static TRAY: Mutex<Option<TrayRecord>>` with hwnd, uID and GUID).

Behaviour: `NIM_ADD` with `NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_GUID | NIF_SHOWTIP`, `uCallbackMessage = WM_NORIBA_TRAY`, then `NIM_SETVERSION` (`NOTIFYICON_VERSION_4`). On failure: `NIM_DELETE` by GUID (stale registration), retry once without `NIF_GUID` (uID 1), then give up and `log::warn!`. Icon size `GetSystemMetricsForDpi(SM_CXSMICON, dpi)`; base = the exe's icon loaded the same way `Window::create` loads it, read with `GetIconInfo` + `GetDIBits`; composed with Task 9; turned into an `HICON` with `CreateIconIndirect`; the previous `HICON` destroyed after `NIM_MODIFY`. Callback (`LOWORD(lParam)`): `NIN_SELECT`, `NIN_KEYSELECT`, `WM_CONTEXTMENU` → `IconClicked`. All `Shell_NotifyIconW` calls happen in `flush()` (outside the App borrow). Test windows: never call the shell; keep the recorder from Task 8.

- [ ] **Step 1: Failing tests:** unit `tray_guid_is_stable_per_instance_and_differs_across_paths`; `tests/status_item_windows.rs`: `tray_callback_opens_the_popup` (`create_test_with_real_proc`, `install_handler_for_test`, seed a wait, `h.send(WM_NORIBA_TRAY, 0, NIN_SELECT as isize)`, assert `test_status_popup_open()`), `test_windows_never_touch_the_shell` (recorder only).
- [ ] **Step 2: Run** `cargo test -p noriba-gui --test status_item_windows` and the unit test — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the tests — Expected: PASS. Then run the app (`cargo run -p noriba-gui`): icon appears (in `^`), pin it, quit and relaunch → still pinned; `taskkill /IM explorer.exe /F` then `start explorer` → icon returns; a question from Claude Code turns it amber with `1`.
- [ ] **Step 5: Commit** — `git commit -m "feat(windows): noriba status icon in the notification area (#144)"`

---

### Task 11: Windows: the popup window

**Files:**
- Modify: `crates/noriba-gui/src/platform/windows/status_item.rs` (or `status_popup.rs` next to it if `status_item.rs` passes ~600 lines)
- Modify: `platform/windows/wnd_proc.rs` (`DispatchOp::StatusPopupPaint` → `Runner` → `App::render_status_popup()`)
- Test: `crates/noriba-gui/tests/status_item_windows.rs`

**Interfaces:**
- Consumes: Task 8 contract; App's `Rc<DWriteFontLoader>` passed like `set_modal_surfaces` does (`show_status_popup` gets it through a `Window::set_status_popup_fonts(Rc<DWriteFontLoader>)` call made once from `App::new` on Windows).
- Produces: `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct RectPx { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }` and `pub fn popup_origin(anchor: RectPx, work: RectPx, size: (i32, i32)) -> (i32, i32)` (pure, OS-neutral body so it is unit-testable); `#[doc(hidden)] pub fn test_create_status_popup_hidden(&self) -> Option<isize>` on `Window` (creates the real popup HWND without showing it and returns it; used only by `tests/status_item_windows.rs`).

Behaviour: class `noriba_status_popup` (registered once, arrow cursor, `CS_DROPSHADOW`); `CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, …, WS_POPUP, …, owner = None)` — **no owner** (spec §5.1, Task 1 (b)). Size `360 × min(content, 0.7 × work height)` DIP × `GetDpiForWindow` scale. Anchor from `Shell_NotifyIconGetRect` (fallback: cursor position); `popup_origin`: anchor below the work area → above it (8 px gap), above → below, left of it → right, right of it → left; x/y clamped inside `work`. Show with `SW_SHOW` + `SetForegroundWindow(popup)` from `flush()` (the tray click grants foreground). Backend `D2dBackend::new_with_fonts(hwnd, w, h, scale, fonts)`; `WM_PAINT` → `StatusPopupPaint`; `WM_MOUSEMOVE` (with `TrackMouseEvent` for `Leave`), `WM_LBUTTONUP`, `WM_MOUSEWHEEL`, `WM_KEYDOWN` (`VK_UP`/`VK_DOWN`/`VK_RETURN`/`VK_ESCAPE`) → `StatusItemInput` in DIP; `WM_ACTIVATE(WA_INACTIVE)` → `Dismissed`; `WM_DPICHANGED` like `modal.rs:746-765`. The popup is not part of `modal::is_own_window`, so it never counts as noriba having focus (spec §8-3).

- [ ] **Step 1: Failing tests:** unit `popup_origin_sits_above_a_bottom_taskbar_and_clamps` (and top / left / right cases); integration `popup_window_has_no_owner_and_is_a_tool_window` (`create_test_with_real_proc` + `test_create_status_popup_hidden()`: assert `GetWindow(GW_OWNER)` is null and `WS_EX_TOOLWINDOW | WS_EX_TOPMOST` are set), `popup_paint_draws_through_app` (`present_count` grows after `StatusPopupPaint`), `popup_deactivation_dismisses`.
- [ ] **Step 2: Run** — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the tests; then by hand with noriba on desktop 2 and the browser on desktop 1: click the icon → popup on desktop 1 above the icon; ↑↓ Enter on a row → desktop switches, terminal active; Esc / click outside closes; 150% scale looks right.
- [ ] **Step 5: Commit** — `git commit -m "feat(windows): status popup window drawn with the gallery widget (#144)"`

---

### Task 12: macOS: menu bar item and popup (implemented on the Mac)

Run on the Mac (role `mac`): 洋一郎さん pushes `feat/tray-status`, then the Windows side sends this task with `noriba-cli msg send --role mac` and waits for the reply. Code must already pass `cargo check-mac` from Windows before handing over.

**Files:**
- Modify: `crates/noriba-gui/src/platform/macos/status_item.rs` (real implementation behind the Task 8 contract; split `status_popup.rs` if large)
- Modify: `platform/macos/event_loop/pending.rs` (`PendingInput::StatusItem(StatusItemInput)`), `event_loop/host.rs` (apply → `self.app.on_status_item_input(..)`), `event_loop/run.rs` (`MainWindow.status_item` keeps the objects alive), `event_loop/app_delegate.rs:85` (`applicationWillTerminate:` removes the item)
- Test: `crates/noriba-gui/tests/macos_events/status_item.rs` (+ `mod` line and table rows in `macos_events/main.rs`)

**Interfaces:**
- Consumes: Task 8 contract; `MetalBackend::new_with_fonts(layer, self.backend.coretext_font_loader())`.

Behaviour: `NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength)`; button image = `NSImage` from `assets/noriba-256.png` (`include_bytes!`, same const as `os_notify.rs:117`) at 18×18 pt, not a template; `attributedTitle`: `Calm` → empty, `Working` → `"●"` in `status_running`, `NeedsYou(n)` → `"● {count_label(n)}"` in `attention`; tooltip = `StatusItemView::tooltip`. Button action target = a `define_class!` NSObject like `MenuTarget` (`menu.rs:37-75`) dispatching `PendingInput::StatusItem(IconClicked)`. Popup: an `NSPanel` subclass (`canBecomeKeyWindow` → true, `NSWindowStyleMaskNonactivatingPanel | Borderless`, level `NSPopUpMenuWindowLevel`, `hidesOnDeactivate` false) placed under the button (`button.window().frame()`), clamped to `screen.visibleFrame()`; content view built like `ModalView` (`setLayer(CAMetalLayer)` **before** `setWantsLayer(true)`), `contentsScale` = screen backing scale; drawing via the redraw scheduler → `App::render_status_popup()` (not gated on the main window being hidden); mouse / scroll / key events → `PendingInput::StatusItem(..)`; `windowDidResignKey:` → `Dismissed`. All AppKit work from `set_status_item` / `show` / `hide` runs through `DispatchQueue::main().exec_async` (never while App is borrowed). `WindowOpts::test()` windows keep the headless recorder.

- [ ] **Step 1: Failing tests** (`macos_events/status_item.rs`, `MacHarness::new()`): `status_item_title_shows_the_count` (seed a wait via `h.with_app`, pump; the real item is not created under the test harness — assert the recorded view's state), `popup_input_reaches_app_through_pending_input` (dispatch `StatusItem(IconClicked)` then `Key(Esc)`), and a unit test for the panel origin clamp.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --test macos_events -- status_item::` — Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** the tests and by hand: noriba on Space 2, browser on Space 1 → menu bar shows `● 1` on a question, click → panel under the item, Enter → Space switches and the terminal is active; light / dark menu bar.
- [ ] **Step 5: Commit and push** (the Mac side) — `git commit -m "feat(macos): noriba status item in the menu bar with the status popup (#144)"`; reply to role `win` with the commit hash and test results.

---

### Task 13: QA manifests, rules, history, version, gates

**Files:**
- Create: `docs/qa/status-item.toml` (`area = "status-item"`, items `STATUS-001`…)
- Modify: `docs/qa/sidebar.toml` (`SIDEBAR-027`… process gear / grey dot / no motion), `docs/qa/messaging.toml` (`MSG-039` `AgentWorking` round trip)
- Modify: `.agents/rules/invariants.md` (Sidebar: "Running" splits into agent (spins) and process (static ⚙️); Notifications / new Status item section: built in Phase A, pushed only on change, popup unowned and not counted as noriba focus, one icon per exe path, test windows never touch the shell)
- Modify: `docs/history.md`, `CLAUDE.md` (version line), workspace `Cargo.toml` version `0.5.28` (before the tag)

- [ ] **Step 1: Write the manifest rows.** `auto` rows point only at tests that prove the whole title on the listed OS (Task 2–12 test names); `manual` rows (`reason = "os-event"`, `recheck = "when-touched"`, `paths` = the two `status_item.rs` files) carry the hand checks of Tasks 10–12 Step 4: virtual desktop / Space flow, pin survives restart, Explorer restart, taskbar position, light / dark, 150% / 200%, notch overflow on macOS.
- [ ] **Step 2: Run** `cargo xtask qa lint` — Expected: PASS.
- [ ] **Step 3: Update rules, history, CLAUDE.md, version.**
- [ ] **Step 4: Gate 1 (Windows)** — `cargo xtask qa run --record 0.5.28` on a clean tree, exit 0; then ask the Mac (role `mac`) for its Gate 1 and `cargo xtask qa merge 0.5.28` / `cargo xtask qa status 0.5.28`.
- [ ] **Step 5: Commit** — `git commit -m "docs(qa): status item manifests, rules and v0.5.28 history (#144)"`; then Gate 2 (whole-branch review) and the PR (`Closes #144.`).
