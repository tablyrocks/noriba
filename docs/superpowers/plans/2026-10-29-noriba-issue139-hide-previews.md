# Hide Previews (Issue #139) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let a project hide its preview carousel (a double-arrow button in the main terminal card's header, `Ctrl+Shift+P` / `Cmd+P`, View ▸ Toggle Previews) and give the freed 140 px to the main terminal and viewer cards; a project with at most one carousel row never shows it.

**Architecture:** One pure rule on `AppState` decides whether the active project's carousel is shown: at least two rows (`terminal_rows(pid)`) and no manual hide whose recorded row set still equals today's. `LayoutEngine::compute` injects the carousel height (140 or 0) every frame like the sidebar width, the tree omits the carousel node when hidden, and the existing layout-driven PTY resize does the rest. `App::sync_previews_hidden` (once per frame, before the tree is built) clears a manual hide whose row set changed, saves, and re-pushes remote `Wants`.

**Tech Stack:** Rust 1.98.1, taffy layout, `noriba-gallery` widgets (`IconButton`, `RecordingCanvas`), `noriba-gui` `App` / `InputRouter` / `FakePty` test harness, `noriba-config` workspace TOML.

**Spec:** `docs/superpowers/specs/2026-10-29-noriba-issue139-hide-previews-design.md`

## Global Constraints

- Comments, commit messages and Issue / PR text are single-line English (Directive 3). Commit subjects end with `(#139)`.
- Every source file stays under ~1,000 lines (Directive 4). `state/app_state.rs` is at 997 and `app/modal_ops.rs` at 1,240: `app_state.rs` gains nothing (the new rule lives in `state/app_state_previews.rs`), `modal_ops.rs` gains only one 4-line match arm.
- Both `cargo check-win` and `cargo check-mac` pass (Directive 5); `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` are clean.
- Carousel height: `PREVIEW_CAROUSEL_HEIGHT_PX` = 140 when shown, 0 when hidden. Shown ⇔ `rows.len() >= 2 && !manually_hidden` (spec §3.1).
- Row-set comparison is by set of `TerminalId`, never by count or order (spec D7).
- Shortcut letter `P` (`VK_P = 0x50`): Windows `Ctrl+Shift+P`, Mac `Cmd+P`. Menu title `Toggle Previews`, tag `14`, right after `Toggle Sidebar` in the View menu.
- Button: `IconButtonSize::Sm`, `IconButtonVariant::Ghost`, 8 px (`GAP`) left of the header's right-end slot (`header_action_x()`); icon `DoubleArrowUp` while shown, `DoubleArrowDown` while hidden; no button when the project has at most one row. Labels `Hide previews (Ctrl+Shift+P)` / `Show previews (Ctrl+Shift+P)` on Windows, `Hide previews (⌘P)` / `Show previews (⌘P)` on macOS. The word "maximize" appears nowhere.
- `workspace.toml`: `PersistedProject.previews_hidden: bool`, `#[serde(default)]`, declared before `terminals`; schema version unchanged.
- Never set the Issue to Done by hand; the PR body starts with `Closes #139.`.

## Review Focus

1. **A remote peer's connection blips while previews are hidden** (`PeerLost`, then the same `Terminals` list again): the carousel must stay hidden (Task 4 test `a_peer_blip_keeps_previews_hidden`).
2. **The user closes one terminal and opens another in the same project** (count unchanged, set changed): the carousel must come back (Task 4 test `swapping_a_terminal_resets_the_hide`).
3. **The hide was made in project A, then a terminal is added to A while B is active**: switching back to A shows the carousel, and B was never affected (Task 4 test `a_change_in_a_background_project_resets_on_return`).
4. **`Ctrl+Shift+P` in a single-terminal project**: nothing changes, nothing reaches the shell, and the Windows `WM_CHAR` 0x10 is still dropped (Task 7 test `ctrl_shift_p_is_a_no_op_with_one_row_and_types_nothing`).
5. **Hidden carousel while scrolling or selecting via `ensure_preview_visible` / `carousel_next` / `Ctrl+Shift+1..9`**: no panic, and the scroll offset is valid again when the carousel returns (Task 4 test `carousel_scroll_survives_a_hidden_stretch`).

---

### Task 1: Branch, Issue to In Progress, commit the spec and plan

**Files:**
- Create: branch `feat/hide-previews` from `main`
- Commit: `docs/superpowers/specs/2026-10-29-noriba-issue139-hide-previews-design.md`, this plan

- [ ] **Step 1: Create the branch**

```bash
git switch -c feat/hide-previews
```

- [ ] **Step 2: Move Issue #139 to In Progress** with the project-local skill `noriba-issue-tracking` (transition 2, "branch created").

Expected: the board shows #139 under In Progress.

- [ ] **Step 3: Commit the spec and plan**

```bash
git add docs/superpowers/specs/2026-10-29-noriba-issue139-hide-previews-design.md docs/superpowers/plans/2026-10-29-noriba-issue139-hide-previews.md
git commit -m "docs(spec): hide the preview carousel per project and give its height to the main area (#139)"
```

---

### Task 2: `PersistedProject.previews_hidden`

**Files:**
- Modify: `crates/noriba-config/src/workspace.rs` (`PersistedProject`, tests)
- Modify: `crates/noriba-config/src/workspace_io.rs:168` area (default struct literal) and every other `PersistedProject { .. }` literal the compiler flags

**Interfaces:**
- Produces: `PersistedProject.previews_hidden: bool` (default `false`), used by Task 3.

- [ ] **Step 1: Write the failing tests** in `workspace.rs`'s `mod tests`

```rust
#[test]
fn previews_hidden_round_trips_before_the_terminals_table() {
    let mut ws = sample();
    ws.projects[0].previews_hidden = true;
    let text = toml::to_string(&ws).unwrap();
    let flag = text.find("previews_hidden = true").expect(&text);
    let table = text.find("[[projects.terminals]]").expect(&text);
    assert!(flag < table, "{text}");
    let parsed: WorkspaceState = toml::from_str(&text).unwrap();
    assert!(parsed.projects[0].previews_hidden);
}

#[test]
fn a_file_without_previews_hidden_shows_previews() {
    // A v0.5.29 file: the key is absent.
    let text = toml::to_string(&sample()).unwrap().replace("previews_hidden = false\n", "");
    let parsed: WorkspaceState = toml::from_str(&text).unwrap();
    assert!(!parsed.projects[0].previews_hidden);
}
```

(Use the serializer the existing `sidebar_collapsed_round_trips_and_defaults_to_false` test uses if it is not `toml::to_string`.)

- [ ] **Step 2: Run** `cargo test -p noriba-config previews_hidden` — Expected: FAIL (no field).

- [ ] **Step 3: Add the field** `#[serde(default)] pub previews_hidden: bool` to `PersistedProject`, after `passcode` and before `terminals`, with a doc comment: `/// #139: the user hid this project's preview carousel. Missing in older files (= shown); keep it before the \`terminals\` table.` Set `false` in `sample()` and every other literal.

- [ ] **Step 4: Run** `cargo test -p noriba-config` — Expected: PASS.

- [ ] **Step 5: Commit** — `git commit -m "feat(config): persist a per-project previews_hidden flag (#139)"`

---

### Task 3: The shown rule, the row-set hide, and its persistence

**Files:**
- Modify: `crates/noriba-gui/src/state/project.rs` (`Project`)
- Create: `crates/noriba-gui/src/state/app_state_previews.rs` (+ `mod` line in `state/mod.rs`)
- Modify: `crates/noriba-gui/src/state/persist.rs` (`persisted_project`, `project_from_persisted` / `from_workspace`)
- Test: `#[cfg(test)] mod tests` in `app_state_previews.rs`; persistence tests next to the existing ones in `persist.rs`

**Interfaces:**
- Consumes: `PersistedProject.previews_hidden` (Task 2), `AppState::terminal_rows(pid) -> Vec<TerminalId>` (existing).
- Produces (all `impl AppState`, in `app_state_previews.rs`):
  - `pub struct HiddenRows(BTreeSet<TerminalId>)` with `HiddenRows::of(rows: &[TerminalId]) -> Self` and `PartialEq` (in `state/project.rs` or the new file; `Project.previews_hidden: Option<HiddenRows>`). `TerminalId` must be `Ord`; derive it if it is not.
  - `pub fn previews_toggle_available(&self, pid: ProjectId) -> bool` — `terminal_rows(pid).len() >= 2`.
  - `pub fn previews_shown(&self, pid: ProjectId) -> bool` — spec §3.1.
  - `pub fn active_previews_shown(&self) -> bool` — `active_project.is_some_and(|p| self.previews_shown(p))`.
  - `pub fn toggle_previews_hidden(&mut self, pid: ProjectId) -> bool` — no-op returning `false` when the toggle is not available; otherwise flips `Some(HiddenRows::of(rows))` ⇔ `None` and returns `true`.
  - `pub fn reset_changed_previews_hidden(&mut self, pid: ProjectId) -> bool` — `Some(h)` with `h != HiddenRows::of(rows)` becomes `None`, returns `true`; otherwise `false`.

- [ ] **Step 1: Write the failing tests** (seed with `AppState::seeded()` and local `TerminalSpec`s, as `app_state_remote.rs`'s neighbours do)

```rust
#[test] fn one_row_never_shows_and_cannot_toggle()      // rows 0 and 1: previews_shown false, toggle returns false, previews_hidden stays None
#[test] fn two_rows_show_until_toggled_and_back()       // shown; toggle -> !shown and Some; toggle -> shown and None
#[test] fn adding_a_row_resets_the_hide()               // hide with 2, add a 3rd: reset returns true, shown again
#[test] fn removing_a_row_down_to_two_resets_the_hide() // hide with 3, remove 1
#[test] fn swapping_a_row_resets_the_hide()             // hide with {a,b}, replace b by c: reset true
#[test] fn the_same_set_in_another_order_keeps_the_hide() // reorder p.terminals: reset false, still hidden
#[test] fn the_hide_is_per_project()                    // hide pid A; previews_shown(B) is true
```

- [ ] **Step 2: Run** `cargo test -p noriba-gui app_state_previews` — Expected: FAIL (module missing).

- [ ] **Step 3: Implement** `Project.previews_hidden` (default `None` wherever `Project` is built) and the functions above.

- [ ] **Step 4: Write the failing persistence tests** in `persist.rs`

```rust
#[test] fn a_hidden_project_saves_previews_hidden_true()   // snapshot(state).projects[i].previews_hidden == true
#[test] fn a_saved_hide_restores_over_the_local_terminals() // from_workspace: previews_hidden == Some(HiddenRows::of(local ids)), previews_shown false with 2 locals
```

- [ ] **Step 5: Implement** `persisted_project`: `previews_hidden: p.previews_hidden.is_some()`; restore: `true` → `Some(HiddenRows::of(&local terminal ids))`, `false` → `None`.

- [ ] **Step 6: Run** `cargo test -p noriba-gui app_state_previews persist` — Expected: PASS.

- [ ] **Step 7: Commit** — `git commit -m "feat(state): decide per project whether previews show, keyed by the row set at hide time (#139)"`

---

### Task 4: Layout, tree, per-frame reset and `App::toggle_previews`

**Files:**
- Modify: `crates/noriba-gui/src/layout.rs` (`compute` + its doc comment "two inputs" → three)
- Modify: `crates/noriba-gui/src/widget_tree/build.rs:158-167` (skip the carousel node)
- Create: `crates/noriba-gui/src/app/previews.rs` (+ `mod previews;` in `app/mod.rs`)
- Modify: `crates/noriba-gui/src/app/render.rs:495` (call `sync_previews_hidden` right before `build_widget_tree_at`)
- Test: `crates/noriba-gui/tests/hide_previews.rs` (new, OS-neutral; fixture copied from `tests/sidebar_collapse.rs`), layout unit test in `layout.rs`

**Interfaces:**
- Consumes: Task 3's `active_previews_shown`, `toggle_previews_hidden`, `reset_changed_previews_hidden`.
- Produces:
  - `pub fn toggle_previews(&mut self)` on `App` (spec §3.7): no active project or toggle unavailable → return; else flip, `mark_dirty()`, `push_wants()`, `window().invalidate()`.
  - `pub(super) fn sync_previews_hidden(&mut self)` on `App`: for the active project, `reset_changed_previews_hidden`; on `true`, `mark_dirty()` and `push_wants()`. (Refines spec §3.2: the reset runs in `App` just before the build, so `build_widget_tree_at` stays free of save / messaging side effects.)
  - `push_wants` becomes `pub(super)` in `app/remote.rs` if `previews.rs` cannot reach it.

- [ ] **Step 1: Write the failing layout test** in `layout.rs`

```rust
#[test]
fn a_hidden_carousel_has_zero_height_and_the_main_area_takes_it() {
    // seeded state with two local terminals in the active project; hide it via toggle_previews_hidden
    // shown: carousel.height == 140; hidden: carousel.height == 0,
    // hidden main.height == shown main.height + 140, main.y == header.bottom()
}
```

- [ ] **Step 2: Write the failing integration tests** in `tests/hide_previews.rs` (fixture: `App::new_test_app`, `test_seed_fake_session` twice, `InputRouter::with_scheme`)

```rust
#[test] fn toggling_hides_the_carousel_and_grows_the_terminal()
    // frame; rows_before = test_session_dims(tid).1; toggle_previews(); frame;
    // test_widget_rect_px(&WidgetId::PreviewCarousel) is None; dims.1 > rows_before; cols unchanged;
    // toggle back; frame; dims == before; fake outgoing is empty
#[test] fn the_viewer_card_grows_with_the_terminal()        // open a viewer (existing test helper), compare ViewerContainer rect heights: +140 * scale (±1 px)
#[test] fn one_terminal_never_shows_the_carousel()          // one session: PreviewCarousel rect None; toggle_previews() leaves previews_hidden None
#[test] fn adding_a_terminal_brings_the_carousel_back()     // hide with 2; test_seed_fake_session_inactive(); frame: carousel rect Some
#[test] fn swapping_a_terminal_resets_the_hide()            // hide with 3; test_close_terminal(one); seed another; frame: shown
#[test] fn switching_the_active_terminal_keeps_the_hide()   // set_active_terminal(other row); frame: still hidden
#[test] fn a_change_in_a_background_project_resets_on_return() // hide A; switch to B (shown); add a terminal to A while B is active; switch to A; frame: shown
#[test] fn carousel_scroll_survives_a_hidden_stretch()      // 5 terminals, scroll right (carousel_next), hide, ensure_preview_visible + carousel_next, show, frame: no panic, every drawn card index < 5
#[test] fn the_hide_is_saved_and_a_reset_is_saved_too()     // with the test save sink (if new_test_app has none, assert via crate::state::persist::snapshot(app.state()))
```

and in `src/app/tests/remote_tree.rs` style (needs `feed`; add to a new `src/app/tests/previews_remote.rs` registered in `app/tests/mod.rs`):

```rust
#[test] fn a_peer_blip_keeps_previews_hidden()   // 1 local + 1 remote; hide; push PeerLost then the same Terminals; sync; frame: still hidden
#[test] fn a_new_remote_terminal_shows_previews() // hide; feed a list with one more uuid; frame: shown
#[test] fn a_remote_gone_down_to_one_row_hides()  // 1 local + 1 remote shown; Gone: rows 1, carousel hidden, no button
```

- [ ] **Step 3: Run** `cargo test -p noriba-gui --test hide_previews` and `cargo test -p noriba-gui previews_remote layout` — Expected: FAIL.

- [ ] **Step 4: Implement**: in `LayoutEngine::compute`, `set_style(self.preview_carousel, ...)` with height `if state.active_previews_shown() { PREVIEW_CAROUSEL_HEIGHT_PX } else { 0.0 }` (keep `flex_shrink: 0.0`); in `build.rs`, when `!state.active_previews_shown()`, set `state.preview_visible_count = 0` and push no `PreviewCarousel` node; `previews.rs` with `toggle_previews` / `sync_previews_hidden`; the one call in `render.rs`. `test_build_widget_tree` (test_support.rs:376) calls `sync_previews_hidden` too so unit tests see the same reset.

- [ ] **Step 5: Run** the tests of Step 3 and `cargo test -p noriba-gui --test layout_tree --test sidebar_collapse` — Expected: PASS (existing layout tests keep two seeded terminals or one; fix only assertions that assumed a carousel with one row, and say so in the commit body).

- [ ] **Step 6: Commit** — `git commit -m "feat(gui): hide the carousel per project and give its 140 px to the main area (#139)"`

---

### Task 5: The double-arrow icon and the header button in the gallery

**Files:**
- Modify: `crates/noriba-gallery/src/primitives/icon.rs` (`IconName`)
- Modify: `crates/noriba-gallery/src/widgets/main_terminal_container.rs` (now 558 lines; if tests push it past ~900, move its tests to `main_terminal_container_tests.rs` with `#[path]`, as other widgets do)
- Modify: `crates/noriba-gallery/src/widgets/mod.rs` (export `PreviewsButton`)

**Interfaces:**
- Produces:
  - `IconName::DoubleArrowUp` (`'\u{eacf}'`, `keyboard_double_arrow_up`), `IconName::DoubleArrowDown` (`'\u{ead0}'`, `keyboard_double_arrow_down`). Verify both against the bundled `assets/MaterialSymbolsRounded-VariableFont.ttf` cmap (fontTools `ttx -t cmap` or the gallery showcase) before committing; fix the code point if it renders blank.
  - `pub enum PreviewsButton { Hide, Show }` (`Hide` draws `DoubleArrowUp`, `Show` draws `DoubleArrowDown`).
  - `MainTerminalContainer::with_previews_button(self, Option<PreviewsButton>) -> Self`, `with_previews_state(self, InteractionState) -> Self`, `pub fn previews_button(&self) -> Option<IconButton>` (rect: right edge at `header_action_x() - GAP_PX`, `IconButtonSize::Sm`, vertically centred like `close_button`), `pub const GAP_PX: f32 = 8.0`.
  - `MainTerminalContainerHit::Previews`.
  - The name pill and status label clamp against `previews_button().rect.x` when present, else `header_action_x()` as today.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn no_previews_button_leaves_the_header_geometry_unchanged() // name_pill_rect / status_label_rect / close_button equal the v0.5.29 values for None
#[test] fn the_previews_button_sits_left_of_the_close_slot()        // Close and None: button.right() == close.x - 8.0; same y and height as close
#[test] fn the_previews_button_sits_left_of_the_reply_button()      // Reply: button.right() == reply.x - 8.0
#[test] fn a_long_name_stops_before_the_previews_button()           // name_pill_rect.right() <= button.x - PAD_X
#[test] fn hit_test_reports_previews()                              // centre of the button -> Some(Previews)
#[test] fn hide_draws_the_up_arrow_and_show_the_down_arrow()        // RecordingCanvas: the glyph drawn is IconName::DoubleArrowUp / Down's codepoint
```

- [ ] **Step 2: Run** `cargo test -p noriba-gallery main_terminal_container` — Expected: FAIL.

- [ ] **Step 3: Implement** the icon names, the enum, the builders, the rect, the clamp, the hit and the draw (in `draw_above_body`, after the close / reply button). Set the button's `label` to the spec's copy; the gallery takes the label string from the caller (`with_previews_button` stays string-free; add `with_previews_label(String)` or put the label on `PreviewsButton` — pick one and use it in Task 6).

- [ ] **Step 4: Run** `cargo test -p noriba-gallery` — Expected: PASS.

- [ ] **Step 5: Commit** — `git commit -m "feat(gallery): a double-arrow previews button in the main terminal header (#139)"`

---

### Task 6: Wire the button through the tree, draw, hit map and dispatch

**Files:**
- Modify: `crates/noriba-gui/src/widget_tree/node.rs:197` (`WidgetNode::MainTerminalContainer.previews_button: Option<PreviewsButton>`)
- Modify: `crates/noriba-gui/src/widget_tree/build.rs:172` (fill it)
- Modify: `crates/noriba-gui/src/widget_tree/draw/main_terminal.rs` and its caller in `draw/mod.rs`
- Modify: `crates/noriba-gui/src/widget_id.rs` (`WidgetId::MainTerminalPreviews`)
- Modify: `crates/noriba-gui/src/dispatch.rs` (`WidgetAction::TogglePreviews`, map `MainTerminalPreviews`, tests next to `sidebar_collapse_and_expand_buttons_map_to_toggle_sidebar`)
- Modify: `crates/noriba-gui/src/app/modal_ops.rs:943` area (one arm: `WidgetAction::TogglePreviews => { self.toggle_previews(); }`)
- Test: `crates/noriba-gui/tests/hide_previews.rs`

**Interfaces:**
- Consumes: Task 4's `App::toggle_previews`, Task 5's `PreviewsButton` / `previews_button()` / `with_previews_state`.
- Produces: `WidgetId::MainTerminalPreviews`, `WidgetAction::TogglePreviews` (Task 7 reuses the action name only through `toggle_previews`).

- [ ] **Step 1: Write the failing tests** in `tests/hide_previews.rs`

```rust
#[test] fn clicking_the_button_hides_and_shows()      // two terminals: click_widget(&WidgetId::MainTerminalPreviews) -> hidden; again -> shown
#[test] fn one_terminal_has_no_previews_button()      // rect(&WidgetId::MainTerminalPreviews) is None
#[test] fn the_button_is_left_of_close_and_inside_the_header() // rect right < MainTerminalClose rect left; vertical centres within 1 px
#[test] fn dispatching_toggle_previews_toggles()      // app.dispatch(WidgetAction::TogglePreviews)
```

and in `dispatch.rs`: `main_terminal_previews_maps_to_toggle_previews`.

- [ ] **Step 2: Run** `cargo test -p noriba-gui --test hide_previews dispatch` — Expected: FAIL.

- [ ] **Step 3: Implement**: `build.rs` sets `previews_button = state.active_project.filter(|p| state.previews_toggle_available(*p)).map(|_| if state.active_previews_shown() { Hide } else { Show })`; draw pushes the hit `(rect, Radius::Full.px(h), WidgetId::MainTerminalPreviews)` and draws the hover overlay with `animations.hover_value(WidgetId::MainTerminalPreviews, now)`, exactly like `MainTerminalClose`; labels from Global Constraints chosen by `ShortcutScheme::current()`.

- [ ] **Step 4: Run** `cargo test -p noriba-gui --test hide_previews --test hit_test --test dispatch_matrix` and `cargo test -p noriba-gui dispatch` — Expected: PASS (add the new id to `dispatch_matrix` if it enumerates every `WidgetId`).

- [ ] **Step 5: Commit** — `git commit -m "feat(gui): the main terminal header button toggles the previews (#139)"`

---

### Task 7: `Ctrl+Shift+P` / `Cmd+P` and View ▸ Toggle Previews

**Files:**
- Modify: `crates/noriba-gui/src/shortcut.rs` (`VK_P`, `ShortcutAction::TogglePreviews` after `ToggleSidebar`, `SHORTCUT_ACTIONS: [_; 23]`, `group_action`, `key_equivalent_for`, tests)
- Modify: `crates/noriba-gui/src/app/input/keyboard.rs:279` (arm calling `self.toggle_previews()`, returning `true`)
- Modify: `crates/noriba-gui/src/app/menu.rs` (`MENU_COMMANDS: [_; 15]`, tag 14 both ways, title, View section right after `ToggleSidebar`, `menu_item_enabled`, tests incl. renaming `toggle_sidebar_is_tag_13_and_last_in_the_windows_view_menu` since Toggle Previews is now last)
- Test: `crates/noriba-gui/tests/hide_previews.rs`, `crates/noriba-gui/tests/input_router.rs`, `crates/noriba-gui/tests/menu_commands.rs`

**Interfaces:**
- Consumes: `App::toggle_previews` (Task 4).
- Produces: `ShortcutAction::TogglePreviews`, `MenuCommand::Shortcut(TogglePreviews)` tag 14.

- [ ] **Step 1: Write the failing tests**

```rust
// shortcut.rs
#[test] fn toggle_previews_is_ctrl_shift_p_and_cmd_p() // both schemes, key_to_shortcut and key_equivalent_for round trip; SHORTCUT_ACTIONS contains it
// tests/hide_previews.rs (VK_P = 0x50)
#[test] fn ctrl_shift_p_toggles_and_a_modal_blocks_it()           // mirror ctrl_shift_b_toggles_and_a_modal_blocks_it
#[test] fn cmd_p_toggles_on_the_mac_scheme_and_ctrl_shift_p_does_not()
#[test] fn ctrl_shift_p_is_a_no_op_with_one_row_and_types_nothing() // Consumed, previews_hidden None, outgoing empty, then on_char(0x10) sends nothing
// tests/input_router.rs
#[test] fn ctrl_shift_p_drops_only_its_own_control_char()        // mirror a_letter_shortcut_drops_only_its_own_control_char with 0x10
// tests/menu_commands.rs
#[test] fn toggle_previews_menu_item_is_enabled_only_with_two_rows_and_toggles_once()
// menu.rs
#[test] fn toggle_previews_is_tag_14_right_after_toggle_sidebar_in_the_view_menu() // title "Toggle Previews", windows_accelerator_text == "Ctrl+Shift+P", appkit_key_equivalent(0x50) == "p"
```

- [ ] **Step 2: Run** `cargo test -p noriba-gui shortcut menu --test hide_previews --test input_router --test menu_commands` — Expected: FAIL.

- [ ] **Step 3: Implement** the table entries, the keyboard arm and the menu entries. `menu_item_enabled`: `TogglePreviews => active_project.is_some_and(|p| self.state.previews_toggle_available(p.id))` (the modal check above it already returns `false`).

- [ ] **Step 4: Run** the Step 2 command plus `cargo check-mac` (the AppKit menu builder iterates `MENU_COMMANDS`) — Expected: PASS / clean.

- [ ] **Step 5: Commit** — `git commit -m "feat(input): Ctrl+Shift+P / Cmd+P and View > Toggle Previews (#139)"`

---

### Task 8: Stop asking peers for hidden remote previews

**Files:**
- Modify: `crates/noriba-gui/src/app/remote.rs:135` (`remote_wants`)
- Test: `crates/noriba-gui/src/app/tests/remote_sync.rs` (next to the existing `remote_wants` tests at :397)

**Interfaces:**
- Consumes: `AppState::previews_shown(pid)` (Task 3); Task 4 already calls `push_wants` after a toggle / reset.

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn hidden_previews_want_no_remote_screens_but_keep_the_peer()   // 1 local + 2 remote, hidden: wants[peer] is empty, key present
#[test] fn hidden_previews_still_want_the_active_remote_terminal()       // active = remote r1: wants[peer] == [r1.uuid]
#[test] fn toggling_previews_pushes_the_new_wants()                      // after toggle_previews, the host's recorded set_wants for the peer is empty (use the messaging host test double the existing wants tests use)
```

- [ ] **Step 2: Run** `cargo test -p noriba-gui remote_sync` — Expected: FAIL.

- [ ] **Step 3: Implement**: in `remote_wants`, add `hub.of_project(pid)` rows only when `self.state.previews_shown(pid)`; peers of the project keep their (possibly empty) entry; the active-remote clause is unchanged.

- [ ] **Step 4: Run** `cargo test -p noriba-gui remote` — Expected: PASS.

- [ ] **Step 5: Commit** — `git commit -m "perf(remote): do not stream screens for a hidden carousel (#139)"`

---

### Task 9: Pixel scene, QA manifests, rules, docs, version

**Files:**
- Modify: `crates/noriba-gui/tests/pixel_snapshots.rs` (scene `main-previews-hidden`: `scene_base` + `toggle_previews()`), baselines
- Modify: `docs/qa/keyboard-shortcuts.toml`, `docs/qa/menu-dnd.toml`, `docs/qa/persistence.toml`, `docs/qa/window.toml` (or the area holding layout rows; pick by where carousel / layout rows live today), `docs/qa/messaging.toml` (Task 8)
- Modify: `.agents/rules/invariants.md` (§4 shortcut list gains `P`; §3 one line: "The carousel height is injected into `LayoutEngine::compute` every frame; a hidden carousel has no node, so no card is drawn or hit")
- Modify: `README.md:31,320`, `README.ja.md:21,225` (feature bullet + shortcut table row `Ctrl+Shift+P` | `⌘P` | Hide / show the preview carousel)
- Modify: `docs/history.md` (v0.5.30 entry), `CLAUDE.md` (version line), `Cargo.toml` workspace version `0.5.30`

- [ ] **Step 1: Add the scene** and run `cargo test -p noriba-gui --test pixel_snapshots` — Expected: FAIL on the new scene (missing baseline) and diffs on every existing scene (the up-arrow button, since `scene_base` has two terminals).

- [ ] **Step 2: Compare before blessing** (`process.md` §5): copy the current baseline dir, bless into a scratch copy, inspect `main-previews-hidden` and two existing scenes (`base`, `base-sky-dark`) to confirm the only change is the button. Then `cargo xtask qa bless`. Repeat on macOS through the Mac terminal (`noriba-messaging` skill).

- [ ] **Step 3: Write the QA rows**: `auto` rows each pointing to the tests that prove exactly their title (shortcut both schemes; menu tag / enablement; persistence round trip + restore; layout +140 and PTY rows; reset on row-set change incl. the peer blip; remote wants). `manual` rows (spec §6.5): `tput lines` grows / shrinks with Claude Code intact (both OSes, `reason = "external-app"`); a real peer Wi-Fi blip keeps the carousel hidden and a new remote terminal shows it (`reason = "hardware"`). Run `cargo xtask qa lint` — Expected: clean.

- [ ] **Step 4: Rules, READMEs, history, version** as listed above.

- [ ] **Step 5: Run** `cargo fmt --all --check && cargo check-win && cargo test --workspace` (and `cargo check-mac` on the Mac) — Expected: clean / all pass.

- [ ] **Step 6: Commit** — `git commit -m "docs(qa): record the hide-previews rows, pixel scene and v0.5.30 notes (#139)"`

---

### Task 10: Gates and PR

- [ ] **Step 1: Manual checks on both OSes** (spec §6.5), noting results in `docs/history.md`.
- [ ] **Step 2: Gate 1** — `cargo xtask qa run --record v0.5.30` on Windows (untouched tree during the run) and on macOS; `cargo xtask qa merge v0.5.30`; `cargo xtask qa status v0.5.30` — Expected: 0 automated problems. Commit each record (`qa: record v0.5.30 <os> gate 1 (#139)`).
- [ ] **Step 3: Gate 2** — whole-branch review (`superpowers:requesting-code-review`), fix findings, re-run affected tests.
- [ ] **Step 4: PR** — body starts with `Closes #139.`; after merge, `--no-ff` merge commit on `main` and an annotated tag `v0.5.30` on `main`'s HEAD (never on the feature branch).
