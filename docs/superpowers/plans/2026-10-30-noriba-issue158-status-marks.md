# Unified Status Marks (#158) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace every status emoji with one 8 px status dot (per-theme colors), every other emoji badge with a monochrome glyph, and every status motion with a single bounce, on the sidebar row, rail, preview card, main header, toast and tray / menu bar.

**Architecture:** `noriba-gallery` owns the vocabulary (`StatusDot`, the slimmed `BadgeKind` glyph marks, `draw_status_dot`, `bounce`) and the per-theme colors; every widget draws through it. `noriba-gui` maps app state onto it, schedules bounce frames off the ambient grid only during the hop, and gives the tray / menu bar the rail's states and colors by OS appearance.

**Tech Stack:** Rust 1.98.1, `noriba-gallery` widgets over `noriba_render::Canvas` (Direct2D / Metal), Material Symbols Rounded + Noriba Brand Glyphs fonts, `windows =0.62.2` (registry), `objc2` (AppKit).

**Spec:** `docs/superpowers/specs/2026-10-30-noriba-issue158-status-marks-design.md`

## Global Constraints

- Branch `feat/unified-status-marks`; commits end with `(#158)`; PR body starts with `Closes #158.` and also `Closes #92.`
- English single-line commit messages and source comments (Directive 3); keep existing comments unless they describe removed code.
- No color emoji may remain in any status / badge / label / toast / popup draw path; OS notification text is out of scope.
- Status dot: 8 px (`STATUS_DOT_PX = 8.0`). Glyph slot: 16 px (`BADGE_SIZE_PX`).
- Bounce: cycle `BOUNCE_PERIOD = 2400 ms`, hop `BOUNCE_HOP = 650 ms`, hop frames every `BOUNCE_FRAME = 33 ms`; peak 7 px; only appealing Waiting / Done / Error dots bounce; Running / Process / Failed never move; the header, the tray and the menu bar never move.
- Contrast: every theme's `status_running`, `status_success`, `status_failed` and `attention` ≥ 3 : 1 against `surface`, `surface_subtle`, `surface_secondary_subtle`, `terminal_header`, and the dot's own wait tint (`attention_soft` for `attention`; the color at α 0.15 over `surface` for success / failed).
- The tray / menu bar use the Sky Light or Sky Dark palette by OS appearance, never the app theme.
- `cargo check-win` and `cargo check-mac` pass; files stay under ~1,000 lines (split behavior-neutrally).
- `settings.sidebar.motion = false` means static dots everywhere.

## Review Focus

1. A terminal that is both an unread failure and running again: one dot only, red (rail order Waiting > Failed/Error > Running > Process) — pinned in Task 3 (`status_dot_priority_follows_the_rail`).
2. The active, focused terminal that is Done: green dot, no tint, no bounce, while the same terminal in the background bounces — Task 3 (`an_active_done_row_has_a_still_dot_and_no_tint`) and Task 5 (`no_bounce_frames_when_only_the_focused_terminal_waits`).
3. A wait that lasts hours: frames stop between hops (no frame scheduled inside the rest of the cycle) — Task 5 (`rest_of_cycle_schedules_the_next_hop_start`).
4. The OS switches light / dark while the tray shows a state: the icon is re-composed in the new colors without waiting for a state change — Task 7 (Windows `ImmersiveColorSet`, macOS `AppleInterfaceThemeChangedNotification`).
5. A Light theme with a Process terminal shown on the always-dark card / header: the grey dot stays visible — Task 2 (`process_dot_on_terminal_header_uses_dimmed_terminal_fg`).

---

### Task 1: Per-theme status colors and their contrast test

**Files:**
- Modify: `crates/noriba-gallery/src/tokens/themes/mod.rs` (`ThemeCore`, `Palette` build at ~:75-95, contrast test at ~:230-260)
- Modify: all 12 `crates/noriba-gallery/src/tokens/themes/<concept>.rs` (LIGHT and DARK)

**Interfaces:**
- Produces: `ThemeCore { status_running: Rgb, status_success: Rgb, status_failed: Rgb, .. }`; `Palette.status_*` now come from the theme (field names unchanged).

- [ ] **Step 1: Write the failing test** in the existing contrast test module of `themes/mod.rs`:

```rust
#[test]
fn status_colors_and_attention_read_on_every_dot_surface() {
    for theme in AppTheme::all() {
        let p = Palette::for_theme(theme);
        for (name, c, tint) in [
            ("status_running", p.status_running, p.status_running.over(p.surface, 0.15)),
            ("status_success", p.status_success, p.status_success.over(p.surface, 0.15)),
            ("status_failed", p.status_failed, p.status_failed.over(p.surface, 0.15)),
            ("attention", p.attention, p.attention_soft),
        ] {
            for (bg_name, bg) in [
                ("surface", p.surface),
                ("surface_subtle", p.surface_subtle),
                ("surface_secondary_subtle", p.surface_secondary_subtle),
                ("terminal_header", p.terminal_header),
                ("own tint", tint),
            ] {
                assert!(contrast(c, bg) >= 3.0, "{theme:?} {name}/{bg_name} = {:.2}", contrast(c, bg));
            }
        }
    }
}

#[test]
fn status_colors_differ_per_theme() {
    let sky = Palette::for_theme(AppTheme::new(ThemeConcept::Sky, ThemeMode::Light));
    let crt = Palette::for_theme(AppTheme::new(ThemeConcept::GreenCrt, ThemeMode::Dark));
    assert_ne!(sky.status_success, crt.status_success);
}
```

Use the module's existing contrast helper and theme iterator (rename in the snippet to match); add `Rgb::over(self, bg: Rgb, alpha: f32) -> Rgb` (straight alpha blend) in `tokens/palette.rs` if no equivalent exists.

- [ ] **Step 2: Run** `cargo test -p noriba-gallery status_colors` — Expected: FAIL (fixed #22C55E on Sky Light surface ≈ 2 : 1).

- [ ] **Step 3: Add the three fields to `ThemeCore`, read them in the `Palette` build (drop the hard-coded `Rgb::new(0x3B,0x82,0xF6)` etc.), and set values in all 24 cores.** Each value stays recognisably blue / green / red and fits the concept (CRT themes: phosphor-tinted; EightBit: saturated primaries; Mono CRT: may lean on lightness differences but must stay hue-distinct). Light themes need mid-tones (≈ relative luminance 0.15–0.25) to pass both light surfaces and the dark `terminal_header`. If a theme cannot pass with one value, stop and report it (the spec allows an `_on_dark` variant, but do not add it silently).

- [ ] **Step 4: Run** `cargo test -p noriba-gallery tokens` — Expected: PASS, including the existing contrast pairs (`status_*/terminal_header`).

- [ ] **Step 5: Commit** `git commit -m "feat(themes): give each theme its own status colors with a 3:1 test on every dot surface (#158)"`

---

### Task 2: The status vocabulary (dot, glyph marks, bounce)

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/status_badges.rs` (rewrite; keep the module name)
- Modify: `crates/noriba-gallery/src/widgets/status_motion.rs` (add bounce; old motion stays until Task 4)
- Modify: `crates/noriba-gallery/src/primitives/icon.rs` (new `IconName` variants)
- Modify: `crates/noriba-gallery/assets/NoribaBrandGlyphs.ttf`, `crates/noriba-gallery/assets/NOTICES.md`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs` (exports)

**Interfaces:**
- Produces:
  - `pub enum StatusDot { Waiting, Done, Error, Failed, Running, Process }`
  - `impl StatusDot { pub fn for_wait(kind: WaitKind) -> StatusDot; pub fn color(self, palette: &Palette, on: DotSurface) -> Rgb; pub fn bounces(self) -> bool }`
  - `pub enum DotSurface { Panel, TerminalHeader }`
  - `pub const STATUS_DOT_PX: f32 = 8.0;`
  - `pub fn draw_status_dot(canvas: &mut dyn Canvas, palette: &Palette, center: (f32, f32), dot: StatusDot, on: DotSurface, bounce: Option<MotionPhase>)`
  - Glyph marks on `BadgeKind`: `MsgAutoEnter, MsgManual, Dead, Bell, ViewerOpened, RemoteStale, RemoteMac, RemoteWindows, RemoteLinux, RemoteOther` get `pub fn mark_glyph(self) -> Option<(char, GlyphFont)>` (`None` for the status variants that are going away); `pub enum GlyphFont { Symbols, Brands }`
  - `pub fn draw_mark(canvas: &mut dyn Canvas, fonts: &UiFonts, rect: Rect, kind: BadgeKind, color: Rgb)`
  - `pub const BOUNCE_PERIOD: Duration = 2400 ms; pub const BOUNCE_HOP: Duration = 650 ms; pub const BOUNCE_FRAME: Duration = 33 ms;`
  - `pub struct Bounce { pub dy: f32, pub sx: f32, pub sy: f32 }`, `pub fn bounce(phase: MotionPhase) -> Bounce`, `pub fn in_hop(phase: MotionPhase) -> bool`
- Transition: this task is **additive**. The old `BadgeKind` status variants (`Failed, Attention*, Running, Process`), `BadgeKind::glyph() -> &str`, `draw_badge` and `draw_emoji_badge` stay untouched because widgets use them until Tasks 3, 6 and 7; Task 7 deletes them.

- [ ] **Step 1: Write the failing tests** in `status_badges.rs`:

```rust
#[test] fn for_wait_maps_kinds_to_dots() {
    assert_eq!(StatusDot::for_wait(WaitKind::Permission), StatusDot::Waiting);
    assert_eq!(StatusDot::for_wait(WaitKind::Question), StatusDot::Waiting);
    assert_eq!(StatusDot::for_wait(WaitKind::Auth), StatusDot::Waiting);
    assert_eq!(StatusDot::for_wait(WaitKind::Done), StatusDot::Done);
    assert_eq!(StatusDot::for_wait(WaitKind::Error), StatusDot::Error);
}
#[test] fn only_waits_bounce() {
    assert!(StatusDot::Waiting.bounces() && StatusDot::Done.bounces() && StatusDot::Error.bounces());
    assert!(!StatusDot::Failed.bounces() && !StatusDot::Running.bounces() && !StatusDot::Process.bounces());
}
#[test] fn dot_colors_come_from_the_palette() {
    let p = Palette::for_theme(AppTheme::default());
    assert_eq!(StatusDot::Waiting.color(&p, DotSurface::Panel), p.attention);
    assert_eq!(StatusDot::Done.color(&p, DotSurface::Panel), p.status_success);
    assert_eq!(StatusDot::Error.color(&p, DotSurface::Panel), p.status_failed);
    assert_eq!(StatusDot::Failed.color(&p, DotSurface::Panel), p.status_failed);
    assert_eq!(StatusDot::Running.color(&p, DotSurface::Panel), p.status_running);
    assert_eq!(StatusDot::Process.color(&p, DotSurface::Panel), p.on_surface_variant);
}
#[test] fn process_dot_on_terminal_header_uses_dimmed_terminal_fg() {
    let p = Palette::for_theme(AppTheme::default()); // Sky Light: on_surface_variant is dark ink
    assert_eq!(StatusDot::Process.color(&p, DotSurface::TerminalHeader), p.terminal_fg.over(p.terminal_header, 0.55));
}
#[test] fn a_still_dot_is_one_8px_disc_centred() { /* RecordingCanvas: one FillRoundedRect, bounds (c-4, c-4, c+4, c+4), radius 4 */ }
#[test] fn every_mark_is_a_monochrome_glyph() {
    for k in [MsgAutoEnter, MsgManual, Dead, Bell, ViewerOpened, RemoteStale, RemoteMac, RemoteWindows, RemoteLinux, RemoteOther] {
        let (ch, _) = k.mark_glyph().unwrap();
        assert!(('\u{E000}'..='\u{F8FF}').contains(&ch), "{k:?} is a private-use icon glyph, not an emoji");
    }
    assert_eq!(RemoteMac.mark_glyph(), Some(('\u{F179}', GlyphFont::Brands)));
    assert_eq!(RemoteWindows.mark_glyph(), Some(('\u{F17A}', GlyphFont::Brands)));
    assert_eq!(RemoteLinux.mark_glyph(), Some(('\u{F17C}', GlyphFont::Brands)));
}
#[test] fn draw_mark_uses_the_given_color_without_color_glyphs() { /* one DrawCmd::Text, color == given.with_alpha(1.0), color_glyphs == false */ }
```

and in `status_motion.rs`:

```rust
#[test] fn bounce_is_still_outside_the_hop() {
    let rest = MotionPhase(0.5); // 1.2 s into 2.4 s, past the 0.65 s hop
    assert_eq!(bounce(rest), Bounce { dy: 0.0, sx: 1.0, sy: 1.0 });
    assert!(!in_hop(rest));
}
#[test] fn bounce_peaks_seven_px_up() {
    let hop = BOUNCE_HOP.as_secs_f32() / BOUNCE_PERIOD.as_secs_f32();
    let top = (0..=200).map(|i| bounce(MotionPhase(hop * i as f32 / 200.0)).dy).fold(0.0, f32::min);
    assert!((top + 7.0).abs() < 0.25, "{top}");
}
#[test] fn bounce_squashes_on_take_off_and_landing() { /* at hop-time 0.17 and 0.67: sx ≈ 1.15, sy ≈ 0.85 (±0.01) */ }
```

- [ ] **Step 2: Run** `cargo test -p noriba-gallery status_badges status_motion` — Expected: FAIL (types missing).

- [ ] **Step 3: Implement.**
  - `bounce`: map `phase` to hop-time `t = phase * PERIOD / HOP`; `t >= 1` → still. Keyframes over `t` (from the approved mockup): `t=0 (dy 0, sx 1, sy 1)`, `0.17 (0, 1.15, 0.85)`, `0.42 (-7, 0.92, 1.08)`, `0.67 (0, 1.15, 0.85)`, `0.83 (-2, 1, 1)`, `1.0 (0, 1, 1)`; interpolate each segment with smoothstep.
  - `draw_status_dot`: disc of `8*sx` × `8*sy`, bottom-anchored (`cy + dy + 4 - 4*sy` is the centre), via `fill_rounded_rect` with radius `min(w,h)/2`.
  - `DotSurface::TerminalHeader` changes only `Process` (`terminal_fg.over(terminal_header, 0.55)`); other dots keep their palette color.
  - New `IconName` variants with codepoints `Bolt U+EA0B`, `Pause U+E034`, `PowerOff U+E8AC` (power_settings_new), `Description U+E873`, `LinkOff U+E16F`, `Computer U+E30A`; `Bell` exists. Verify each against the bundled font's cmap (`python -I -c "from fontTools.ttLib import TTFont; ..."` on `assets/MaterialSymbolsRounded-VariableFont.ttf`) and pick the nearest present symbol if one is missing; report the check command and its output in the task report.
  - Re-subset the brand font: `pyftsubset fa-brands-400.ttf --unicodes=U+F179,U+F17A,U+F17C --no-layout-closure --layout-features='' --no-hinting`, rename all name records to "Noriba Brand Glyphs" exactly as before, keep the copyright record. Update `NOTICES.md` ("three glyphs (U+F179 Apple, U+F17A Windows, U+F17C Linux)", and the trademark sentence adds "Linux is a registered trademark of Linus Torvalds; the Tux logo is used to indicate the OS").

- [ ] **Step 4: Run** `cargo test -p noriba-gallery` — Expected: PASS.

- [ ] **Step 5: Commit** `git commit -m "feat(gallery): add the status dot, monochrome marks and the bounce curve (#158)"`

---

### Task 3: Sidebar row and preview card speak the new vocabulary

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/terminal_list_item.rs` (split first: move `TerminalBadges` + `WaitKind` to `widgets/terminal_badges.rs` behavior-neutrally, its own commit)
- Modify: `crates/noriba-gallery/src/widgets/preview_card.rs`
- Modify: `crates/noriba-gallery/src/widgets/status_motion.rs` (`RowMotion`)
- Modify: `crates/noriba-gui/src/widget_tree/draw/sidebar.rs`, `crates/noriba-gui/src/widget_tree/draw/preview.rs`, `crates/noriba-gui/src/widget_tree/node.rs` (`PreviewCardLayout.appeal`), `crates/noriba-gui/src/widget_tree/build.rs`, `crates/noriba-gui/src/app/badges.rs` (fill card `appeal` with `row_appeals`)
- Test: same files' test modules; `crates/noriba-gui/tests/attention_pipeline.rs` (rows that read badge kinds)

**Interfaces:**
- Consumes: Task 2 `StatusDot`, `DotSurface`, `draw_status_dot`, `draw_mark`, `bounce`.
- Produces: `TerminalBadges::status_dot(&self) -> Option<StatusDot>` (Waiting/Done/Error from `attention`, else `Failed` if `failed`, else `Running`, else `Process`); `TerminalBadges::stack(&self) -> Vec<BadgeKind>` with glyph marks only (remote, stale, msg, dead, bell unless waiting, viewer); `RowMotion { bounce: Option<MotionPhase> }`; `PreviewCard::with_motion(Option<MotionPhase>)`; `TerminalListItem::status_dot_center(&self) -> Option<(f32, f32)>`; `PreviewCardLayout.appeal: bool`.

- [ ] **Step 1: Split `TerminalBadges` / `WaitKind` out of `terminal_list_item.rs`** (no behavior change), run `cargo test -p noriba-gallery`, commit `refactor(gallery): move TerminalBadges into its own module (#158)`.

- [ ] **Step 2: Write the failing tests.**

```rust
// terminal_badges.rs
#[test] fn status_dot_priority_follows_the_rail() {
    let b = TerminalBadges { failed: true, running: true, process: true, ..Default::default() };
    assert_eq!(b.status_dot(), Some(StatusDot::Failed));
    let w = TerminalBadges { attention: Some(WaitKind::Done), failed: true, ..Default::default() };
    assert_eq!(w.status_dot(), Some(StatusDot::Done));
    let r = TerminalBadges { running: true, process: true, ..Default::default() };
    assert_eq!(r.status_dot(), Some(StatusDot::Running));
    assert_eq!(TerminalBadges::default().status_dot(), None);
}
#[test] fn stack_holds_only_glyph_marks() {
    let b = TerminalBadges { attention: Some(WaitKind::Question), running: true, failed: true, bell: true,
        dead: true, viewer_unseen: true, messaging_badge: Some(BadgeKind::MsgAutoEnter), ..Default::default() };
    assert_eq!(b.stack(), vec![BadgeKind::MsgAutoEnter, BadgeKind::Dead, BadgeKind::ViewerOpened]);
}
// terminal_list_item.rs
#[test] fn a_waiting_row_has_a_tint_and_no_bar() { /* no RoundedRect 3px wide; fill == attention_soft */ }
#[test] fn the_status_dot_sits_left_of_the_name() { /* status_dot_center().0 == rect.x + PAD_X + 4.0; layout.name.x == rect.x + PAD_X + 16.0 */ }
#[test] fn an_active_done_row_has_a_still_dot_and_no_tint() { /* Active + Done + bounce Some(phase in hop): dot drawn at rest geometry, no tint fill */ }
#[test] fn a_bouncing_row_moves_only_its_dot() { /* text rects and badge rects equal with and without motion */ }
#[test] fn a_row_draws_no_emoji() { /* no DrawCmd::Text whose text contains a char outside BMP-PUA + ASCII + the row's own name/secondary/trailing */ }
// preview_card.rs
#[test] fn a_waiting_card_keeps_the_idle_border() { /* resolve_border(Idle, Some(Done)) == resolve_border(Idle, None) */ }
#[test] fn the_card_dot_sits_left_of_the_name_and_glyphs_use_terminal_fg() { /* dot centre x == header.x + HEADER_PAD_X + 4; badge Text color == terminal_fg */ }
#[test] fn a_process_card_dot_is_visible_on_the_dark_header() { /* Sky Light: dot color == StatusDot::Process.color(p, TerminalHeader) */ }
```

- [ ] **Step 3: Run** `cargo test -p noriba-gallery terminal_badges terminal_list_item preview_card` — Expected: FAIL.

- [ ] **Step 4: Implement.**
  - Row: delete `attention_bar_rect` / `colored_attention_bar`; keep `attention_fill` (now drawn whenever a non-active row waits); reserve `STATUS_SLOT_PX = 8.0` + `STATUS_GAP_PX = 8.0` at the left of the text area in `text_layout` **always** (aligned names); `draw_badges` draws the dot (`DotSurface::Panel`, bounce only if `motion.bounce` and the dot `bounces()` and the row is not Active) and the glyph stack in `look.text_color`.
  - Card: `resolve_border` loses its `attention` parameter; dot at `header.x + HEADER_PAD_X` (+4 centre), name shifted by 16; glyphs in `palette.terminal_fg`; `with_motion` drives the dot bounce (`DotSurface::TerminalHeader`).
  - gui: `section()` passes `RowMotion { bounce: row.appeal.then_some(phase) }` with `phase = animations.motion_phase(now, BOUNCE_PERIOD)`; `draw_preview_card` passes the same phase when `card.appeal`; set `PreviewCardLayout.appeal` in `apply_session_badges` with `row_appeals`.
  - Update `attention_pipeline.rs` / `bell_app_dispatch.rs` assertions that read `BadgeKind::Attention*` / `Running` / `Process` / `Failed` from the stack to read `status_dot()` instead.

- [ ] **Step 5: Run** `cargo test -p noriba-gallery && cargo test -p noriba-gui` — Expected: PASS.

- [ ] **Step 6: Commit** `git commit -m "feat(sidebar): rows and cards show one status dot and monochrome marks (#158)"`

---

### Task 4: The rail bounces; old motion goes

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/project_rail.rs` (draw at ~:395-515, doc comments at :42, :77)
- Modify: `crates/noriba-gallery/src/widgets/status_motion.rs` (delete spin / breathe / ripple, `RIPPLE_*`, `BREATHE_*`, `SPIN_*`, `RING_*`, `TILE_RIPPLE_SCALE`, `draw_spin_badge`, `draw_ripple_*`, `ripple_color` and their tests)
- Modify: `crates/noriba-gui/src/widget_tree/draw/sidebar.rs`, `crates/noriba-gui/src/animation.rs` (tests that name `SPIN_PERIOD`)
- Delete if unused: `crates/noriba-gallery/src/primitives/spinner.rs` (check other users first; `IconName::Hourglass` likewise)

**Interfaces:**
- Consumes: Task 2 `bounce`, `BOUNCE_PERIOD`.
- Produces: `RailMotion { bounce: Option<MotionPhase> }`.

- [ ] **Step 1: Write the failing tests** in `project_rail.rs`:

```rust
#[test] fn an_appealing_done_tile_bounces_its_dot() { /* motion bounce at peak: dot disc top < still top by ~7 (or the rail hop height chosen) */ }
#[test] fn a_running_tile_dot_is_still_even_with_motion() { /* same disc bounds with and without motion */ }
#[test] fn an_appealing_wait_count_disc_bounces_with_its_digits() { /* disc and text rect move by the same dy */ }
#[test] fn the_rail_draws_no_ripple_stroke() { /* no DrawCmd::StrokeRoundedRect in any state */ }
```

- [ ] **Step 2: Run** `cargo test -p noriba-gallery project_rail` — Expected: FAIL.

- [ ] **Step 3: Implement.** The count disc and the 8 px dot (with its 12 px `surface` halo moving with it) translate by `bounce(phase).dy` (scale by `RAIL_HOP_SCALE`, default `1.0`; lower it only if the hop leaves the 48 px rail column, and state the value in the task report); squash applies to the 8 px dot only. Fix the "teal" comments to "blue (`status_running`)". Delete the old motion code and its tests.

- [ ] **Step 4: Run** `cargo test --workspace` — Expected: PASS.

- [ ] **Step 5: Commit** `git commit -m "feat(rail): bounce the wait, error and done marks and drop the ripple, breathe and spin (#158)"`

---

### Task 5: Bounce frames — burst during the hop, nothing at rest

**Files:**
- Modify: `crates/noriba-gui/src/app/sidebar.rs` (`sync_sidebar_motion_deadline`, `tree_has_sidebar_motion`)
- Modify: `crates/noriba-gui/src/app/frame_deadlines.rs` (new `DeadlineKind::Bounce`, not ambient)
- Test: `crates/noriba-gui/src/app/tests/` (the module that tests `sync_sidebar_motion_deadline` today; grep `SidebarMotion`)

**Interfaces:**
- Consumes: Task 2 `BOUNCE_PERIOD`, `BOUNCE_HOP`, `BOUNCE_FRAME`; Task 3 `PreviewCardLayout.appeal`.
- Produces: `pub(crate) fn next_bounce_frame(now: Instant, origin: Instant) -> Instant`; `pub(crate) fn tree_has_bounce(tree: &WidgetTree) -> bool` (any appealing tile, row or visible card; running no longer counts).

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn hop_schedules_the_next_frame_33ms_later() {
    let o = Instant::now();
    assert_eq!(next_bounce_frame(o + Duration::from_millis(100), o), o + Duration::from_millis(133));
}
#[test] fn rest_of_cycle_schedules_the_next_hop_start() {
    let o = Instant::now();
    assert_eq!(next_bounce_frame(o + Duration::from_millis(700), o), o + Duration::from_millis(2400));
}
#[test] fn a_running_terminal_alone_arms_no_motion_deadline() { /* tree with is_running row, no appeal → both SidebarMotion and Bounce disarmed */ }
#[test] fn an_appealing_card_arms_bounce_even_when_the_sidebar_is_collapsed() { /* card.appeal → Bounce armed */ }
#[test] fn no_bounce_frames_when_only_the_focused_terminal_waits() { /* active + focused waiting → no deadline */ }
#[test] fn deferred_background_uses_the_250ms_ambient_grid() { /* battery + background + opt-in → SidebarMotion armed on the grid, Bounce disarmed */ }
#[test] fn motion_off_arms_nothing() {}
```

- [ ] **Step 2: Run** `cargo test -p noriba-gui bounce` — Expected: FAIL.

- [ ] **Step 3: Implement.** `next_bounce_frame`: `pos = (now - origin) % BOUNCE_PERIOD`; inside the hop → `now + BOUNCE_FRAME`; else → `now + (BOUNCE_PERIOD - pos)`. In `sync_sidebar_motion_deadline` (rename to `sync_status_motion_deadline`): not bouncing or motion off → disarm both; deferred (`motion_frame_interval_ms == MOTION_FRAME_DEFERRED_MS`) → `arm_ambient_deadline(SidebarMotion, now + 250ms)` and disarm `Bounce`; else → `arm_frame_deadline(Bounce, next_bounce_frame(now, animations.motion_origin))` and disarm `SidebarMotion`. A due `Bounce` deadline calls `note_external_change()` like `SidebarMotion` does. Update the #140 doc comments.

- [ ] **Step 4: Run** `cargo test -p noriba-gui` — Expected: PASS.

- [ ] **Step 5: Commit** `git commit -m "perf(motion): draw bounce frames only during the hop and none at rest (#158)"`

---

### Task 6: Main header, remote label, remote input panel and toast

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/main_terminal_container.rs` (`StatusLabel`, `status_label_rect`, draw at ~:433)
- Create: `crates/noriba-gallery/src/widgets/status_label.rs` (`StatusLabel`, `LabelPart`, measure + draw helpers; moved out of `main_terminal_container.rs`)
- Modify: `crates/noriba-gallery/src/widgets/remote_input_panel.rs` (~:201), `crates/noriba-gallery/src/widgets/toast.rs` (~:403)
- Modify: `crates/noriba-gui/src/state/session_status.rs` (`main_terminal_status_label` gains `by: Option<RunBy>`), `crates/noriba-gui/src/messaging/header.rs`, `crates/noriba-gui/src/state/remote.rs` (`os_icon` → `os_badge(os) -> BadgeKind`), `crates/noriba-gui/src/app/badges.rs` (~:140-171), `crates/noriba-gui/src/widget_tree/remote_input.rs`
- Test: those modules; `crates/noriba-gui/src/app/tests/remote_sync.rs`, `remote_tree.rs`, `remote_input_panel.rs`

**Interfaces:**
- Produces:
  - `pub enum LabelPart { Dot(StatusDot), Mark(BadgeKind), Text(String) }`
  - `pub struct StatusLabel { pub parts: Vec<LabelPart>, pub tone: StatusTone }` with `pub fn text(&self) -> String` (Text parts joined, marks and dots omitted) and `pub fn measure(&self, m: &dyn TextMeasure, style: TextStyle) -> f32`
  - `pub fn draw_status_label(canvas, fonts, palette, rect: Rect, label: &StatusLabel, style: TextStyle)` — text in `tone.color`, dot via `draw_status_dot(.., DotSurface::TerminalHeader, None)`, marks in `terminal_fg`; dot = 8 px + 6 px gap, mark = 14 px + 4 px gap.
  - `main_terminal_status_label(status, by: Option<RunBy>, waiting_since, wait_kind, now)`

- [ ] **Step 1: Write the failing tests** (`session_status.rs`, `header.rs`, `status_label.rs`, `toast.rs`):

```rust
#[test] fn wait_labels_lead_with_the_dot_and_keep_their_words() {
    let l = main_terminal_status_label(&SessionStatus::Idle, None, Some(t0), Some(WaitKind::Question), t0 + 40s).unwrap();
    assert_eq!(l.parts[0], LabelPart::Dot(StatusDot::Waiting));
    assert_eq!(l.text(), "Question — 40s");
    // Permission "Action Required — …", Auth "Sign-in required — …", Done "Turn complete — …" (Done dot),
    // Error "Error — …" (Error dot), plain wait "Waiting for input — <1m" (Waiting dot)
}
#[test] fn a_plain_process_is_grey_and_an_agent_blue() {
    // Running { by: Process } → Dot(Process), "Running — 8s"; by Agent → Dot(Running)
}
#[test] fn the_residual_exit_line_uses_done_and_failed_dots() { /* "exit 0 in 21s" Dot(Done); "exit 101 in 34s" Dot(Failed) */ }
#[test] fn a_join_appends_the_bolt_mark_and_role() { /* parts end with [Text(" · "), Mark(MsgAutoEnter), Text("win")] */ }
#[test] fn a_remote_label_uses_the_os_mark() { /* parts contain Mark(RemoteMac) before Text("host · name · …") */ }
#[test] fn no_label_text_contains_an_emoji() { /* for every variant above: text().chars().all(|c| c.is_ascii() || "—·".contains(c)) */ }
#[test] fn the_completion_toast_leads_with_a_dot() { /* exit 0 → Done dot disc; exit 1 → Failed dot; title text == terminal name */ }
#[test] fn status_label_measure_counts_dot_and_mark_slots() { /* FixedAdvance(10): [Dot, Text("ab")] == 8+6+20 */ }
```

- [ ] **Step 2: Run** `cargo test -p noriba-gallery status_label toast && cargo test -p noriba-gui session_status header` — Expected: FAIL.

- [ ] **Step 3: Implement** the types and helpers; switch `MainTerminalContainer`, the remote input panel status line and the toast to `draw_status_label` / `draw_status_dot`; pass `RunBy` from `app/badges.rs` (it already computes `run_kind`); replace every `label.text` field read in gui tests with `label.text()` and drop the emoji from expected strings.

- [ ] **Step 4: Run** `cargo test --workspace` — Expected: PASS.

- [ ] **Step 5: Commit** `git commit -m "feat(header): lead status labels with the dot and draw join and OS marks as glyphs (#158)"`

---

### Task 7: Tray, menu bar and popup tell the rail's story

**Files:**
- Modify: `crates/noriba-gui/src/status_item/summary.rs`, `summary_tests.rs`, `mod.rs` (`to_popup`, `to_popup_row`), `icon.rs`, `menu_bar.rs`
- Modify: `crates/noriba-gallery/src/widgets/status_popup.rs` (row mark)
- Modify: `crates/noriba-gui/src/platform/windows/status_icon.rs`, `crates/noriba-gui/src/platform/windows/wnd_proc.rs` (~:859), `crates/noriba-gui/src/platform/windows/mod.rs` (handler), new `crates/noriba-gui/src/platform/windows/taskbar_theme.rs`
- Modify: `crates/noriba-gui/src/platform/macos/status_item.rs` (~:414-445)
- Modify: `crates/noriba-gallery/src/widgets/status_badges.rs` (delete the emoji path and the old variants now that nothing uses them)
- Modify: `docs/qa/*.toml` rows of #144 that name "Needs you"

**Interfaces:**
- Consumes: Task 2 `StatusDot`, `BadgeKind`; Task 1 Sky palettes.
- Produces:
  - `pub enum TrayState { Calm, Running, Done, Error, Waiting(usize) }` (rail priority: Waiting > Error > Done > Running)
  - `pub struct StatusSummary { pub waiting, pub error, pub done, pub agent_working, pub other: Vec<StatusRow> }`; `StatusRow.mark: PopupMark` replacing `badge`
  - `pub enum PopupMark { Dot(StatusDot), Badge(BadgeKind) }` (in `status_popup.rs`)
  - `IconColors { waiting, error, done, running: Rgb }`, `IconColors::for_os_appearance(dark: bool) -> IconColors` (Sky Dark / Sky Light palette); `compose_tray_icon(base, state, &colors)`; `menu_bar_title(state, dark: bool) -> Option<(String, Rgb)>`
  - Windows: `pub fn taskbar_uses_dark() -> bool` (HKCU `Software\Microsoft\Windows\CurrentVersion\Themes\Personalize` `SystemUsesLightTheme` == 0; missing → dark)

- [ ] **Step 1: Write the failing tests** (`summary_tests.rs`, `icon.rs`, `menu_bar.rs`, `mod.rs`):

```rust
#[test] fn tray_state_follows_the_rail_priority() {
    // waits: Question + Done + Error + an agent working → Waiting(1)
    // Done + Error + agent → Error; Done + agent → Done; agent only → Running; process only → Calm
}
#[test] fn unread_failures_list_under_error() { /* a terminal with unread exit 2 → summary.error row, mark Dot(Failed), detail "exited 2" */ }
#[test] fn each_terminal_is_listed_once_in_rail_order() {}
#[test] fn popup_sections_are_waiting_error_done_agent_working_other() {
    // headers "Waiting · 1", "Error · 1", "Done · 1", "Agent working · 1", "Other · 1"; empty ones omitted
}
#[test] fn tooltip_counts_each_state() { assert_eq!(s.tooltip(), "noriba — 1 waiting · 1 error · 1 done · 1 agent working"); }
#[test] fn tray_colors_follow_the_os_appearance_not_the_theme() {
    let light = IconColors::for_os_appearance(false);
    let sky_light = Palette::for_theme(AppTheme::new(ThemeConcept::Sky, ThemeMode::Light));
    assert_eq!(light.waiting, sky_light.attention);
    assert_eq!(light.done, sky_light.status_success);
    // dark → Sky Dark likewise
}
#[test] fn every_tray_state_but_calm_paints_one_dot_in_its_color() {}
#[test] fn menu_bar_title_counts_waiting_only() {
    assert_eq!(menu_bar_title(TrayState::Waiting(3), true).unwrap().0, "● 3");
    assert_eq!(menu_bar_title(TrayState::Done, true).unwrap(), ("●".into(), IconColors::for_os_appearance(true).done));
    assert_eq!(menu_bar_title(TrayState::Calm, false), None);
}
#[test] fn popup_rows_draw_a_dot_or_a_mark_never_an_emoji() {}
```

- [ ] **Step 2: Run** `cargo test -p noriba-gui status_item && cargo test -p noriba-gallery status_popup` — Expected: FAIL.

- [ ] **Step 3: Implement** the summary, popup, colors and titles. Windows: `tray_hicon` takes `IconColors::for_os_appearance(taskbar_uses_dark())`; in `wnd_proc` `WM_SETTINGCHANGE`, when `lParam` is the wide string `"ImmersiveColorSet"`, dispatch a new `DispatchOp::OsAppearanceChanged` whose handler re-pushes the current `StatusItemView` (force, even if unchanged). macOS: read `NSApp.effectiveAppearance` (`bestMatchFromAppearancesWithNames([Aqua, DarkAqua]) == DarkAqua`) when building the title, and observe `AppleInterfaceThemeChangedNotification` on `NSDistributedNotificationCenter` to re-push. Delete `draw_badge`, `draw_emoji_badge`, `BadgeKind::glyph()`, the status variants of `BadgeKind` and their tests; `mark_glyph` may then return the tuple directly (drop the `Option`, update its callers). Update the #144 QA rows' titles to the new section names.

- [ ] **Step 4: Run** `cargo test --workspace && cargo check-win` (Windows) / `cargo check-mac` (macOS) — Expected: PASS.

- [ ] **Step 5: Commit** `git commit -m "feat(tray): show the rail's states and colors in the tray, menu bar and popup (#158)"`

---

### Task 8: Showcase, theme guide, QA and baselines

**Files:**
- Modify: `crates/noriba-gallery/src/viewer/widget_sections.rs` (+ any showcase section that builds badges)
- Modify: `docs/guide/{en,ja}/themes.md`, `docs/guide/{en,ja}/themes/gui-*.svg` (24 × 2), `gui-active-comparison.svg` if it shows status marks
- Modify: `docs/qa/attention.toml`, `messaging.toml`, `notifications.toml`, `session-lifecycle.toml`, `render.toml` (#148 row names "badges"), and any row whose title or `expect` names an emoji or the ripple
- Modify: pixel baselines (`cargo xtask qa bless`)
- Modify: `docs/history.md` is **not** touched here (release step)

- [ ] **Step 1: Showcase.** One section listing every `StatusDot` (Panel and TerminalHeader), every `BadgeKind` glyph, a bouncing row and card, all in the current theme; remove emoji samples. Run `cargo run -p noriba-gallery` and check every theme renders.

- [ ] **Step 2: Theme guide.** Add `status_running`, `status_success`, `status_failed` swatches (labelled with the token name and hex) to each `gui-<concept>-<mode>.svg`, and replace emoji in their UI previews with dots / glyph shapes. The #110 generator is not in the tree: write `xtask`-free script `docs/guide/tools/gen_theme_svgs.py` only if it is cheaper than editing 48 files consistently; either way validate every SVG parses as XML (`python -I -c "import sys,xml.dom.minidom as m;[m.parse(f) for f in sys.argv[1:]]" docs/guide/*/themes/*.svg`) and keep `en` and `ja` SVGs byte-identical (`diff -r`). In `themes.md` (both languages) mention that the swatches include the status dot colors.

- [ ] **Step 3: QA manifests.** Update titles / `expect` texts to the dot + glyph wording, point `tests` at the renamed tests, add rows: `STATUS-*` (new area `docs/qa/status-marks.toml`) for the per-theme contrast test, the bounce curve, the bounce frame schedule, the tray state priority and colors, and a `manual` row "Light and Dark theme look on both OSes (row, rail, card, header, tray / menu bar)". Run `cargo xtask qa lint` — Expected: PASS.

- [ ] **Step 4: No-emoji guard.** Add a test in `noriba-gallery` that renders a row, card, header label, toast and popup for every state into a `RecordingCanvas` and asserts no text run contains a char in the emoji ranges (`U+1F000..=U+1FAFF`, `U+2600..=U+27BF`, `U+2B00..=U+2BFF`, `U+FE0F`).

- [ ] **Step 5: Baselines and gates.** `cargo xtask qa bless` on Windows (Mac blesses its own in Gate 1), then `cargo xtask qa run --gates lint,build,test,link` — Expected: PASS. `cargo fmt --all --check`.

- [ ] **Step 6: Commit** `git commit -m "docs(qa): status marks in the showcase, theme guide, manifests and baselines (#158)"`

---

## After the tasks

- Ask 洋一郎さん to review the per-theme colors in the gallery and the theme guide (spec §7); adjust in Task 1's files and re-run the contrast test.
- Gate 1 on both OSes (`cargo xtask qa run --record <version>`), Gate 2 review, release steps per `.agents/rules/process.md`.
