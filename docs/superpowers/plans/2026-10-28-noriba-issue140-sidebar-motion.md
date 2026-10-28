# Sidebar Motion (Issue #140) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Animate the sidebar: a ring spinner on a running terminal's row and a breathing dot on its project tile; a ripple around the badge of a waiting terminal and around its project tile's indicator, until the wait is looked at.

**Architecture:** Pure geometry and drawing live in a new `noriba-gallery` module (`status_motion.rs`) driven by a 0..1 phase; the app derives the phase from one clock origin, decides per frame which rows and tiles move (`apply_session_badges`), and asks for the next frame through a new `DeadlineKind::SidebarMotion` (100 ms, 250 ms when unfocused and power-saving) instead of the 16 ms anim tick. No per-badge timers, no new OS code: both backends already have `stroke_arc` and `stroke_rounded_rect`.

**Tech Stack:** Rust 1.98.1, `noriba-gallery` widgets, `noriba-render` `Canvas` / `RecordingCanvas`, `noriba-gui` `FrameDeadlines` / `AnimationState`, `noriba-config` settings TOML.

**Spec:** `docs/superpowers/specs/2026-10-28-noriba-issue140-sidebar-motion-design.md`

## Global Constraints

- Comments, commit messages and Issue text are single-line English (Directive 3). Commit subjects end with `(#140)`.
- Every source file stays under ~1,000 lines (Directive 4); `terminal_list_item.rs` is already 1,088, so it may only gain the `motion` field, one builder and a short branch in `draw_badges`; all new drawing and tests go to `status_motion.rs`.
- Both `cargo check-win` and `cargo check-mac` must pass (Directive 5); `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` clean.
- Periods (spec §2.1): `SPIN_PERIOD` 1.0 s, `BREATHE_PERIOD` 1.4 s, `RIPPLE_PERIOD` 1.4 s. Ring radius 6 px, stroke 1.5 px, colour `palette.status_running`. Breathe 1.0 → 1.35 → 1.0 scale, alpha 1.0 → 0.6 → 1.0. Row ripple: base radius 7 px, expand 0 → 7 px ease-out, alpha 0.8 → 0, stroke 1.5 px. Tile ripple expand is scaled by `TILE_RIPPLE_SCALE = 3.0 / 7.0` (max 3 px).
- Ripple colours: ✋ ❓ 🔑 → `palette.attention`; ✅ → `palette.status_success`; ❌ → `palette.status_failed`.
- Frame cadence (spec §4): `MOTION_FRAME_MS = 100`, `MOTION_FRAME_DEFERRED_MS = 250`, deferred under exactly the `spinner_tick_interval_ms` predicate. A due `SidebarMotion` frame is full (`frame_policy.note_external_change()`).
- Appeal rule (spec §3.3): `is_waiting && !(is_active_terminal && window_focused)`; `window_focused` is `WindowState::focused` as it is (already app-level across noriba's own modals).
- Spin and breathe ignore focus and activity (spec D7). Preview cards and the main terminal header are unchanged (spec §2.4).
- With `[sidebar] motion = false` the sidebar renders exactly as v0.5.26 (⏳, static badges, no `SidebarMotion` deadline).
- The v0.4.6 spinner invalidate in `render.rs` (`last_spinner_tick`) is skipped while a `SidebarMotion` deadline is armed (spec §2.4).
- Never set the Issue to Done by hand; the PR body starts with `Closes #140.`.

## Review Focus

1. **A wait that starts on the active terminal while noriba is focused, then the user switches to another app**: the row must start rippling on the next frame after `set_window_focus(false)` with no other event (Task 7 test `appeal_follows_focus_for_a_wait_on_the_active_terminal`).
2. **ELSEWHERE rows**: a waiting terminal of another project appears in ELSEWHERE, is never the active terminal, and must ripple whether or not noriba is focused (Task 7 test `elsewhere_rows_always_appeal`).
3. **Remote terminals (#87)**: a remote `WireStatus::Running` row spins and a remote wait ripples through the same post-pass; `acknowledge_wait` has no session for it, so focus alone must stop its ripple (Task 7 test `remote_rows_spin_and_ripple_like_local_ones`).
4. **Hidden window then restore**: Phase B is skipped while hidden, so the deadline is not re-armed; the first frame after restore must arm it again while a terminal still runs (Task 8 test `motion_deadline_is_rearmed_by_the_first_frame_after_a_hidden_stretch`).
5. **A tile whose only moving terminal stopped**: when the last running / waiting terminal of the tree goes idle, the deadline must be disarmed the same frame, not one frame later (Task 8 test `motion_deadline_is_disarmed_when_nothing_moves`).

---

### Task 1: Branch, Issue, frame-cost measurement, spec commit

**Files:**
- Create: branch `feat/sidebar-motion` from `main`
- Modify: `docs/superpowers/specs/2026-10-28-noriba-issue140-sidebar-motion-design.md` (§4: record the measured cost and the chosen interval)

**Interfaces:**
- Produces: the value of `MOTION_FRAME_MS` used by Task 6 (100 unless the measurement says 125).

- [ ] **Step 1: Create the branch and move the Issue to In Progress**

```bash
git switch -c feat/sidebar-motion
gh project item-edit --project-id PVT_kwDOA2cJY84BniYK --id PVTI_lADOA2cJY84BniYKzhEBiig \
  --field-id PVTSSF_lADOA2cJY84BniYKzhmGhnE --single-select-option-id 41089fbf
```

Expected: `Edited item "Sidebar: animate the terminal badges and rail tiles while an agent works or waits"`.

- [ ] **Step 2: Measure the cost of one full sidebar frame on this machine**

Run (the pixel harness writes a `timings` file with the median draw time of every scene):

```bash
mkdir -p /tmp/noriba-snap && NORIBA_SNAPSHOT_DIR=/tmp/noriba-snap cargo test -p noriba-gui --test pixel_snapshots -- --ignored --nocapture
grep sidebar-expanded /tmp/noriba-snap/timings
```

Expected: a line per scale with a median in ms. Decision rule (spec §4): median of `sidebar-expanded@1.0` ≤ 15 ms → `MOTION_FRAME_MS = 100`; otherwise 125. Write the measured value and the decision as one sentence at the end of spec §4.

- [ ] **Step 3: Commit the spec**

```bash
git add docs/superpowers/specs/2026-10-28-noriba-issue140-sidebar-motion-design.md docs/superpowers/plans/2026-10-28-noriba-issue140-sidebar-motion.md
git commit -m "docs(spec): sidebar motion design and plan (#140)"
```

---

### Task 2: `[sidebar] motion` setting

**Files:**
- Modify: `crates/noriba-config/src/settings.rs` (`SettingsState`, new `SidebarSettings`, tests next to `v0_4_7_tests`)

**Interfaces:**
- Produces: `pub struct SidebarSettings { pub motion: bool }` with `Default` (`motion: true`), `#[serde(default)]`; `SettingsState.sidebar: SidebarSettings` under `[sidebar]`.

- [ ] **Step 1: Write the failing tests** (in a new `mod v0_5_27_tests`)

```rust
#[test]
fn sidebar_settings_default_enables_motion() {
    assert!(SidebarSettings::default().motion);
    assert!(SettingsState::default().sidebar.motion);
}

#[test]
fn settings_toml_without_sidebar_section_loads_with_motion_on() {
    let parsed: SettingsState = toml::from_str("[terminal]\ncolor_scheme = \"noriba-dark\"\n[terminal.font]\nfamily = \"Cascadia Mono\"\nsize = 14.0\n[terminal.cursor]\nstyle = \"block\"\nblinking = true\n[drag_drop]\nwsl_translate_paths = false\n[shell_integration]\nenabled = true\n[notification]\nlong_command_threshold_secs = 5\n").expect("parse");
    assert!(parsed.sidebar.motion);
}

#[test]
fn sidebar_motion_false_round_trips() {
    let mut s = SettingsState::default();
    s.sidebar.motion = false;
    let text = toml::to_string(&s).expect("serialize");
    assert!(text.contains("[sidebar]") && text.contains("motion = false"));
    let back: SettingsState = toml::from_str(&text).expect("parse");
    assert!(!back.sidebar.motion);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p noriba-config v0_5_27_tests`
Expected: compile error, `sidebar` / `SidebarSettings` not found.

- [ ] **Step 3: Add `SidebarSettings` and the field**

`#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct SidebarSettings { pub motion: bool }` with a doc comment naming #140, `impl Default` (`motion: true`), and `#[serde(default)] pub sidebar: SidebarSettings` on `SettingsState` plus its `Default` arm.

- [ ] **Step 4: Run the crate's tests**

Run: `cargo test -p noriba-config`
Expected: all pass, including the three new ones.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-config/src/settings.rs
git commit -m "feat(config): add the [sidebar] motion setting (#140)"
```

---

### Task 3: `status_motion.rs`: phase, geometry and drawing

**Files:**
- Create: `crates/noriba-gallery/src/widgets/status_motion.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs` (declare and re-export)

**Interfaces:**
- Produces (all `pub`, in `noriba_gallery::widgets`):
  - `#[derive(Debug, Clone, Copy, PartialEq)] pub struct MotionPhase(pub f32);` with `pub fn from_elapsed(elapsed: Duration, period: Duration) -> MotionPhase` (0.0 ≤ value < 1.0, wraps).
  - `pub const SPIN_PERIOD: Duration`, `BREATHE_PERIOD`, `RIPPLE_PERIOD` (values above).
  - `pub const RING_RADIUS_PX: f32 = 6.0; pub const RING_STROKE_PX: f32 = 1.5; pub const RIPPLE_BASE_RADIUS_PX: f32 = 7.0; pub const RIPPLE_EXPAND_PX: f32 = 7.0; pub const RIPPLE_STROKE_PX: f32 = 1.5; pub const TILE_RIPPLE_SCALE: f32 = 3.0 / 7.0;`
  - `pub fn spin_start_rad(phase: MotionPhase) -> f32`
  - `pub fn breathe(phase: MotionPhase) -> (f32, f32)` (scale, alpha)
  - `pub fn ripple(phase: MotionPhase) -> (f32, f32)` (expand_px, alpha)
  - `#[derive(Debug, Clone, Copy, PartialEq, Default)] pub struct RowMotion { pub spin: Option<MotionPhase>, pub ripple: Option<MotionPhase> }`
  - `#[derive(Debug, Clone, Copy, PartialEq, Default)] pub struct RailMotion { pub breathe: Option<MotionPhase>, pub ripple: Option<MotionPhase> }`
  - `pub fn ripple_color(kind: WaitKind, palette: &Palette) -> Rgb`
  - `pub fn draw_spin_badge(canvas: &mut dyn Canvas, palette: &Palette, slot: Rect, phase: MotionPhase)` (uses `primitives::Spinner` centred in `slot`)
  - `pub fn draw_ripple_circle(canvas: &mut dyn Canvas, center: (f32, f32), base_radius: f32, expand_scale: f32, phase: MotionPhase, color: Rgb)` (radius = `base_radius + ripple(phase).0 * expand_scale`; rows pass `1.0`, tiles `TILE_RIPPLE_SCALE`)
  - `pub fn draw_ripple_rounded(canvas: &mut dyn Canvas, rect: Rect, radius: f32, phase: MotionPhase, color: Rgb)` (expands `rect` by `ripple(phase).0 * TILE_RIPPLE_SCALE` on every side; `radius` grows by the same amount; tiles only)

- [ ] **Step 1: Write the failing tests** (`#[cfg(test)] mod tests` in the new file; use `RecordingCanvas` and `DrawCmd` from `noriba_render`)

```rust
#[test]
fn phase_wraps_within_the_period() {
    assert_eq!(MotionPhase::from_elapsed(Duration::ZERO, SPIN_PERIOD).0, 0.0);
    assert!((MotionPhase::from_elapsed(Duration::from_millis(500), SPIN_PERIOD).0 - 0.5).abs() < 1e-6);
    assert!((MotionPhase::from_elapsed(Duration::from_millis(1700), BREATHE_PERIOD).0 - 300.0 / 1400.0).abs() < 1e-6);
}

#[test]
fn spin_turns_once_per_period() {
    assert_eq!(spin_start_rad(MotionPhase(0.0)), 0.0);
    assert!((spin_start_rad(MotionPhase(0.5)) - std::f32::consts::PI).abs() < 1e-6);
}

#[test]
fn breathe_peaks_mid_period() {
    assert_eq!(breathe(MotionPhase(0.0)), (1.0, 1.0));
    let (s, a) = breathe(MotionPhase(0.5));
    assert!((s - 1.35).abs() < 1e-5 && (a - 0.6).abs() < 1e-5);
    let (s1, a1) = breathe(MotionPhase(0.999));
    assert!(s1 < 1.01 && a1 > 0.99);
}

#[test]
fn ripple_expands_and_fades() {
    assert_eq!(ripple(MotionPhase(0.0)), (0.0, 0.8));
    let (e, a) = ripple(MotionPhase(0.5));
    assert!(e > 3.5 && e < 7.0 && a > 0.0 && a < 0.8, "ease-out: past half way at mid phase");
    let (e1, a1) = ripple(MotionPhase(0.999));
    assert!(e1 > 6.9 && a1 < 0.01);
}

#[test]
fn ripple_colors_follow_the_wait_kind() {
    let p = Palette::cool_dark();
    assert_eq!(ripple_color(WaitKind::Permission, &p), p.attention);
    assert_eq!(ripple_color(WaitKind::Question, &p), p.attention);
    assert_eq!(ripple_color(WaitKind::Auth, &p), p.attention);
    assert_eq!(ripple_color(WaitKind::Done, &p), p.status_success);
    assert_eq!(ripple_color(WaitKind::Error, &p), p.status_failed);
}

#[test]
fn spin_badge_is_one_arc_centred_in_the_slot() {
    let mut c = RecordingCanvas::new(1.0);
    draw_spin_badge(&mut c, &Palette::cool_dark(), Rect::new(100.0, 10.0, 16.0, 16.0), MotionPhase(0.25));
    let arcs: Vec<_> = c.cmds.iter().filter(|k| matches!(k, DrawCmd::StrokeArc { .. })).collect();
    assert_eq!(arcs.len(), 1);
    let DrawCmd::StrokeArc { center, radius, start_rad, width, .. } = arcs[0] else { unreachable!() };
    assert_eq!((center.x, center.y), (108.0, 18.0));
    assert_eq!(*radius, RING_RADIUS_PX);
    assert!((start_rad - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    assert_eq!(*width, RING_STROKE_PX);
}

#[test]
fn ripple_circle_is_a_full_turn_at_the_expanded_radius() {
    let mut c = RecordingCanvas::new(1.0);
    draw_ripple_circle(&mut c, (50.0, 17.0), RIPPLE_BASE_RADIUS_PX, 1.0, MotionPhase(0.0), Rgb::new(255, 0, 0));
    let DrawCmd::StrokeArc { radius, sweep_rad, color, .. } = &c.cmds[0] else { panic!("arc") };
    assert_eq!(*radius, 7.0);
    assert!((sweep_rad - std::f32::consts::TAU).abs() < 1e-5);
    assert!((color.a - 0.8).abs() < 1e-5);
}

#[test]
fn ripple_rounded_grows_at_most_three_px_on_a_tile() {
    let mut c = RecordingCanvas::new(1.0);
    draw_ripple_rounded(&mut c, Rect::new(30.0, 4.0, 14.0, 14.0), 7.0, MotionPhase(0.999), Rgb::new(255, 0, 0));
    let DrawCmd::StrokeRoundedRect { bounds, .. } = &c.cmds[0] else { panic!("rounded") };
    assert!(bounds.left >= 27.0 - 0.05 && bounds.right <= 47.0 + 0.05 && bounds.top >= 1.0 - 0.05);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p noriba-gallery status_motion`
Expected: compile error, module not found.

- [ ] **Step 3: Implement the module**

Write the items in **Interfaces**. `breathe` and `ripple`: use `sin(phase * π)` for breathe (scale `1.0 + 0.35 * s`, alpha `1.0 - 0.4 * s`) and `1 - (1 - phase)^2` as the ease-out for the ripple expansion (`expand = 7.0 * eased`, `alpha = 0.8 * (1.0 - phase)`). `draw_spin_badge` builds a `Spinner { center: slot centre, radius: RING_RADIUS_PX, color: status_running as RGBA 255, phase: phase.0 }` and calls its `draw` (its 270° sweep and 1.5 px width already match the spec). `draw_ripple_circle` / `draw_ripple_rounded` call `canvas.stroke_arc` (sweep `TAU`) / `canvas.stroke_rounded_rect` with the colour's alpha set from `ripple(phase).1`. Add the `pub mod status_motion;` and `pub use status_motion::*;` lines to `widgets/mod.rs` following the existing style there.

- [ ] **Step 4: Run the tests**

Run: `cargo test -p noriba-gallery status_motion`
Expected: 8 passed.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gallery/src/widgets/status_motion.rs crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add the sidebar motion phase, geometry and drawing (#140)"
```

---

### Task 4: `TerminalListItem` draws the ring and the ripple

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/terminal_list_item.rs` (struct, `new`, a `with_motion` builder, `draw_badges`)
- Test: `crates/noriba-gallery/src/widgets/status_motion.rs` (tests module; keeps the row file from growing)

**Interfaces:**
- Consumes: `RowMotion`, `draw_spin_badge`, `draw_ripple_circle`, `ripple_color` (Task 3).
- Produces: `TerminalListItem.motion: Option<RowMotion>` (default `None`), `pub fn with_motion(self, motion: Option<RowMotion>) -> Self`.

- [ ] **Step 1: Write the failing tests** (in `status_motion.rs` tests, building the row with `TerminalListItem::new(Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX), "noriba")` and `UiFonts::new(Rc::new(FakeFontLoader::new()))` as `terminal_list_item.rs` tests do)

```rust
#[test]
fn a_running_row_with_spin_draws_an_arc_instead_of_the_hourglass() {
    let row = running_row().with_motion(Some(RowMotion { spin: Some(MotionPhase(0.0)), ripple: None }));
    let cmds = draw(&row);
    assert!(cmds.iter().any(|c| matches!(c, DrawCmd::StrokeArc { .. })));
    assert!(!cmds.iter().any(|c| matches!(c, DrawCmd::Text { text, .. } if text == "⏳")));
}

#[test]
fn a_running_row_without_motion_keeps_the_hourglass() {
    let cmds = draw(&running_row());
    assert!(cmds.iter().any(|c| matches!(c, DrawCmd::Text { text, .. } if text == "⏳")));
    assert!(!cmds.iter().any(|c| matches!(c, DrawCmd::StrokeArc { .. })));
}

#[test]
fn a_waiting_row_with_ripple_draws_one_full_circle_around_the_attention_slot() {
    let row = waiting_row(WaitKind::Question).with_motion(Some(RowMotion { spin: None, ripple: Some(MotionPhase(0.0)) }));
    let slot = row.badge_rects().iter().find(|(k, _)| *k == BadgeKind::AttentionQuestion).map(|(_, r)| *r).expect("slot");
    let arcs: Vec<_> = draw(&row).into_iter().filter(|c| matches!(c, DrawCmd::StrokeArc { .. })).collect();
    assert_eq!(arcs.len(), 1);
    let DrawCmd::StrokeArc { center, radius, .. } = arcs[0] else { unreachable!() };
    assert_eq!((center.x, center.y), (slot.x + 8.0, slot.y + 8.0));
    assert!(*radius * 2.0 <= TerminalListItem::HEIGHT_PX);
}

#[test]
fn motion_does_not_move_the_badge_geometry() {
    let a = waiting_row(WaitKind::Done);
    let b = a.clone().with_motion(Some(RowMotion { spin: Some(MotionPhase(0.3)), ripple: Some(MotionPhase(0.7)) }));
    assert_eq!(a.badge_rects(), b.badge_rects());
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p noriba-gallery status_motion`
Expected: compile error, no `with_motion` / `motion`.

- [ ] **Step 3: Add the field, the builder and the branch**

In `draw_badges`: for each `(kind, rect)` of `badge_rects()`, if `kind == BadgeKind::Running` and `motion.spin` is `Some` call `draw_spin_badge` instead of `draw_badge`; after drawing all badges, if `motion.ripple` is `Some` and the stack holds an `Attention*` kind, call `draw_ripple_circle` at that slot's centre with `RIPPLE_BASE_RADIUS_PX` and `ripple_color(self.badges.attention.expect(..), palette)`. Keep the existing comments.

- [ ] **Step 4: Run the gallery tests**

Run: `cargo test -p noriba-gallery`
Expected: all pass; `wc -l crates/noriba-gallery/src/widgets/terminal_list_item.rs` grew by fewer than 40 lines.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gallery/src/widgets/terminal_list_item.rs crates/noriba-gallery/src/widgets/status_motion.rs
git commit -m "feat(gallery): spin the running badge and ripple the attention badge of a terminal row (#140)"
```

---

### Task 5: `ProjectRail` breathes and ripples

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/project_rail.rs` (`RailTile`, `ProjectRail`, `draw_tile`, tests)

**Interfaces:**
- Consumes: `RailMotion`, `breathe`, `draw_ripple_circle`, `draw_ripple_rounded` (Task 3).
- Produces: `RailTile.appeal: bool` (default `false`); `ProjectRail.motion: Option<RailMotion>` (default `None`), `pub fn with_motion(self, motion: Option<RailMotion>) -> Self`.

- [ ] **Step 1: Write the failing tests** (in the file's `tests` module; `rail(n, h)` helper exists)

```rust
#[test]
fn a_running_tile_breathes_when_motion_is_on() {
    let mut r = rail(1, 600.0);
    r.tiles[0].running = true;
    let r = r.with_motion(Some(RailMotion { breathe: Some(MotionPhase(0.5)), ripple: None }));
    let cmds = draw_rail(&r);
    let dot = largest_full_round_rect_near(&cmds, ProjectRail::run_dot_rect(r.tile_rects()[0]));
    assert!(dot.width > 10.7 && dot.width < 10.9, "8 px * 1.35");
}

#[test]
fn an_appealing_waiting_tile_draws_a_rounded_ripple_inside_the_rail() {
    let mut r = rail(1, 600.0);
    r.tiles[0].waiting = 2;
    r.tiles[0].appeal = true;
    let r = r.with_motion(Some(RailMotion { breathe: None, ripple: Some(MotionPhase(0.999)) }));
    let rings: Vec<_> = draw_rail(&r).into_iter().filter(|c| matches!(c, DrawCmd::StrokeRoundedRect { .. })).collect();
    assert_eq!(rings.len(), 1);
    let DrawCmd::StrokeRoundedRect { bounds, .. } = &rings[0] else { unreachable!() };
    assert!(bounds.left >= 0.0 && bounds.right <= ProjectRail::WIDTH_PX && bounds.top >= 0.0);
}

#[test]
fn an_appealing_done_tile_ripples_its_dot_and_a_quiet_tile_draws_no_ring() {
    let mut r = rail(2, 600.0);
    r.tiles[0].done = 1;
    r.tiles[0].appeal = true;
    r.tiles[1].done = 1;
    let r = r.with_motion(Some(RailMotion { breathe: None, ripple: Some(MotionPhase(0.0)) }));
    let arcs = draw_rail(&r).into_iter().filter(|c| matches!(c, DrawCmd::StrokeArc { .. })).count();
    assert_eq!(arcs, 1, "only the appealing tile rings");
}

#[test]
fn motion_none_draws_exactly_what_v0_5_26_drew() {
    let mut r = rail(1, 600.0);
    r.tiles[0].running = true;
    r.tiles[0].appeal = true;
    let plain = draw_rail(&r.clone().with_motion(None));
    assert!(!plain.iter().any(|c| matches!(c, DrawCmd::StrokeArc { .. } | DrawCmd::StrokeRoundedRect { .. })));
}
```

`draw_rail` records `ProjectRail::draw` on a `RecordingCanvas`; `largest_full_round_rect_near` picks the `FillRoundedRect` whose centre is within 1 px of the given rect's centre and returns its bounds as a `Rect` (the tile's border is a `StrokeRoundedRect`, so only discs match).

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p noriba-gallery project_rail`
Expected: compile error, no `appeal` / `with_motion`.

- [ ] **Step 3: Implement**

`draw_tile` gains a `motion: Option<RailMotion>` parameter. `Running` indicator + `breathe`: scale the dot rect about its centre by `breathe(phase).0` and multiply the disc's alpha by `breathe(phase).1` (`disc` gains an alpha parameter, 1.0 at the other call sites). `tile.appeal && motion.ripple.is_some()`: after drawing the indicator, `Waiting(_)` → `draw_ripple_rounded(canvas, wait_dot_rect, WAIT_DOT_PX / 2.0, phase, palette.attention)`; `Done` / `Error` → `draw_ripple_circle(canvas, dot centre, RUN_DOT_PX / 2.0, TILE_RIPPLE_SCALE, phase, palette.status_success / status_failed)`. Add `appeal: false` to the `RailTile` literal in `draw/sidebar.rs` now so the workspace builds; Task 8 fills it.

- [ ] **Step 4: Run the gallery tests and the workspace check**

Run: `cargo test -p noriba-gallery && cargo check-win` (or `cargo check-mac`)
Expected: all pass; the gui crate compiles with `appeal: false` in `draw/sidebar.rs`.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gallery/src/widgets/project_rail.rs crates/noriba-gallery/src/widgets/status_motion.rs crates/noriba-gui/src/widget_tree/draw/sidebar.rs
git commit -m "feat(gallery): breathe the running dot and ripple the indicator of a project tile (#140)"
```

---

### Task 6: Clock, deadline kind and frame interval in `noriba-gui`

**Files:**
- Modify: `crates/noriba-gui/src/animation.rs` (`AnimationState`: `motion_origin`, `sidebar_motion`, `motion_phase`)
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs` (`DeadlineKind::SidebarMotion` in the enum, the slot, `arm`, `disarm`, `rendered`, `deadline_of`, `earliest`)
- Modify: `crates/noriba-gui/src/state/window_state.rs` (`MOTION_FRAME_MS`, `MOTION_FRAME_DEFERRED_MS`, `motion_frame_interval_ms`)
- Modify: `crates/noriba-gui/src/app/mod.rs` (`App::new`: `animations.sidebar_motion = settings.sidebar.motion`)
- Modify: `crates/noriba-gui/src/app/lifecycle/test_support.rs` (`test_set_motion_origin`)

**Interfaces:**
- Produces:
  - `AnimationState { pub motion_origin: Instant, pub sidebar_motion: bool, .. }` (`Default` derive replaced by `impl Default` with `motion_origin: Instant::now()`, `sidebar_motion: true`); `pub fn motion_phase(&self, now: Instant, period: Duration) -> MotionPhase` (`MotionPhase::from_elapsed(now.saturating_duration_since(self.motion_origin), period)`).
  - `DeadlineKind::SidebarMotion`.
  - `pub const MOTION_FRAME_MS: u64 = 100;` (or 125 per Task 1) `pub const MOTION_FRAME_DEFERRED_MS: u64 = 250;` `WindowState::motion_frame_interval_ms(&self, defer_background_ticks: bool) -> u64` sharing the predicate with `spinner_tick_interval_ms` through one private `fn defers_background_ticks(&self, defer: bool) -> bool`.
  - `App::test_set_motion_origin(&mut self, origin: Instant)` (`#[doc(hidden)]`).

- [ ] **Step 1: Write the failing tests**

In `animation.rs` tests:

```rust
#[test]
fn motion_phase_runs_from_the_origin() {
    let mut s = AnimationState::new();
    let t0 = Instant::now();
    s.motion_origin = t0;
    assert_eq!(s.motion_phase(t0, SPIN_PERIOD).0, 0.0);
    assert!((s.motion_phase(t0 + Duration::from_millis(250), SPIN_PERIOD).0 - 0.25).abs() < 1e-6);
    assert_eq!(s.motion_phase(t0 - Duration::from_millis(5), SPIN_PERIOD).0, 0.0, "before the origin reads as zero");
}
```

In `frame_deadlines.rs` tests:

```rust
#[test]
fn sidebar_motion_is_its_own_slot() {
    let t0 = Instant::now();
    let mut d = FrameDeadlines::default();
    assert_eq!(d.arm(DeadlineKind::SidebarMotion, t0 + ms(100), t0), Some(t0 + ms(100)));
    assert_eq!(d.deadline_of(DeadlineKind::SidebarMotion), Some(t0 + ms(100)));
    d.rendered(t0 + ms(50));
    assert_eq!(d.deadline_of(DeadlineKind::SidebarMotion), Some(t0 + ms(100)), "not due yet, kept");
    d.rendered(t0 + ms(100));
    assert_eq!(d.deadline_of(DeadlineKind::SidebarMotion), None, "a due deadline is cleared by the frame");
    d.arm(DeadlineKind::SidebarMotion, t0 + ms(300), t0 + ms(100));
    d.disarm(DeadlineKind::SidebarMotion);
    assert_eq!(d.earliest(), None);
}
```

In `state/window_state.rs` tests (extend the existing table-driven test's shape):

```rust
#[test]
fn motion_frame_interval_defers_exactly_like_the_spinner_tick() {
    use PowerSource::*;
    for (focused, power, low_power, defer) in [(true, Battery, true, true), (false, Ac, false, true), (false, Battery, false, true), (false, Ac, true, true), (false, Battery, true, false)] {
        let w = ws(focused, power, low_power);
        let expected = if w.spinner_tick_interval_ms(defer) == SPINNER_TICK_DEFERRED_MS { MOTION_FRAME_DEFERRED_MS } else { MOTION_FRAME_MS };
        assert_eq!(w.motion_frame_interval_ms(defer), expected, "focused={focused} power={power:?} low_power={low_power} defer={defer}");
    }
    assert_eq!(MOTION_FRAME_DEFERRED_MS, 250);
}
```

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p noriba-gui --lib motion_phase_runs_from_the_origin sidebar_motion_is_its_own_slot motion_frame_interval_defers` (three invocations or one with a shared substring)
Expected: compile errors for the missing items.

- [ ] **Step 3: Implement the items in Interfaces**

`AnimationState` loses `#[derive(Default)]`; write `impl Default` and keep `new()` calling it. In `App::new` (where `animations: AnimationState::new()` is built, `app/mod.rs`) set `sidebar_motion` from `settings.sidebar.motion` right after construction. Add the `SidebarMotion` arms to every `match` / array in `frame_deadlines.rs` (the compiler lists them).

- [ ] **Step 4: Run the gui lib tests**

Run: `cargo test -p noriba-gui --lib`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/animation.rs crates/noriba-gui/src/app/frame_deadlines.rs crates/noriba-gui/src/state/window_state.rs crates/noriba-gui/src/app/mod.rs crates/noriba-gui/src/app/lifecycle/test_support.rs
git commit -m "feat(gui): add the motion clock, the SidebarMotion deadline kind and its frame interval (#140)"
```

---

### Task 7: Appeal in the badge post-pass

**Files:**
- Modify: `crates/noriba-gui/src/widget_tree/node.rs` (`TerminalRow.appeal: bool`, `RailTileRow.appeal: bool`, both `false` at build)
- Modify: `crates/noriba-gui/src/widget_tree/build.rs` and `build_sidebar_tests.rs` (the literals gain `appeal: false`)
- Modify: `crates/noriba-gui/src/app/badges.rs` (`row_appeals`, fill `appeal` on rows and tiles, tests)

**Interfaces:**
- Produces: `pub(crate) fn row_appeals(is_waiting: bool, is_active_terminal: bool, window_focused: bool) -> bool` in `badges.rs`; `apply_session_badges` (signature unchanged: it already receives `state`, which holds `active_terminal` and `window_state.focused`) sets `TerminalRow.appeal` for `current` and `elsewhere` rows and `RailTileRow.appeal` for tiles (`any` over `state.terminal_rows(tile.pid)` with the same rule; an ELSEWHERE row is never active, so for rows the "active" input is `state.active_terminal == Some(row.tid)` whichever section they sit in).

- [ ] **Step 1: Write the failing tests** (in `badges.rs` `tests`, using `make_test_tree` / `add_test_terminal`; set `state.window_state.focused` directly)

```rust
#[test]
fn row_appeals_truth_table() {
    assert!(!row_appeals(false, true, true));
    assert!(!row_appeals(false, false, false));
    assert!(!row_appeals(true, true, true), "looked at: active and focused");
    assert!(row_appeals(true, true, false), "active but noriba is in the background");
    assert!(row_appeals(true, false, true));
    assert!(row_appeals(true, false, false));
}

#[test]
fn appeal_follows_focus_for_a_wait_on_the_active_terminal() {
    let (mut state, pid, tid) = one_project_with_active_terminal();          // helper: AppState::seeded + add_test_terminal + active_terminal = Some(tid)
    let attention = waiting(tid, WaitKind::Question);                        // helper: HashMap with one Osc7501 wait
    state.window_state.focused = true;
    let (rows, tiles) = appeal_after_badges(&state, &attention, pid, tid);   // helper: make_test_tree + apply_session_badges → (row appeal by tid, tile appeal by pid)
    assert!(!rows[&tid] && !tiles[&pid], "looked at: active and focused");
    state.window_state.focused = false;
    let (rows, tiles) = appeal_after_badges(&state, &attention, pid, tid);
    assert!(rows[&tid] && tiles[&pid], "noriba in the background: the active row appeals");
}

#[test]
fn elsewhere_rows_always_appeal() {
    // active project `pid` with active terminal `tid`; second project `other` whose terminal `elsewhere_tid` waits (Permission) and sits in `elsewhere`
    for focused in [true, false] {
        state.window_state.focused = focused;
        let (rows, tiles) = appeal_after_badges(&state, &attention, pid, tid);
        assert!(rows[&elsewhere_tid] && tiles[&other], "focused={focused}");
        assert!(!tiles[&pid], "the active project's tile has no wait");
    }
}

#[test]
fn remote_rows_spin_and_ripple_like_local_ones() {
    // a `RemoteHub` terminal `rtid` (see the remote row in `apply_session_badges_populates_wait_kinds_on_sidebar_and_preview_cards`) with `WireStatus::Running`, listed in `current`, window focused, not active
    assert!(rows_after_badges(..)[&rtid].is_running);
    // then with an `Attention::Waiting { kind: Done, .. }` entry for `rtid`
    assert!(rows_after_badges(..)[&rtid].appeal);
}
```

The three helpers (`one_project_with_active_terminal`, `waiting`, `appeal_after_badges`) are new private fns in the `tests` module, built from `AppState::seeded`, `add_test_terminal`, `make_test_tree` and `apply_session_badges` that already exist there.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p noriba-gui --lib badges::tests`
Expected: compile errors (`appeal`, `row_appeals`).

- [ ] **Step 3: Implement**

Add the two fields with doc comments (`/// #140: this row's wait asks for attention (spec §3.3).`), fill every `TerminalRow` / `RailTileRow` literal in `build.rs` and its tests with `appeal: false`, write `row_appeals`, and extend the `WidgetNode::Sidebar` arm of `apply_session_badges`: rows after `terminal.is_waiting` is known; tiles inside the per-tile loop (`appeal |= row_appeals(attn.is_some(), state.active_terminal == Some(tid), state.window_state.focused)`).

- [ ] **Step 4: Run the gui lib tests**

Run: `cargo test -p noriba-gui --lib`
Expected: all pass.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/widget_tree/node.rs crates/noriba-gui/src/widget_tree/build.rs crates/noriba-gui/src/widget_tree/build_sidebar_tests.rs crates/noriba-gui/src/app/badges.rs
git commit -m "feat(gui): mark the sidebar rows and tiles that appeal for attention (#140)"
```

---

### Task 8: Draw the motion and drive the frames

**Files:**
- Modify: `crates/noriba-gui/src/widget_tree/draw/sidebar.rs` (build `RowMotion` / `RailMotion` from `animations` + `now`, pass `appeal`)
- Modify: `crates/noriba-gui/src/app/sidebar.rs` (`sync_sidebar_motion_deadline`)
- Modify: `crates/noriba-gui/src/app/render.rs` (call it next to `sync_sidebar_age_deadline`; gate the `last_spinner_tick` invalidate)
- Modify: `crates/noriba-gui/src/app/badges.rs` or a new `crates/noriba-gui/src/app/sidebar_motion_tests.rs` under `app/tests/` (App-level tests; register in `app/tests/mod.rs` like the others)

**Interfaces:**
- Consumes: Tasks 3–7.
- Produces: `pub(super) fn sync_sidebar_motion_deadline(&mut self, tree: &WidgetTree, now: Instant)`; `pub(crate) fn tree_has_sidebar_motion(tree: &WidgetTree) -> bool` (any row with `is_running || appeal`, any tile with `running || appeal`) in `app/sidebar.rs`; `#[doc(hidden)]` test hooks in `test_support.rs`: `App::test_motion_deadline(&self) -> Option<Instant>` (`frame_deadlines.deadline_of(DeadlineKind::SidebarMotion)`), `App::test_last_spinner_tick(&self) -> Instant`, `App::test_frame_policy_must_be_full(&self) -> bool`.

- [ ] **Step 1: Write the failing tests** (`app/tests/sidebar_motion.rs`; `App::new_test_app()`, `test_add_project_with_fake_terminal`, a session made running by pushing `b"\x1b]133;C\x1b\\"` into its `FakePty` and `test_pump_all_sessions()`, frames through `test_render_offscreen(800, 600, 1.0, now, None)`)

```rust
#[test]
fn a_running_terminal_arms_the_motion_deadline_one_interval_ahead() {
    // after a frame at t0 with one running session: test_motion_deadline() == Some(t0 + 100 ms)
}

#[test]
fn motion_deadline_is_disarmed_when_nothing_moves() {
    // frame with running session → armed; push b"\x1b]133;D;0\x1b\\", pump, frame → None
}

#[test]
fn motion_deadline_is_rearmed_by_the_first_frame_after_a_hidden_stretch() {
    // armed; set window_state.minimized = true; render (Phase B skipped) ; minimized = false; render → Some(..)
}

#[test]
fn a_due_motion_frame_is_full_and_skips_the_spinner_invalidate() {
    // frame at t0 (armed at t0 + 100 ms); call `sync_sidebar_motion_deadline` path through a frame at t0 + 100 ms:
    // before draw_frame runs, `test_frame_policy_must_be_full()` is true (observe it from `test_render_offscreen`'s return or a frame-stats hook: the frame kind is `presented(partial = false)`), and `test_last_spinner_tick()` is the same Instant as before the frame (the v0.4.6 path did not run)
}

#[test]
fn motion_off_keeps_the_hourglass_and_arms_nothing() {
    // new_test_app_with_settings with sidebar.motion = false; running session; frame → test_motion_deadline() == None and the recorded draw has no StrokeArc (test_render_offscreen draws pixels, so instead assert through tree_has_sidebar_motion(&tree) && !animations.sidebar_motion → no arm)
}

#[test]
fn deferred_interval_applies_in_the_background_on_battery() {
    // set_window_focus(false), window_state.power_source = Battery; frame → deadline == Some(t0 + 250 ms)
}
```

Pick the assertion hooks that exist in `app/tests/key_frames.rs` and `cursor_hide_frames.rs` (frame-count and policy observers); add a `#[doc(hidden)]` getter only if neither fits.

- [ ] **Step 2: Run them to see them fail**

Run: `cargo test -p noriba-gui --lib sidebar_motion`
Expected: compile errors (`test_motion_deadline`, `sync_sidebar_motion_deadline`).

- [ ] **Step 3: Implement**

`draw/sidebar.rs`: compute once per frame `let motion_on = animations.sidebar_motion; let spin = motion_on.then(|| animations.motion_phase(now, SPIN_PERIOD)); let breathe = …BREATHE_PERIOD; let ripple = …RIPPLE_PERIOD;` then rail `.with_motion(motion_on.then_some(RailMotion { breathe, ripple }))`, tiles get `appeal: t.appeal`, and `terminal_row_to_item` gains a `motion: Option<RowMotion>` argument: `RowMotion { spin: row.is_running.then_some(spin).flatten(), ripple: row.appeal.then_some(ripple).flatten() }` (so a quiet row carries `None`s and draws as before). `app/sidebar.rs`: `sync_sidebar_motion_deadline` mirrors `sync_sidebar_age_deadline`: if the `SidebarMotion` deadline is due → `note_external_change()`; if `animations.sidebar_motion && tree_has_sidebar_motion(tree)` → `arm_frame_deadline(SidebarMotion, now + Duration::from_millis(self.state.window_state.motion_frame_interval_ms(self.settings.power.battery_defer_background_ticks)))` else `disarm`. `render.rs`: call it right after `sync_sidebar_age_deadline`; wrap the `any_running && last_spinner_tick…` invalidate in `if self.frame_deadlines.deadline_of(DeadlineKind::SidebarMotion).is_none()` (keep the v0.4.6 / v0.5.10 comment and add one line naming #140). Also add `SidebarMotion` to `on_deadline`'s doc comment list of kinds.

- [ ] **Step 4: Run the gui tests on this OS**

Run: `cargo test -p noriba-gui`
Expected: all pass (lib + integration), no new ignored tests.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/widget_tree/draw/sidebar.rs crates/noriba-gui/src/app/sidebar.rs crates/noriba-gui/src/app/render.rs crates/noriba-gui/src/app/tests/mod.rs crates/noriba-gui/src/app/tests/sidebar_motion.rs crates/noriba-gui/src/app/lifecycle/test_support.rs
git commit -m "feat(gui): draw the sidebar motion and drive it with the SidebarMotion deadline (#140)"
```

---

### Task 9: Pixel scenes, QA manifest, rules, history, version

**Files:**
- Modify: `crates/noriba-gui/tests/pixel_snapshots.rs` (`scene_sidebar_expanded` adds one running terminal; the render loop passes one `now` to both `test_set_motion_origin` and `test_render_offscreen`)
- Modify: `docs/qa/sidebar.toml` (SIDEBAR-021 … SIDEBAR-026; update the row that names the `sidebar-expanded` / `sidebar-collapsed` scenes)
- Modify: `.agents/rules/invariants.md` §10 (one bullet), `docs/history.md` (v0.5.27 section), `CLAUDE.md` (version line), `Cargo.toml` of the three product crates (`0.5.27`)
- Bless: pixel baselines on this OS (`cargo xtask qa bless`), the other OS blesses its own in its Gate 1

**Interfaces:**
- Consumes: Task 6 `test_set_motion_origin`, Task 8 behaviour.

- [ ] **Step 1: Pin the phase in the pixel harness and extend the scene**

In `gui_pixel_snapshots` (and the warm-cache block under it): `let now = Instant::now(); app.test_set_motion_origin(now);` before `test_render_offscreen(.., now, ..)`. In `scene_sidebar_expanded`, make one terminal of the active project running by pushing `b"\x1b]133;C\x1b\\"` into its fake PTY (the scene already pumps all sessions afterwards). Update the scene's doc comment.

- [ ] **Step 2: Render, compare against a copy of the baseline, bless**

Run: `cargo xtask qa run --gates pixel` (or the pixel step the manifest names), inspect the diffs of `sidebar-expanded` and `sidebar-collapsed` (expected changes: a ring on the running row at phase 0, a ripple at radius 7 around the ELSEWHERE waiting row's ✋ and around its tile's count badge; nothing else differs), then `cargo xtask qa bless`.

- [ ] **Step 3: QA manifest rows**

Add to `docs/qa/sidebar.toml`, `introduced = "v0.5.27"`, `os = ["windows", "macos"]`:
- SIDEBAR-021 `auto`: "Motion phase, ring, breathe and ripple geometry follow the spec values (1 s / 1.4 s periods, 6 px ring, 1.35× breathe, 7 px row ripple, 3 px tile ripple) and the ripple colour follows the wait kind" → the Task 3 tests.
- SIDEBAR-022 `auto`: "A running row draws the ring in place of ⏳ and a waiting row rings its attention badge inside the row height; a running tile breathes and an appealing tile rings its indicator inside the rail; without motion both draw as v0.5.26" → Task 4 + Task 5 tests.
- SIDEBAR-023 `auto`: "A wait appeals unless its terminal is active while noriba is focused; ELSEWHERE and remote rows follow the same rule" → Task 7 tests.
- SIDEBAR-024 `auto`: "The SidebarMotion deadline is armed one interval ahead while a row or tile moves, disarmed the frame nothing moves, re-armed after a hidden stretch, full when due, 250 ms in the background on battery, and silences the v0.4.6 spinner invalidate" → Task 8 tests.
- SIDEBAR-025 `auto`: "`[sidebar] motion` defaults to true, round-trips, and false keeps the v0.5.26 sidebar" → Task 2 tests + `motion_off_keeps_the_hourglass_and_arms_nothing`.
- SIDEBAR-026 `manual`, `reason = "external-app"`, `recheck = "when-touched"`, paths = the files of Tasks 3–8: steps with real Claude Code: start a task → ring turns about once a second and the tile dot breathes; a question → ripple on the row and the tile; activate it with noriba focused → quiet; Alt+Tab / ⌘-Tab away, let it finish → ✅ ripples; come back → quiet; set `[sidebar] motion = false` → v0.5.26 look; check 150 % / 200 % DPI.

Run: `cargo xtask qa lint`
Expected: OK, every test id resolves.

- [ ] **Step 4: Rules, history, version**

`.agents/rules/invariants.md` §10: "- **Sidebar Motion (#140)**: the ring / breathe / ripple are pure functions of `AnimationState::motion_origin` and the tree's `is_running` / `appeal` flags, driven only by `DeadlineKind::SidebarMotion` (full frame; never `invalidate` inside `render`); while it is armed the v0.4.6 spinner invalidate is skipped." `docs/history.md`: a `## v0.5.27 sidebar motion (issue #140) (2026-10-28)` section in the shape of v0.5.26's (why, decisions D3 / D4 / D6 / D8, the files, the builder-check corrections, gates to be filled by Gate 1 / 2). Bump `version = "0.5.27"` in the three product crate `Cargo.toml`s and the first paragraph of `CLAUDE.md`.

- [ ] **Step 5: Full checks and commit**

Run: `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo check-win && cargo check-mac`
Expected: clean; test totals ≥ the v0.5.26 baseline plus the new tests, 0 failed.

```bash
git add crates/noriba-gui/tests/pixel_snapshots.rs docs/qa/sidebar.toml .agents/rules/invariants.md docs/history.md CLAUDE.md Cargo.toml crates/*/Cargo.toml <blessed baseline files>
git commit -m "docs: v0.5.27 sidebar motion QA manifest, pixel baselines, rules, history and version (#140)"
```

After this task the Dual-Gate release follows the process rules: Gate 1 on both OSes (`cargo xtask qa run --record v0.5.27`, the macOS run asked through `noriba-cli msg`), Gate 2 whole-branch review, PR with `Closes #140.`, merge, tag.
