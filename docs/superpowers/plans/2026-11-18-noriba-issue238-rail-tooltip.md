# Rail Tile and Icon Button Tooltip Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Hovering a rail tile shows the project's full name, and hovering a labelled icon button shows its existing `IconButton::label`, in one canvas-drawn tooltip shared by Windows and macOS.

**Architecture:** Spec §3, approach A. A pure `TooltipState` on `AppState` records the hovered target, its anchor rect, its text and the show time. `App::on_hover_change` feeds it, and an off-grid `DeadlineKind::Tooltip` wakes the frame 500 ms later. `build_widget_tree_at` appends one `WidgetNode::Tooltip` last when `show_at <= now`. The gallery widget owns the text layout (grapheme wrap, 3 lines, tail `…`), the placement (right of / below the anchor, clamped to the window, kept off visible WebView cards) and the drawing.

**Tech Stack:** Rust 1.98.1, `noriba-gallery` (widgets, `text_layout`), `noriba-gui` (`AppState`, `InputRouter`, `widget_tree`, `FrameDeadlines`), `noriba-render` `Canvas`.

**Spec:** [`docs/superpowers/specs/2026-11-18-noriba-issue238-rail-tooltip-design.md`](../specs/2026-11-18-noriba-issue238-rail-tooltip-design.md)

**Issue:** #238 · **Branch:** `feature/issue-238-rail-tooltip`

**Security Review:** Not Required

## Deviation from the spec (applied to the spec in Task 0)

Spec §5.3 says the anchor rect and the text are taken from the nodes inside `build_widget_tree_at`. The buttons' rects are only computed in the draw pass (`draw/sidebar.rs`, `draw/project_header.rs`, `draw/main_terminal.rs`), so doing that would duplicate their layout in `build`. Instead, `App::on_hover_change` reads the anchor rect from the hit map of the frame the pointer was hit-tested against (`HitTestMap::rect_of`) and resolves the text once, and both are stored in `TooltipState`. `build_widget_tree_at` stays a pure function of `AppState` and `now`. Anything that moves the anchor while the tooltip shows (rail scroll, click, key, resize) dismisses it, so a stored anchor cannot go stale on screen.

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon. No Win32 / AppKit call is added (invariants §3).
- Single-line English commit messages ending with `(#238)`; English comments.
- Source file size limit: ~1,000 lines (#77). `router.rs` is 957 lines: it gets one-line calls only; the logic lives in new modules.
- `cargo check-win`, `cargo check-mac` and `cargo fmt --all --check` clean, zero warnings.
- Colours come only from `Palette` (invariants §12). `render` never invalidates; the follow-up frame comes from the deadline (invariants §3, §10).
- Preserve every existing comment and doc comment (Directive 2).
- LF line endings; edit source files with the Edit tool, not shell rewrites.
- Tests never touch the user's real profile or settings.

## Constants (used across tasks)

| Name | Value | Where |
|---|---|---|
| `TOOLTIP_DELAY` | 500 ms | `noriba-gui/src/state/tooltip.rs` |
| `TOOLTIP_WARM` | 500 ms | same |
| `Tooltip::MAX_WIDTH_PX` | 320.0 | `noriba-gallery/src/widgets/tooltip.rs` |
| `Tooltip::MAX_LINES` | 3 | same |
| `Tooltip::GAP_PX` | 6.0 | same |
| `Tooltip::EDGE_PX` | 4.0 | same |
| `Tooltip::PAD_X_PX` / `PAD_Y_PX` | 8.0 / 4.0 | same |
| `Tooltip::STYLE` | `TextStyle::BodySm` | same |

---

## Phase 0: Spec alignment

### Task 0: Record the anchor deviation in the spec

**Files:**
- Modify: `docs/superpowers/specs/2026-11-18-noriba-issue238-rail-tooltip-design.md` (§5.1 struct, §5.3)

- [x] **Step 1:** In §5.1 add `anchor: Rect`, `side: TooltipSide` and `text: String` to `TooltipState`. In §5.3 replace "taken from the nodes" with the hit-map approach described in "Deviation from the spec" above, in Japanese.
- [x] **Step 2: Commit** `docs: take the tooltip anchor from the hit map in the #238 spec (#238)`

---

## Phase 1: Gallery (pure, OS-neutral)

### Task 1: `wrap_graphemes` in `text_layout.rs`

**Files:**
- Modify: `crates/noriba-gallery/src/text_layout.rs` (after `end_truncate`, tests in its `mod tests`)

**Interfaces:**
- Produces: `pub fn wrap_graphemes(text: &str, max_w: f32, max_lines: usize, measure: impl Fn(&str) -> f32) -> Vec<String>`
  - Greedy by grapheme: each line is the longest prefix of the rest that `fits` `max_w`; a line always takes at least one grapheme (so a too-narrow box still makes progress).
  - When text remains after line `max_lines`, that last line becomes `end_truncate(<that line + the rest>, max_w, &measure)`.
  - `""` → `vec![]`; `max_lines == 0` → `vec![]`.
  - Leading spaces of a continuation line are kept (names are shown verbatim).

- [ ] **Step 1: Write failing tests** (with the module's `fake`, one unit per grapheme):

```rust
#[test]
fn wrap_graphemes_keeps_a_fitting_text_on_one_line() {
    assert_eq!(wrap_graphemes("abc", 5.0, 3, fake), vec!["abc"]);
}

#[test]
fn wrap_graphemes_breaks_cjk_names_between_graphemes() {
    assert_eq!(
        wrap_graphemes("PM反省会の議事録", 4.0, 3, fake),
        vec!["PM反省", "会の議事", "録"]
    );
}

#[test]
fn wrap_graphemes_ends_the_last_line_with_the_marker_when_text_remains() {
    assert_eq!(
        wrap_graphemes("abcdefghijkl", 3.0, 3, fake),
        vec!["abc", "def", "gh…"]
    );
}

#[test]
fn wrap_graphemes_takes_one_grapheme_per_line_when_none_fits() {
    assert_eq!(wrap_graphemes("ab", 0.5, 3, fake), vec!["a", "b"]);
}

#[test]
fn wrap_graphemes_of_nothing_is_no_line() {
    assert!(wrap_graphemes("", 4.0, 3, fake).is_empty());
    assert!(wrap_graphemes("abc", 4.0, 0, fake).is_empty());
}
```

- [ ] **Step 2: Run** `cargo test -p noriba-gallery --lib text_layout::` → the new tests FAIL to compile (function missing).
- [ ] **Step 3: Implement** `wrap_graphemes` with a doc comment citing #238 and the reason (CJK names have no spaces; `wrap: true` in `TextRun` cannot report the line count).
- [ ] **Step 4: Run** the tests → PASS. Run `cargo check-win` and `cargo check-mac`.
- [ ] **Step 5: Commit, push and open the draft PR**
  - Commit: `feat(gallery): wrap text by grapheme for the tooltip (#238)`
  - `git fetch origin && git push -u origin feature/issue-238-rail-tooltip`
  - `gh pr create --draft --title "Sidebar: show the full project name and icon button labels in a tooltip (#238)" --body-file <scratch>` with a body that starts with `Closes #238.`, links the spec and the plan, and lists the tasks as a checklist.

### Task 2: Gallery `Tooltip` widget (layout, placement, draw)

**Files:**
- Create: `crates/noriba-gallery/src/widgets/tooltip.rs` (+ `mod tests` inside)
- Modify: `crates/noriba-gallery/src/widgets/mod.rs` (`pub mod tooltip;` and `pub use tooltip::{Tooltip, TooltipSide};`)

**Interfaces:**
- Produces:

```rust
/// Which side of its anchor the tooltip opens on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TooltipSide { Right, Below }

#[derive(Clone, Debug, PartialEq)]
pub struct Tooltip {
    pub rect: Rect,
    pub lines: Vec<String>,
}

impl Tooltip {
    pub const MAX_WIDTH_PX: f32 = 320.0;
    pub const MAX_LINES: usize = 3;
    pub const GAP_PX: f32 = 6.0;
    pub const EDGE_PX: f32 = 4.0;
    pub const PAD_X_PX: f32 = 8.0;
    pub const PAD_Y_PX: f32 = 4.0;
    pub const STYLE: TextStyle = TextStyle::BodySm;

    /// Lines and box size for `text`; `None` for an empty text.
    pub fn layout(text: &str, m: &dyn TextMeasure) -> Option<(Vec<String>, f32, f32)>;

    /// Place a `w` x `h` box next to `anchor` inside `window`, off every
    /// rect in `avoid`; `None` when it cannot be kept off them.
    pub fn place(anchor: Rect, w: f32, h: f32, side: TooltipSide, window: Rect, avoid: &[Rect]) -> Option<Rect>;

    /// `layout` then `place`.
    pub fn build(text: &str, anchor: Rect, side: TooltipSide, window: Rect, avoid: &[Rect], m: &dyn TextMeasure) -> Option<Tooltip>;

    pub fn draw(&self, canvas: &mut dyn Canvas, palette: &Palette, shadow: &ElevationShadow);
}
```

- Layout: inner width budget `MAX_WIDTH_PX - 2 * PAD_X_PX`; `lines = wrap_graphemes(text, budget, MAX_LINES, |s| m.measure(STYLE, s))`; width = widest line + `2 * PAD_X_PX`; height = `lines.len() * STYLE.line_height_px() + 2 * PAD_Y_PX` (`TextStyle::line_height_px`, `typography.rs:64`).
- Place:
  - `Right`: `x = anchor.right() + GAP_PX`, `y = anchor.center_y - h / 2`.
  - `Below`: `x = anchor.center_x - w / 2`, `y = anchor.bottom() + GAP_PX`.
  - Clamp `x` into `[window.x + EDGE_PX, window.right() - EDGE_PX - w]` and `y` likewise.
  - For each `avoid` rect it overlaps, move it left so `right = avoid.x - EDGE_PX`, then clamp again; if it still overlaps any `avoid` rect, return `None`.
- Draw: shadow `level1` behind the box; `fill_rounded_rect` with `palette.terminal_header`, radius `Radius::Xs`; `stroke_rounded_rect` 1 px `palette.outline_variant`; each line with `Text::new(row_rect, line, STYLE, palette.terminal_fg)` (single line, clipped).

- [ ] **Step 1: Write failing tests** with `FixedAdvance::new(10.0)`:
  - `layout_of_a_short_name_is_one_line_sized_to_the_text`: "PM検討" → 1 line, width `4*10 + 16`.
  - `layout_wraps_a_long_name_into_three_lines_with_the_marker`: a 100-grapheme name → 3 lines, the last ends with `…`, width ≤ `MAX_WIDTH_PX`.
  - `layout_of_an_empty_text_is_none`.
  - `place_right_centres_on_the_anchor`, `place_below_centres_on_the_anchor`.
  - `place_clamps_into_the_window_edges` (anchor at the right and bottom edges).
  - `place_moves_left_off_an_avoided_rect` and `place_gives_up_when_the_avoided_rect_cannot_be_cleared` (avoid covers the whole window width).
- [ ] **Step 2: Run** `cargo test -p noriba-gallery --lib widgets::tooltip::` → FAIL (module missing).
- [ ] **Step 3: Implement** the widget. Module doc: #238, why the colours are the header pair (contrast-checked in every theme, `themes/mod.rs`), why no wrap in `TextRun`.
- [ ] **Step 4: Run** the tests → PASS; `cargo check-win`, `cargo check-mac`.
- [ ] **Step 5: Commit, push, post the task review to the PR**
  - Commit: `feat(gallery): add the canvas tooltip widget (#238)`
  - `git push origin feature/issue-238-rail-tooltip`; `gh pr comment <PR> --body-file <review>`

### Task 3: Label constants for the labelled buttons (behaviour-neutral)

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/project_rail.rs` (`button()` callers at :232-244)
- Modify: `crates/noriba-gallery/src/widgets/project_header.rs` (`new_terminal_button`)

**Interfaces:**
- Produces on `ProjectRail`: `pub const NEW_PROJECT_LABEL: &str = "New Project"`, `SETTINGS_LABEL = "Settings"`, `EXPAND_LABEL = "Expand Sidebar"`, `COLLAPSE_LABEL = "Collapse Sidebar"`; on `ProjectHeader`: `pub const NEW_TERMINAL_LABEL: &str = "New Terminal (Ctrl+Shift+T)"`. The builders use them, so the strings exist once.

- [ ] **Step 1:** Run the existing tests that pin these labels (`cargo test -p noriba-gallery --lib project_rail:: project_header::`) → PASS (baseline).
- [ ] **Step 2:** Add the constants and use them in the builders.
- [ ] **Step 3:** Re-run the same tests → PASS; add one assertion per constant equal to the builder's `label`.
- [ ] **Step 4: Commit, push, PR comment** — `refactor(gallery): name the rail and header button labels (#238)`

### Task 4: Gallery section

**Files:**
- Create: `crates/noriba-gallery/src/viewer/tooltip_section.rs`
- Modify: `crates/noriba-gallery/src/viewer/widget_sections.rs` (module, `HEIGHT` in `calculate_total_height`, call in `draw_widgets_page`)

- [ ] **Step 1:** Draw, under a caption `Tooltip (#238)`: a fake rail tile with the tooltip on the right for "PM検討"; one for a long Japanese name (3 lines, `…`); an icon button with "New Terminal (Ctrl+Shift+T)" below it. Template: `sidebar_v0516_section.rs`. Use `Tooltip::build` with `fonts` as the `TextMeasure`.
- [ ] **Step 2:** `cargo build -p noriba-gallery` and `cargo check-mac`.
- [ ] **Step 3:** If `viewer/snapshot.rs` renders `ScenePage::Widgets`, re-bless the pixel baselines with `cargo xtask qa bless` (invariants §15) on this OS and note in the PR that the other OS re-blesses too.
- [ ] **Step 4: Commit, push, PR comment** — `feat(gallery): preview the tooltip (#238)`. The PR comment asks 洋一郎さん to look at the section in all 16 themes (`cargo run -p noriba-gallery`), light and dark; the colour pair is final only after that look (spec §5.4).

---

## Phase 2: GUI integration

### Task 5: `TooltipState` and its transitions

**Files:**
- Create: `crates/noriba-gui/src/state/tooltip.rs` (+ `mod tests` inside)
- Modify: `crates/noriba-gui/src/state/mod.rs` (`pub mod tooltip;`), `crates/noriba-gui/src/state/app_state.rs` (field `pub tooltip: TooltipState` next to `hover_widget`, default in the constructor)

**Interfaces:**

```rust
pub const TOOLTIP_DELAY: Duration = Duration::from_millis(500);
pub const TOOLTIP_WARM: Duration = Duration::from_millis(500);

#[derive(Clone, Debug, PartialEq)]
pub struct TooltipTarget {
    pub id: WidgetId,
    pub anchor: Rect,
    pub side: TooltipSide,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct TooltipState {
    target: Option<TooltipTarget>,
    show_at: Option<Instant>,
    hidden_at: Option<Instant>,
    suppressed: bool,
}

impl TooltipState {
    /// The pointer moved onto `target` (or off every target with `None`).
    /// Returns the instant a frame is needed at, if any.
    pub fn hover(&mut self, target: Option<TooltipTarget>, now: Instant) -> Option<Instant>;
    /// A click, scroll or key press: hide and stay hidden over this target.
    pub fn dismiss(&mut self, now: Instant) -> bool; // true if it was visible
    /// Focus loss, minimise, modal, resize: forget the target.
    pub fn clear(&mut self, now: Instant) -> bool;   // true if it was visible
    /// The target to draw at `now`, if any.
    pub fn visible_at(&self, now: Instant) -> Option<&TooltipTarget>;
}
```

Rules (spec §5.2): `hover(Some(t))` with the same `id` as now is a no-op (`None`). A new target: warm when `visible_at(now)` is `Some` or `now - hidden_at < TOOLTIP_WARM` → `show_at = now`, return `Some(now)`; otherwise `show_at = now + TOOLTIP_DELAY`, return `Some(show_at)`. Leaving a visible tooltip sets `hidden_at = now`. `dismiss` sets `suppressed`, records `hidden_at` if visible. `visible_at` is `Some` only with a target, `show_at <= now` and `!suppressed`. A new target resets `suppressed`.

- [ ] **Step 1: Write failing tests**: first hover waits 500 ms (`visible_at(t0+499ms)` is `None`, `t0+500ms` is `Some`); hover returns `Some(t0+500ms)`; moving to a second target while visible shows it at once; moving within 499 ms of hiding shows at once, at 500 ms waits again; `dismiss` hides and the same target stays hidden; leaving and re-entering after a dismiss waits again; `clear` forgets the target; re-hovering the same id is a no-op.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib state::tooltip::` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS; `cargo check-win`, `cargo check-mac`.
- [ ] **Step 5: Commit, push, PR comment** — `feat(gui): add the tooltip hover state (#238)`

### Task 6: `DeadlineKind::Tooltip`

**Files:**
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs` (variant, slot `tooltip: Option<Instant>`, every `match` and slot array: `arm`, `cancel`, `rendered`, `deadline_of`, `earliest`; tests at the end)

- [ ] **Step 1: Write failing tests** next to the existing ones: `Tooltip` is not ambient; arming it is reported by `deadline_of`; a presented frame at or after it clears it, before it keeps it.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib frame_deadlines` → FAIL.
- [ ] **Step 3: Implement** (doc on the variant: `/// #238: the tooltip's show delay ends; off the ambient grid so it shows at 500 ms.`).
- [ ] **Step 4: Run** → PASS; checks.
- [ ] **Step 5: Commit, push, PR comment** — `feat(gui): add a frame deadline for the tooltip delay (#238)`

### Task 7: `WidgetNode::Tooltip` — build and draw

**Files:**
- Modify: `crates/noriba-gui/src/widget_tree/node.rs` (variant `Tooltip { target: TooltipTarget, avoid: Vec<Rect> }`)
- Modify: `crates/noriba-gui/src/widget_tree/build.rs` (append in `build_widget_tree_at`, after the remote input panel, i.e. last)
- Create: `crates/noriba-gui/src/widget_tree/draw/tooltip.rs`
- Modify: `crates/noriba-gui/src/widget_tree/draw/mod.rs` (`mod tooltip;`, arm in `walk_and_draw` that draws and pushes no hit)
- Modify: `crates/noriba-gui/src/app/render.rs` (`drew_time_driven` also true when the tree has a `Tooltip` node; helper `tree_has_tooltip` like `tree_has_status_label`)
- Test: `crates/noriba-gui/src/widget_tree/build_tooltip_tests.rs` (new, `#[cfg(test)] mod` from `build.rs`)

**Interfaces:**
- Consumes: `TooltipState::visible_at`, `Tooltip::build`.
- `build_widget_tree_at(state, viewport, cell_metrics, now, home)` receives no fonts, so the node carries the target and the rects to avoid, and `draw/tooltip.rs` lays it out with `Tooltip::build(&target.text, target.anchor, target.side, tree.root_rect, &avoid, fonts)` (`UiFonts` implements `TextMeasure`, `ui_fonts.rs:231`). A `None` from `build` draws nothing.
- `avoid`: the rects of the `ViewerContainer` and `BrowserContainer` nodes already in `nodes` (their whole card: conservative, and the card exists only while its page is shown).
- `window`: `viewport`.

- [ ] **Step 1: Write failing tests** (`build_widget_tree_at` with an explicit `now`):
  - no node when `state.tooltip` has no target;
  - no node at `t0 + 499ms`, one node at `t0 + 500ms`, and it is the **last** node;
  - the node carries the full name for a `SidebarProject` target;
  - with a viewer card in the tree, the node's `avoid` holds the card rect.
  - In `draw/tests.rs` (recording canvas): drawing a tree with a `Tooltip` node pushes no hit for it, so `hits.query` at its centre returns the widget underneath.
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib widget_tree::` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS; checks.
- [ ] **Step 5: Commit, push, PR comment** — `feat(gui): draw the tooltip as the last widget tree node (#238)`

### Task 8: Wire hover, dismissal and the deadline into `App`

**Files:**
- Create: `crates/noriba-gui/src/app/input/tooltip.rs` (`impl App` block; module from `app/input/mod.rs`)
- Modify: `crates/noriba-gui/src/app/mod.rs` (`on_hover_change` calls `self.sync_tooltip_hover(&next, now)`)
- Modify: `crates/noriba-gui/src/app/input/router.rs` (`on_mouse_down`, `route_key`: one `app.dismiss_tooltip()` line each)
- Modify: `crates/noriba-gui/src/app/input/router_wheel.rs` (`on_wheel`: `app.dismiss_tooltip()`)
- Modify: `crates/noriba-gui/src/app/lifecycle/window_state.rs` (`set_window_focus(false)` and `set_window_minimized(true)`: `self.clear_tooltip()`)
- Modify: `crates/noriba-gui/src/app/render.rs` (`resize`: `self.clear_tooltip()`)
- Modify: `crates/noriba-gui/src/app/modal_ops.rs` (`push_modal`: `self.clear_tooltip()`)
- Modify: `crates/noriba-gui/src/widget_tree/draw/main_terminal.rs` (`previews_label` becomes `pub(crate)`)
- Test: `crates/noriba-gui/src/app/tests/tooltip.rs` (+ `mod tooltip;` in `app/tests/mod.rs`)

**Interfaces:**

```rust
impl App {
    /// #238: the tooltip target for a hovered widget, if it has one.
    fn tooltip_target(&self, id: &WidgetId) -> Option<TooltipTarget>;
    pub(crate) fn sync_tooltip_hover(&mut self, next: &Option<WidgetId>, now: Instant);
    pub(crate) fn dismiss_tooltip(&mut self);
    pub(crate) fn clear_tooltip(&mut self);
}
```

- `tooltip_target`: `anchor = self.hits.rect_of(id)?`. Text and side:
  - `SidebarProject(pid)` → the project's name from `self.state.projects`, `Right`;
  - `NewProjectButton` / `SidebarSettingsButton` / `SidebarExpandButton` / `SidebarCollapseButton` → the Task 3 constants, `Right`;
  - `NewTerminalButton` → `ProjectHeader::NEW_TERMINAL_LABEL`, `Below`;
  - `MainTerminalPreviews` → `previews_label(<the button state the last tree drew>)`, `Below` (read from `self.last_tree`'s `MainTerminalContainer` node);
  - anything else → `None`.
- `sync_tooltip_hover`: no target while `!self.state.window_state.focused` or a modal is shown. `if let Some(at) = self.state.tooltip.hover(target, now)` → when `at <= now` `self.window().invalidate()`, else `self.arm_frame_deadline(DeadlineKind::Tooltip, at)`. When the call hid a visible tooltip, invalidate.
- `dismiss_tooltip` / `clear_tooltip`: when they return `true`, `self.window().invalidate()` (full frame, invariants §3).

- [ ] **Step 1: Write failing tests** in `app/tests/tooltip.rs` (harness copied from `links_hover.rs`: `App::new_test_app`, `InputRouter::with_scheme`, `router.render_frame`, positions from `app.test_widget_rect_px(&WidgetId::…)`):
  - hovering a rail tile arms `DeadlineKind::Tooltip` about 500 ms ahead and records the full project name as the target;
  - hovering `NewTerminalButton` and `MainTerminalPreviews` records their labels with side `Below`; hovering the rail buttons records theirs with side `Right`;
  - hovering an unlabelled button (`MainTerminalClose`) records no target;
  - a mouse down, a key, and a wheel event each make `visible_at` `None`;
  - `set_window_focus(false)` clears the target, and hovering while unfocused records none;
  - `on_mouse_leave` clears the target.
  Use only OS-neutral harness pieces so the tests run on both OSes (no Windows-gated file, process.md).
- [ ] **Step 2: Run** `cargo test -p noriba-gui --lib app::tests::tooltip` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** → PASS; then the neighbouring suites that share the touched paths: `cargo test -p noriba-gui --lib -- links_hover sidebar_scroll sidebar_motion header_notice frame_deadlines`, and `cargo test -p noriba-gui --test sidebar_hits` (Windows); checks on both targets.
- [ ] **Step 5: Commit, push, PR comment** — `feat(gui): show the tooltip on hover and hide it on click, scroll, key and focus loss (#238)`

---

## Phase 3: QA and docs

### Task 9: QA manifests, invariants and user docs

**Files:**
- Modify: `docs/qa/sidebar.toml` (new items after SIDEBAR-029)
- Modify: the UI manifest that holds icon-button / header items (find it with `grep -l "MainTerminalPreviews\|previews button" docs/qa/*.toml`)
- Modify: `.agents/rules/invariants.md` (Sidebar section §10: one bullet on the tooltip — last tree node, no hit, deadline-driven, dismissed by click / scroll / key / focus loss, kept off WebView cards)
- Modify: the user guide page that describes the sidebar rail (find it with `grep -rl "rail" docs/guide* docs/*.md`)

- [ ] **Step 1:** Add QA items with `kind = "auto"`, `os = ["windows", "macos"]`, `introduced = "v0.6.1"` (or the release this ships in; the release gate corrects it), each `tests` entry naming a test from Tasks 1, 2, 5-8:
  - `SIDEBAR-030` tile tooltip: full name after 500 ms, warm switching, last node without a hit.
  - `SIDEBAR-031` dismissal: click, scroll, key, focus loss, leave; unfocused windows show none.
  - `SIDEBAR-032` long names: 320 DIP, 3 lines, `…`; placement clamps and avoids WebView cards.
  - One item in the UI manifest for the labelled icon buttons (`NewTerminalButton`, `MainTerminalPreviews`, rail buttons) and none for unlabelled ones.
- [ ] **Step 2:** `cargo xtask qa lint` → clean.
- [ ] **Step 3:** Invariants bullet and user guide sentence.
- [ ] **Step 4:** Full local run: `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`, `cargo test --workspace` (aggregate with the awk one-liner; compare with the main baseline).
- [ ] **Step 5: Commit, push, PR comment** — `docs(qa): register the tooltip items and document the tooltip (#238)`

After Task 9: whole-branch review (noriba-subagent-driven-development), then `noriba-doc-sync` and the release gate as usual.

## Review Focus

- Integration tests and cross-file ripple: every `match` on `WidgetNode` (exhaustive matches in `draw/mod.rs`, `elsewhere.rs`, tests, `noriba-gui/tests/*`) and on `DeadlineKind` gets the new variant. `grep -rn "WidgetNode::" crates/noriba-gui` and `grep -rn "DeadlineKind::" crates/noriba-gui` before Task 6/7 commits.
- `walk_and_draw` with `modal_active`: the tooltip is cleared when a modal opens, so it never draws over a scrim.
- macOS partial frames: the frame that shows or hides the tooltip must be full (`drew_time_driven`, full `invalidate`).
- `router.rs` stays under ~1,000 lines.
