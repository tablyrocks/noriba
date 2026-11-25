# Working Agent Spinner (#272) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Draw a working agent (`StatusDot::Running`) as a spinner that rotates continuously at 15 fps on every surface, so it can never be mistaken for the still blue standby dot (`StatusDot::AgentIdle`).

**Architecture:**
- `noriba-gallery` gains a spin phase next to the bounce phase (`DotMotion`, `RowMotion::spin`, `RailMotion::spin`, `SPIN_PERIOD` 900 ms, `SPIN_FRAME` 66 ms).
- `draw_status_dot` draws a spinner (a faint track ring plus a bright 90° arc) for `StatusDot::spins()`.
- `Running` stops bouncing.
- `noriba-gui` computes the spin phase from `AnimationState::motion_origin` and drives it with a new non-ambient `DeadlineKind::Spin`.
- `tree_has_bounce` is narrowed to dots that really bounce, so the #158 rule "no bounce frames at rest" holds.

**Tech Stack:** Rust; `noriba-gallery` (widgets, primitives), `noriba-gui` (widget tree draw, frame deadlines), `noriba-render` (`Canvas::stroke_arc`, `stroke_rounded_rect`, `RecordingCanvas`).

**Spec:** [`docs/superpowers/specs/2026-11-25-noriba-issue272-working-spinner-design.md`](../specs/2026-11-25-noriba-issue272-working-spinner-design.md)

**Security Review:** Not Required

**Issue / Branch:** #272 / `feature/issue-272-working-spinner`

## Global Constraints

- Target platforms: Windows 10/11 and macOS Apple Silicon.
- Single-line English commit messages ending with `(#272)`. Comments are in English.
- Source file size limit: ~1,000 lines (#77).
  - `preview_card.rs` is 990 lines. If it grows past 1,000, move its `mod tests` to `preview_card_tests.rs` with `#[path]`, the way `project_rail.rs` does.
  - `lifecycle/test_support.rs` is already at 1007 lines. Do not add lines to it.
- `cargo check-win` and `cargo check-mac` must pass with zero warnings. `cargo fmt --all --check` must be clean.
- Never weaken an invariant. `draw_status_dot` stays the only draw path of the status dot in rows, cards, labels and the popup (#158).
- The bounce of waiting / done / error dots is unchanged. The `BOUNCE_*` constants and keyframes are untouched.
- Tests are hermetic. Do not touch the user's running `noriba.exe`.

## File map

| File | Change |
|---|---|
| `crates/noriba-gallery/src/widgets/status_motion.rs` | `SPIN_PERIOD`, `SPIN_FRAME`, `DotMotion`, a `spin` field on `RowMotion` / `RailMotion` |
| `crates/noriba-gallery/src/primitives/spinner.rs` | `sweep_deg` and `width` fields |
| `crates/noriba-gallery/src/viewer/snapshot.rs` | Pass 270 / 1.5 (baseline unchanged) |
| `crates/noriba-gallery/src/widgets/status_badges.rs` | `spins()`, `bounces()` without Running, `draw_working_spinner`, `draw_status_dot(…, DotMotion)` |
| `crates/noriba-gallery/src/widgets/terminal_list_item.rs` | Pass `DotMotion` from `RowMotion` |
| `crates/noriba-gallery/src/widgets/preview_card.rs` | `with_motion(DotMotion)` |
| `crates/noriba-gallery/src/widgets/status_label.rs` | `draw_status_label(…, spin: Option<MotionPhase>)` |
| `crates/noriba-gallery/src/widgets/main_terminal_container.rs` | `with_spin(Option<MotionPhase>)` |
| `crates/noriba-gallery/src/widgets/browser_header.rs`, `remote_input_panel.rs`, `status_popup.rs` | Pass a still motion (`None` / `DotMotion::default()`) |
| `crates/noriba-gallery/src/widgets/project_rail.rs` | `RailTile::spins()`, the Running tile draws the spinner |
| `crates/noriba-gallery/src/viewer/status_marks_section.rs` | Show the spinner |
| `crates/noriba-gallery/tests/no_emoji_in_status_paths.rs` | Follow the signatures |
| `crates/noriba-gui/src/app/frame_deadlines.rs` | `DeadlineKind::Spin` |
| `crates/noriba-gui/src/app/sidebar.rs` | `tree_has_spin`, narrowed `tree_has_bounce`, `sync_status_motion_deadline` |
| `crates/noriba-gui/src/widget_tree/draw/{sidebar,preview,main_terminal}.rs` | Compute and pass the spin phase |
| `crates/noriba-gui/src/app/tests/sidebar_motion.rs` | Deadline tests |
| `.agents/rules/invariants.md`, `docs/qa/{sidebar,status-marks,status-item}.toml` | Rules and QA |

---

## Phase 1: Gallery (look and motion)

### Task 1: Spin constants, `DotMotion`, and the generalized `Spinner`

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/status_motion.rs`
- Modify: `crates/noriba-gallery/src/primitives/spinner.rs`
- Modify: `crates/noriba-gallery/src/viewer/snapshot.rs:307-312`

**Interfaces:**
- Produces:
  ```rust
  pub const SPIN_PERIOD: Duration = Duration::from_millis(900);
  pub const SPIN_FRAME: Duration = Duration::from_millis(66);
  /// The motion of one status dot this frame: a bounce phase (only for dots that bounce)
  /// and a spin phase (only for dots that spin); `None` draws the dot still.
  #[derive(Debug, Clone, Copy, PartialEq, Default)]
  pub struct DotMotion { pub bounce: Option<MotionPhase>, pub spin: Option<MotionPhase> }
  pub struct RowMotion  { pub bounce: Option<MotionPhase>, pub spin: Option<MotionPhase> } // + Default
  pub struct RailMotion { pub bounce: Option<MotionPhase>, pub spin: Option<MotionPhase> } // + Default
  pub struct Spinner { pub center, pub radius, pub color, pub phase, pub sweep_deg: f32, pub width: f32 }
  ```

- [ ] **Step 1: Write the failing tests.**
  - `status_motion.rs`: `the_spin_cycle_matches_the_spec` asserts `SPIN_PERIOD == 900 ms` and `SPIN_FRAME == 66 ms`.
  - `status_motion.rs`: `dot_motion_defaults_to_still` asserts `DotMotion::default() == DotMotion { bounce: None, spin: None }`.
  - `spinner.rs`: `draw_uses_the_given_sweep_and_width` builds a `Spinner` with `sweep_deg: 90.0, width: 2.0` and checks that the recorded `StrokeArc` has `sweep_rad == 90°.to_radians()` and `width == 2.0`.
- [ ] **Step 2: Run the tests and see them fail to compile.** `cargo test -p noriba-gallery status_motion spinner`
- [ ] **Step 3: Implement.**
  - Add the constants and `DotMotion`.
  - Add `spin: Option<MotionPhase>` to `RowMotion` and `RailMotion`, and update their doc comments (bounce phase + spin phase).
  - `Spinner::draw` uses `self.sweep_deg.to_radians()` and `self.width`.
  - Update the three existing spinner tests and `snapshot.rs` to pass `sweep_deg: 270.0, width: 1.5`, so the `spinner` baseline is byte-for-byte the same.
  - Rewrite the module comment of `spinner.rs`: it is the stroke primitive, used by the working-agent spinner (#272) and the gallery snapshot.
  - Fix every `RowMotion { bounce: … }` / `RailMotion { bounce: … }` literal in the workspace to add `spin: None`, so behavior is unchanged in this task: `rg "RowMotion \{|RailMotion \{" crates`.
- [ ] **Step 4: Run the tests, then the checks.** `cargo test -p noriba-gallery`, `cargo test -p noriba-gui --no-run`, `cargo check-win`, `cargo check-mac`
- [ ] **Step 5: Commit and create the draft PR.**
  - Commit: `feat(gallery): add the spin phase and a configurable spinner arc (#272)`
  - Push: `git push -u origin feature/issue-272-working-spinner`
  - Draft PR: `gh pr create --draft --title "Sidebar: show a working agent as a spinner (#272)" --body "Closes #272. Spec: docs/superpowers/specs/2026-11-25-noriba-issue272-working-spinner-design.md. Plan: docs/superpowers/plans/2026-11-25-noriba-issue272-working-spinner.md"`

### Task 2: `StatusDot::spins` and the spinner inside `draw_status_dot`

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/status_badges.rs`
- Modify (callers, mechanical): `terminal_list_item.rs:376-378`, `preview_card.rs:441-449`, `status_label.rs:108`, `status_popup.rs:352-360`, `viewer/status_marks_section.rs`, `tests/no_emoji_in_status_paths.rs`

**Interfaces:**
- Consumes: `DotMotion`, `Spinner { sweep_deg, width }` (Task 1)
- Produces:
  ```rust
  impl StatusDot { pub fn bounces(self) -> bool /* Waiting | Done | Error */; pub fn spins(self) -> bool /* Running */ }
  pub const SPINNER_PX: f32 = 9.0;          // outer diameter
  pub const SPINNER_STROKE_PX: f32 = 2.0;
  pub const SPINNER_TRACK_ALPHA: f32 = 0.25;
  pub const SPINNER_SWEEP_DEG: f32 = 90.0;
  /// Track ring + 90° arc, clockwise; phase 0 starts the arc at 12 o'clock. `None` = phase 0.
  pub fn draw_working_spinner(canvas: &mut dyn Canvas, center: (f32, f32), color: Rgb, phase: Option<MotionPhase>);
  pub fn draw_status_dot(canvas, palette, center, dot, on: DotSurface, motion: DotMotion);
  ```

- [ ] **Step 1: Write the failing tests** in `status_badges.rs`.
  - Replace `waits_and_running_bounce` with `waits_bounce_and_only_running_spins`:
    - Waiting, Done and Error bounce.
    - Running, Failed, AgentIdle and Process do not bounce.
    - Only Running spins.
  - `a_working_dot_is_a_track_ring_and_a_quarter_arc`: `draw_status_dot(Running, Panel, DotMotion { spin: Some(MotionPhase(0.25)), .. })` records exactly two commands:
    1. A `StrokeRoundedRect` centred on `center`, with a centreline radius of `(SPINNER_PX - SPINNER_STROKE_PX) / 2` (3.5). Its bounds are `center ± 3.5`, its corner radius is 3.5, its color is `status_running` at alpha 0.25, and its width is 2.
    2. A `StrokeArc` with radius 3.5, `sweep_rad` = π/2, width 2, color `status_running` at alpha 1.0, and `start_rad` ≡ `0.25·2π − π/2` (mod 2π) = 0.
  - `a_still_working_dot_starts_at_twelve_o_clock`: with `DotMotion::default()`, the arc's `start_rad` ≡ `−π/2` (mod 2π), i.e. 3π/2.
  - `a_working_dot_ignores_a_bounce_phase`: a bounce phase on Running changes nothing.
  - `a_bouncing_dot_hops_up_and_squashes_on_the_ground` keeps its assertions and passes `DotMotion { bounce: Some(..), spin: None }`.
  - `a_still_dot_is_one_8px_disc_centred` uses `StatusDot::AgentIdle` instead of Running.
  - Header variant: `draw_status_dot(Running, TerminalHeader, …)` uses `status_running_on_header`.
  - Compare angles with a `rem_euclid(TAU)` helper and a 1e-4 tolerance.
- [ ] **Step 2: Run the tests and verify they fail.** `cargo test -p noriba-gallery status_badges`
- [ ] **Step 3: Implement.**
  - `bounces()` becomes `matches!(self, Waiting | Done | Error)`, and `spins()` is new. Update both doc comments (#272).
  - `draw_working_spinner`:
    - Track: `canvas.stroke_rounded_rect(Bounds{center ± r}, r, color.with_alpha(SPINNER_TRACK_ALPHA), SPINNER_STROKE_PX)` with `r = (SPINNER_PX - SPINNER_STROKE_PX) / 2.0`.
    - Arc: `Spinner { center, radius: r, color: (c.r, c.g, c.b, 255), phase: (p - 0.25).rem_euclid(1.0), sweep_deg: SPINNER_SWEEP_DEG, width: SPINNER_STROKE_PX }.draw(canvas)`, where `p = phase.map_or(0.0, |m| m.0)`. The −0.25 turn puts phase 0 at 12 o'clock, because `stroke_arc`'s angle 0 is 3 o'clock.
  - `draw_status_dot`: if `dot.spins()`, call `draw_working_spinner(canvas, center, dot.color(palette, on), motion.spin)` and return. Otherwise use `motion.bounce.filter(|_| dot.bounces())` for the existing disc.
  - Callers pass the same behavior as before:
    - `terminal_list_item`: `DotMotion { bounce: m.bounce, spin: m.spin }` from `self.motion`. Remove the caller-side `filter`, because it now lives inside `draw_status_dot`.
    - `preview_card`: `DotMotion { bounce: self.motion, spin: None }`. Task 3 changes its field.
    - `status_label`: `DotMotion::default()`.
    - `status_popup`: `DotMotion::default()`. This gives the still spinner for "Agent working" rows.
    - `status_marks_section`, `no_emoji_in_status_paths.rs`: follow the signature.
  - Update the rows' "Running hops" tests to "Running spins":
    - `terminal_list_item_badge_tests.rs::an_inactive_appealing_dot_hops_and_an_agent_idle_dot_never_does` (`:244`, the running part at `:264-271`): a running row with a spin phase records a `StrokeArc` whose start depends on the phase, and nothing else moves.
    - `terminal_badges.rs::running_bounces_and_agent_idle_stays_still`: rename it to `running_spins_and_agent_idle_stays_still`.
- [ ] **Step 4: Run the tests and checks.** `cargo test -p noriba-gallery`, `cargo check-win`, `cargo check-mac`
- [ ] **Step 5: Commit, push, and post a review comment to the PR.**
  - Commit: `feat(gallery): draw a working agent's status dot as a spinner (#272)`
  - `gh pr comment <PR> --body "<task 2 review verdict>"`

### Task 3: Spin phase on preview cards and the header label

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/preview_card.rs` (`motion` field, `with_motion`, tests `:897-924`)
- Modify: `crates/noriba-gallery/src/widgets/status_label.rs`, `main_terminal_container.rs`, `browser_header.rs:710`, `remote_input_panel.rs:231`

**Interfaces:**
- Produces:
  ```rust
  impl PreviewCard { pub fn with_motion(self, motion: DotMotion) -> Self }
  pub fn draw_status_label(canvas, fonts, palette, rect, label, style, on, spin: Option<MotionPhase>);
  impl MainTerminalContainer { pub fn with_spin(self, spin: Option<MotionPhase>) -> Self }
  ```

- [ ] **Step 1: Write the failing tests.**
  - `preview_card.rs`: rewrite `a_bouncing_card_dot_moves_and_nothing_else`.
    - A waiting card with `DotMotion { bounce: Some(0.1), .. }` still hops.
    - A running card with `DotMotion { spin: Some(MotionPhase(0.5)), .. }` differs from the same card with `spin: Some(MotionPhase(0.0))` only in the `StrokeArc` start angle.
    - An AgentIdle card stays still.
  - `status_label.rs`: `a_running_label_spins_with_the_given_phase`. A label with `LabelPart::Dot(Running)`, drawn with `spin = Some(MotionPhase(0.5))`, records a `StrokeArc` with start ≡ π/2. With `None`, the start ≡ 3π/2.
  - `main_terminal_container.rs`: `with_spin_reaches_the_status_label`. With `with_spin(Some(MotionPhase(0.5)))`, the recorded `StrokeArc` start ≡ π/2.
- [ ] **Step 2: Run the tests and verify they fail.** `cargo test -p noriba-gallery preview_card status_label main_terminal_container`
- [ ] **Step 3: Implement.**
  - `PreviewCard.motion: DotMotion`. Its default is `DotMotion::default()`.
  - `draw_status_label` passes `DotMotion { bounce: None, spin }`. The header dot never bounces (unchanged).
  - `MainTerminalContainer` stores `spin` and passes it to `draw_status_label`.
  - `browser_header` and `remote_input_panel` pass `None`.
  - Update the gallery and other callers of `with_motion` (`status_marks_section.rs:143`, `noriba-gui/src/widget_tree/draw/preview.rs:166`). For now, pass `DotMotion { bounce: <the old phase>, spin: None }`; Task 6 adds the spin phase.
  - If `preview_card.rs` passes 1,000 lines, move its tests out (see Global Constraints) in a separate commit first: `refactor(gallery): move preview_card tests into their own file (#272)`.
- [ ] **Step 4: Run the tests and checks.** `cargo test -p noriba-gallery`, `cargo test -p noriba-gui --no-run`, `cargo check-win`, `cargo check-mac`
- [ ] **Step 5: Commit, push, and post a review comment.** Commit: `feat(gallery): pass a spin phase to preview cards and the header status label (#272)`

### Task 4: The rail tile draws the working spinner

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/project_rail.rs` (`RailTile`, `draw_tile` `:623-670`)
- Test: `crates/noriba-gallery/src/widgets/project_rail_tests.rs`

**Interfaces:**
- Consumes: `draw_working_spinner`, `RailMotion::spin`
- Produces: `impl RailTile { pub fn spins(&self) -> bool /* status_indicator().is_some_and(|i| i.dot().spins()) */ }`

- [ ] **Step 1: Write the failing tests.**
  - Replace `an_appealing_running_tile_bounces_its_dot` (`:334`) with `a_running_tile_spins_on_its_halo`:
    - The tile records the 12 px halo disc at rest (no `dy`), then a `StrokeRoundedRect` and a `StrokeArc` centred on `run_dot_rect`'s centre.
    - The arc's start follows `RailMotion { spin: Some(MotionPhase(0.5)), .. }`.
    - A bounce phase does not move it.
  - `a_still_running_tile_draws_the_spinner_at_twelve`: with `motion: None`, the start ≡ 3π/2.
  - `the_spinner_stays_inside_the_list_clip`: the spinner's bounds (centre ± `SPINNER_PX / 2`) for the first tile are inside `list_rect()`. Follow `the_hop_stays_inside_the_list_clip` (`:414`).
  - `each_indicator_is_a_status_dot_in_its_panel_color` (`:482`): assert `tile.spins() == dot.spins()` next to the bounce equality.
  - `the_drag_source_does_not_hop` (`:907`): if a running tile is used there, its spinner stays at phase 0 or keeps the phase. Keep the existing intent: the drag source draws still. Pass no motion to it as today.
- [ ] **Step 2: Run the tests and verify they fail.** `cargo test -p noriba-gallery project_rail`
- [ ] **Step 3: Implement.**
  - In `draw_tile`'s `Some(indicator)` arm, when `indicator.dot().spins()`:
    - Draw the halo at `center` (no hop).
    - Call `draw_working_spinner(canvas, center, indicator.color(palette), motion.and_then(|m| m.spin))`.
    - Return from the arm.
  - The other indicators keep the bounced disc.
  - Update the comment at `:622` (#272: a running tile spins, it no longer hops).
- [ ] **Step 4: Run the tests and checks.** `cargo test -p noriba-gallery`, `cargo check-win`, `cargo check-mac`
- [ ] **Step 5: Commit, push, and post a review comment.** Commit: `feat(gallery): spin the running rail tile's dot on its halo (#272)`

---

## Phase 2: GUI wiring and frame scheduling

### Task 5: `DeadlineKind::Spin`

**Files:**
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs`

**Interfaces:**
- Produces: `DeadlineKind::Spin` (not ambient) with its own slot in `FrameDeadlines`.

- [ ] **Step 1: Write the failing tests** in `frame_deadlines.rs` tests.
  - `spin_is_its_own_slot`: copy `sidebar_motion_is_its_own_slot`. Arming `Spin` does not touch `Bounce`. `deadline_of(Spin)` returns it, and `earliest()` includes it.
  - `is_ambient_covers_exactly_three_kinds`: add `Spin` to the non-ambient list. The test name is stale (it covers four kinds); rename it to `is_ambient_covers_exactly_the_ambient_kinds`.
- [ ] **Step 2: Run the tests and verify they fail.** `cargo test -p noriba-gui frame_deadlines`
- [ ] **Step 3: Implement.**
  - Add the variant with the doc comment: `/// #272: the next frame of the working-agent spinner, every SPIN_FRAME while one shows; off the ambient grid.`
  - Add `spin: Option<Instant>` to the struct and to every match / array: `arm`, `disarm`, `rendered`, `deadline_of`, `earliest`.
- [ ] **Step 4: Run the tests and checks.** `cargo test -p noriba-gui frame_deadlines`, `cargo check-win`, `cargo check-mac`
- [ ] **Step 5: Commit, push, and post a review comment.** Commit: `feat(gui): add the Spin frame deadline (#272)`

### Task 6: Draw the spin phase, arm `Spin`, narrow `tree_has_bounce`

**Files:**
- Modify: `crates/noriba-gui/src/widget_tree/draw/sidebar.rs` (`:42-45`, `gallery_sidebar_from_node`, `section`, `terminal_row_badges` → `pub(crate)`)
- Modify: `crates/noriba-gui/src/widget_tree/draw/preview.rs` (`:147-169`; extract `pub(crate) fn preview_card_badges(card: &PreviewCardLayout) -> TerminalBadges`)
- Modify: `crates/noriba-gui/src/widget_tree/draw/main_terminal.rs` (`.with_spin(...)`)
- Modify: `crates/noriba-gui/src/app/sidebar.rs` (`sync_status_motion_deadline`, `tree_has_bounce`, new `tree_has_spin`, comments `:113-123` / `:177-181`)
- Test: `crates/noriba-gui/src/app/tests/sidebar_motion.rs`
- Check the callers of `gallery_sidebar_from_node` (the rail-drag drop): `rg "gallery_sidebar_from_node" crates/noriba-gui`

**Interfaces:**
- Consumes: `SPIN_PERIOD`, `SPIN_FRAME`, `DotMotion`, `RowMotion::spin`, `RailMotion::spin`, `RailTile::spins`, `MainTerminalContainer::with_spin`, `DeadlineKind::Spin`
- Produces:
  ```rust
  pub(crate) fn gallery_sidebar_from_node(node: &WidgetNode, bounce: Option<MotionPhase>, spin: Option<MotionPhase>) -> Option<Sidebar>;
  pub(crate) fn tree_has_spin(tree: &WidgetTree) -> bool;   // rows / tiles / present cards / header label with a spinning dot
  pub(crate) fn tree_has_bounce(tree: &WidgetTree) -> bool; // only dots whose StatusDot::bounces()
  ```

- [ ] **Step 1: Write the failing tests** in `app/tests/sidebar_motion.rs`. Use the existing helpers of this file (OSC 7501 working / idle sessions, `test_set_motion_origin`, `test_set_sidebar_motion`).
  - Replace `a_running_agent_arms_bounce_motion_deadline` with `a_running_agent_arms_spin_every_66ms_and_no_bounce`: after a frame at `now`, `deadline_of(Spin) == now + SPIN_FRAME` and `deadline_of(Bounce) == None`.
  - Replace `an_agent_working_arms_bounce_while_standby_arms_nothing` with `an_agent_working_arms_spin_while_standby_arms_nothing`.
  - `a_wait_and_a_working_agent_arm_both_bounce_and_spin`.
  - `motion_off_arms_no_spin`: extend `motion_off_arms_nothing` to assert `Spin` is `None`.
  - `deferred_background_steps_the_spinner_on_the_250ms_ambient_grid`: deferred, with only a working agent → `SidebarMotion` is armed, and `Spin` and `Bounce` are `None`.
  - `a_due_spin_frame_is_full`: copy `a_due_bounce_frame_is_full`.
  - `spin_is_rearmed_by_the_first_frame_after_a_hidden_stretch`: copy the bounce version.
  - `a_working_header_arms_spin_with_the_sidebar_collapsed_and_previews_hidden`.
  - `tree_has_bounce_ignores_a_working_row`: a tree whose only appealing row is a working agent → `tree_has_bounce` is false and `tree_has_spin` is true.
  - Keep `row_appeals_always_for_waiting_and_running` and `agent_idle_and_running_badges` (`app/badges_tests.rs`) unchanged. `appeal` keeps its meaning.
- [ ] **Step 2: Run the tests and verify they fail.** `cargo test -p noriba-gui sidebar_motion`
- [ ] **Step 3: Implement.**
  - `draw/sidebar.rs`:
    - `let spin = motion_on.then(|| animations.motion_phase(now, SPIN_PERIOD));`
    - `RailMotion { bounce, spin }` for every tile.
    - `RowMotion { bounce: row.appeal.then_some(phase), spin }` per row. The spin does not depend on `appeal`.
    - Give `gallery_sidebar_from_node` the new parameter. The rail-drag drop caller passes `None, None` (geometry only).
  - `draw/preview.rs`: `.with_motion(DotMotion { bounce: (motion_on && card.appeal).then(|| phase(BOUNCE_PERIOD)), spin: motion_on.then(|| phase(SPIN_PERIOD)) })`.
  - `draw/main_terminal.rs`: `.with_spin(animations.sidebar_motion.then(|| animations.motion_phase(now, SPIN_PERIOD)))`.
  - `app/sidebar.rs`:
    - `tree_has_bounce`: rows use `r.appeal && terminal_row_badges(r).status_dot().is_some_and(StatusDot::bounces)`, cards the same through `preview_card_badges`, tiles are unchanged.
    - `tree_has_spin`:
      - rows: `terminal_row_badges(r).status_dot().is_some_and(StatusDot::spins)`
      - tiles: `t.rail_tile().spins()`
      - cards: `preview_card_badges(c)` likewise
      - `WidgetNode::MainTerminalContainer { status_label: Some(l), .. }`: any `LabelPart::Dot(d)` with `d.spins()`
    - `sync_status_motion_deadline`, following spec §5.3:
      ```rust
      let (bounce, spin) = (tree_has_bounce(tree), tree_has_spin(tree));
      if !(self.animations.sidebar_motion && (bounce || spin)) { disarm SidebarMotion, Bounce, Spin; return; }
      if deferred { disarm Bounce, Spin; arm_ambient_deadline(SidebarMotion, now + 250ms); }
      else {
          disarm SidebarMotion;
          if bounce { arm_frame_deadline(Bounce, next_bounce_frame(now, origin)) } else { disarm Bounce }
          if spin { arm_frame_deadline(Spin, now + SPIN_FRAME) } else { disarm Spin }
      }
      ```
    - A due `Spin` also calls `note_external_change()`: add it to the due-check array at `:129`.
    - Rewrite the doc comments at `:113-123` and `:177-181`. Remove "a running dot never moves" and describe Bounce (waits) vs Spin (working agents).
- [ ] **Step 4: Run the tests and checks.** `cargo test -p noriba-gui`, `cargo test -p noriba-gallery`, `cargo check-win`, `cargo check-mac`
- [ ] **Step 5: Commit, push, and post a review comment.** Commit: `feat(gui): spin working agents at 15 fps on the Spin deadline and count only bouncing dots for Bounce (#272)`

---

## Phase 3: Baselines, showcase, rules and QA

### Task 7: Gallery showcase and pixel baselines

**Files:**
- Modify: `crates/noriba-gallery/src/viewer/status_marks_section.rs` (Running in the DOTS strip at a fixed spin phase, e.g. `MotionPhase(0.125)`; a working row next to the waiting apex row)
- Modify: `crates/noriba-gallery/src/viewer/status_popup_section.rs` (no code change expected: the popup's Running rows now show the still spinner)
- Baselines: `cargo xtask qa bless`

- [ ] **Step 1:** Update the showcase. Run `cargo run -p noriba-gallery` and confirm by eye that the spinner looks like the approved mockup (track + quarter arc).
- [ ] **Step 2:** Run `cargo xtask qa run --gates lint,build,test,pixel` (or the pixel gate available on this host) and see the expected diffs: SIDEBAR-011 working row, the gallery widgets page, the popup section.
- [ ] **Step 3:** Run `cargo xtask qa bless`. Inspect each changed baseline image. Only the working-agent dots may change, and the `spinner` snapshot must not change.
- [ ] **Step 4:** Commit, push, and post a review comment. Commit: `test(gallery): bless baselines for the working-agent spinner (#272)`

### Task 8: Invariants and QA manifests

**Files:**
- Modify: `.agents/rules/invariants.md` (Status Marks #158, Sidebar Motion #140, Running Splits #144, Agent Standby #177)
- Modify: `docs/qa/sidebar.toml`, `docs/qa/status-marks.toml`, `docs/qa/status-item.toml`

- [ ] **Step 1:** Update the invariants per spec §5.6:
  - A working agent is the spinner drawn by `draw_status_dot`. The rail tile draws it through `draw_working_spinner`.
  - `DeadlineKind::Spin` arms a full frame every `SPIN_FRAME` while `tree_has_spin`. Deferred, the spinner steps on `SidebarMotion`.
  - `tree_has_bounce` counts only dots whose `StatusDot::bounces()`.
  - "a running agent bounces since #177" becomes "spins since #272".
  - The main header dot never bounces, but its spinner spins.
- [ ] **Step 2:** Use the `noriba-qa-manifest` skill to update the existing entries: SIDEBAR-011, 021, 022, 024, 026, 028, 029 (and 013 / 034 where they mention the running hop), MARKS-002, 005, 007, 008, STATUS-001, 002, 004.
  - Point the test references at the renamed tests.
  - Add new entries:
    - The working agent spins and standby stays a still disc (gallery tests).
    - The spin deadline every 66 ms and no bounce for working-only (gui tests).
    - Motion off draws a still spinner.
    - The tray popup shows a still spinner.
- [ ] **Step 3:** Run `cargo xtask qa lint`.
- [ ] **Step 4:** Commit, push, and post a review comment. Commit: `docs(rules): describe the working-agent spinner and the Spin deadline (#272)`

### Task 9: Measurement and the full check

- [ ] **Step 1:** Measure the frames on Windows with one OSC 7501 working agent and the sidebar open:
  - Run `NORIBA_FRAME_STATS=1` on `main` (bouncing) and on this branch (spinner).
  - Use a separate config dir and a hermetic shell, following the bench rule.
  - Record frames/s and CPU % for 60 s each.
  - Expected: about 8 frames/s before and about 15 frames/s after, and nothing more.
- [ ] **Step 2:** Post the numbers to the PR as a comment. They go into the Gate 2 report.
- [ ] **Step 3:** Run `cargo fmt --all --check`, `cargo check-win`, `cargo check-mac`, `cargo test --workspace`, and `cargo xtask qa run --gates lint,build,test,link`.
- [ ] **Step 4:** Mark the PR ready only through `noriba-doc-sync` after all of this is green. Do not merge.
