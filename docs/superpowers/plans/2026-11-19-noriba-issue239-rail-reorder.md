# Rail Project Tile Reorder Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let users reorder the projects in the sidebar rail by dragging a tile (with a floating tile, a dimmed source and an insertion line, plus edge auto-scroll) or with View ▸ Move Project Up / Down, saved in the workspace and kept apart from the MRU.

**Architecture:** `AppState::move_project` is the only writer of a new display order (drag drop and menu both go through it). While a drag is in flight nothing saved changes: `App` holds a `RailDrag`, the widget tree carries a `RailDragView` to the gallery `ProjectRail`, which alone computes the drop slot and draws the drag. The router wires press / move / release / Esc to `app/input/rail_drag.rs`; focus loss, a modal and the sidebar toggle cancel it. Edge auto-scroll steps in render's Phase A and is woken by a new `DeadlineKind::RailAutoScroll`.

**Tech Stack:** Rust 1.98.1; crates `noriba-gallery` (widget geometry / draw, `RecordingCanvas` tests), `noriba-gui` (AppState, App, InputRouter, menus on Windows `MenuSection` and macOS NSMenu), `noriba-render` (`Canvas`).

**Spec:** [`docs/superpowers/specs/2026-11-19-noriba-issue239-rail-reorder-design.md`](../specs/2026-11-19-noriba-issue239-rail-reorder-design.md)

**Issue:** #239 (In Progress). Branch: `feature/issue-239-rail-reorder`.

**Security Review:** Not Required (no IPC, PTY / shell, crypto, WebView or link resolution; the workspace file only gets its existing project array in a new order).

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon. `cargo check-win` and `cargo check-mac` pass with zero warnings after every task that touches code.
- Single-line English commit messages ending with `(#239)`; English source comments; preserve every existing comment and docstring (Directive 2).
- Source file size limit ~1,000 lines (#77). Watch: `app/input/router.rs` (960), `app/render.rs` (888), `app/modal_ops.rs` (809), `state/app_state.rs` (831), `app/menu.rs` (770), `app/frame_deadlines.rs` (639). New logic goes to new files; only call sites are added to the big ones.
- No keyboard shortcut is added: `shortcut.rs` and invariants §4 ("Alt / Option belongs to the shell") stay untouched.
- Hermetic tests only (`App::new_test_app`, `RecordingCanvas`); no real profile or workspace file is touched.
- The PR body starts with `Closes #239.`

### Plan-level refinement of the spec (§5.2, needs approval with this plan)

The spec says "commit an in-progress keyboard cycle before reordering", for both the drop and the menu. The menu reaches `App::dispatch_menu` directly (Windows `runner.rs:145`, macOS `PendingInput::Menu`), never the router that owns `cycling_project`. Instead of rerouting the menus through the router on both OSes, this plan makes the cycle itself notice a reorder: `AppState` keeps a `display_order_rev` counter that `move_project` bumps, `ProjectCycle` records it, and a step that sees a different value commits the old cycle (`commit_cycle_mru`) and starts a new one from the new order. Same outcome (no jump, MRU committed), one place, no platform code.

---

## Phase 1: Gallery (geometry and look first)

### Task 1: `ProjectRail` drop geometry

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/project_rail.rs`
- Test: `crates/noriba-gallery/src/widgets/project_rail_tests.rs`
- Modify (re-export): `crates/noriba-gallery/src/widgets/mod.rs`

**Interfaces:**
- Produces:
  ```rust
  /// A reorder drag shown by the rail (#239).
  #[derive(Debug, Clone, Copy, PartialEq)]
  pub struct RailDragView {
      /// Index of the dragged tile in `tiles`.
      pub source: usize,
      /// Pointer y in window DIP.
      pub pointer_y: f32,
      /// Press offset inside the tile, so the floating tile keeps its grip.
      pub grab_dy: f32,
  }
  impl ProjectRail {
      pub fn with_drag(self, drag: Option<RailDragView>) -> Self; // new field `drag`
      /// 0..=n with the source still present: before tile i when the pointer is above its centre.
      pub fn drop_slot(&self, pointer_y: f32) -> usize;
      /// `drop_slot` as the `to` of `AppState::move_project` (the order without the source).
      pub fn drop_index(&self, drag: &RailDragView) -> usize;
      /// The slot changes the order (not `source` or `source + 1`).
      pub fn drop_moves(&self, drag: &RailDragView) -> bool;
  }
  ```

- [x] **Step 1: Write failing tests** in `project_rail_tests.rs` (reuse `rail(n, height)`):
  - `drop_slot_is_before_the_first_tile_whose_centre_is_below_the_pointer` (pointer above tile 0 → 0; between centres of 1 and 2 → 2; below the last centre → n).
  - `drop_slot_follows_the_scroll` (with `with_scroll_y(40.0)` on a rail that overflows, the same window y gives a later slot).
  - `drop_slot_clamps_outside_the_list` (y far above → 0, far below → n).
  - `drop_index_removes_the_source` (source 1, slot 3 → 2; source 3, slot 0 → 0; source 0, slot n → n − 1).
  - `slots_next_to_the_source_do_not_move` (`drop_moves` false for slot `source` and `source + 1`, true otherwise).
- [x] **Step 2: Run** `cargo test -p noriba-gallery project_rail` and confirm the new tests fail to compile / fail.
- [x] **Step 3: Implement** the field, builder and the three functions with `tile_rects()` (centre = `rect.y + CELL_PX / 2`), keeping the existing builders' style. `RailDragView` is re-exported next to `ProjectRail`.
- [x] **Step 4: Verify** `cargo test -p noriba-gallery`, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push and open the draft PR**
  - Commit: `feat(gallery): compute the rail drop slot for a tile drag (#239)`
  - `git push -u origin feature/issue-239-rail-reorder`
  - `gh pr create --draft --title "Sidebar: reorder rail project tiles by dragging or from the View menu" --body "Closes #239. ..."` (body: summary of the spec, link to spec and plan, task checklist)

### Task 2: Draw the drag (dimmed source, floating tile, insertion line) + gallery sample

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/project_rail.rs` (or create `project_rail_drag.rs` if `project_rail.rs` would pass ~800 lines with the draw code)
- Test: `crates/noriba-gallery/src/widgets/project_rail_tests.rs`
- Modify: `crates/noriba-gallery/src/viewer/sidebar_v0516_section.rs` (add a "Rail drag (#239)" sample: a mid-list drag with a moving slot, and one over a no-op slot)

**Interfaces:**
- Consumes: Task 1 `RailDragView`, `drop_slot`, `drop_moves`.
- Produces: `ProjectRail::draw` honours `drag`; `pub const DROP_LINE_PX: f32 = 2.0`.

Design (spec §5.5): source tile drawn in place with reduced alpha (`Canvas` has no group opacity, `noriba-render` `canvas.rs:31-81`: pass an alpha into the tile draw for its fill / stroke / text colours; if text cannot take alpha, overlay a translucent `palette.surface` rect instead — pick the one that looks right in the gallery and say which in the PR comment); floating tile at `pointer_y - grab_dy` clamped to `list_rect()`, same look, no bounce; insertion line `DROP_LINE_PX` high, tile wide, `palette.primary`, centred in the gap before the slot (above the first tile / below the last at the pads), only when `drop_moves`. All inside the list clip.

- [x] **Step 1: Write failing tests** with `draw_rail` / `RecordingCanvas`:
  - `a_drag_draws_an_insertion_line_in_the_gap_of_the_slot` (one `primary` rect of height 2 between tiles 1 and 2).
  - `no_insertion_line_when_the_drop_does_not_move` (slot == source).
  - `the_floating_tile_follows_the_pointer_and_stays_in_the_list` (an extra tile shape at `pointer_y - grab_dy`, clamped at the list top / bottom).
  - `without_a_drag_the_commands_are_unchanged` (snapshot of `draw_rail` equals the pre-change output for the same rail).
- [x] **Step 2: Run** `cargo test -p noriba-gallery project_rail` → fail.
- [x] **Step 3: Implement** the draw and the gallery sample.
- [x] **Step 4: Verify** tests, `cargo check-win`, `cargo check-mac`; run `cargo run -p noriba-gallery`, take the sample on screen and **stop for 洋一郎さん's look check** (the drag look is a human gate; adjust alpha / line before going on).
- [x] **Step 5: Commit, push, PR comment**
  - Commit: `feat(gallery): draw the rail tile drag with a floating tile and an insertion line (#239)`
  - `git push`; `gh pr comment <PR> --body "Task 2: ... (dimming method chosen: ...)"`

---

## Phase 2: State

### Task 3: `AppState::move_project` / `move_project_by` / `display_order_rev`

**Files:**
- Create: `crates/noriba-gui/src/state/app_state_order.rs` (an `impl AppState` block, like `app_state_nav.rs`), registered in `state/mod.rs`
- Modify: `crates/noriba-gui/src/state/app_state.rs` (field `pub display_order_rev: u64`, initialised to 0 in both constructors; nothing else)
- Test: in `app_state_order.rs` (`#[cfg(test)] mod tests`)

**Interfaces:**
- Produces:
  ```rust
  impl AppState {
      /// Move `pid` to `to` in the display order (`to` indexes the order
      /// without `pid`, clamped to the end). Returns whether the order changed.
      /// Bumps `display_order_rev` and sets `sidebar_reveal_pending` when it did.
      /// Never touches `project_mru`, `active_project` or `last_active_terminal`.
      pub fn move_project(&mut self, pid: ProjectId, to: usize) -> bool;
      /// One place up (`delta = -1`) or down (`+1`); false at either end.
      pub fn move_project_by(&mut self, pid: ProjectId, delta: isize) -> bool;
      /// Whether `pid` can move by `delta` (menu enablement).
      pub fn can_move_project_by(&self, pid: ProjectId, delta: isize) -> bool;
  }
  ```

- [x] **Step 1: Write failing tests**: move up / down / to the front / to the end; same place → false and rev unchanged; `to` past the end → end; unknown pid → false; `project_mru`, `active_project`, `last_active_terminal` unchanged; `sidebar_reveal_pending` set; `display_order_rev` bumped once; the default project moves like any other; `move_project_by` false at the ends; `can_move_project_by` matches.
- [x] **Step 2: Run** `cargo test -p noriba-gui app_state_order` → fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify** tests, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, PR comment** — `feat(gui): add AppState::move_project for the rail display order (#239)`

### Task 4: `App::move_project` / `App::move_active_project`, persistence and cycle order

**Files:**
- Create: `crates/noriba-gui/src/app/project_order.rs` (`impl App`), registered in `app/mod.rs`
- Test: `crates/noriba-gui/src/app/tests/project_order.rs` (registered in `app/tests/mod.rs`); `crates/noriba-gui/src/state/persist.rs` tests

**Interfaces:**
- Consumes: Task 3.
- Produces:
  ```rust
  impl App {
      /// No-op under a modal. On a change: `mark_dirty()` and `invalidate()`.
      pub fn move_project(&mut self, pid: ProjectId, to: usize) -> bool;
      /// The active project one place up / down (menu).
      pub fn move_active_project(&mut self, up: bool) -> bool;
  }
  ```

- [x] **Step 1: Write failing tests**: `move_active_project` changes `project_cycle_order()` to the new order and leaves `project_mru()` alone; nothing moves while a modal is open (`push_modal`); the workspace is dirty after a move; `persist.rs`: a reordered `AppState` saved and loaded keeps the order (round trip through the existing to / from persisted functions).
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify** tests, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, PR comment** — `feat(gui): move the active project through App and save the new order (#239)`

### Task 5: A keyboard cycle restarts after a reorder

**Files:**
- Modify: `crates/noriba-gui/src/app/input/project_cycle.rs`
- Test: `crates/noriba-gui/src/app/tests/project_order.rs`

**Interfaces:**
- Consumes: `AppState::display_order_rev`.
- Produces: `ProjectCycle { snapshot, current, rev }`; `step` commits (`app.commit_cycle_mru()`) and rebuilds the cycle anchored on the active project when `rev` differs.

- [x] **Step 1: Write failing test** (router-level, Windows scheme): Ctrl+Shift+Down once (cycling, Ctrl held), `app.move_active_project(true)`, Ctrl+Shift+Down again → the active project is the one after it in the **new** order, and the MRU front is the project the first cycle reached (committed).
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Implement.** Keep the doc comment on `snapshot` ("frozen for its duration") and extend it: frozen unless the display order changes.
- [x] **Step 4: Verify** tests (also the existing cycle tests in `viewer_focus.rs`, `macos/tests/keyboard.rs` via `cargo check-mac`), `cargo check-win`.
- [x] **Step 5: Commit, push, PR comment** — `fix(gui): restart a project cycle when the display order changes mid-cycle (#239)`

---

## Phase 3: Menu

### Task 6: View ▸ Move Project Up / Move Project Down

**Files:**
- Modify: `crates/noriba-gui/src/app/menu.rs` (`MenuCommand::MoveProjectUp/Down`, tags, `from_tag`, `title`, `menu_key_equivalent` → `None`, `MENU_COMMANDS`, `WINDOWS_MENU` View after `CycleProjectNext`, `menu_item_enabled`, `dispatch_menu`)
- Modify: `crates/noriba-gui/src/platform/macos/menu.rs` (View list after `CycleProjectNext`, and its assert near line 286)
- Test: existing tests in `menu.rs` (`MENU_COMMANDS: [_; 15]` → 17 and the order test at ~477; tag round trip; View section tests ~687 / ~713); `app/tests/project_order.rs` for enablement / dispatch

**Interfaces:**
- Consumes: Task 4 `App::move_active_project`, Task 3 `can_move_project_by`.
- Produces: two new `MenuCommand` variants; free tags (pick the next unused numbers, e.g. 40 / 41; check `from_tag` for collisions).

- [x] **Step 1: Write / update failing tests**: titles `"Move Project Up"` / `"Move Project Down"`; no key equivalent on either scheme; tag round trip; View order (Windows) `… Previous Project, Next Project, Move Project Up, Move Project Down, ─, Toggle Sidebar …`; enabled only when the active project can move that way, disabled with one project and under a modal; `dispatch_menu` moves the active project.
- [x] **Step 2: Run** `cargo test -p noriba-gui menu` → fail.
- [x] **Step 3: Implement** (macOS list in `macos/menu.rs` too).
- [x] **Step 4: Verify** tests, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, PR comment** — `feat(gui): add Move Project Up / Down to the View menu (#239)`

---

## Phase 4: Drag wiring

### Task 7: `RailDrag` state machine (`app/input/rail_drag.rs`)

**Files:**
- Create: `crates/noriba-gui/src/app/input/rail_drag.rs` (registered in `app/input/mod.rs`)
- Modify: `crates/noriba-gui/src/app/mod.rs` (field `rail_drag: Option<RailDrag>` on `App`, initialised `None`; not in `AnimationState`, spec §5.4)
- Test: `crates/noriba-gui/src/app/tests/rail_drag.rs`

**Interfaces:**
- Produces:
  ```rust
  pub(crate) struct RailDrag { pid: ProjectId, press: (f32, f32), pointer: (f32, f32), grab_dy: f32, started: bool, last_step: Option<Instant> }
  pub(crate) const DRAG_THRESHOLD_DIP: f32 = 4.0;
  impl App {
      pub(crate) fn rail_drag(&self) -> Option<&RailDrag>;
      pub(crate) fn rail_drag_press(&mut self, pid: ProjectId, at: (f32, f32));
      /// Updates the pointer; returns true when the drag is (now) started.
      pub(crate) fn rail_drag_move(&mut self, at: (f32, f32)) -> bool;
      /// Started: reorder through `move_project` at the drop index; else nothing.
      pub(crate) fn rail_drag_release(&mut self);
      pub(crate) fn cancel_rail_drag(&mut self);
      pub(crate) fn is_rail_dragging(&self) -> bool; // a RailDrag exists (started or not)
  }
  ```
  `grab_dy` is taken when the drag starts, from the dragged tile's rect in `last_tree` (after any press-time reveal scroll). The drop index is computed by Task 8's helper; until Task 8 lands, `rail_drag_release` takes it through a function stub that Task 8 replaces (keep the call site final).

- [x] **Step 1: Write failing tests** (App level): under the threshold no start and a release changes nothing; past the threshold `started`; release after a start calls `move_project` (with the Task 8 helper, use a two-tile fixture where the target slot is unambiguous); the drag is keyed by `pid` (add a project mid-drag, the dragged one still lands right); an unknown `pid` at release cancels.
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify** tests, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, PR comment** — `feat(gui): add the rail drag state machine (#239)`

### Task 8: Widget tree carries the drag; one rail rebuild helper for draw and drop

**Files:**
- Modify: `crates/noriba-gui/src/widget_tree/node.rs` (`WidgetNode::Sidebar { …, drag: Option<RailDragView> }`)
- Modify: `crates/noriba-gui/src/widget_tree/build.rs` (`build_sidebar_node` gets the drag from `App` state passed in; fills `drag` only when `started`, with `source` = index of `pid`)
- Modify: `crates/noriba-gui/src/widget_tree/draw/sidebar.rs` (extract `pub(crate) fn gallery_sidebar_from_node(node) -> Option<Sidebar>` used by `draw_sidebar`, which also calls `with_drag`)
- Modify: `crates/noriba-gui/src/app/input/rail_drag.rs` (drop index = `gallery_sidebar_from_node(last_tree's Sidebar).rail.drop_index(&view)`; `last_tree == None` → cancel)
- Test: `crates/noriba-gui/src/widget_tree/build_sidebar_tests.rs`, `app/tests/rail_drag.rs`

**Interfaces:**
- Consumes: Task 1 / 2 gallery API, Task 7 `RailDrag`.
- Produces: `gallery_sidebar_from_node`; the tree's `drag`.

The drag reaches `build_sidebar_node` the same way the other per-frame App inputs do (check how `build_widget_tree_at` gets `now` / `home`; add an `Option<RailDragView>` argument or a small struct, whichever the call site already uses). Update every `WidgetNode::Sidebar { .. }` pattern (`build_sidebar_tests.rs:70`, `:270`, `draw/sidebar.rs`).

- [x] **Step 1: Write failing tests**: a started drag puts `drag: Some(view)` with the right `source`; an unstarted one leaves `None`; the helper rebuilds a rail whose `tile_rects` equal the tree's tile rects (pixel-identical rule); the drop through `last_tree` reorders as the gallery slot says.
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify** tests, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, PR comment** — `feat(gui): draw the rail drag from the widget tree and drop through the last tree (#239)`

### Task 9: Router wiring (press, move, release, Esc, pages)

**Files:**
- Modify: `crates/noriba-gui/src/app/input/router.rs` (call sites only; keep under 1,000 lines — if it would pass, move `noriba_drag_active` / `press_in_flight` helpers or the Esc branch into `rail_drag.rs` as `InputRouter` methods)
- Modify: `crates/noriba-gui/src/app/input/rail_drag.rs`
- Test: `crates/noriba-gui/src/app/tests/rail_drag.rs` (router-level, `fx()` like `tests/tooltip.rs`)

Wiring (spec §5.4):
- `on_mouse_down`, left: first drop a stale `RailDrag` (lost release); after dispatching a `SidebarProject(pid)` hit with `click_count == 1`, call `rail_drag_press(pid, dip)`. Double clicks and other buttons create none.
- `on_mouse_move`: at the top, next to the splitter branches: while `is_rail_dragging`, `rail_drag_move(dip)`, `invalidate()` when started, `return` (never forwarded to a page, never cancelled by a move — invariants §4).
- `on_mouse_up`, left: before the Selection fallback, `rail_drag_release()` + `invalidate()` + `return` when `is_rail_dragging`.
- `noriba_drag_active` (and so `press_in_flight`) includes `app.is_rail_dragging()`.
- `route_key`: after the modal gate, Esc (`VK_ESCAPE`) while a drag is **started** cancels it, arms `expect_control_char` so its WM_CHAR is swallowed, and returns `Consumed`; otherwise Esc behaves as today.

- [x] **Step 1: Write failing tests**: press on tile B (A active) → B active at once (unchanged behaviour), release without moving → order unchanged; press B, move 10 DIP down past C, release → order A, C, B and B active, MRU untouched by the reorder; a stale drag is dropped on the next press; Esc mid-drag cancels and sends nothing to the PTY; the drag keeps going over a shown page (use the existing page-shown test host from `tests/viewer_mouse.rs` / `browser_mouse.rs`).
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify** tests, `wc -l router.rs` < 1,000, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, PR comment** — `feat(gui): route rail tile presses, drags and releases to the reorder drag (#239)`

### Task 10: Cancels and tooltip suppression

**Files:**
- Modify: `crates/noriba-gui/src/app/lifecycle/window_state.rs` (`set_window_focus(false)` → `cancel_rail_drag()`)
- Modify: `crates/noriba-gui/src/app/modal_ops.rs` (`push_modal` → `cancel_rail_drag()`; one line)
- Modify: `crates/noriba-gui/src/app/sidebar.rs` (`toggle_sidebar` → `cancel_rail_drag()` next to `end_splitter_drag()`)
- Modify: `crates/noriba-gui/src/app/input/tooltip.rs` (`sync_tooltip_hover`: no target while `is_rail_dragging()`)
- Test: `app/tests/rail_drag.rs`, `app/tests/tooltip.rs`

- [x] **Step 1: Write failing tests**: each of focus loss, modal open, sidebar toggle cancels a started drag with the order unchanged; hovering another tile mid-drag arms no `DeadlineKind::Tooltip`.
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify** tests, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, PR comment** — `feat(gui): cancel the rail drag on focus loss, a modal or a sidebar toggle (#239)`

### Task 11: Edge auto-scroll

**Files:**
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs` (`DeadlineKind::RailAutoScroll`: enum + doc, slot field, `arm`, `disarm`, `rendered`, `deadline_of`, `earliest`, `is_ambient` (false) and its test list near line 606)
- Modify: `crates/noriba-gui/src/app/input/rail_drag.rs` (pure `autoscroll_velocity(pointer_y, list: Rect) -> f32` and `App::step_rail_autoscroll(now)`)
- Modify: `crates/noriba-gui/src/app/render.rs` (one call in Phase A, before the widget tree build)
- Test: `rail_drag.rs` unit tests, `app/tests/rail_drag.rs`, `frame_deadlines.rs` tests

Rules (spec §5.6): `AUTOSCROLL_EDGE_DIP = 24`, `AUTOSCROLL_MAX_DIP_PER_S = 480`, linear from 0 at the band's inner edge to max at the list edge; the step uses `now - last_step` (first step only records the time); it changes `state.rail_scroll_y` (clamping is left to the build) and arms `RailAutoScroll` at `now + 16 ms` only while the pointer is in a band, the drag is started and the rail can still scroll that way; otherwise it disarms. No `invalidate()` inside render (invariants §3): the deadline's wake-up does the repaint.

- [x] **Step 1: Write failing tests**: velocity 0 outside the bands, max at the edge, negative at the top; a step in the bottom band scrolls by `v * dt` and arms the deadline; at max scroll it disarms; ending the drag disarms; `is_ambient(RailAutoScroll)` is false.
- [x] **Step 2: Run** → fail.
- [x] **Step 3: Implement.**
- [x] **Step 4: Verify** tests, `wc -l` of `render.rs` / `frame_deadlines.rs`, `cargo check-win`, `cargo check-mac`.
- [x] **Step 5: Commit, push, PR comment** — `feat(gui): auto-scroll the rail while a dragged tile nears its edge (#239)`

---

## Phase 5: Rules and whole-branch check

### Task 12: Invariants

**Files:**
- Modify: `.agents/rules/invariants.md` §10

- [x] **Step 1:** "Display Order vs MRU": the display order changes only on create / delete / move (`AppState::move_project`, #239); a reorder never touches `project_mru`; a keyboard cycle restarts from the new order when `display_order_rev` changes.
- [x] **Step 2:** "Sidebar Reveal & Scroll Clamping": add `move_project` to the setters of `sidebar_reveal_pending`.
- [x] **Step 3:** New bullet "Rail Reorder Drag (#239)": nothing saved changes until the drop; only `ProjectRail` computes the drop slot (`drop_slot` / `drop_index`, through `gallery_sidebar_from_node`); the drag is cancelled by Esc, focus loss, `push_modal`, `toggle_sidebar` and a stale drag at the next press, never by a mouse move; `RailDrag` is not in `AnimationState`; auto-scroll steps in Phase A and is woken only by `DeadlineKind::RailAutoScroll`.
- [x] **Step 4: Commit, push, PR comment** — `docs(rules): record the rail reorder invariants (#239)`

### Task 13: Whole-branch verification

- [x] `cargo fmt --all --check`
- [x] `cargo check-win` and `cargo check-mac` (zero warnings)
- [x] `cargo test --workspace` (aggregate the `test result:` lines; compare with the last baseline)
- [x] `wc -l` of every touched file (all under ~1,000)
- [x] Post the results as a PR comment. Then hand over to `noriba-qa-manifest` (sidebar / menu-dnd / persistence manifests) and `noriba-doc-sync` (user guide: sidebar chapter and View menu).
