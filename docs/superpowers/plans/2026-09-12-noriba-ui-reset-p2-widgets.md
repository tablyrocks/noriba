# noriba UI Reset — Phase 2 (Composed Widgets) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:subagent-driven-development` (recommended) or `superpowers:executing-plans` to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the 13 composed widgets from spec §3.2, in dependency order, each verified in the `noriba-gallery` viewer against the Mint & Sky Studio mockup — no changes to `noriba-gui` (main app) yet. Producing pixel-perfect, state-complete widget primitives so P3 can compose them into the real app.

**Architecture:** Widgets live in a new `noriba-gallery::widgets` module. Each widget is a plain struct that owns its geometry (a `Rect`), its per-instance state (an `InteractionState`, plus widget-specific config), and exposes `draw(ctx, fonts, palette, dpi_scale) -> Result<(), DrawError>`. Where a widget composes other widgets (`Sidebar` → `ProjectNode` → `TerminalListItem`), the parent lays out its children with simple absolute-position arithmetic (no taffy — taffy is a P3 concern) and calls their draw methods in Z-order. Hit-testing exposes per-widget enums (`ProjectNodeHit`, `PreviewCarouselHit`, …) so P3 can map them to its app-wide `WidgetId` vocabulary. State transitions live in the P1 `InteractionState` state machine — widgets do not re-implement them. Interactive behaviour (mouse routing, animation ticking) is out of scope for P2 gallery; each widget is rendered as one static snapshot per relevant state.

**Tech Stack:** Rust 1.98.1 (workspace toolchain), `windows` crate `=0.62.2`, Direct2D + DirectWrite (via `noriba-render::GraphicsDevice`), `noriba-gallery` P1 primitives + tokens + fonts. `noriba-terminal` `Row` / `Cell` / `Color` are used only for the `ScaledTerminalRenderer` fake grid sample (already a workspace member; spec §2 declares this dependency).

**Dependency rule:** P2 adds no third-party crate that the workspace does not already build. Task 9 adds two lines to `crates/noriba-gallery/Cargo.toml` — `noriba-terminal` (a path dep on an existing workspace member) and `windows-numerics = "0.3"` (already a dependency of `noriba-render` at the same version). `Matrix3x2` genuinely does not exist in `windows` 0.62 — `windows::Foundation::Numerics` was removed — so `windows-numerics` is not optional. Nothing beyond those two may be added.

**Spec:** `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md` — the plan implements §3.2 (13 widgets), §3.3 (gallery viewer showcase layout), §6 (Design Language tokens applied to widgets), §7.1 P2 row (branch, deliverable, acceptance).

## Global Constraints

Copied verbatim from the spec — every task's requirements implicitly include this section.

- **Rust toolchain:** 1.98.1 (`rust-toolchain.toml`, workspace edition 2024, `resolver = "3"`). Do not bump the pin as part of P2.
- **`windows` crate:** `=0.62.2` (workspace pin). Do not casually bump.
- **Windows-only D2D code:** any file that pulls in `windows::Win32::Graphics::Direct2D::*` must be behind `#[cfg(target_os = "windows")]` at the module level so pure-Rust CI still passes on Linux/macOS runners.
- **`noriba-terminal` / `noriba-input` carry NO `windows` crate dep** (`CLAUDE.md` §Workspace layout). P2 does not change that.
- **All colors go through `Palette`** — never hard-code hex codes in widget files, never colour-blend inline. Add helpers to `Palette` only if a P1 token is missing.
- **All text goes through `TextStyle` + `FontLoader`** — never construct `IDWriteTextFormat` directly in a widget.
- **All corner radii go through `Radius`** — never pass raw `f32` corner radii to `RoundedRect`.
- **Widget files never own D2D device state** — no `ID2D1SolidColorBrush` cached in a struct field. Brushes are minted per-draw via `Palette` colors (matches P1 primitive pattern; brush-cache optimisation is a P3 concern per spec §4.2).
- **`ElevationShadow` baking still requires no active `begin_draw` on the shared context** — widgets that use shadows must be passed a pre-baked `&ElevationShadow`, never bake mid-draw.
- **CI green throughout:** `cargo test --workspace`, `cargo fmt --all --check`, `cargo clippy --workspace -- -D warnings` all pass at the end of every task.
- **`noriba-gui` (main app) must not be modified** in P2 — spec §7.1 says "P0〜P2 は main の現行 UI に影響ゼロ (追加のみ)". If a task tempts you to touch `crates/noriba-gui/`, stop and re-read.
- **Comments in code are English only** (`CLAUDE.md` §Programming). Doc-comments should be brief — "why", not "what".
- **Commit messages are English single-line** (`CLAUDE.md` §Programming). Use the `feat(gallery):` / `refactor(gallery):` / `docs:` prefixes established in Phase 1 commits.

## File Structure

New files (P2 creates all of these):

```
crates/noriba-gallery/src/
├── widgets/
│   ├── mod.rs                              — module wiring + re-exports (Task 1)
│   ├── pill_button.rs                      — Task 1 (PillButton + PillButtonVariant)
│   ├── icon_button.rs                      — Task 2 (IconButton + IconButtonVariant)
│   ├── badge.rs                            — Task 3 (Badge)
│   ├── sidebar_header.rs                   — Task 4 (SidebarHeader)
│   ├── terminal_list_item.rs               — Task 5 (TerminalListItem)
│   ├── project_node.rs                     — Task 6 (ProjectNode + ProjectNodeHit)
│   ├── sidebar.rs                          — Task 7 (Sidebar container)
│   ├── project_header.rs                   — Task 8 (ProjectHeader + ProjectHeaderHit)
│   ├── scaled_terminal_renderer.rs         — Task 9 (ScaledTerminalRenderer + FakeGridSample)
│   ├── preview_card.rs                     — Task 10 (PreviewCard)
│   ├── preview_carousel.rs                 — Task 11 (PreviewCarousel + PreviewCarouselHit)
│   ├── main_terminal_container.rs          — Task 12 (MainTerminalContainer)
│   └── splitter.rs                         — Task 13 (Splitter + SplitterDragState)
└── viewer/
    └── widget_sections.rs                  — Task 14 (gallery viewer widget page)
```

Modifications (P2 touches these existing files):

- `crates/noriba-gallery/src/lib.rs` — Task 1: add `pub mod widgets;`
- `crates/noriba-gallery/src/widgets/pill_button.rs` — Task 8: promote the leading-icon size to a const, add `preferred_width`, and move the inline text-width estimate onto the shared `approx_text_width` helper
- `crates/noriba-gallery/Cargo.toml` — Task 9: add the `noriba-terminal` path dep and `windows-numerics = "0.3"` (no new `windows` features needed)
- `crates/noriba-gallery/src/tokens/palette.rs` — Task 9: add the `terminal_fg` token (spec §6.1 has no terminal body-text colour and hardcoded hex is forbidden elsewhere)
- `crates/noriba-gallery/src/viewer/mod.rs` — Task 14: add `pub mod widget_sections;`
- `crates/noriba-gallery/src/viewer/window.rs` — Task 14: render the widgets page below the primitives page and sum both page heights into `canvas_height_px`. No extra `ElevationShadow` bakes are needed — the existing `[Level1, Level2, TerminalGlow]` array, all baked at 20px, already covers every P2 widget (Sidebar and PreviewCard use Level1, MainTerminalContainer uses TerminalGlow, and all three are `Radius::Default`)
- `crates/noriba-gallery/src/viewer/sections.rs` — Task 14: promote `CANVAS_PAD_X` / `SECTION_GAP` / `CAPTION_HEIGHT` / `draw_caption` to `pub(crate)` so the widgets page reuses them instead of redeclaring them. `calculate_total_height` is left alone; the widgets page owns its own
- `docs/manual-qa-v0.3.0-rc.2.md` — Task 15: new manual QA doc for the P2 gallery
- `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md` — Task 15: add an implementation-status table under the §7.1 timeline (the timeline rows themselves were never updated for P0/P1, so P2 adds the record rather than retrofitting the row format)

**No changes to** `crates/noriba-gui/`, `crates/noriba-terminal/`, `crates/noriba-input/`, `crates/noriba-pty/`, `crates/noriba-render/` — P2 stays inside the gallery crate.

### Widget composition graph (build order = task order)

```
Task 1  PillButton              — primitives only
Task 2  IconButton              — primitives only
Task 3  Badge                   — primitives only
Task 4  SidebarHeader           — Text + IconButton (Task 2)
Task 5  TerminalListItem        — RoundedRect + Text
Task 6  ProjectNode             — Icon(chevron) + Text + Badge (T3) + IconButton (T2)
Task 7  Sidebar                 — SidebarHeader (T4) + ProjectNode (T6) [contains TerminalListItem (T5)]
Task 8  ProjectHeader           — Text + IconButton ×2 (T2) + PillButton ×3 (T1)
Task 9  ScaledTerminalRenderer  — primitives only (FakeGridSample built in-task)
Task 10 PreviewCard             — RoundedRect + Text + IconButton (T2) + ScaledTerminalRenderer (T9)
Task 11 PreviewCarousel         — IconButton (T2) + PreviewCard (T10)
Task 12 MainTerminalContainer   — RoundedRect + Text + IconButton (T2) + FakeGridSample (T9)
Task 13 Splitter                — RoundedRect (dots) + drag state machine
Task 14 gallery widget sections — every widget above, in showcase form
Task 15 P2 完了検証 + QA doc + PR
```

### Branch (Task 1 に入る前に 1 回だけ)

spec §7.1 の P2 行が指定するブランチ名で feature branch を切る。main への
直コミットはしない。Task 1〜15 の各コミットはこのブランチ上に積み、
Task 15 の PR で main に取り込む。

```powershell
git switch main
git pull
git switch -c feature/ui-reset-p2-widgets
```

この時点で未追跡の本プラン (`docs/superpowers/plans/2026-09-12-noriba-ui-reset-p2-widgets.md`)
もブランチに載せてしまう:

```powershell
git add docs/superpowers/plans/2026-09-12-noriba-ui-reset-p2-widgets.md
git commit -m "docs(plan): add UI Reset Phase 2 composed widgets implementation plan"
```

---

## Task 1: `widgets/mod.rs` scaffold + `PillButton`

### 目的

`noriba-gallery::widgets` module を新設し、composed widget 層の最初の一員として `PillButton` を実装する。この widget は Sidebar / ProjectHeader 系の "+ New Project" ボタン等で使われる汎用 pill 型ボタン。RoundedRect(Full) + optional leading Icon + Text label + InteractionState overlay を組み合わせる。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/mod.rs`
- Create: `crates/noriba-gallery/src/widgets/pill_button.rs`
- Modify: `crates/noriba-gallery/src/lib.rs` — `pub mod widgets;` 追加

**Interfaces:**
- Consumes:
  - `crate::primitives::{Rect, RoundedRect, StrokeSpec, Text, Icon, IconName, FocusRing, InteractionState, DrawError}`
  - `crate::tokens::{Palette, Radius, TextStyle, Rgb}`
  - `crate::fonts::FontLoader`
- Produces:
  - `noriba_gallery::widgets::pill_button::PillButtonVariant` — enum `{ Primary, Secondary, Ghost }`
  - `noriba_gallery::widgets::pill_button::PillButton { rect, label, leading_icon: Option<IconName>, variant, state }`
  - `PillButton::new(rect, label) -> Self` (defaults: variant=Primary, state=Idle, leading_icon=None)
  - Builder methods: `with_variant`, `with_leading_icon`, `with_state`, `with_text_style` (default `TextStyle::BodyMd`)
  - `PillButton::hit_rect(&self) -> Rect`
  - `PillButton::draw(&self, ctx: &ID2D1DeviceContext, fonts: &FontLoader, palette: &Palette, dpi_scale: f32) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: `widgets/mod.rs` scaffold を書く**

Create `crates/noriba-gallery/src/widgets/mod.rs`:

```rust
//! Composed widgets — spec §3.2. Each widget is a small owned struct
//! (geometry + config + InteractionState) that draws itself by
//! composing P1 primitives. Widgets do not own D2D handles; brushes
//! are minted per-draw from the shared `Palette`.
//!
//! Hit-testing is per-widget (each file defines its own `<Widget>Hit`
//! enum where meaningful); P3 will translate these into its app-wide
//! `WidgetId` scheme (spec §5.3).
//!
//! Windows-gated modules are marked with `#[cfg(target_os = "windows")]`
//! only where they hold Direct2D-typed fields. Pure-data widget structs
//! (rect, config, state) compile everywhere so unit tests keep running
//! on non-Windows CI.

pub mod pill_button;

pub use pill_button::{PillButton, PillButtonVariant};
```

- [ ] **Step 2: `pill_button.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/pill_button.rs`:

```rust
//! Pill-shaped button (spec §3.2 #1). Variant + state combine into
//! surface / text colors; layout is icon-then-label with 16px h-padding
//! and 8px inter-item gap. Content is horizontally centered inside
//! the pill.

use crate::primitives::{IconName, InteractionState, Rect};
use crate::tokens::TextStyle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillButtonVariant {
    /// Filled primary — teal fill, on-teal text. The main CTA look.
    Primary,
    /// Outline — teal border on transparent, teal text.
    Secondary,
    /// No fill, no border — text-only pill (still hit-tests as the whole
    /// pill so the tap target stays comfortable).
    Ghost,
}

#[derive(Debug, Clone)]
pub struct PillButton {
    pub rect: Rect,
    pub label: String,
    pub leading_icon: Option<IconName>,
    pub variant: PillButtonVariant,
    pub state: InteractionState,
    pub text_style: TextStyle,
}

impl PillButton {
    pub fn new(rect: Rect, label: impl Into<String>) -> Self {
        Self {
            rect,
            label: label.into(),
            leading_icon: None,
            variant: PillButtonVariant::Primary,
            state: InteractionState::Idle,
            text_style: TextStyle::BodyMd,
        }
    }

    pub fn with_variant(mut self, v: PillButtonVariant) -> Self {
        self.variant = v;
        self
    }

    pub fn with_leading_icon(mut self, name: IconName) -> Self {
        self.leading_icon = Some(name);
        self
    }

    pub fn with_state(mut self, s: InteractionState) -> Self {
        self.state = s;
        self
    }

    pub fn with_text_style(mut self, s: TextStyle) -> Self {
        self.text_style = s;
        self
    }

    /// Whole-pill click target — buttons never expose sub-regions.
    pub fn hit_rect(&self) -> Rect {
        self.rect
    }

    /// Effective content padding on the inside edge of the pill (spec §6.3
    /// pill philosophy — comfortable tap target > tight text-hugging).
    pub(crate) fn horizontal_pad(&self) -> f32 {
        16.0
    }

    pub(crate) fn icon_label_gap(&self) -> f32 {
        8.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_defaults_are_primary_idle_no_icon_body_md() {
        let b = PillButton::new(Rect::new(0.0, 0.0, 120.0, 36.0), "OK");
        assert_eq!(b.variant, PillButtonVariant::Primary);
        assert_eq!(b.state, InteractionState::Idle);
        assert!(b.leading_icon.is_none());
        assert_eq!(b.text_style, TextStyle::BodyMd);
        assert_eq!(b.label, "OK");
    }

    #[test]
    fn builders_chain_and_override_defaults() {
        let b = PillButton::new(Rect::new(0.0, 0.0, 160.0, 36.0), "New Project")
            .with_variant(PillButtonVariant::Secondary)
            .with_leading_icon(IconName::Add)
            .with_state(InteractionState::Hover)
            .with_text_style(TextStyle::LabelLg);
        assert_eq!(b.variant, PillButtonVariant::Secondary);
        assert_eq!(b.leading_icon, Some(IconName::Add));
        assert_eq!(b.state, InteractionState::Hover);
        assert_eq!(b.text_style, TextStyle::LabelLg);
    }

    #[test]
    fn hit_rect_is_full_pill() {
        let r = Rect::new(10.0, 20.0, 120.0, 36.0);
        let b = PillButton::new(r, "x");
        assert_eq!(b.hit_rect(), r);
    }
}
```

- [ ] **Step 3: pure-data test を実行**

Run: `cargo test -p noriba-gallery pill_button`
Expected: 3 tests PASS.

- [ ] **Step 4: `PillButton::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/pill_button.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{
        DrawError, FocusRing, Icon, RoundedRect, StrokeSpec, Text,
    };
    use crate::tokens::{Palette, Radius, Rgb};
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    /// Fill/text/border color triple resolved from variant + state.
    /// Pulled out so the palette wiring is easy to eyeball against
    /// spec §6.5 (state overlays) and §6.1 (color tokens).
    struct Colors {
        fill: Option<(Rgb, f32)>,
        border: Option<(Rgb, f32, f32)>, // (color, alpha, width_px)
        content: (Rgb, f32),             // text + icon color
    }

    fn resolve_colors(variant: PillButtonVariant, state: InteractionState, palette: &Palette) -> Colors {
        // Disabled dims everything uniformly (spec §6.5).
        let disabled_alpha = if state == InteractionState::Disabled { 0.4 } else { 1.0 };
        match variant {
            PillButtonVariant::Primary => Colors {
                fill: Some((palette.primary_teal, disabled_alpha)),
                border: None,
                content: (palette.surface_card, disabled_alpha),
            },
            PillButtonVariant::Secondary => Colors {
                fill: None,
                border: Some((palette.primary_teal, disabled_alpha, 1.5)),
                content: (palette.primary_teal, disabled_alpha),
            },
            PillButtonVariant::Ghost => Colors {
                fill: None,
                border: None,
                content: (palette.on_surface, disabled_alpha),
            },
        }
    }

    /// Hover / Pressed overlay alpha (spec §6.5). Returns 0 when no
    /// overlay applies (Idle / Focused / Active / Disabled).
    fn hover_overlay_alpha(state: InteractionState) -> f32 {
        match state {
            InteractionState::Hover => 0.5,   // spec §6.5 says 0.4-0.6 → pick midpoint
            InteractionState::Pressed => 0.8,
            _ => 0.0,
        }
    }

    impl PillButton {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            let colors = resolve_colors(self.variant, self.state, palette);

            // 1) Base pill (fill and/or outline).
            RoundedRect {
                rect: self.rect,
                radius: Radius::Full,
                fill: colors.fill,
                stroke: colors.border.map(|(c, a, w)| StrokeSpec {
                    color: c,
                    alpha: a,
                    width_px: w,
                }),
            }
            .draw(ctx)?;

            // 2) Hover / Pressed overlay — spec §6.5 mint-subtle wash on
            //    top of the base. Kept as a separate rounded rect (rather
            //    than blending into `fill`) so it composites over both
            //    filled and outline variants uniformly.
            let overlay_a = hover_overlay_alpha(self.state);
            if overlay_a > 0.0 {
                RoundedRect {
                    rect: self.rect,
                    radius: Radius::Full,
                    fill: Some((palette.surface_mint_subtle, overlay_a)),
                    stroke: None,
                }
                .draw(ctx)?;
            }

            // 3) Layout icon + label. Vertically centered; horizontally
            //    centered as a group.
            let (content_color, content_alpha) = colors.content;
            let pad = self.horizontal_pad();
            let gap = self.icon_label_gap();
            let icon_size = 18.0_f32;

            // Content group width = (icon? + gap?) + text advance.
            // We approximate text advance from style size_px * label.chars()
            // * 0.55 — good enough to center; DirectWrite will re-lay it out
            //   inside the returned rect via its own alignment.
            let approx_char_advance = self.text_style.size_px() * 0.55;
            let label_w = approx_char_advance * self.label.chars().count() as f32;
            let icon_w = if self.leading_icon.is_some() { icon_size + gap } else { 0.0 };
            let group_w = (icon_w + label_w).min(self.rect.width - pad * 2.0);
            let mut x = self.rect.x + (self.rect.width - group_w) / 2.0;
            let cy = self.rect.y + self.rect.height / 2.0;

            if let Some(icon_name) = self.leading_icon {
                let icon_rect = Rect::new(x, cy - icon_size / 2.0, icon_size, icon_size);
                let mut icon = Icon::new(icon_rect, icon_name, icon_size, content_color);
                icon.alpha = content_alpha;
                icon.draw(ctx, fonts, dpi_scale)?;
                x += icon_size + gap;
            }

            let text_rect = Rect::new(
                x,
                cy - self.text_style.line_height_px() / 2.0,
                self.rect.right() - x - pad,
                self.text_style.line_height_px(),
            );
            Text::new(text_rect, self.label.clone(), self.text_style, content_color)
                .with_alpha(content_alpha)
                .draw(ctx, fonts, dpi_scale)?;

            // 4) Focus ring on top of everything else.
            if self.state == InteractionState::Focused {
                FocusRing::new(self.rect, Radius::Full).draw(ctx, palette)?;
            }

            Ok(())
        }
    }
}
```

- [ ] **Step 5: `lib.rs` に `pub mod widgets;` を追加**

Edit `crates/noriba-gallery/src/lib.rs`:

```rust
pub mod fonts;
pub mod primitives;
pub mod tokens;
pub mod widgets;

#[cfg(target_os = "windows")]
pub mod viewer;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
```

- [ ] **Step 6: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 7: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/ `
        crates/noriba-gallery/src/lib.rs
git commit -m "feat(gallery): add PillButton widget + widgets module scaffold"
```

---

## Task 2: `IconButton`

### 目的

Icon-only pill button — spec §3.2 #2。Sidebar の `+`, project の `✎` / `🗑`, preview card の `✕`, carousel の `<` / `>`, project node の chevron などで使う。Icon サイズと背景変化 (Ghost / Filled) の 2 バリアント × InteractionState 全種の見た目を扱う。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/icon_button.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs` — `pub mod icon_button; pub use icon_button::{IconButton, IconButtonVariant, IconButtonSize};`

**Interfaces:**
- Consumes:
  - `crate::primitives::{Rect, RoundedRect, Icon, IconName, FocusRing, InteractionState, DrawError}`
    (no `StrokeSpec` — icon buttons have no outline variant in the mockup)
  - `crate::tokens::{Palette, Radius}`
  - `crate::fonts::FontLoader`
- Produces:
  - `IconButtonSize` enum `{ Sm, Md }` — Sm = 28px square, Md = 36px square
  - `IconButtonVariant` enum `{ Ghost, Filled }` — Ghost = no bg (default), Filled = teal-soft fill
  - `IconButton { rect, icon: IconName, size, variant, state, tint: Option<Rgb> }` — `tint` overrides the default content color (used e.g. by delete = error color)
  - `IconButton::new(rect, icon) -> Self` (defaults Sm/Ghost/Idle/tint=None)
  - Builders `with_size`, `with_variant`, `with_state`, `with_tint`
  - `IconButton::hit_rect(&self) -> Rect`
  - `IconButton::draw(&self, ctx, fonts, palette, dpi_scale) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: `icon_button.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/icon_button.rs`:

```rust
//! Icon-only pill button (spec §3.2 #2). Used for chevrons, close /
//! delete / edit actions, and carousel navigation. Ghost variant is
//! the default (chrome-free until hovered); Filled variant paints a
//! teal-soft chip underneath for prominence (e.g. the sidebar `+` CTA).

use crate::primitives::{IconName, InteractionState, Rect};
use crate::tokens::Rgb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconButtonSize {
    /// 28px square — tight lists, project row actions.
    Sm,
    /// 36px square — top-of-panel CTAs.
    Md,
}

impl IconButtonSize {
    pub fn dim_px(self) -> f32 {
        match self {
            Self::Sm => 28.0,
            Self::Md => 36.0,
        }
    }

    /// Icon glyph size inside the button. Leaves ~5px of padding on
    /// each side for Sm and ~6px for Md.
    pub fn icon_size_px(self) -> f32 {
        match self {
            Self::Sm => 18.0,
            Self::Md => 24.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconButtonVariant {
    /// No background chip in Idle — hover fills mint-subtle.
    Ghost,
    /// Teal-soft chip even at Idle — used when the button is a primary
    /// affordance (the sidebar `+ New Project` header button).
    Filled,
}

#[derive(Debug, Clone)]
pub struct IconButton {
    pub rect: Rect,
    pub icon: IconName,
    pub size: IconButtonSize,
    pub variant: IconButtonVariant,
    pub state: InteractionState,
    /// Overrides the default icon color. `None` means the variant's
    /// natural color (Ghost → on_surface_variant, Filled → primary_teal).
    pub tint: Option<Rgb>,
}

impl IconButton {
    pub fn new(rect: Rect, icon: IconName) -> Self {
        Self {
            rect,
            icon,
            size: IconButtonSize::Sm,
            variant: IconButtonVariant::Ghost,
            state: InteractionState::Idle,
            tint: None,
        }
    }

    pub fn with_size(mut self, s: IconButtonSize) -> Self {
        self.size = s;
        self
    }

    pub fn with_variant(mut self, v: IconButtonVariant) -> Self {
        self.variant = v;
        self
    }

    pub fn with_state(mut self, s: InteractionState) -> Self {
        self.state = s;
        self
    }

    pub fn with_tint(mut self, c: Rgb) -> Self {
        self.tint = Some(c);
        self
    }

    pub fn hit_rect(&self) -> Rect {
        self.rect
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_defaults_sm_ghost_idle_no_tint() {
        let b = IconButton::new(Rect::new(0.0, 0.0, 28.0, 28.0), IconName::Add);
        assert_eq!(b.size, IconButtonSize::Sm);
        assert_eq!(b.variant, IconButtonVariant::Ghost);
        assert_eq!(b.state, InteractionState::Idle);
        assert!(b.tint.is_none());
        assert_eq!(b.icon, IconName::Add);
    }

    #[test]
    fn size_dim_and_icon_size_match_spec() {
        assert_eq!(IconButtonSize::Sm.dim_px(), 28.0);
        assert_eq!(IconButtonSize::Md.dim_px(), 36.0);
        assert_eq!(IconButtonSize::Sm.icon_size_px(), 18.0);
        assert_eq!(IconButtonSize::Md.icon_size_px(), 24.0);
    }

    #[test]
    fn with_tint_stores_color() {
        let b = IconButton::new(Rect::new(0.0, 0.0, 28.0, 28.0), IconName::Delete)
            .with_tint(Rgb::new(0xBA, 0x1A, 0x1A));
        assert_eq!(b.tint, Some(Rgb::new(0xBA, 0x1A, 0x1A)));
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery icon_button`
Expected: 3 tests PASS.

- [ ] **Step 3: `IconButton::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/icon_button.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, FocusRing, Icon, RoundedRect};
    use crate::tokens::{Palette, Radius};
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    /// Fill under the icon based on variant + state. Kept small since
    /// icon buttons have no border in the mockup.
    fn resolve_fill(
        variant: IconButtonVariant,
        state: InteractionState,
        palette: &Palette,
    ) -> Option<(crate::tokens::Rgb, f32)> {
        if state == InteractionState::Disabled {
            return match variant {
                IconButtonVariant::Filled => Some((palette.primary_teal_soft, 0.4)),
                IconButtonVariant::Ghost => None,
            };
        }
        match (variant, state) {
            (IconButtonVariant::Filled, InteractionState::Pressed) => {
                Some((palette.primary_teal_soft, 1.0))
            }
            (IconButtonVariant::Filled, _) => Some((palette.primary_teal_soft, 0.85)),
            (IconButtonVariant::Ghost, InteractionState::Hover) => {
                Some((palette.surface_mint_subtle, 0.7))
            }
            (IconButtonVariant::Ghost, InteractionState::Pressed) => {
                Some((palette.surface_mint_subtle, 1.0))
            }
            (IconButtonVariant::Ghost, _) => None,
        }
    }

    fn resolve_content_color(
        variant: IconButtonVariant,
        state: InteractionState,
        tint: Option<crate::tokens::Rgb>,
        palette: &Palette,
    ) -> (crate::tokens::Rgb, f32) {
        let alpha = if state == InteractionState::Disabled { 0.4 } else { 1.0 };
        let color = tint.unwrap_or(match variant {
            IconButtonVariant::Ghost => palette.on_surface_variant,
            IconButtonVariant::Filled => palette.primary_teal,
        });
        (color, alpha)
    }

    impl IconButton {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // 1) Background chip.
            if let Some(fill) = resolve_fill(self.variant, self.state, palette) {
                RoundedRect {
                    rect: self.rect,
                    radius: Radius::Full,
                    fill: Some(fill),
                    stroke: None,
                }
                .draw(ctx)?;
            }

            // 2) Icon glyph, vertically + horizontally centered inside rect.
            let (color, alpha) = resolve_content_color(self.variant, self.state, self.tint, palette);
            let icon_dim = self.size.icon_size_px();
            let icon_rect = Rect::new(
                self.rect.x + (self.rect.width - icon_dim) / 2.0,
                self.rect.y + (self.rect.height - icon_dim) / 2.0,
                icon_dim,
                icon_dim,
            );
            let mut icon = Icon::new(icon_rect, self.icon, icon_dim, color);
            icon.alpha = alpha;
            icon.draw(ctx, fonts, dpi_scale)?;

            // 3) Focus ring on top.
            if self.state == InteractionState::Focused {
                FocusRing::new(self.rect, Radius::Full).draw(ctx, palette)?;
            }

            Ok(())
        }
    }
}
```

- [ ] **Step 4: `widgets/mod.rs` に登録**

Edit `crates/noriba-gallery/src/widgets/mod.rs`:

```rust
pub mod icon_button;
pub mod pill_button;

pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use pill_button::{PillButton, PillButtonVariant};
```

(Prepend / interleave with the existing `pill_button` line so alphabetic order is preserved.)

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/icon_button.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add IconButton widget (Sm/Md × Ghost/Filled × 6 states)"
```

---

## Task 3: `Badge`

### 目的

Small count pill (spec §3.2 #3) — project 名の右にターミナル数を出す (`3`, `10`, `999`)。1〜3 digits を想定した幅可変 pill。RoundedRect(Full) + Text だけの単純な組合せで、interaction state は持たない (常に static)。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/badge.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs` — `pub mod badge; pub use badge::Badge;`

**Interfaces:**
- Consumes: `crate::primitives::{Rect, RoundedRect, Text, DrawError}`, `crate::tokens::{Palette, Radius, TextStyle}`, `crate::fonts::FontLoader`
- Produces:
  - `Badge { rect, count: u32 }` — the count is displayed verbatim; caller is responsible for capping at "999+" if desired
  - `Badge::new(rect, count) -> Self`
  - `Badge::preferred_width(count: u32) -> f32` — helper for callers who need to lay out siblings; returns min width based on digit count
  - `Badge::draw(&self, ctx, fonts, palette, dpi_scale) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: `badge.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/badge.rs`:

```rust
//! Small count-badge pill (spec §3.2 #3). Rendered as a mint-tinted
//! pill with a JetBrains Mono LabelSm bold digit inside. Width is
//! caller-supplied; `preferred_width` gives a sensible minimum for a
//! given digit count.

use crate::primitives::Rect;

#[derive(Debug, Clone, Copy)]
pub struct Badge {
    pub rect: Rect,
    pub count: u32,
}

impl Badge {
    /// Nominal badge height (spec §6.3 — small pill, matches LabelSm
    /// line-height with vertical breathing room).
    pub const HEIGHT_PX: f32 = 20.0;

    pub fn new(rect: Rect, count: u32) -> Self {
        Self { rect, count }
    }

    /// Minimum width to fit `count` at LabelSm mono size, with 8px h-pad
    /// on each side. Kept as a static helper so a parent widget can size
    /// its layout row before it knows the actual `Badge` `Rect` (e.g.
    /// ProjectNode allocating trailing space for the badge).
    pub fn preferred_width(count: u32) -> f32 {
        let digits = if count == 0 {
            1
        } else {
            (count.checked_ilog10().unwrap_or(0) + 1) as u32
        };
        // JetBrains Mono LabelSm (11px, 500 weight) ≈ 7px per digit.
        16.0 + digits as f32 * 7.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferred_width_grows_with_digits() {
        assert!(Badge::preferred_width(9) < Badge::preferred_width(10));
        assert!(Badge::preferred_width(99) < Badge::preferred_width(100));
    }

    #[test]
    fn preferred_width_for_zero_is_single_digit_wide() {
        assert_eq!(Badge::preferred_width(0), Badge::preferred_width(1));
    }

    #[test]
    fn preferred_width_at_least_covers_horizontal_padding() {
        // 16px of padding + at least one digit worth of glyph.
        assert!(Badge::preferred_width(1) > 16.0);
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery badge`
Expected: 3 tests PASS.

- [ ] **Step 3: `Badge::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/badge.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, RoundedRect, Text};
    use crate::tokens::{Palette, Radius, TextStyle};
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    impl Badge {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // 1) Mint-subtle chip.
            RoundedRect {
                rect: self.rect,
                radius: Radius::Full,
                fill: Some((palette.surface_mint_subtle, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;

            // 2) Centered digit glyph. DirectWrite handles alignment via
            //    the text_format the caller stored on FontLoader; here we
            //    just size the rect vertically to the badge's height and
            //    trust the LabelSm line-height to sit visually centered.
            let label = format!("{}", self.count);
            let text_rect = Rect::new(
                self.rect.x,
                self.rect.y + (self.rect.height - TextStyle::LabelSm.line_height_px()) / 2.0,
                self.rect.width,
                TextStyle::LabelSm.line_height_px(),
            );
            let text = Text::new(text_rect, label, TextStyle::LabelSm, palette.primary_teal);
            text.draw(ctx, fonts, dpi_scale)
        }
    }
}
```

- [ ] **Step 4: `widgets/mod.rs` に登録**

Edit `crates/noriba-gallery/src/widgets/mod.rs`:

```rust
pub mod badge;
pub mod icon_button;
pub mod pill_button;

pub use badge::Badge;
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use pill_button::{PillButton, PillButtonVariant};
```

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/badge.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add Badge widget (mint pill + centered mono count)"
```

---

## Task 4: `SidebarHeader`

### 目的

Sidebar 最上段のヘッダ帯 (spec §3.2 #4) — `Text("PROJECTS")` + 右端の `IconButton(+)`。
Sidebar (Task 7) の子として使われる最初の "複合" widget で、**親が子 widget を
オンデマンドに組み立てて描画と hit-test の両方で使い回す** という P2 全体の
パターンをここで確立する。

**設計判断 (mockup からの意図的な逸脱):**
mockup のヘッダ帯には `bg-[#f0fdfa]` の淡いミント地がある。P2 ではこれを
**描かない**。理由: `#f0fdfa` は白 (`surface_card` = `#FFFFFF`) との差が 1% 未満で、
spec §6.1 の token に存在しない。最も近い `surface_mint_subtle` (`#E6F7F3`) を
使うと mockup より明らかに濃く出るので、token を足してまで再現する価値が無い。
代わりにヘッダとリストの境界は **1px の bottom hairline** (`outline_variant`) だけで示す。

(なお「矩形の帯が Sidebar container の 20px 丸角からはみ出す」という幾何の問題は
Task 10 / 12 で確立する *clip-then-paint-the-whole-card* idiom で解決できる。
ここで帯を描かないのは上記の色の理由だけであって、描けないからではない。)

**Files:**
- Create: `crates/noriba-gallery/src/widgets/sidebar_header.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs` — `pub mod sidebar_header;` + re-export

**Interfaces:**
- Consumes:
  - `crate::primitives::{Rect, RoundedRect, Text, IconName, InteractionState, DrawError, hit_test_rounded_rect}`
  - `crate::widgets::{IconButton, IconButtonSize, IconButtonVariant}` (Task 2)
  - `crate::tokens::{Palette, Radius, TextStyle}`
  - `crate::fonts::FontLoader`
- Produces:
  - `SidebarHeaderHit` enum `{ AddProject }`
  - `SidebarHeader { rect, add_button_state: InteractionState }`
  - `SidebarHeader::HEIGHT_PX: f32 = 52.0`
  - `SidebarHeader::new(rect) -> Self`
  - `SidebarHeader::with_add_button_state(state) -> Self`
  - `SidebarHeader::add_button(&self) -> IconButton` — 描画と hit-test の唯一の幾何ソース
  - `SidebarHeader::hit_test(&self, point: (f32, f32)) -> Option<SidebarHeaderHit>`
  - `SidebarHeader::draw(&self, ctx, fonts, palette, dpi_scale) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: `sidebar_header.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/sidebar_header.rs`:

```rust
//! Sidebar header band (spec §3.2 #4). "PROJECTS" label on the left,
//! a Filled `+` IconButton on the right, and a 1px hairline along the
//! bottom edge.
//!
//! The header paints no background of its own — see the plan's Task 4
//! note: the mockup's `#f0fdfa` tint has no palette token and a square
//! band would poke out of the Sidebar container's 20px rounded corners.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::Radius;
use crate::widgets::{IconButton, IconButtonSize, IconButtonVariant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarHeaderHit {
    /// The `+` button — P3 maps this to "create a new project".
    AddProject,
}

#[derive(Debug, Clone, Copy)]
pub struct SidebarHeader {
    pub rect: Rect,
    pub add_button_state: InteractionState,
}

impl SidebarHeader {
    /// Header band height. Sized so a 36px Md IconButton sits with 8px
    /// of breathing room above and below.
    pub const HEIGHT_PX: f32 = 52.0;
    /// Left inset of the "PROJECTS" label.
    pub const LABEL_PAD_X: f32 = 16.0;
    /// Right inset of the `+` button.
    pub const BUTTON_INSET_X: f32 = 12.0;

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            add_button_state: InteractionState::Idle,
        }
    }

    pub fn with_add_button_state(mut self, state: InteractionState) -> Self {
        self.add_button_state = state;
        self
    }

    /// The `+` button, built on demand. Both `draw` and `hit_test` go
    /// through this so geometry can never drift between the two.
    pub fn add_button(&self) -> IconButton {
        let dim = IconButtonSize::Md.dim_px();
        let r = Rect::new(
            self.rect.right() - Self::BUTTON_INSET_X - dim,
            self.rect.y + (self.rect.height - dim) / 2.0,
            dim,
            dim,
        );
        IconButton::new(r, IconName::Add)
            .with_size(IconButtonSize::Md)
            .with_variant(IconButtonVariant::Filled)
            .with_state(self.add_button_state)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarHeaderHit> {
        let btn = self.add_button();
        let radius = Radius::Full.px(btn.rect.height);
        if hit_test_rounded_rect(&btn.rect, radius, point) {
            Some(SidebarHeaderHit::AddProject)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header() -> SidebarHeader {
        SidebarHeader::new(Rect::new(
            10.0,
            20.0,
            288.0,
            SidebarHeader::HEIGHT_PX,
        ))
    }

    #[test]
    fn add_button_is_right_aligned_and_vertically_centered() {
        let b = header().add_button();
        // 36px Md button, 12px inset from the right edge (10 + 288 = 298).
        assert_eq!(b.rect.width, 36.0);
        assert_eq!(b.rect.height, 36.0);
        assert_eq!(b.rect.right(), 298.0 - 12.0);
        // (52 - 36) / 2 = 8 below the header's top edge.
        assert_eq!(b.rect.y, 20.0 + 8.0);
    }

    #[test]
    fn add_button_carries_the_headers_state() {
        let h = header().with_add_button_state(InteractionState::Pressed);
        assert_eq!(h.add_button().state, InteractionState::Pressed);
        assert_eq!(h.add_button().variant, IconButtonVariant::Filled);
    }

    #[test]
    fn hit_test_inside_add_button_returns_add_project() {
        let h = header();
        let b = h.add_button();
        let center = (
            b.rect.x + b.rect.width / 2.0,
            b.rect.y + b.rect.height / 2.0,
        );
        assert_eq!(h.hit_test(center), Some(SidebarHeaderHit::AddProject));
    }

    #[test]
    fn hit_test_over_the_label_returns_none() {
        let h = header();
        // Left side of the band, where "PROJECTS" sits.
        assert_eq!(h.hit_test((30.0, 46.0)), None);
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery sidebar_header`
Expected: 4 tests PASS.

- [ ] **Step 3: `SidebarHeader::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/sidebar_header.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, RoundedRect, Text};
    use crate::tokens::{Palette, TextStyle};
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    impl SidebarHeader {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // 1) "PROJECTS" label. LabelLg (13px mono 600, +0.02em) is
            //    the closest token to the mockup's bold/tracking-wider
            //    small caps treatment.
            let style = TextStyle::LabelLg;
            let text_rect = Rect::new(
                self.rect.x + Self::LABEL_PAD_X,
                self.rect.y + (self.rect.height - style.line_height_px()) / 2.0,
                self.rect.width - Self::LABEL_PAD_X - Self::BUTTON_INSET_X,
                style.line_height_px(),
            );
            Text::new(text_rect, "PROJECTS", style, palette.on_teal).draw(ctx, fonts, dpi_scale)?;

            // 2) The `+` button.
            self.add_button().draw(ctx, fonts, palette, dpi_scale)?;

            // 3) Bottom hairline. `Radius::Full` on a 1px-tall rect
            //    resolves to a 0.5px radius, i.e. a plain line — this is
            //    how the crate draws hairlines without a `Radius::None`
            //    token.
            RoundedRect {
                rect: Rect::new(self.rect.x, self.rect.bottom() - 1.0, self.rect.width, 1.0),
                radius: Radius::Full,
                fill: Some((palette.outline_variant, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;

            Ok(())
        }
    }
}
```

- [ ] **Step 4: `widgets/mod.rs` に登録**

Edit `crates/noriba-gallery/src/widgets/mod.rs` — the module list + re-export block becomes:

```rust
pub mod badge;
pub mod icon_button;
pub mod pill_button;
pub mod sidebar_header;

pub use badge::Badge;
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use pill_button::{PillButton, PillButtonVariant};
pub use sidebar_header::{SidebarHeader, SidebarHeaderHit};
```

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/sidebar_header.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add SidebarHeader widget (PROJECTS label + add button)"
```

---

## Task 5: `TerminalListItem`

### 目的

Sidebar のプロジェクト配下に並ぶターミナル行 (spec §3.2 #5)。
`RoundedRect` + `Text` だけの構成だが、**spec §6.5 の Active 行 (list item bg =
`surface_sky_subtle` + border = `secondary_sky_soft` + text = `on_teal`) を
実装する最初の widget** であり、Active という状態を持つ widget の見本になる。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/terminal_list_item.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs`

**Interfaces:**
- Consumes:
  - `crate::primitives::{Rect, RoundedRect, StrokeSpec, Text, FocusRing, InteractionState, DrawError, hit_test_rounded_rect}`
  - `crate::tokens::{Palette, Radius, TextStyle, Rgb}`
  - `crate::fonts::FontLoader`
- Produces:
  - `TerminalListItem { rect, name: String, state: InteractionState }`
  - `TerminalListItem::HEIGHT_PX: f32 = 34.0`
  - `TerminalListItem::new(rect, name) -> Self`
  - `TerminalListItem::with_state(state) -> Self`
  - `TerminalListItem::is_active(&self) -> bool`
  - `TerminalListItem::hit_rect(&self) -> Rect`
  - `TerminalListItem::hit_test(&self, point) -> bool`
  - `TerminalListItem::draw(&self, ctx, fonts, palette, dpi_scale) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: `terminal_list_item.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/terminal_list_item.rs`:

```rust
//! One terminal row inside a ProjectNode's expanded subtree
//! (spec §3.2 #5). Idle is chrome-free; Hover washes mint; Active is
//! the sky-tinted selected row from spec §6.5.
//!
//! `Radius::Sm` (16px) rather than `Radius::Full`: at 34px tall a full
//! pill would read as a button, and this is a list row.

use crate::primitives::{InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::Radius;

#[derive(Debug, Clone)]
pub struct TerminalListItem {
    pub rect: Rect,
    pub name: String,
    pub state: InteractionState,
}

impl TerminalListItem {
    /// Row height. Matches the mockup's `px-3 py-2` row at our
    /// LabelMd line-height.
    pub const HEIGHT_PX: f32 = 34.0;
    /// Left/right text inset.
    pub const PAD_X: f32 = 12.0;
    pub const RADIUS: Radius = Radius::Sm;

    pub fn new(rect: Rect, name: impl Into<String>) -> Self {
        Self {
            rect,
            name: name.into(),
            state: InteractionState::Idle,
        }
    }

    pub fn with_state(mut self, state: InteractionState) -> Self {
        self.state = state;
        self
    }

    pub fn is_active(&self) -> bool {
        self.state == InteractionState::Active
    }

    pub fn hit_rect(&self) -> Rect {
        self.rect
    }

    pub fn hit_test(&self, point: (f32, f32)) -> bool {
        hit_test_rounded_rect(&self.rect, Self::RADIUS.px(self.rect.height), point)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item() -> TerminalListItem {
        TerminalListItem::new(
            Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX),
            "Next.js (:3000)",
        )
    }

    #[test]
    fn new_defaults_to_idle_and_keeps_the_name() {
        let i = item();
        assert_eq!(i.state, InteractionState::Idle);
        assert_eq!(i.name, "Next.js (:3000)");
        assert!(!i.is_active());
    }

    #[test]
    fn is_active_only_for_the_active_state() {
        assert!(item().with_state(InteractionState::Active).is_active());
        assert!(!item().with_state(InteractionState::Hover).is_active());
    }

    #[test]
    fn hit_test_hits_the_middle_and_misses_outside() {
        let i = item();
        assert!(i.hit_test((110.0, 17.0)));
        assert!(!i.hit_test((110.0, 40.0)));
        assert!(!i.hit_test((-1.0, 17.0)));
    }

    #[test]
    fn hit_rect_is_the_whole_row() {
        let i = item();
        assert_eq!(i.hit_rect(), i.rect);
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery terminal_list_item`
Expected: 4 tests PASS.

- [ ] **Step 3: `TerminalListItem::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/terminal_list_item.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, FocusRing, RoundedRect, StrokeSpec, Text};
    use crate::tokens::{Palette, Rgb, TextStyle};
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    /// Surface + text treatment for one row state (spec §6.5).
    struct RowLook {
        fill: Option<(Rgb, f32)>,
        stroke: Option<(Rgb, f32)>,
        text_color: Rgb,
        text_style: TextStyle,
        alpha: f32,
    }

    fn resolve_look(state: InteractionState, palette: &Palette) -> RowLook {
        match state {
            // Active wins over everything else: selection must stay
            // legible while the mouse is also over the row.
            InteractionState::Active => RowLook {
                fill: Some((palette.surface_sky_subtle, 1.0)),
                stroke: Some((palette.secondary_sky_soft, 1.0)),
                text_color: palette.on_teal,
                text_style: TextStyle::LabelLg,
                alpha: 1.0,
            },
            InteractionState::Hover => RowLook {
                fill: Some((palette.surface_mint_subtle, 0.6)),
                stroke: None,
                text_color: palette.on_surface,
                text_style: TextStyle::LabelMd,
                alpha: 1.0,
            },
            InteractionState::Pressed => RowLook {
                fill: Some((palette.surface_mint_subtle, 0.8)),
                stroke: None,
                text_color: palette.on_surface,
                text_style: TextStyle::LabelMd,
                alpha: 1.0,
            },
            InteractionState::Disabled => RowLook {
                fill: None,
                stroke: None,
                text_color: palette.on_surface_variant,
                text_style: TextStyle::LabelMd,
                alpha: 0.4,
            },
            // Idle and Focused share the resting surface; Focused adds
            // the ring on top at the end of `draw`.
            InteractionState::Idle | InteractionState::Focused => RowLook {
                fill: None,
                stroke: None,
                text_color: palette.on_surface_variant,
                text_style: TextStyle::LabelMd,
                alpha: 1.0,
            },
        }
    }

    impl TerminalListItem {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            let look = resolve_look(self.state, palette);

            if look.fill.is_some() || look.stroke.is_some() {
                RoundedRect {
                    rect: self.rect,
                    radius: Self::RADIUS,
                    fill: look.fill,
                    stroke: look.stroke.map(|(c, a)| StrokeSpec {
                        color: c,
                        alpha: a,
                        width_px: 1.0,
                    }),
                }
                .draw(ctx)?;
            }

            // Single-line label. The layout rect is exactly one
            // line-height tall so DirectWrite clips rather than wraps a
            // long session name (the mockup uses `truncate`; real
            // ellipsis trimming is a P3 concern).
            let lh = look.text_style.line_height_px();
            let text_rect = Rect::new(
                self.rect.x + Self::PAD_X,
                self.rect.y + (self.rect.height - lh) / 2.0,
                (self.rect.width - Self::PAD_X * 2.0).max(0.0),
                lh,
            );
            Text::new(
                text_rect,
                self.name.clone(),
                look.text_style,
                look.text_color,
            )
            .with_alpha(look.alpha)
            .draw(ctx, fonts, dpi_scale)?;

            if self.state == InteractionState::Focused {
                FocusRing::new(self.rect, Self::RADIUS).draw(ctx, palette)?;
            }
            Ok(())
        }
    }
}
```

- [ ] **Step 4: `widgets/mod.rs` に登録**

Edit `crates/noriba-gallery/src/widgets/mod.rs`:

```rust
pub mod badge;
pub mod icon_button;
pub mod pill_button;
pub mod sidebar_header;
pub mod terminal_list_item;

pub use badge::Badge;
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use pill_button::{PillButton, PillButtonVariant};
pub use sidebar_header::{SidebarHeader, SidebarHeaderHit};
pub use terminal_list_item::TerminalListItem;
```

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/terminal_list_item.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add TerminalListItem widget with sky-tinted active row"
```

---

## Task 6: `ProjectNode`

### 目的

Sidebar のプロジェクト 1 件分 (spec §3.2 #6) — chevron + 名前 + `Badge` +
hover 表示の `IconButton(🗑)` から成る行と、展開時にその下へ並ぶ
`TerminalListItem` のサブツリー。**P2 で最初の「子 widget を自分で配置する
親 widget」** であり、hit-test enum で子のインデックスまで返す形をここで決める。

**設計判断 (spec の 2 箇所の記述の衝突を解消):**
spec §3.2 #8 は Default project で edit/delete を **非表示**、§6.5 の Disabled 行は
「Default project の 🗑 / edit」を **opacity 0.4 の Disabled** と書いており矛盾する。
P2 は **両方とも非表示** を採る。理由: 絶対に有効化されない永続 disabled ボタンは
ノイズでしかなく、より具体的な widget カタログ (§3.2) の記述を優先する。
`Disabled` state の見た目は PillButton / IconButton の state 見本と、
PreviewCarousel の `<` `>` (spec §4.3 で session 数 ≤ 5 のとき明示的に disabled)
で gallery に登場するのでカバレッジは落ちない。この判断は Task 15 の QA doc に
「洋一郎さん確認項目」として明記する。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/project_node.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs`

**Interfaces:**
- Consumes:
  - `crate::primitives::{Rect, RoundedRect, StrokeSpec, Text, Icon, IconName, InteractionState, DrawError, hit_test_rounded_rect}`
  - `crate::widgets::{Badge, IconButton, IconButtonSize, IconButtonVariant, TerminalListItem}` (Tasks 2/3/5)
  - `crate::tokens::{Palette, Radius, TextStyle}`
  - `crate::fonts::FontLoader`
- Produces:
  - `ProjectNodeHit` enum `{ Chevron, Row, Delete, Terminal(usize) }`
  - `ProjectNode { rect, name, expanded, is_default, state, delete_state, items: Vec<TerminalListItem> }`
  - consts `ROW_HEIGHT_PX = 32.0`, `INDENT_PX = 18.0`, `ITEM_GAP_PX = 4.0`, `RAIL_WIDTH_PX = 2.0`
  - `ProjectNode::new(rect, name) -> Self`
  - Builders `with_expanded`, `with_default_flag`, `with_state`, `with_delete_state`, `with_items`
  - `ProjectNode::row_rect(&self) -> Rect`
  - `ProjectNode::chevron_rect(&self) -> Rect`
  - `ProjectNode::badge(&self) -> Badge`
  - `ProjectNode::delete_button(&self) -> Option<IconButton>` — `None` for the
    default project and when the row is not hovered
  - `ProjectNode::positioned_item(&self, index: usize) -> Option<TerminalListItem>`
  - `ProjectNode::total_height(&self) -> f32`
  - `ProjectNode::hit_test(&self, point) -> Option<ProjectNodeHit>`
  - `ProjectNode::draw(&self, ctx, fonts, palette, dpi_scale) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: `project_node.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/project_node.rs`:

```rust
//! One project in the sidebar tree (spec §3.2 #6): a header row
//! (chevron + name + count Badge + hover-only delete) plus, when
//! expanded, the project's TerminalListItem rows indented behind a
//! 2px rail.
//!
//! `rect` describes only the node's horizontal band and its top edge;
//! the vertical extent is derived (`total_height`) so the Sidebar can
//! stack nodes without the node and its parent disagreeing about size.
//!
//! Child `TerminalListItem`s are stored with whatever `rect` the caller
//! built them with — that field is IGNORED. `positioned_item` hands
//! back a copy carrying the rect this node computed, so the node is the
//! single source of truth for child geometry.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::Radius;
use crate::widgets::{Badge, IconButton, IconButtonSize, IconButtonVariant, TerminalListItem};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectNodeHit {
    /// The expand/collapse chevron.
    Chevron,
    /// The row itself (anywhere not covered by a more specific target) —
    /// P3 maps this to "make this the active project".
    Row,
    /// The hover-only trash button.
    Delete,
    /// A child terminal row, by index into `items`.
    Terminal(usize),
}

#[derive(Debug, Clone)]
pub struct ProjectNode {
    /// x / width / top-y are meaningful; `height` is ignored in favour
    /// of `total_height()`.
    pub rect: Rect,
    pub name: String,
    pub expanded: bool,
    /// The Default project: cannot be renamed or deleted (spec §1.2).
    pub is_default: bool,
    pub state: InteractionState,
    pub delete_state: InteractionState,
    pub items: Vec<TerminalListItem>,
}

impl ProjectNode {
    pub const ROW_HEIGHT_PX: f32 = 32.0;
    /// Horizontal offset of the child rail from the node's left edge.
    pub const INDENT_PX: f32 = 18.0;
    /// Vertical gap between the row and the first child, and between
    /// consecutive children.
    pub const ITEM_GAP_PX: f32 = 4.0;
    pub const RAIL_WIDTH_PX: f32 = 2.0;
    /// Gap between the rail and a child row's left edge.
    pub const RAIL_TO_ITEM_PX: f32 = 8.0;
    pub const CHEVRON_SIZE_PX: f32 = 18.0;
    pub const PAD_X: f32 = 8.0;
    /// Gap between the trailing badge and the delete button.
    pub const TRAILING_GAP_PX: f32 = 6.0;
    pub const ROW_RADIUS: Radius = Radius::Sm;

    pub fn new(rect: Rect, name: impl Into<String>) -> Self {
        Self {
            rect,
            name: name.into(),
            expanded: false,
            is_default: false,
            state: InteractionState::Idle,
            delete_state: InteractionState::Idle,
            items: Vec::new(),
        }
    }

    pub fn with_expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }

    pub fn with_default_flag(mut self, is_default: bool) -> Self {
        self.is_default = is_default;
        self
    }

    pub fn with_state(mut self, state: InteractionState) -> Self {
        self.state = state;
        self
    }

    pub fn with_delete_state(mut self, state: InteractionState) -> Self {
        self.delete_state = state;
        self
    }

    pub fn with_items(mut self, items: Vec<TerminalListItem>) -> Self {
        self.items = items;
        self
    }

    pub fn row_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y,
            self.rect.width,
            Self::ROW_HEIGHT_PX,
        )
    }

    pub fn chevron_rect(&self) -> Rect {
        let row = self.row_rect();
        Rect::new(
            row.x + Self::PAD_X,
            row.y + (row.height - Self::CHEVRON_SIZE_PX) / 2.0,
            Self::CHEVRON_SIZE_PX,
            Self::CHEVRON_SIZE_PX,
        )
    }

    /// The delete slot is reserved (but possibly unpainted) for every
    /// non-default project so the badge does not jump sideways when the
    /// row is hovered.
    fn delete_slot_width(&self) -> f32 {
        if self.is_default {
            0.0
        } else {
            IconButtonSize::Sm.dim_px() + Self::TRAILING_GAP_PX
        }
    }

    fn delete_rect(&self) -> Rect {
        let row = self.row_rect();
        let dim = IconButtonSize::Sm.dim_px();
        Rect::new(
            row.right() - Self::PAD_X - dim,
            row.y + (row.height - dim) / 2.0,
            dim,
            dim,
        )
    }

    /// `None` for the default project (never deletable) and when the row
    /// is not hovered — the trash can is a hover-only affordance.
    pub fn delete_button(&self) -> Option<IconButton> {
        if self.is_default || self.state != InteractionState::Hover {
            return None;
        }
        Some(
            IconButton::new(self.delete_rect(), IconName::Delete)
                .with_size(IconButtonSize::Sm)
                .with_variant(IconButtonVariant::Ghost)
                .with_state(self.delete_state),
        )
    }

    pub fn badge(&self) -> Badge {
        let row = self.row_rect();
        let w = Badge::preferred_width(self.items.len() as u32);
        let r = Rect::new(
            row.right() - Self::PAD_X - self.delete_slot_width() - w,
            row.y + (row.height - Badge::HEIGHT_PX) / 2.0,
            w,
            Badge::HEIGHT_PX,
        );
        Badge::new(r, self.items.len() as u32)
    }

    /// Geometry of the `index`-th child row, or `None` when the node is
    /// collapsed or the index is out of range.
    pub fn item_rect(&self, index: usize) -> Option<Rect> {
        if !self.expanded || index >= self.items.len() {
            return None;
        }
        let left = self.rect.x + Self::INDENT_PX + Self::RAIL_WIDTH_PX + Self::RAIL_TO_ITEM_PX;
        let top = self.rect.y
            + Self::ROW_HEIGHT_PX
            + Self::ITEM_GAP_PX
            + index as f32 * (TerminalListItem::HEIGHT_PX + Self::ITEM_GAP_PX);
        Some(Rect::new(
            left,
            top,
            (self.rect.right() - Self::PAD_X - left).max(0.0),
            TerminalListItem::HEIGHT_PX,
        ))
    }

    /// A copy of the child carrying this node's computed geometry.
    pub fn positioned_item(&self, index: usize) -> Option<TerminalListItem> {
        let rect = self.item_rect(index)?;
        let mut item = self.items.get(index)?.clone();
        item.rect = rect;
        Some(item)
    }

    pub fn total_height(&self) -> f32 {
        if !self.expanded || self.items.is_empty() {
            return Self::ROW_HEIGHT_PX;
        }
        Self::ROW_HEIGHT_PX
            + self.items.len() as f32 * (TerminalListItem::HEIGHT_PX + Self::ITEM_GAP_PX)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<ProjectNodeHit> {
        // Most specific first: delete button, then chevron, then children,
        // then the row as a catch-all.
        if let Some(btn) = self.delete_button()
            && hit_test_rounded_rect(&btn.rect, Radius::Full.px(btn.rect.height), point)
        {
            return Some(ProjectNodeHit::Delete);
        }
        if hit_test_rounded_rect(&self.chevron_rect(), 0.0, point) {
            return Some(ProjectNodeHit::Chevron);
        }
        for index in 0..self.items.len() {
            if let Some(item) = self.positioned_item(index)
                && item.hit_test(point)
            {
                return Some(ProjectNodeHit::Terminal(index));
            }
        }
        if hit_test_rounded_rect(&self.row_rect(), Self::ROW_RADIUS.px(Self::ROW_HEIGHT_PX), point)
        {
            return Some(ProjectNodeHit::Row);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(n: usize) -> Vec<TerminalListItem> {
        (0..n)
            .map(|i| {
                TerminalListItem::new(
                    Rect::new(0.0, 0.0, 0.0, 0.0),
                    format!("term-{i}"),
                )
            })
            .collect()
    }

    fn node() -> ProjectNode {
        ProjectNode::new(Rect::new(0.0, 0.0, 264.0, 0.0), "NextGen E-Commerce")
            .with_items(items(3))
    }

    #[test]
    fn collapsed_total_height_is_just_the_row() {
        assert_eq!(node().total_height(), ProjectNode::ROW_HEIGHT_PX);
    }

    #[test]
    fn expanded_total_height_counts_every_child_plus_its_gap() {
        let n = node().with_expanded(true);
        let expected = ProjectNode::ROW_HEIGHT_PX
            + 3.0 * (TerminalListItem::HEIGHT_PX + ProjectNode::ITEM_GAP_PX);
        assert_eq!(n.total_height(), expected);
    }

    #[test]
    fn expanded_with_no_items_is_row_height_only() {
        let n = ProjectNode::new(Rect::new(0.0, 0.0, 264.0, 0.0), "Empty").with_expanded(true);
        assert_eq!(n.total_height(), ProjectNode::ROW_HEIGHT_PX);
    }

    #[test]
    fn child_rows_stack_below_the_row_in_order() {
        let n = node().with_expanded(true);
        let r0 = n.item_rect(0).expect("row 0");
        let r1 = n.item_rect(1).expect("row 1");
        assert_eq!(r0.y, ProjectNode::ROW_HEIGHT_PX + ProjectNode::ITEM_GAP_PX);
        assert_eq!(
            r1.y - r0.y,
            TerminalListItem::HEIGHT_PX + ProjectNode::ITEM_GAP_PX
        );
        // Indented behind the rail.
        assert_eq!(
            r0.x,
            ProjectNode::INDENT_PX + ProjectNode::RAIL_WIDTH_PX + ProjectNode::RAIL_TO_ITEM_PX
        );
    }

    #[test]
    fn collapsed_node_exposes_no_child_geometry() {
        assert!(node().item_rect(0).is_none());
        assert!(node().positioned_item(0).is_none());
    }

    #[test]
    fn positioned_item_overrides_the_stored_rect() {
        let n = node().with_expanded(true);
        let item = n.positioned_item(2).expect("row 2");
        assert_eq!(item.rect, n.item_rect(2).unwrap());
        assert_eq!(item.name, "term-2");
    }

    #[test]
    fn badge_shows_the_child_count() {
        assert_eq!(node().badge().count, 3);
    }

    #[test]
    fn default_project_never_offers_delete() {
        let n = node()
            .with_default_flag(true)
            .with_state(InteractionState::Hover);
        assert!(n.delete_button().is_none());
    }

    #[test]
    fn delete_button_appears_only_while_the_row_is_hovered() {
        assert!(node().delete_button().is_none());
        assert!(
            node()
                .with_state(InteractionState::Hover)
                .delete_button()
                .is_some()
        );
    }

    #[test]
    fn default_project_badge_sits_flush_right_without_a_delete_slot() {
        let plain = node();
        let default_project = node().with_default_flag(true);
        assert!(default_project.badge().rect.right() > plain.badge().rect.right());
    }

    #[test]
    fn hit_test_chevron_row_and_children() {
        let n = node()
            .with_expanded(true)
            .with_state(InteractionState::Hover);
        let chevron = n.chevron_rect();
        assert_eq!(
            n.hit_test((chevron.x + 4.0, chevron.y + 4.0)),
            Some(ProjectNodeHit::Chevron)
        );
        assert_eq!(n.hit_test((140.0, 16.0)), Some(ProjectNodeHit::Row));
        let r1 = n.item_rect(1).unwrap();
        assert_eq!(
            n.hit_test((r1.x + 20.0, r1.y + r1.height / 2.0)),
            Some(ProjectNodeHit::Terminal(1))
        );
    }

    #[test]
    fn hit_test_delete_wins_over_the_row() {
        let n = node().with_state(InteractionState::Hover);
        let btn = n.delete_button().unwrap().rect;
        assert_eq!(
            n.hit_test((btn.x + btn.width / 2.0, btn.y + btn.height / 2.0)),
            Some(ProjectNodeHit::Delete)
        );
    }

    #[test]
    fn hit_test_below_a_collapsed_node_is_a_miss() {
        assert_eq!(node().hit_test((100.0, 200.0)), None);
    }
}
```

> **Note on `let ... && ...` chains:** the `if let Some(x) = e && cond` form
> used in `hit_test` is let-chains, stable since Rust 2024 edition / 1.88 —
> fine on the workspace's pinned 1.98.1.

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery project_node`
Expected: 12 tests PASS.

- [ ] **Step 3: `ProjectNode::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/project_node.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, Icon, RoundedRect, StrokeSpec, Text};
    use crate::tokens::{Palette, TextStyle};
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    impl ProjectNode {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            let row = self.row_rect();

            // 1) Row surface. Active is the sky-tinted selected look
            //    (spec §6.5); Hover is the mint wash.
            let (fill, stroke) = match self.state {
                InteractionState::Active => (
                    Some((palette.surface_sky_subtle, 1.0)),
                    Some(StrokeSpec {
                        color: palette.secondary_sky_soft,
                        alpha: 1.0,
                        width_px: 1.0,
                    }),
                ),
                InteractionState::Hover => (Some((palette.surface_mint_subtle, 0.7)), None),
                InteractionState::Pressed => (Some((palette.surface_mint_subtle, 1.0)), None),
                _ => (None, None),
            };
            if fill.is_some() || stroke.is_some() {
                RoundedRect {
                    rect: row,
                    radius: Self::ROW_RADIUS,
                    fill,
                    stroke,
                }
                .draw(ctx)?;
            }

            // 2) Chevron — points down when expanded, right when collapsed.
            let chevron_name = if self.expanded {
                IconName::ChevronDown
            } else {
                IconName::ChevronRight
            };
            Icon::new(
                self.chevron_rect(),
                chevron_name,
                Self::CHEVRON_SIZE_PX,
                palette.primary_teal,
            )
            .draw(ctx, fonts, dpi_scale)?;

            // 3) Project name. Bold teal while active, medium otherwise.
            let (name_style, name_color) = if self.state == InteractionState::Active {
                (TextStyle::LabelLg, palette.on_teal)
            } else {
                (TextStyle::LabelMd, palette.on_surface_variant)
            };
            let chevron = self.chevron_rect();
            let name_left = chevron.right() + Self::PAD_X;
            let name_right = self.badge().rect.x - Self::TRAILING_GAP_PX;
            let lh = name_style.line_height_px();
            Text::new(
                Rect::new(
                    name_left,
                    row.y + (row.height - lh) / 2.0,
                    (name_right - name_left).max(0.0),
                    lh,
                ),
                self.name.clone(),
                name_style,
                name_color,
            )
            .draw(ctx, fonts, dpi_scale)?;

            // 4) Count badge, then the hover-only delete button.
            self.badge().draw(ctx, fonts, palette, dpi_scale)?;
            if let Some(btn) = self.delete_button() {
                // Delete is tinted with the error color rather than the
                // ghost default — destructive actions read red (spec §6.1
                // `error`).
                btn.with_tint(palette.error)
                    .draw(ctx, fonts, palette, dpi_scale)?;
            }

            // 5) Children + the rail they hang off.
            if self.expanded && !self.items.is_empty() {
                let rail_top = row.bottom() + Self::ITEM_GAP_PX;
                let rail_bottom = self.rect.y + self.total_height();
                RoundedRect {
                    rect: Rect::new(
                        self.rect.x + Self::INDENT_PX,
                        rail_top,
                        Self::RAIL_WIDTH_PX,
                        (rail_bottom - rail_top).max(0.0),
                    ),
                    radius: Radius::Full,
                    fill: Some((palette.primary_teal_soft, 1.0)),
                    stroke: None,
                }
                .draw(ctx)?;

                for index in 0..self.items.len() {
                    if let Some(item) = self.positioned_item(index) {
                        item.draw(ctx, fonts, palette, dpi_scale)?;
                    }
                }
            }

            Ok(())
        }
    }
}
```

- [ ] **Step 4: `widgets/mod.rs` に登録**

Edit `crates/noriba-gallery/src/widgets/mod.rs`:

```rust
pub mod badge;
pub mod icon_button;
pub mod pill_button;
pub mod project_node;
pub mod sidebar_header;
pub mod terminal_list_item;

pub use badge::Badge;
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use pill_button::{PillButton, PillButtonVariant};
pub use project_node::{ProjectNode, ProjectNodeHit};
pub use sidebar_header::{SidebarHeader, SidebarHeaderHit};
pub use terminal_list_item::TerminalListItem;
```

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/project_node.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add ProjectNode widget with expand state and child rail"
```

---
## Task 7: `Sidebar`

### 目的

Sidebar コンテナ本体 (spec §3.2 #7) — 白 card + teal border + Level 1 shadow の
`Radius::Default` 枠の中に `SidebarHeader` (Task 4) と `ProjectNode` (Task 6) の
縦リストを収める。**P2 で初めて (a) pre-baked shadow を受け取り、(b) 子を矩形
クリップし、(c) スクロールオフセットを持つ widget**。

**API 検証済みメモ (`windows` = 0.62.2 で実コンパイル確認):**
`ID2D1DeviceContext::PushAxisAlignedClip` / `PopAxisAlignedClip` は
`ID2D1RenderTarget` からの `Deref` 経由で生えており **`Result` ではなく `()` を返す**。
`?` や `.map_err(...)` を付けるとコンパイルエラーになる。矩形は参照渡し
(`&D2D_RECT_F`)、アンチエイリアス定数は
`windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE`
(モジュールレベル const)。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/sidebar.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs`

**Interfaces:**
- Consumes:
  - `crate::primitives::{Rect, RoundedRect, StrokeSpec, ElevationShadow, InteractionState, DrawError}`
  - `crate::widgets::{SidebarHeader, SidebarHeaderHit, ProjectNode, ProjectNodeHit}` (Tasks 4/6)
    — note: `Sidebar` does NOT use `hit_test_rounded_rect` itself; it does a
    plain viewport bounds check and delegates the rest to its children
  - `crate::tokens::{Palette, Radius}`
  - `crate::fonts::FontLoader`
- Produces:
  - `SidebarHit` enum `{ Header(SidebarHeaderHit), Node(usize, ProjectNodeHit) }`
  - `Sidebar { rect, header: SidebarHeader, nodes: Vec<ProjectNode>, scroll_y: f32 }`
  - consts `MIN_WIDTH_PX = 200.0`, `MAX_WIDTH_PX = 500.0`, `DEFAULT_WIDTH_PX = 288.0`,
    `LIST_PAD_X = 12.0`, `LIST_TOP_PAD_PX = 8.0`, `NODE_GAP_PX = 8.0`
  - `Sidebar::new(rect) -> Self`
  - Builders `with_nodes`, `with_header_state`, `with_scroll_y`
  - `Sidebar::list_rect(&self) -> Rect`
  - `Sidebar::content_height(&self) -> f32`
  - `Sidebar::max_scroll(&self) -> f32`
  - `Sidebar::positioned_node(&self, index: usize) -> Option<ProjectNode>`
  - `Sidebar::hit_test(&self, point) -> Option<SidebarHit>`
  - `Sidebar::draw(&self, ctx, fonts, palette, shadow: &ElevationShadow, dpi_scale) -> Result<(), DrawError>` (Windows-only)
    — note the extra `shadow` parameter: P2's global constraint says shadows
    must be pre-baked outside `begin_draw`, so every shadow-bearing widget
    takes a `&ElevationShadow` rather than baking one.

### Steps

- [ ] **Step 1: `sidebar.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/sidebar.rs`:

```rust
//! The sidebar container (spec §3.2 #7): a white `Radius::Default` card
//! with a teal hairline border and a Level 1 shadow, holding a
//! SidebarHeader above a vertically scrolling ProjectNode list.
//!
//! Like ProjectNode, the container is the single source of truth for
//! child geometry — the `rect` stored on each ProjectNode is ignored and
//! `positioned_node` hands back a copy carrying the computed rect.

use crate::primitives::{InteractionState, Rect};
use crate::tokens::Radius;
use crate::widgets::{ProjectNode, ProjectNodeHit, SidebarHeader, SidebarHeaderHit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarHit {
    Header(SidebarHeaderHit),
    /// A project node, by index, plus what inside it was hit.
    Node(usize, ProjectNodeHit),
}

#[derive(Debug, Clone)]
pub struct Sidebar {
    pub rect: Rect,
    pub header: SidebarHeader,
    pub nodes: Vec<ProjectNode>,
    /// Pixels the project list is scrolled down by. Always within
    /// `0..=max_scroll()`.
    pub scroll_y: f32,
}

impl Sidebar {
    /// Splitter drag limits (spec §4.4).
    pub const MIN_WIDTH_PX: f32 = 200.0;
    pub const MAX_WIDTH_PX: f32 = 500.0;
    /// Mockup's `w-72` (spec §4.4 "Initial value").
    pub const DEFAULT_WIDTH_PX: f32 = 288.0;
    pub const LIST_PAD_X: f32 = 12.0;
    pub const LIST_TOP_PAD_PX: f32 = 8.0;
    pub const NODE_GAP_PX: f32 = 8.0;
    pub const RADIUS: Radius = Radius::Default;

    pub fn new(rect: Rect) -> Self {
        let header = SidebarHeader::new(Rect::new(
            rect.x,
            rect.y,
            rect.width,
            SidebarHeader::HEIGHT_PX,
        ));
        Self {
            rect,
            header,
            nodes: Vec::new(),
            scroll_y: 0.0,
        }
    }

    pub fn with_nodes(mut self, nodes: Vec<ProjectNode>) -> Self {
        self.nodes = nodes;
        self
    }

    pub fn with_header_state(mut self, state: InteractionState) -> Self {
        self.header = self.header.with_add_button_state(state);
        self
    }

    /// Clamps to the scrollable range so callers can feed raw wheel
    /// deltas without pre-checking.
    pub fn with_scroll_y(mut self, scroll_y: f32) -> Self {
        self.scroll_y = scroll_y.clamp(0.0, self.max_scroll());
        self
    }

    /// The clipped viewport the project list scrolls inside.
    pub fn list_rect(&self) -> Rect {
        let top = self.rect.y + SidebarHeader::HEIGHT_PX;
        Rect::new(
            self.rect.x,
            top,
            self.rect.width,
            (self.rect.bottom() - top).max(0.0),
        )
    }

    /// Unscrolled height of every node stacked with gaps between them.
    pub fn content_height(&self) -> f32 {
        if self.nodes.is_empty() {
            return 0.0;
        }
        let nodes: f32 = self.nodes.iter().map(|n| n.total_height()).sum();
        nodes + Self::NODE_GAP_PX * (self.nodes.len() - 1) as f32 + Self::LIST_TOP_PAD_PX * 2.0
    }

    pub fn max_scroll(&self) -> f32 {
        (self.content_height() - self.list_rect().height).max(0.0)
    }

    /// A copy of node `index` carrying the geometry this sidebar
    /// computed for it (scroll already applied).
    pub fn positioned_node(&self, index: usize) -> Option<ProjectNode> {
        let mut node = self.nodes.get(index)?.clone();
        let mut y = self.list_rect().y + Self::LIST_TOP_PAD_PX - self.scroll_y;
        for previous in &self.nodes[..index] {
            y += previous.total_height() + Self::NODE_GAP_PX;
        }
        node.rect = Rect::new(
            self.rect.x + Self::LIST_PAD_X,
            y,
            (self.rect.width - Self::LIST_PAD_X * 2.0).max(0.0),
            node.total_height(),
        );
        Some(node)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<SidebarHit> {
        if let Some(hit) = self.header.hit_test(point) {
            return Some(SidebarHit::Header(hit));
        }
        // Nodes are clipped to the list viewport, so a point outside it
        // can never reach one even if a node's rect extends past the edge.
        let list = self.list_rect();
        if point.0 < list.x
            || point.0 > list.right()
            || point.1 < list.y
            || point.1 > list.bottom()
        {
            return None;
        }
        for index in 0..self.nodes.len() {
            if let Some(node) = self.positioned_node(index)
                && let Some(hit) = node.hit_test(point)
            {
                return Some(SidebarHit::Node(index, hit));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::TerminalListItem;

    fn node(name: &str, items: usize) -> ProjectNode {
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), name).with_items(
            (0..items)
                .map(|i| {
                    TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), format!("{name}-{i}"))
                })
                .collect(),
        )
    }

    fn sidebar() -> Sidebar {
        Sidebar::new(Rect::new(
            0.0,
            0.0,
            Sidebar::DEFAULT_WIDTH_PX,
            600.0,
        ))
        .with_nodes(vec![node("alpha", 2), node("beta", 0), node("gamma", 1)])
    }

    #[test]
    fn list_rect_starts_below_the_header() {
        let s = sidebar();
        assert_eq!(s.list_rect().y, SidebarHeader::HEIGHT_PX);
        assert_eq!(s.list_rect().bottom(), 600.0);
    }

    #[test]
    fn nodes_stack_top_down_with_gaps() {
        let s = sidebar();
        let a = s.positioned_node(0).unwrap();
        let b = s.positioned_node(1).unwrap();
        assert_eq!(a.rect.y, SidebarHeader::HEIGHT_PX + Sidebar::LIST_TOP_PAD_PX);
        assert_eq!(b.rect.y - a.rect.y, a.total_height() + Sidebar::NODE_GAP_PX);
        assert_eq!(a.rect.x, Sidebar::LIST_PAD_X);
        assert_eq!(
            a.rect.width,
            Sidebar::DEFAULT_WIDTH_PX - Sidebar::LIST_PAD_X * 2.0
        );
    }

    #[test]
    fn content_height_sums_nodes_gaps_and_padding() {
        let s = sidebar();
        let bodies: f32 = s.nodes.iter().map(|n| n.total_height()).sum();
        assert_eq!(
            s.content_height(),
            bodies + Sidebar::NODE_GAP_PX * 2.0 + Sidebar::LIST_TOP_PAD_PX * 2.0
        );
    }

    #[test]
    fn empty_sidebar_has_no_content_and_no_scroll() {
        let s = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 600.0));
        assert_eq!(s.content_height(), 0.0);
        assert_eq!(s.max_scroll(), 0.0);
    }

    #[test]
    fn max_scroll_is_zero_while_the_content_fits() {
        assert_eq!(sidebar().max_scroll(), 0.0);
    }

    #[test]
    fn scroll_is_clamped_to_the_overflow() {
        // A short sidebar so the same three nodes overflow it.
        let s = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 120.0))
            .with_nodes(vec![node("alpha", 4).with_expanded(true)])
            .with_scroll_y(10_000.0);
        assert_eq!(s.scroll_y, s.max_scroll());
        assert!(s.max_scroll() > 0.0);
    }

    #[test]
    fn scrolling_moves_nodes_up_by_the_offset() {
        let base = sidebar().positioned_node(0).unwrap().rect.y;
        let scrolled = Sidebar::new(Rect::new(0.0, 0.0, 288.0, 120.0))
            .with_nodes(vec![node("alpha", 4).with_expanded(true), node("beta", 0)]);
        let max = scrolled.max_scroll();
        let after = scrolled.with_scroll_y(max).positioned_node(0).unwrap().rect.y;
        assert!(after < base);
    }

    #[test]
    fn hit_test_routes_the_header_add_button() {
        let s = sidebar();
        let b = s.header.add_button().rect;
        assert_eq!(
            s.hit_test((b.x + b.width / 2.0, b.y + b.height / 2.0)),
            Some(SidebarHit::Header(SidebarHeaderHit::AddProject))
        );
    }

    #[test]
    fn hit_test_routes_to_the_node_index() {
        let s = sidebar();
        let n = s.positioned_node(1).unwrap();
        assert_eq!(
            s.hit_test((n.rect.x + 60.0, n.rect.y + ProjectNode::ROW_HEIGHT_PX / 2.0)),
            Some(SidebarHit::Node(1, ProjectNodeHit::Row))
        );
    }

    #[test]
    fn hit_test_above_the_list_viewport_is_a_miss() {
        let s = sidebar();
        // Inside the header band but not on the `+` button.
        assert_eq!(s.hit_test((40.0, 10.0)), None);
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery sidebar::`
Expected: 10 tests PASS.

- [ ] **Step 3: `Sidebar::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/sidebar.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, ElevationShadow, RoundedRect, StrokeSpec};
    use crate::tokens::Palette;
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };

    impl Sidebar {
        /// `shadow` must have been baked with `ElevationShadow::new_baked`
        /// BEFORE the frame started — baking swaps the shared context's
        /// render target and cannot run mid-`begin_draw`.
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            shadow: &ElevationShadow,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // 1) Shadow under the card, then the card itself.
            shadow.draw(ctx, self.rect)?;
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some((palette.surface_card, 1.0)),
                stroke: Some(StrokeSpec {
                    color: palette.primary_teal_soft,
                    alpha: 1.0,
                    width_px: 1.0,
                }),
            }
            .draw(ctx)?;

            // 2) Header band.
            self.header.draw(ctx, fonts, palette, dpi_scale)?;

            // 3) Project list, clipped to the viewport so scrolled-out
            //    nodes don't bleed over the card's rounded bottom edge.
            //    PushAxisAlignedClip / PopAxisAlignedClip return `()`, not
            //    a Result — do not add `?`.
            let list = self.list_rect();
            let clip = D2D_RECT_F {
                left: list.x,
                top: list.y,
                right: list.right(),
                bottom: list.bottom(),
            };
            unsafe {
                ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            }
            // Collect the result rather than `?`-ing out, so the clip is
            // always popped even when a child draw fails.
            let mut result = Ok(());
            for index in 0..self.nodes.len() {
                if let Some(node) = self.positioned_node(index) {
                    result = node.draw(ctx, fonts, palette, dpi_scale);
                    if result.is_err() {
                        break;
                    }
                }
            }
            unsafe {
                ctx.PopAxisAlignedClip();
            }
            result
        }
    }
}
```

- [ ] **Step 4: `widgets/mod.rs` に登録**

Edit `crates/noriba-gallery/src/widgets/mod.rs`:

```rust
pub mod badge;
pub mod icon_button;
pub mod pill_button;
pub mod project_node;
pub mod sidebar;
pub mod sidebar_header;
pub mod terminal_list_item;

pub use badge::Badge;
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use pill_button::{PillButton, PillButtonVariant};
pub use project_node::{ProjectNode, ProjectNodeHit};
pub use sidebar::{Sidebar, SidebarHit};
pub use sidebar_header::{SidebarHeader, SidebarHeaderHit};
pub use terminal_list_item::TerminalListItem;
```

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/sidebar.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add Sidebar container with clipped scrolling project list"
```

---

## Task 8: `ProjectHeader` + 共有 `approx_text_width` ヘルパ

### 目的

RightSide 最上段のプロジェクトヘッダ (spec §3.2 #8) — プロジェクト名 +
rename/delete の `IconButton` + 右寄せの shell 別 "新規ターミナル" ボタン 3 個。

**設計判断 1 (spec §3.2 #8 の `IconButton×3` を `PillButton×3` に読み替え):**
spec は `IconButton×3` と書きつつラベルを `[+ PS5] [+ PS7] [+ WSL]` と示している。
アイコンのみのボタンでは PS5 / PS7 / WSL を区別できないため、**leading icon 付きの
`PillButton` (Task 1) 3 個**として実装する。これは spec のラベル指定を満たし、
Task 1 の成果物をそのまま再利用できる。

**設計判断 2 (プロジェクト名のスタイル):**
mockup は `text-sm font-bold` (14px/700 sans) だが、spec §6.2 の typography token に
14px/600 以上の sans は存在しない (`BodyMd` = 14/400、`HeadlineSm` = 18/600)。
ProjectHeader は 50px の帯における主見出しなので **`HeadlineSm` (18/600)** を採る。
新しい token を足すより既存 token で成立させる方が P2 の scope に合う。

**このタスクで入れる小リファクタ:**
テキスト幅の概算は Task 1 が `pill_button.rs` 内にインラインで持っている
(`size_px * 0.55 * chars`)。ProjectHeader も同じ計算を必要とするので、
`widgets/mod.rs` に `approx_text_width` を切り出し、フォントファミリ別の
advance 比 (mono 0.60 / sans 0.52) に精度を上げたうえで PillButton を
それに載せ替える。あわせて PillButton の leading icon サイズを
`const LEADING_ICON_SIZE_PX` に昇格し、`PillButton::preferred_width()` を追加する
(ProjectHeader が shell ボタンの幅を先に知る必要があるため)。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/project_header.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs` — `approx_text_width` 追加 + 登録
- Modify: `crates/noriba-gallery/src/widgets/pill_button.rs` — `LEADING_ICON_SIZE_PX` / `preferred_width` / `approx_text_width` 利用

**Interfaces:**
- Consumes:
  - `crate::primitives::{Rect, IconName, InteractionState, DrawError, hit_test_rounded_rect}`
  - `crate::widgets::{IconButton, IconButtonSize, IconButtonVariant, PillButton, PillButtonVariant, approx_text_width}`
  - `crate::tokens::{Palette, Radius, TextStyle}`
  - `crate::fonts::FontLoader`
- Produces:
  - `widgets::approx_text_width(style: TextStyle, text: &str) -> f32` (crate-internal)
  - `PillButton::LEADING_ICON_SIZE_PX: f32 = 18.0`
  - `PillButton::preferred_width(&self) -> f32`
  - `ShellKind` enum `{ PowerShell5, PowerShell7, Wsl }` + `ShellKind::ALL` + `label()`
  - `ProjectHeaderHit` enum `{ Rename, Delete, NewTerminal(ShellKind) }`
  - `ProjectHeader { rect, project_name, is_default, rename_state, delete_state, shell_states: [InteractionState; 3] }`
  - `ProjectHeader::HEIGHT_PX: f32 = 50.0`
  - `ProjectHeader::new(rect, project_name) -> Self`
  - Builders `with_default_flag`, `with_rename_state`, `with_delete_state`, `with_shell_state`
  - `ProjectHeader::name_rect(&self) -> Rect`
  - `ProjectHeader::rename_button(&self) -> Option<IconButton>`
  - `ProjectHeader::delete_button(&self) -> Option<IconButton>`
  - `ProjectHeader::shell_button(&self, index: usize) -> Option<PillButton>`
  - `ProjectHeader::hit_test(&self, point) -> Option<ProjectHeaderHit>`
  - `ProjectHeader::draw(&self, ctx, fonts, palette, dpi_scale) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: `widgets/mod.rs` に `approx_text_width` を足し、その test を書く**

Edit `crates/noriba-gallery/src/widgets/mod.rs` — add after the `pub use` block:

```rust
use crate::tokens::{FontFamily, TextStyle};

/// Rough text advance estimate, in px.
///
/// DirectWrite is the only source of truth for real metrics, but widgets
/// need a width *before* they can position siblings, and building an
/// `IDWriteTextLayout` every frame just to centre a 3-character label is
/// not worth it. Ratios are average-advance / em for the two bundled
/// families; Material Symbols glyphs are square so their ratio is 1.0.
pub(crate) fn approx_text_width(style: TextStyle, text: &str) -> f32 {
    let ratio = match style.family() {
        // Monospace: this is the exact advance, not an estimate.
        FontFamily::JetBrainsMono => 0.60,
        FontFamily::PlusJakartaSans => 0.52,
        FontFamily::MaterialSymbols => 1.0,
    };
    style.size_px() * ratio * text.chars().count() as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_scales_linearly_with_character_count() {
        let one = approx_text_width(TextStyle::LabelMd, "a");
        let four = approx_text_width(TextStyle::LabelMd, "aaaa");
        assert!((four - one * 4.0).abs() < f32::EPSILON);
    }

    #[test]
    fn mono_advance_is_wider_than_sans_at_comparable_sizes() {
        // LabelLg is 13px mono, BodyMd is 14px sans — the mono glyph is
        // still the wider of the two.
        assert!(
            approx_text_width(TextStyle::LabelLg, "MMM")
                > approx_text_width(TextStyle::BodyMd, "MMM")
        );
    }

    #[test]
    fn empty_text_has_zero_width() {
        assert_eq!(approx_text_width(TextStyle::BodyMd, ""), 0.0);
    }
}
```

- [ ] **Step 2: `pill_button.rs` をヘルパに載せ替える**

In `crates/noriba-gallery/src/widgets/pill_button.rs`, add the const and
`preferred_width` to the pure-data `impl PillButton` block (right after
`icon_label_gap`):

```rust
    /// Leading-icon glyph size. A const (rather than a local in `draw`)
    /// so `preferred_width` and `draw` can never disagree.
    pub const LEADING_ICON_SIZE_PX: f32 = 18.0;

    /// Width that fits the pill's content without clipping: padding on
    /// both sides, the optional icon and its gap, and the label.
    pub fn preferred_width(&self) -> f32 {
        let icon = if self.leading_icon.is_some() {
            Self::LEADING_ICON_SIZE_PX + self.icon_label_gap()
        } else {
            0.0
        };
        self.horizontal_pad() * 2.0
            + icon
            + crate::widgets::approx_text_width(self.text_style, &self.label)
    }
```

Then in the `win_impl` `draw`, replace these three lines:

```rust
            let icon_size = 18.0_f32;
            let approx_char_advance = self.text_style.size_px() * 0.55;
            let label_w = approx_char_advance * self.label.chars().count() as f32;
```

with:

```rust
            let icon_size = Self::LEADING_ICON_SIZE_PX;
            let label_w = crate::widgets::approx_text_width(self.text_style, &self.label);
```

Then clamp the two derived widths just below. Task 1's review flagged that a
pill narrower than `horizontal_pad() * 2` yields a negative `group_w` and a
negative-width `text_rect`. Replace:

```rust
            let group_w = (icon_w + label_w).min(self.rect.width - pad * 2.0);
```

with:

```rust
            // `.max(0.0)`: a pill narrower than its own padding would
            // otherwise produce a negative content width, which centres the
            // group outside the pill and hands DirectWrite an inverted rect.
            let group_w = (icon_w + label_w).min(self.rect.width - pad * 2.0).max(0.0);
```

and, in the same function, replace the `text_rect` width expression:

```rust
                self.rect.right() - x - pad,
```

with:

```rust
                (self.rect.right() - x - pad).max(0.0),
```

Add one pure-data test alongside the others in `pill_button.rs`'s `mod tests`
to pin the clamp (it exercises `preferred_width`, the only clamped value
reachable without a D2D context):

```rust
    #[test]
    fn preferred_width_of_an_empty_label_is_just_the_padding() {
        let b = PillButton::new(Rect::new(0.0, 0.0, 0.0, 32.0), "");
        assert_eq!(b.preferred_width(), b.horizontal_pad() * 2.0);
    }
```

And add a pure-data test to `pill_button.rs`'s `mod tests`:

```rust
    #[test]
    fn preferred_width_accounts_for_the_leading_icon() {
        let plain = PillButton::new(Rect::new(0.0, 0.0, 0.0, 32.0), "PS5");
        let with_icon = plain.clone().with_leading_icon(IconName::Add);
        // Tolerance, not equality: the two widths accumulate their terms
        // in a different order, so f32 rounding can leave a 1-ULP gap.
        let delta = with_icon.preferred_width() - plain.preferred_width();
        assert!(
            (delta - (PillButton::LEADING_ICON_SIZE_PX + plain.icon_label_gap())).abs() < 0.01,
            "delta was {delta}"
        );
    }
```

- [ ] **Step 3: Step 1-2 の test を実行**

Run: `cargo test -p noriba-gallery widgets::`
Expected: PASS (3 new `approx_text_width` tests + the 4 PillButton tests).

- [ ] **Step 4: `project_header.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/project_header.rs`:

```rust
//! The project header bar above the preview carousel (spec §3.2 #8):
//! project name, rename / delete actions, and one "new terminal" pill
//! per shell.
//!
//! Spec §3.2 describes the shell buttons as `IconButton×3` but labels
//! them `[+ PS5] [+ PS7] [+ WSL]`; icon-only buttons cannot carry those
//! labels, so they are PillButtons with a leading `+`.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::{Radius, TextStyle};
use crate::widgets::{
    IconButton, IconButtonSize, IconButtonVariant, PillButton, PillButtonVariant,
    approx_text_width,
};

/// The shells a terminal can be created with (spec §1.3). Gallery-local:
/// P3 maps these onto `noriba-gui`'s own `ShellChoice`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellKind {
    PowerShell5,
    PowerShell7,
    Wsl,
}

impl ShellKind {
    /// Left-to-right order in the header.
    pub const ALL: [ShellKind; 3] = [Self::PowerShell5, Self::PowerShell7, Self::Wsl];

    pub fn label(self) -> &'static str {
        match self {
            Self::PowerShell5 => "PS5",
            Self::PowerShell7 => "PS7",
            Self::Wsl => "WSL",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectHeaderHit {
    Rename,
    Delete,
    NewTerminal(ShellKind),
}

#[derive(Debug, Clone)]
pub struct ProjectHeader {
    pub rect: Rect,
    pub project_name: String,
    /// The Default project cannot be renamed or deleted (spec §1.2), so
    /// both actions are omitted entirely rather than shown disabled.
    pub is_default: bool,
    pub rename_state: InteractionState,
    pub delete_state: InteractionState,
    /// Indexed the same way as `ShellKind::ALL`.
    pub shell_states: [InteractionState; 3],
}

impl ProjectHeader {
    pub const HEIGHT_PX: f32 = 50.0;
    pub const PAD_X: f32 = 16.0;
    pub const GAP_PX: f32 = 8.0;
    pub const SHELL_BUTTON_HEIGHT_PX: f32 = 32.0;
    pub const NAME_STYLE: TextStyle = TextStyle::HeadlineSm;
    pub const SHELL_LABEL_STYLE: TextStyle = TextStyle::LabelMd;

    pub fn new(rect: Rect, project_name: impl Into<String>) -> Self {
        Self {
            rect,
            project_name: project_name.into(),
            is_default: false,
            rename_state: InteractionState::Idle,
            delete_state: InteractionState::Idle,
            shell_states: [InteractionState::Idle; 3],
        }
    }

    pub fn with_default_flag(mut self, is_default: bool) -> Self {
        self.is_default = is_default;
        self
    }

    pub fn with_rename_state(mut self, state: InteractionState) -> Self {
        self.rename_state = state;
        self
    }

    pub fn with_delete_state(mut self, state: InteractionState) -> Self {
        self.delete_state = state;
        self
    }

    /// `index` follows `ShellKind::ALL`; out-of-range indices are ignored.
    pub fn with_shell_state(mut self, index: usize, state: InteractionState) -> Self {
        if let Some(slot) = self.shell_states.get_mut(index) {
            *slot = state;
        }
        self
    }

    pub fn name_rect(&self) -> Rect {
        let lh = Self::NAME_STYLE.line_height_px();
        Rect::new(
            self.rect.x + Self::PAD_X,
            self.rect.y + (self.rect.height - lh) / 2.0,
            approx_text_width(Self::NAME_STYLE, &self.project_name),
            lh,
        )
    }

    fn action_rect(&self, slot: usize) -> Rect {
        let dim = IconButtonSize::Sm.dim_px();
        let x = self.name_rect().right() + Self::GAP_PX + slot as f32 * (dim + Self::GAP_PX);
        Rect::new(
            x,
            self.rect.y + (self.rect.height - dim) / 2.0,
            dim,
            dim,
        )
    }

    pub fn rename_button(&self) -> Option<IconButton> {
        if self.is_default {
            return None;
        }
        Some(
            IconButton::new(self.action_rect(0), IconName::Edit)
                .with_size(IconButtonSize::Sm)
                .with_variant(IconButtonVariant::Ghost)
                .with_state(self.rename_state),
        )
    }

    pub fn delete_button(&self) -> Option<IconButton> {
        if self.is_default {
            return None;
        }
        Some(
            IconButton::new(self.action_rect(1), IconName::Delete)
                .with_size(IconButtonSize::Sm)
                .with_variant(IconButtonVariant::Ghost)
                .with_state(self.delete_state),
        )
    }

    /// A zero-width probe used only to ask `preferred_width`.
    fn shell_probe(kind: ShellKind, state: InteractionState) -> PillButton {
        PillButton::new(Rect::new(0.0, 0.0, 0.0, Self::SHELL_BUTTON_HEIGHT_PX), kind.label())
            .with_leading_icon(IconName::Add)
            .with_variant(PillButtonVariant::Secondary)
            .with_text_style(Self::SHELL_LABEL_STYLE)
            .with_state(state)
    }

    /// Width of every shell pill plus the gaps between them.
    fn shell_group_width(&self) -> f32 {
        let widths: f32 = ShellKind::ALL
            .iter()
            .map(|k| Self::shell_probe(*k, InteractionState::Idle).preferred_width())
            .sum();
        widths + Self::GAP_PX * (ShellKind::ALL.len() - 1) as f32
    }

    /// `index` follows `ShellKind::ALL`, laid out left-to-right and
    /// ending flush against the header's right inset.
    pub fn shell_button(&self, index: usize) -> Option<PillButton> {
        let kind = *ShellKind::ALL.get(index)?;
        let state = self.shell_states[index];
        let mut x = self.rect.right() - Self::PAD_X - self.shell_group_width();
        for previous in &ShellKind::ALL[..index] {
            x += Self::shell_probe(*previous, InteractionState::Idle).preferred_width()
                + Self::GAP_PX;
        }
        let mut button = Self::shell_probe(kind, state);
        button.rect = Rect::new(
            x,
            self.rect.y + (self.rect.height - Self::SHELL_BUTTON_HEIGHT_PX) / 2.0,
            button.preferred_width(),
            Self::SHELL_BUTTON_HEIGHT_PX,
        );
        Some(button)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<ProjectHeaderHit> {
        for (index, kind) in ShellKind::ALL.iter().enumerate() {
            if let Some(b) = self.shell_button(index)
                && hit_test_rounded_rect(&b.rect, Radius::Full.px(b.rect.height), point)
            {
                return Some(ProjectHeaderHit::NewTerminal(*kind));
            }
        }
        if let Some(b) = self.rename_button()
            && hit_test_rounded_rect(&b.rect, Radius::Full.px(b.rect.height), point)
        {
            return Some(ProjectHeaderHit::Rename);
        }
        if let Some(b) = self.delete_button()
            && hit_test_rounded_rect(&b.rect, Radius::Full.px(b.rect.height), point)
        {
            return Some(ProjectHeaderHit::Delete);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header() -> ProjectHeader {
        ProjectHeader::new(
            Rect::new(0.0, 0.0, 900.0, ProjectHeader::HEIGHT_PX),
            "NextGen E-Commerce",
        )
    }

    #[test]
    fn shell_buttons_run_left_to_right_and_end_at_the_right_inset() {
        let h = header();
        let ps5 = h.shell_button(0).unwrap();
        let ps7 = h.shell_button(1).unwrap();
        let wsl = h.shell_button(2).unwrap();
        assert!(ps5.rect.x < ps7.rect.x && ps7.rect.x < wsl.rect.x);
        // Tolerances, not equalities: `shell_group_width` sums the widths
        // and `shell_button` adds them back one at a time, so the two
        // paths can differ by an f32 ULP even though the layout is exact.
        assert!((ps7.rect.x - ps5.rect.right() - ProjectHeader::GAP_PX).abs() < 0.01);
        assert!((wsl.rect.right() - (900.0 - ProjectHeader::PAD_X)).abs() < 0.01);
        assert_eq!(ps5.label, "PS5");
        assert_eq!(wsl.label, "WSL");
    }

    #[test]
    fn shell_button_index_out_of_range_is_none() {
        assert!(header().shell_button(3).is_none());
    }

    #[test]
    fn non_default_project_shows_rename_then_delete_after_the_name() {
        let h = header();
        let name = h.name_rect();
        let rename = h.rename_button().unwrap().rect;
        let delete = h.delete_button().unwrap().rect;
        assert!(rename.x >= name.right());
        assert!(delete.x > rename.x);
        assert!((delete.x - rename.right() - ProjectHeader::GAP_PX).abs() < 0.01);
    }

    #[test]
    fn default_project_hides_rename_and_delete() {
        let h = header().with_default_flag(true);
        assert!(h.rename_button().is_none());
        assert!(h.delete_button().is_none());
    }

    #[test]
    fn hit_test_maps_each_shell_button_to_its_kind() {
        let h = header();
        for (index, kind) in ShellKind::ALL.iter().enumerate() {
            let b = h.shell_button(index).unwrap().rect;
            let p = (b.x + b.width / 2.0, b.y + b.height / 2.0);
            assert_eq!(h.hit_test(p), Some(ProjectHeaderHit::NewTerminal(*kind)));
        }
    }

    #[test]
    fn hit_test_finds_rename_and_delete() {
        let h = header();
        let r = h.rename_button().unwrap().rect;
        let d = h.delete_button().unwrap().rect;
        assert_eq!(
            h.hit_test((r.x + r.width / 2.0, r.y + r.height / 2.0)),
            Some(ProjectHeaderHit::Rename)
        );
        assert_eq!(
            h.hit_test((d.x + d.width / 2.0, d.y + d.height / 2.0)),
            Some(ProjectHeaderHit::Delete)
        );
    }

    #[test]
    fn hit_test_over_the_name_returns_none() {
        let h = header();
        let n = h.name_rect();
        assert_eq!(h.hit_test((n.x + 4.0, n.y + n.height / 2.0)), None);
    }

    #[test]
    fn with_shell_state_targets_the_right_button() {
        let h = header().with_shell_state(2, InteractionState::Hover);
        assert_eq!(h.shell_button(0).unwrap().state, InteractionState::Idle);
        assert_eq!(h.shell_button(2).unwrap().state, InteractionState::Hover);
    }
}
```

- [ ] **Step 5: pure-data test を実行**

Run: `cargo test -p noriba-gallery project_header`
Expected: 8 tests PASS.

- [ ] **Step 6: `ProjectHeader::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/project_header.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, Text};
    use crate::tokens::Palette;
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    impl ProjectHeader {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // The header sits directly on the canvas — no surface of its
            // own (the mockup wraps it in the same card as the carousel,
            // which is a P3 layout concern).
            Text::new(
                self.name_rect(),
                self.project_name.clone(),
                Self::NAME_STYLE,
                palette.on_surface,
            )
            .draw(ctx, fonts, dpi_scale)?;

            if let Some(b) = self.rename_button() {
                b.draw(ctx, fonts, palette, dpi_scale)?;
            }
            if let Some(b) = self.delete_button() {
                // Destructive action reads red (spec §6.1 `error`).
                b.with_tint(palette.error)
                    .draw(ctx, fonts, palette, dpi_scale)?;
            }
            for index in 0..ShellKind::ALL.len() {
                if let Some(b) = self.shell_button(index) {
                    b.draw(ctx, fonts, palette, dpi_scale)?;
                }
            }
            Ok(())
        }
    }
}
```

- [ ] **Step 7: `widgets/mod.rs` に登録**

Edit `crates/noriba-gallery/src/widgets/mod.rs` — module list and re-exports:

```rust
pub mod badge;
pub mod icon_button;
pub mod pill_button;
pub mod project_header;
pub mod project_node;
pub mod sidebar;
pub mod sidebar_header;
pub mod terminal_list_item;

pub use badge::Badge;
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use pill_button::{PillButton, PillButtonVariant};
pub use project_header::{ProjectHeader, ProjectHeaderHit, ShellKind};
pub use project_node::{ProjectNode, ProjectNodeHit};
pub use sidebar::{Sidebar, SidebarHit};
pub use sidebar_header::{SidebarHeader, SidebarHeaderHit};
pub use terminal_list_item::TerminalListItem;
```

- [ ] **Step 8: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 9: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/project_header.rs `
        crates/noriba-gallery/src/widgets/pill_button.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add ProjectHeader widget and shared approx_text_width helper"
```

---

## Task 9: `ScaledTerminalRenderer` + `FakeGridSample`

### 目的

ターミナル grid を任意倍率で縮小描画する widget (spec §3.2 #9)。
`PreviewCard` (Task 10) と `MainTerminalContainer` (Task 12) の両方がこれを使う
(前者は 0.45x、後者は 1.0x)。gallery で見せるサンプル grid (`FakeGridSample`) も
ここで作る。

**重要な設計判断 (spec §3.2 #9 の文言をそのまま実装できない理由):**
spec は「既存 `Renderer::draw_grid` を `SetTransform(scale)` で縮小描画」と書くが、
実際の `noriba_render::Renderer` は自前の `GraphicsDevice` + `RenderSurface` を
所有し、`Renderer::draw()` の中で `begin_draw` / `EndDraw` / `present` まで
完結している (`crates/noriba-render/src/renderer.rs:359`)。したがって gallery の
1 フレームの内側にネストして呼ぶことは**できない**。
P2 は同じ `SetTransform(scale)` の機構を使いつつ、セル描画ループを
共有 `ID2D1DeviceContext` 上に自前で実装する。`noriba-render::Renderer` を
「借りた context に描く」形へリファクタするかどうかは P3 の判断
(spec §4.2 の「1 フレーム 1 Present」パイプラインはいずれにせよそれを要求する)。

**API 検証済みメモ (`windows` = 0.62.2 で実コンパイル確認):**
- `SetTransform` は `Deref` 経由で `()` を返す (`Result` ではない)。
- `Matrix3x2` は `windows` ではなく **`windows-numerics` crate** にある
  (`windows::Foundation::Numerics` は 0.62 には存在しない)。
  `Matrix3x2::identity()` / `::scale(sx, sy)` / `::translation(x, y)` と
  `Mul` 演算子が使える。フィールドは `M11..M32` (大文字)。
- `ctx.FillRectangle(&D2D_RECT_F, &brush)` は `Deref` 経由で使える。

**新規トークン:** `Palette` に `terminal_fg` (`#D1D5DB` — mockup のターミナル本文
グレー) を追加する。spec §6.1 に該当トークンが無く、ハードコード禁止の
グローバル制約に抵触するため。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/scaled_terminal_renderer.rs`
- Modify: `crates/noriba-gallery/Cargo.toml` — `noriba-terminal` path dep + `windows-numerics`
- Modify: `crates/noriba-gallery/src/tokens/palette.rs` — `terminal_fg` トークン追加
- Modify: `crates/noriba-gallery/src/widgets/mod.rs`

**Interfaces:**
- Consumes:
  - `noriba_terminal::{Cell, Color, Row}`
  - `crate::primitives::{Rect, Text, DrawError}`
  - `crate::tokens::{Palette, Rgb, TextStyle}`
  - `crate::fonts::FontLoader`
- Produces:
  - `Palette::terminal_fg: Rgb`
  - `FakeGridSample { rows: Vec<Row>, cols: u16 }`
    - `FakeGridSample::from_lines(cols: u16, lines: &[(&str, Color)]) -> Self`
    - `FakeGridSample::dev_server() -> Self` — canned dev-server output
    - `FakeGridSample::line_count(&self) -> usize`
    - `FakeGridSample::rows(&self) -> &[Row]`
  - `ScaledTerminalRenderer { rect, scale, cell_w_px, cell_h_px }`
    - consts `CELL_W_PX = 7.8`, `CELL_H_PX = 22.0` (JetBrains Mono CodeBody 13px)
    - `ScaledTerminalRenderer::new(rect, scale) -> Self`
    - `visible_cols(&self) -> u16`, `visible_rows(&self) -> u16`
    - `draw(&self, ctx, fonts, palette, sample: &FakeGridSample, dpi_scale) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: Cargo.toml に依存を足す**

Edit `crates/noriba-gallery/Cargo.toml`:

```toml
[dependencies]
noriba-render = { path = "../noriba-render" }
noriba-terminal = { path = "../noriba-terminal" }
thiserror = { workspace = true }
tracing = { workspace = true }
tracing-subscriber = "0.3"
anyhow = "1"
```

and append one line to the Windows dependency block (no new `windows`
features are needed — verified by compiling against the unmodified list):

```toml
[target.'cfg(target_os = "windows")'.dependencies]
windows = { workspace = true, features = [
    "Win32_Foundation",
    "Win32_UI_HiDpi",
    "Win32_UI_WindowsAndMessaging",
    "Win32_System_LibraryLoader",
    "Win32_Graphics_Direct2D",
    "Win32_Graphics_Direct2D_Common",
    "Win32_Graphics_DirectWrite",
    "Win32_Graphics_Dxgi_Common",
    "Win32_Graphics_Gdi",
] }
# Matrix3x2 lives in the separate `windows-numerics` crate as of
# windows 0.62 — `windows::Foundation::Numerics` no longer exists.
windows-numerics = "0.3"
```

`noriba-terminal` is a path dep inside the workspace (spec §2 already
declares `noriba-gallery` depends on `noriba-render` + `noriba-terminal`),
so this does not violate the "no new workspace dependencies" constraint.
`noriba-terminal` stays `windows`-free — the dependency arrow only points
downward.

- [ ] **Step 2: `Palette` に `terminal_fg` を足す**

Edit `crates/noriba-gallery/src/tokens/palette.rs` — add the field to the
`Terminal core (dark)` group of the struct:

```rust
    // Terminal core (dark)
    pub terminal_bg: Rgb,
    pub terminal_header: Rgb,
    pub terminal_border: Rgb,
    /// Default terminal body text. Not in spec §6.1 — added in P2 because
    /// the mockup's terminal output is `gray-300` and the crate forbids
    /// hardcoded hex outside this file.
    pub terminal_fg: Rgb,
```

and the value to `mint_and_sky_studio_light()`:

```rust
            terminal_bg: Rgb::new(0x0B, 0x0F, 0x17),
            terminal_header: Rgb::new(0x11, 0x18, 0x27),
            terminal_border: Rgb::new(0x1E, 0x29, 0x3B),
            terminal_fg: Rgb::new(0xD1, 0xD5, 0xDB),
```

plus a test in `palette.rs`'s `mod tests`:

```rust
    #[test]
    fn terminal_fg_is_the_mockups_gray_300() {
        let p = Palette::mint_and_sky_studio_light();
        assert_eq!(p.terminal_fg, Rgb::new(0xD1, 0xD5, 0xDB));
    }
```

- [ ] **Step 3: Step 2 の test を実行**

Run: `cargo test -p noriba-gallery palette`
Expected: 6 tests PASS (5 existing + 1 new).

- [ ] **Step 4: `scaled_terminal_renderer.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/scaled_terminal_renderer.rs`:

```rust
//! Scaled terminal grid renderer (spec §3.2 #9) plus the canned grid the
//! gallery feeds it.
//!
//! spec §3.2 says to reuse `noriba_render::Renderer::draw_grid` under a
//! scale transform, but that type owns its own device and swapchain and
//! presents inside `draw()`, so it cannot nest inside the gallery's
//! frame. P2 keeps the mechanic (a `SetTransform` scale) and issues the
//! cell loop itself against the shared device context.

use crate::primitives::Rect;
use noriba_terminal::{Cell, Color, Row};

/// A fixed, hand-written grid used as preview/main-terminal content in
/// the gallery. Real grids arrive from `noriba_terminal::Terminal` in P3.
#[derive(Debug, Clone)]
pub struct FakeGridSample {
    rows: Vec<Row>,
    cols: u16,
}

impl FakeGridSample {
    /// Build a grid from `(text, fg)` lines. Text longer than `cols` is
    /// truncated; shorter lines keep their trailing blanks.
    pub fn from_lines(cols: u16, lines: &[(&str, Color)]) -> Self {
        let rows = lines
            .iter()
            .map(|(text, fg)| {
                let mut row = Row::blank(cols);
                for (index, ch) in text.chars().take(cols as usize).enumerate() {
                    row.cells[index] = Cell {
                        ch,
                        fg: *fg,
                        ..Cell::default()
                    };
                }
                row
            })
            .collect();
        Self { rows, cols }
    }

    /// The dev-server transcript from the mockup's active preview card.
    pub fn dev_server() -> Self {
        Self::from_lines(
            72,
            &[
                ("- ready started server on 0.0.0.0:3000", Color::Rgb(0x2D, 0xD4, 0xBF)),
                ("- info loaded env from .env.local", Color::Default),
                ("- event compiled client in 412ms", Color::Default),
                ("GET /api/v1/cart 200 (18ms)", Color::Rgb(0x7D, 0xD3, 0xFC)),
                ("GET /api/user/session 200 (19ms)", Color::Rgb(0x7D, 0xD3, 0xFC)),
                ("- event compiled /checkout in 218 ms", Color::Default),
                ("[webpack] fast refresh enabled", Color::Indexed(8)),
                ("$ git diff --stat", Color::Rgb(0xFF, 0xFF, 0xFF)),
            ],
        )
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn cols(&self) -> u16 {
        self.cols
    }

    pub fn line_count(&self) -> usize {
        self.rows.len()
    }
}

/// Draws a `FakeGridSample` into `rect`, scaled by `scale`.
#[derive(Debug, Clone, Copy)]
pub struct ScaledTerminalRenderer {
    pub rect: Rect,
    /// 1.0 = full size (MainTerminalContainer), ~0.45 = preview card.
    pub scale: f32,
    pub cell_w_px: f32,
    pub cell_h_px: f32,
}

impl ScaledTerminalRenderer {
    /// JetBrains Mono at `TextStyle::CodeBody` (13px): advance is
    /// 13 * 0.60, line box is the token's 22px line-height.
    pub const CELL_W_PX: f32 = 7.8;
    pub const CELL_H_PX: f32 = 22.0;
    /// Inset between the rect edge and the first cell.
    pub const PAD_PX: f32 = 8.0;

    pub fn new(rect: Rect, scale: f32) -> Self {
        Self {
            rect,
            scale: scale.max(0.01),
            cell_w_px: Self::CELL_W_PX,
            cell_h_px: Self::CELL_H_PX,
        }
    }

    /// How many columns fit in `rect` at the current scale.
    pub fn visible_cols(&self) -> u16 {
        let usable = (self.rect.width - Self::PAD_PX * 2.0).max(0.0);
        (usable / (self.cell_w_px * self.scale)).floor().max(0.0) as u16
    }

    /// How many rows fit in `rect` at the current scale.
    pub fn visible_rows(&self) -> u16 {
        let usable = (self.rect.height - Self::PAD_PX * 2.0).max(0.0);
        (usable / (self.cell_h_px * self.scale)).floor().max(0.0) as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_lines_truncates_to_the_column_count() {
        let s = FakeGridSample::from_lines(4, &[("abcdefg", Color::Default)]);
        assert_eq!(s.cols(), 4);
        assert_eq!(s.rows()[0].len(), 4);
        let text: String = s.rows()[0].cells.iter().map(|c| c.ch).collect();
        assert_eq!(text, "abcd");
    }

    #[test]
    fn from_lines_pads_short_lines_with_blanks() {
        let s = FakeGridSample::from_lines(6, &[("ab", Color::Default)]);
        let text: String = s.rows()[0].cells.iter().map(|c| c.ch).collect();
        assert_eq!(text, "ab    ");
    }

    #[test]
    fn from_lines_keeps_the_per_line_foreground() {
        let teal = Color::Rgb(0x2D, 0xD4, 0xBF);
        let s = FakeGridSample::from_lines(4, &[("ok", teal)]);
        assert_eq!(s.rows()[0].cells[0].fg, teal);
        // Untouched trailing cells keep the terminal default.
        assert_eq!(s.rows()[0].cells[3].fg, Color::Default);
    }

    #[test]
    fn dev_server_sample_has_eight_lines() {
        assert_eq!(FakeGridSample::dev_server().line_count(), 8);
    }

    #[test]
    fn halving_the_scale_roughly_doubles_the_visible_grid() {
        let full = ScaledTerminalRenderer::new(Rect::new(0.0, 0.0, 800.0, 440.0), 1.0);
        let half = ScaledTerminalRenderer::new(Rect::new(0.0, 0.0, 800.0, 440.0), 0.5);
        assert!(half.visible_cols() >= full.visible_cols() * 2);
        assert!(half.visible_rows() >= full.visible_rows() * 2);
    }

    #[test]
    fn a_rect_smaller_than_its_padding_shows_nothing() {
        let tiny = ScaledTerminalRenderer::new(Rect::new(0.0, 0.0, 4.0, 4.0), 1.0);
        assert_eq!(tiny.visible_cols(), 0);
        assert_eq!(tiny.visible_rows(), 0);
    }

    #[test]
    fn scale_is_clamped_away_from_zero() {
        assert!(ScaledTerminalRenderer::new(Rect::new(0.0, 0.0, 10.0, 10.0), 0.0).scale > 0.0);
    }
}
```

> **Note on `halving_the_scale_roughly_doubles_the_visible_grid`:** the
> assertion is `>=`, not `==`, on purpose. `(800-16)/7.8 = 100.51 → 100` at
> 1.0x and `784/3.9 = 201.02 → 201` at 0.5x, so the exact relation is
> `2n + 1` here — but that off-by-one is an artifact of where the floor
> lands, not a property worth pinning. The claim under test is "a smaller
> scale shows strictly more grid". **If this test fails, do NOT adjust
> `CELL_W_PX` / `CELL_H_PX` to make it pass** — those are typography
> constants derived from `TextStyle::CodeBody`; investigate `visible_cols`
> instead.

- [ ] **Step 5: pure-data test を実行**

Run: `cargo test -p noriba-gallery scaled_terminal_renderer`
Expected: 7 tests PASS.

- [ ] **Step 6: `ScaledTerminalRenderer::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/scaled_terminal_renderer.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, Text};
    use crate::tokens::{Palette, Rgb, TextStyle};
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };
    use windows_numerics::Matrix3x2;

    /// Map a terminal cell colour onto the palette. The gallery sample
    /// only uses `Rgb`, `Default`, and a couple of `Indexed` values; the
    /// 256-colour cube is a P3 concern (`noriba-render` already owns a
    /// full palette for the real renderer).
    fn resolve_fg(color: Color, palette: &Palette) -> Rgb {
        match color {
            Color::Rgb(r, g, b) => Rgb::new(r, g, b),
            Color::Indexed(index) => match index {
                1 | 9 => palette.syntax_rose,
                2 | 10 => palette.syntax_mint,
                3 | 11 => palette.syntax_amber,
                4 | 12 => palette.syntax_sky,
                6 | 14 => palette.syntax_cyan,
                _ => palette.terminal_fg,
            },
            Color::Default => palette.terminal_fg,
        }
    }

    fn to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
        let [r, g, b, a] = rgb.to_rgba_f32(alpha);
        D2D1_COLOR_F { r, g, b, a }
    }

    impl ScaledTerminalRenderer {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            sample: &FakeGridSample,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            let clip = D2D_RECT_F {
                left: self.rect.x,
                top: self.rect.y,
                right: self.rect.right(),
                bottom: self.rect.bottom(),
            };
            // PushAxisAlignedClip / PopAxisAlignedClip / SetTransform /
            // FillRectangle all return `()` via Deref — no `?` on any of
            // them.
            // Mint the brush BEFORE pushing the clip. A `?` between push
            // and pop would return with the clip still stacked on the
            // shared context and corrupt every later draw in the frame.
            let bg = unsafe {
                ctx.CreateSolidColorBrush(&to_d2d_color(palette.terminal_bg, 1.0), None)
                    .map_err(|e| DrawError::D2d(format!("terminal bg brush: {e}")))?
            };
            unsafe {
                ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                ctx.FillRectangle(&clip, &bg);
            }

            // Local (unscaled) grid coordinates map to the screen via
            // scale-then-translate: world = origin + scale * local.
            let origin_x = self.rect.x + Self::PAD_PX;
            let origin_y = self.rect.y + Self::PAD_PX;
            let transform =
                Matrix3x2::scale(self.scale, self.scale) * Matrix3x2::translation(origin_x, origin_y);
            unsafe { ctx.SetTransform(&transform) };

            let result = self.draw_cells(ctx, fonts, palette, sample, dpi_scale);

            unsafe {
                ctx.SetTransform(&Matrix3x2::identity());
                ctx.PopAxisAlignedClip();
            }
            result
        }

        /// Emits one `Text` per run of consecutive cells sharing a
        /// foreground colour — far fewer DrawText calls than per-cell,
        /// and the monospace advance keeps the runs aligned.
        fn draw_cells(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            sample: &FakeGridSample,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            let max_rows = (self.visible_rows() as usize).min(sample.line_count());
            let max_cols = (self.visible_cols() as usize).min(sample.cols() as usize);

            // `Cell::attrs` (bold / italic / underline / reverse) is
            // ignored here — SGR-faithful rendering is what the real
            // `noriba-render::Renderer` is for; the gallery only needs
            // legible colour runs.
            for (row_index, row) in sample.rows().iter().take(max_rows).enumerate() {
                let y = row_index as f32 * self.cell_h_px;
                let mut col = 0usize;
                while col < max_cols {
                    let fg = row.cells[col].fg;
                    let start = col;
                    let mut run = String::new();
                    while col < max_cols && row.cells[col].fg == fg {
                        run.push(row.cells[col].ch);
                        col += 1;
                    }
                    if run.trim().is_empty() {
                        continue;
                    }
                    let width = (col - start) as f32 * self.cell_w_px;
                    Text::new(
                        Rect::new(start as f32 * self.cell_w_px, y, width, self.cell_h_px),
                        run,
                        TextStyle::CodeBody,
                        resolve_fg(fg, palette),
                    )
                    .draw(ctx, fonts, dpi_scale)?;
                }
            }
            Ok(())
        }
    }
}
```

- [ ] **Step 7: `widgets/mod.rs` に登録**

Edit `crates/noriba-gallery/src/widgets/mod.rs` — add to the module list and
re-exports (alphabetical):

```rust
pub mod scaled_terminal_renderer;
...
pub use scaled_terminal_renderer::{FakeGridSample, ScaledTerminalRenderer};
```

- [ ] **Step 8: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 9: コミット**

```powershell
git add crates/noriba-gallery/Cargo.toml `
        crates/noriba-gallery/src/tokens/palette.rs `
        crates/noriba-gallery/src/widgets/scaled_terminal_renderer.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add ScaledTerminalRenderer and FakeGridSample"
```

---
## Task 10: `PreviewCard`

### 目的

カルーセルに並ぶターミナルのミニプレビュー (spec §3.2 #10) — 暗色カード +
ヘッダ帯 (セッション名 + `✕`) + `ScaledTerminalRenderer` (Task 9) による
0.45x の grid + Active 時の下端 gradient bar + Level 1 shadow。

**このタスクで確立する idiom — "帯を丸角カードの中に描く":**
角丸 20px のカードの上端に四角いヘッダ帯を敷くと、カードの丸角から
帯の四角い角がはみ出す。解決策は **帯の矩形でクリップしてから、カード全体と
同じ形の `RoundedRect` を帯色で塗る** こと。クリップが帯の高さだけを残し、
丸角はカード本体の形状から引き継がれる。Task 12 でも同じ idiom を使う。

**API 検証済みメモ (`windows` = 0.62.2 で実コンパイル確認):**
gradient bar は `ID2D1DeviceContext::CreateGradientStopCollection` の
**6 引数版** (継承元 `ID2D1RenderTarget` の 3 引数版ではない — 固有メソッドが
優先解決されるので `ctx.` 呼び出しでは常に 6 引数版が選ばれる) と
`CreateLinearGradientBrush` を使う。`startPoint` / `endPoint` は
`windows_numerics::Vector2`、フィールドは大文字の `X` / `Y`。
`.cast::<ID2D1RenderTarget>()` は不要。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/preview_card.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs`

**Interfaces:**
- Consumes:
  - `crate::primitives::{Rect, RoundedRect, StrokeSpec, Text, IconName, ElevationShadow, InteractionState, DrawError, hit_test_rounded_rect}`
  - `crate::widgets::{IconButton, IconButtonSize, IconButtonVariant, FakeGridSample, ScaledTerminalRenderer, approx_text_width}` (Tasks 2/8/9)
  - `crate::tokens::{Palette, Radius, TextStyle}`
  - `crate::fonts::FontLoader`
- Produces:
  - `PreviewCardHit` enum `{ Card, Close }`
  - `PreviewCard { rect, session_name, state }`
  - consts `HEIGHT_PX = 112.0`, `HEADER_HEIGHT_PX = 28.0`, `GRADIENT_BAR_HEIGHT_PX = 4.0`,
    `GRADIENT_BAR_INSET_X = 16.0`, `GRADIENT_BAR_BOTTOM_GAP = 6.0`, `PREVIEW_SCALE = 0.45`
  - `PreviewCard::new(rect, session_name) -> Self`, `with_state`
  - `header_rect()`, `body_rect()`, `gradient_bar_rect() -> Option<Rect>`
  - `close_button() -> IconButton`
  - `terminal_renderer() -> ScaledTerminalRenderer`
  - `hit_test(&self, point) -> Option<PreviewCardHit>`
  - `draw(&self, ctx, fonts, palette, sample: &FakeGridSample, shadow: &ElevationShadow, dpi_scale) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: `preview_card.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/preview_card.rs`:

```rust
//! A miniature terminal preview (spec §3.2 #10). Dark card, a 28px
//! header strip carrying the session name and a close button, a 0.45x
//! grid below it, and — while active — a teal→sky→mint accent bar
//! floating near the bottom edge.
//!
//! The accent bar is inset from the card's rounded corners rather than
//! spanning the full width: at `Radius::Default` (20px) a full-bleed bar
//! would be clipped into a wedge at each end.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::{Radius, TextStyle};
use crate::widgets::{IconButton, IconButtonSize, IconButtonVariant, ScaledTerminalRenderer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewCardHit {
    /// Anywhere on the card that isn't the close button — P3 maps this
    /// to "make this terminal active".
    Card,
    Close,
}

#[derive(Debug, Clone)]
pub struct PreviewCard {
    pub rect: Rect,
    pub session_name: String,
    pub state: InteractionState,
}

impl PreviewCard {
    /// Fixed card height (spec §4.3).
    pub const HEIGHT_PX: f32 = 112.0;
    pub const HEADER_HEIGHT_PX: f32 = 28.0;
    pub const HEADER_PAD_X: f32 = 10.0;
    pub const GRADIENT_BAR_HEIGHT_PX: f32 = 4.0;
    pub const GRADIENT_BAR_INSET_X: f32 = 16.0;
    pub const GRADIENT_BAR_BOTTOM_GAP: f32 = 6.0;
    /// Spec §3.2 #9 calls for 0.4–0.5x; 0.45 is the midpoint.
    pub const PREVIEW_SCALE: f32 = 0.45;
    pub const RADIUS: Radius = Radius::Default;
    pub const NAME_STYLE: TextStyle = TextStyle::LabelSm;

    pub fn new(rect: Rect, session_name: impl Into<String>) -> Self {
        Self {
            rect,
            session_name: session_name.into(),
            state: InteractionState::Idle,
        }
    }

    pub fn with_state(mut self, state: InteractionState) -> Self {
        self.state = state;
        self
    }

    pub fn header_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y,
            self.rect.width,
            Self::HEADER_HEIGHT_PX,
        )
    }

    pub fn body_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y + Self::HEADER_HEIGHT_PX,
            self.rect.width,
            (self.rect.height - Self::HEADER_HEIGHT_PX).max(0.0),
        )
    }

    /// `Some` only while the card is the active terminal (spec §3.2 #10
    /// — the gradient bar IS the active affordance).
    pub fn gradient_bar_rect(&self) -> Option<Rect> {
        if self.state != InteractionState::Active {
            return None;
        }
        Some(Rect::new(
            self.rect.x + Self::GRADIENT_BAR_INSET_X,
            self.rect.bottom() - Self::GRADIENT_BAR_BOTTOM_GAP - Self::GRADIENT_BAR_HEIGHT_PX,
            (self.rect.width - Self::GRADIENT_BAR_INSET_X * 2.0).max(0.0),
            Self::GRADIENT_BAR_HEIGHT_PX,
        ))
    }

    pub fn close_button(&self) -> IconButton {
        let header = self.header_rect();
        let dim = IconButtonSize::Sm.dim_px();
        IconButton::new(
            Rect::new(
                header.right() - Self::HEADER_PAD_X - dim,
                header.y + (header.height - dim) / 2.0,
                dim,
                dim,
            ),
            IconName::Close,
        )
        .with_size(IconButtonSize::Sm)
        .with_variant(IconButtonVariant::Ghost)
    }

    pub fn terminal_renderer(&self) -> ScaledTerminalRenderer {
        ScaledTerminalRenderer::new(self.body_rect(), Self::PREVIEW_SCALE)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<PreviewCardHit> {
        let close = self.close_button().rect;
        if hit_test_rounded_rect(&close, Radius::Full.px(close.height), point) {
            return Some(PreviewCardHit::Close);
        }
        if hit_test_rounded_rect(&self.rect, Self::RADIUS.px(self.rect.height), point) {
            return Some(PreviewCardHit::Card);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> PreviewCard {
        PreviewCard::new(
            Rect::new(0.0, 0.0, 180.0, PreviewCard::HEIGHT_PX),
            "Next.js :3000",
        )
    }

    #[test]
    fn header_and_body_tile_the_card_without_overlap() {
        let c = card();
        assert_eq!(c.header_rect().y, c.rect.y);
        assert_eq!(c.header_rect().bottom(), c.body_rect().y);
        assert_eq!(c.body_rect().bottom(), c.rect.bottom());
    }

    #[test]
    fn close_button_sits_at_the_right_of_the_header() {
        let c = card();
        let b = c.close_button().rect;
        assert_eq!(b.right(), 180.0 - PreviewCard::HEADER_PAD_X);
        assert!(b.y >= c.header_rect().y);
        assert!(b.bottom() <= c.header_rect().bottom());
    }

    #[test]
    fn gradient_bar_appears_only_while_active() {
        assert!(card().gradient_bar_rect().is_none());
        assert!(
            card()
                .with_state(InteractionState::Hover)
                .gradient_bar_rect()
                .is_none()
        );
        assert!(
            card()
                .with_state(InteractionState::Active)
                .gradient_bar_rect()
                .is_some()
        );
    }

    #[test]
    fn gradient_bar_is_inset_clear_of_the_rounded_corners() {
        let c = card().with_state(InteractionState::Active);
        let bar = c.gradient_bar_rect().unwrap();
        let radius = PreviewCard::RADIUS.px(c.rect.height);
        assert!(bar.x >= c.rect.x);
        assert!(bar.right() <= c.rect.right());
        assert!(PreviewCard::GRADIENT_BAR_INSET_X < radius);
        assert_eq!(
            bar.bottom(),
            c.rect.bottom() - PreviewCard::GRADIENT_BAR_BOTTOM_GAP
        );
    }

    #[test]
    fn terminal_renderer_fills_the_body_at_preview_scale() {
        let c = card();
        let r = c.terminal_renderer();
        assert_eq!(r.rect, c.body_rect());
        assert_eq!(r.scale, PreviewCard::PREVIEW_SCALE);
    }

    #[test]
    fn hit_test_prefers_close_then_card_then_misses() {
        let c = card();
        let b = c.close_button().rect;
        assert_eq!(
            c.hit_test((b.x + b.width / 2.0, b.y + b.height / 2.0)),
            Some(PreviewCardHit::Close)
        );
        assert_eq!(c.hit_test((60.0, 70.0)), Some(PreviewCardHit::Card));
        assert_eq!(c.hit_test((-5.0, 70.0)), None);
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery preview_card`
Expected: 6 tests PASS.

- [ ] **Step 3: `PreviewCard::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/preview_card.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, ElevationShadow, RoundedRect, StrokeSpec, Text};
    use crate::tokens::{Palette, Rgb};
    use crate::widgets::FakeGridSample;
    use windows::Win32::Graphics::Direct2D::Common::{
        D2D_RECT_F, D2D1_COLOR_F, D2D1_GRADIENT_STOP,
    };
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BUFFER_PRECISION_8BPC_UNORM,
        D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED, D2D1_COLOR_SPACE_SRGB,
        D2D1_EXTEND_MODE_CLAMP, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_ROUNDED_RECT,
        ID2D1DeviceContext,
    };
    use windows_numerics::Vector2;

    fn to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
        let [r, g, b, a] = rgb.to_rgba_f32(alpha);
        D2D1_COLOR_F { r, g, b, a }
    }

    /// Border treatment per state. Active gets the sky ring from the
    /// mockup; hover warms the border to teal; idle is the quiet
    /// terminal border.
    fn resolve_border(state: InteractionState, palette: &Palette) -> StrokeSpec {
        match state {
            InteractionState::Active => StrokeSpec {
                color: palette.secondary_sky,
                alpha: 1.0,
                width_px: 2.0,
            },
            InteractionState::Hover | InteractionState::Pressed => StrokeSpec {
                color: palette.primary_teal_soft,
                alpha: 0.8,
                width_px: 1.0,
            },
            _ => StrokeSpec {
                color: palette.terminal_border,
                alpha: 1.0,
                width_px: 1.0,
            },
        }
    }

    impl PreviewCard {
        /// Draws the header strip WITHOUT square corners: clip to the
        /// strip, then paint a rounded rect the size of the whole card.
        /// The clip trims everything below the strip while the card's
        /// own 20px corners survive at the top.
        fn draw_header_band(
            &self,
            ctx: &ID2D1DeviceContext,
            palette: &Palette,
        ) -> Result<(), DrawError> {
            let header = self.header_rect();
            let clip = D2D_RECT_F {
                left: header.x,
                top: header.y,
                right: header.right(),
                bottom: header.bottom(),
            };
            // PushAxisAlignedClip / PopAxisAlignedClip return `()`.
            unsafe { ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
            let result = RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some((palette.terminal_header, 1.0)),
                stroke: None,
            }
            .draw(ctx);
            unsafe { ctx.PopAxisAlignedClip() };
            result
        }

        fn draw_gradient_bar(
            &self,
            ctx: &ID2D1DeviceContext,
            palette: &Palette,
            bar: Rect,
        ) -> Result<(), DrawError> {
            let stops = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: to_d2d_color(palette.primary_teal, 1.0),
                },
                D2D1_GRADIENT_STOP {
                    position: 0.5,
                    color: to_d2d_color(palette.secondary_sky, 1.0),
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: to_d2d_color(palette.tertiary_mint, 1.0),
                },
            ];
            unsafe {
                // The 6-arg inherent overload on ID2D1DeviceContext — the
                // 3-arg ID2D1RenderTarget one is never selected here.
                let collection = ctx
                    .CreateGradientStopCollection(
                        &stops,
                        D2D1_COLOR_SPACE_SRGB,
                        D2D1_COLOR_SPACE_SRGB,
                        D2D1_BUFFER_PRECISION_8BPC_UNORM,
                        D2D1_EXTEND_MODE_CLAMP,
                        D2D1_COLOR_INTERPOLATION_MODE_PREMULTIPLIED,
                    )
                    .map_err(|e| {
                        DrawError::D2d(format!("CreateGradientStopCollection: {e}"))
                    })?;
                let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: bar.x,
                        Y: bar.y,
                    },
                    endPoint: Vector2 {
                        X: bar.right(),
                        Y: bar.y,
                    },
                };
                let brush = ctx
                    .CreateLinearGradientBrush(&props, None, &collection)
                    .map_err(|e| DrawError::D2d(format!("CreateLinearGradientBrush: {e}")))?;
                let radius = bar.height / 2.0;
                let rounded = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: bar.x,
                        top: bar.y,
                        right: bar.right(),
                        bottom: bar.bottom(),
                    },
                    radiusX: radius,
                    radiusY: radius,
                };
                ctx.FillRoundedRectangle(&rounded, &brush);
            }
            Ok(())
        }

        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            sample: &FakeGridSample,
            shadow: &ElevationShadow,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            // 1) Shadow, then the dark card body.
            shadow.draw(ctx, self.rect)?;
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some((palette.terminal_bg, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;

            // 2) Scaled grid (clips itself to the body rect).
            self.terminal_renderer()
                .draw(ctx, fonts, palette, sample, dpi_scale)?;

            // 3) Header band + its contents, over the grid.
            self.draw_header_band(ctx, palette)?;
            let header = self.header_rect();
            let name_color = if self.state == InteractionState::Active {
                palette.primary_teal_soft
            } else {
                palette.terminal_fg
            };
            let lh = Self::NAME_STYLE.line_height_px();
            let close = self.close_button();
            Text::new(
                Rect::new(
                    header.x + Self::HEADER_PAD_X,
                    header.y + (header.height - lh) / 2.0,
                    (close.rect.x - header.x - Self::HEADER_PAD_X * 2.0).max(0.0),
                    lh,
                ),
                self.session_name.clone(),
                Self::NAME_STYLE,
                name_color,
            )
            .draw(ctx, fonts, dpi_scale)?;
            close
                .with_tint(palette.terminal_fg)
                .draw(ctx, fonts, palette, dpi_scale)?;

            // 4) Hover wash — the mockup's `brightness-110`, approximated
            //    as a low-alpha white veil (D2D has no brightness filter
            //    outside an effect graph, which is too heavy per frame).
            if matches!(
                self.state,
                InteractionState::Hover | InteractionState::Pressed
            ) {
                RoundedRect {
                    rect: self.rect,
                    radius: Self::RADIUS,
                    fill: Some((palette.surface_card, 0.06)),
                    stroke: None,
                }
                .draw(ctx)?;
            }

            // 5) Border, then the active accent bar on top of everything.
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: None,
                stroke: Some(resolve_border(self.state, palette)),
            }
            .draw(ctx)?;
            if let Some(bar) = self.gradient_bar_rect() {
                self.draw_gradient_bar(ctx, palette, bar)?;
            }
            Ok(())
        }
    }
}
```

> **If `FillRoundedRectangle` rejects the gradient brush:** it takes the
> same `P1: Param<ID2D1Brush>` as `FillRectangle` (verified), so it should
> compile. If a future `windows` bump breaks it, fall back to
> `ctx.FillRectangle(&rect_f, &brush)` and drop the 2px rounding — the bar
> is 4px tall and the difference is invisible.

- [ ] **Step 4: `widgets/mod.rs` に登録**

Add `pub mod preview_card;` and `pub use preview_card::{PreviewCard, PreviewCardHit};`
in alphabetical position.

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/preview_card.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add PreviewCard widget with active gradient accent bar"
```

---

## Task 11: `PreviewCarousel`

### 目的

`PreviewCard` (Task 10) を横に 5 枚 fit させ、`<` `>` でスクロールする
カルーセル (spec §3.2 #11、メカニクスは spec §4.3)。
P2 では translateX アニメーションは扱わず、**与えられた `leftmost_index` に
対する静止フレームを 1 枚描く** (アニメ tick は P3 / spec §4.5)。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/preview_carousel.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs`

**Interfaces:**
- Consumes:
  - `crate::primitives::{Rect, IconName, ElevationShadow, InteractionState, DrawError, hit_test_rounded_rect}`
  - `crate::widgets::{IconButton, IconButtonSize, IconButtonVariant, PreviewCard, PreviewCardHit, FakeGridSample}` (Tasks 2/9/10)
  - `crate::tokens::{Palette, Radius}`
  - `crate::fonts::FontLoader`
- Produces:
  - `PreviewCarouselHit` enum `{ Prev, Next, Card(usize), CardClose(usize) }`
  - `PreviewCarousel { rect, cards: Vec<PreviewCard>, leftmost_index, prev_state, next_state }`
  - consts `VISIBLE_COUNT = 5`, `NAV_BUTTON_WIDTH_PX = 28.0`, `NAV_GAP_PX = 8.0`, `CARD_GAP_PX = 12.0`
  - `PreviewCarousel::new(rect) -> Self`, `with_cards`, `with_leftmost_index`, `with_nav_states`
  - `viewport_rect()`, `card_width()`, `translate_x()`, `card_rect(index) -> Option<Rect>`
  - `positioned_card(index) -> Option<PreviewCard>`
  - `can_scroll() -> bool`, `max_leftmost_index() -> usize`
  - `prev_button() -> IconButton`, `next_button() -> IconButton`
  - `hit_test(&self, point) -> Option<PreviewCarouselHit>`
  - `draw(&self, ctx, fonts, palette, sample: &FakeGridSample, shadow: &ElevationShadow, dpi_scale) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: `preview_carousel.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/preview_carousel.rs`:

```rust
//! Horizontal preview strip (spec §3.2 #11, mechanics in spec §4.3).
//! Always fits exactly `VISIBLE_COUNT` cards in the viewport; the nav
//! buttons shift the track one card at a time and are disabled whenever
//! there is nothing to scroll to.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::Radius;
use crate::widgets::{IconButton, IconButtonSize, IconButtonVariant, PreviewCard, PreviewCardHit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewCarouselHit {
    Prev,
    Next,
    Card(usize),
    CardClose(usize),
}

#[derive(Debug, Clone)]
pub struct PreviewCarousel {
    pub rect: Rect,
    pub cards: Vec<PreviewCard>,
    /// Index of the leftmost card currently in the viewport.
    pub leftmost_index: usize,
    pub prev_state: InteractionState,
    pub next_state: InteractionState,
}

impl PreviewCarousel {
    /// Cards visible at once (spec §4.3 "N=5").
    pub const VISIBLE_COUNT: usize = 5;
    pub const NAV_BUTTON_WIDTH_PX: f32 = 28.0;
    pub const NAV_GAP_PX: f32 = 8.0;
    pub const CARD_GAP_PX: f32 = 12.0;

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            cards: Vec::new(),
            leftmost_index: 0,
            prev_state: InteractionState::Idle,
            next_state: InteractionState::Idle,
        }
    }

    pub fn with_cards(mut self, cards: Vec<PreviewCard>) -> Self {
        self.cards = cards;
        self.leftmost_index = self.leftmost_index.min(self.max_leftmost_index());
        self
    }

    /// Clamped so the track can never scroll past the last full page.
    pub fn with_leftmost_index(mut self, index: usize) -> Self {
        self.leftmost_index = index.min(self.max_leftmost_index());
        self
    }

    pub fn with_nav_states(mut self, prev: InteractionState, next: InteractionState) -> Self {
        self.prev_state = prev;
        self.next_state = next;
        self
    }

    /// The clipped area between the two nav buttons.
    pub fn viewport_rect(&self) -> Rect {
        let inset = Self::NAV_BUTTON_WIDTH_PX + Self::NAV_GAP_PX;
        Rect::new(
            self.rect.x + inset,
            self.rect.y,
            (self.rect.width - inset * 2.0).max(0.0),
            self.rect.height,
        )
    }

    /// spec §4.3: `(visible_area - (N-1) * gap) / N`.
    pub fn card_width(&self) -> f32 {
        let n = Self::VISIBLE_COUNT as f32;
        ((self.viewport_rect().width - (n - 1.0) * Self::CARD_GAP_PX) / n).max(0.0)
    }

    /// spec §4.3: `-leftmost_index * (card_width + gap)`.
    pub fn translate_x(&self) -> f32 {
        -(self.leftmost_index as f32) * (self.card_width() + Self::CARD_GAP_PX)
    }

    pub fn can_scroll(&self) -> bool {
        self.cards.len() > Self::VISIBLE_COUNT
    }

    pub fn max_leftmost_index(&self) -> usize {
        self.cards.len().saturating_sub(Self::VISIBLE_COUNT)
    }

    pub fn card_rect(&self, index: usize) -> Option<Rect> {
        if index >= self.cards.len() {
            return None;
        }
        let viewport = self.viewport_rect();
        let width = self.card_width();
        Some(Rect::new(
            viewport.x + self.translate_x() + index as f32 * (width + Self::CARD_GAP_PX),
            viewport.y,
            width,
            PreviewCard::HEIGHT_PX,
        ))
    }

    /// A copy of card `index` carrying the geometry this carousel
    /// computed for it.
    pub fn positioned_card(&self, index: usize) -> Option<PreviewCard> {
        let rect = self.card_rect(index)?;
        let mut card = self.cards.get(index)?.clone();
        card.rect = rect;
        Some(card)
    }

    fn nav_rect(&self, on_the_right: bool) -> Rect {
        let dim = Self::NAV_BUTTON_WIDTH_PX;
        let x = if on_the_right {
            self.rect.right() - dim
        } else {
            self.rect.x
        };
        Rect::new(
            x,
            self.rect.y + (self.rect.height - dim) / 2.0,
            dim,
            dim,
        )
    }

    /// Disabled at the left edge and whenever every card already fits
    /// (spec §4.3: "Session 数 ≤ N → `<` `>` 無効化").
    pub fn prev_button(&self) -> IconButton {
        let state = if !self.can_scroll() || self.leftmost_index == 0 {
            InteractionState::Disabled
        } else {
            self.prev_state
        };
        IconButton::new(self.nav_rect(false), IconName::ChevronLeft)
            .with_size(IconButtonSize::Sm)
            .with_variant(IconButtonVariant::Ghost)
            .with_state(state)
    }

    pub fn next_button(&self) -> IconButton {
        let state = if !self.can_scroll() || self.leftmost_index >= self.max_leftmost_index() {
            InteractionState::Disabled
        } else {
            self.next_state
        };
        IconButton::new(self.nav_rect(true), IconName::ChevronRight)
            .with_size(IconButtonSize::Sm)
            .with_variant(IconButtonVariant::Ghost)
            .with_state(state)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<PreviewCarouselHit> {
        let prev = self.prev_button();
        if prev.state != InteractionState::Disabled
            && hit_test_rounded_rect(&prev.rect, Radius::Full.px(prev.rect.height), point)
        {
            return Some(PreviewCarouselHit::Prev);
        }
        let next = self.next_button();
        if next.state != InteractionState::Disabled
            && hit_test_rounded_rect(&next.rect, Radius::Full.px(next.rect.height), point)
        {
            return Some(PreviewCarouselHit::Next);
        }
        // Cards are clipped to the viewport, so a point outside it can
        // never land on a partially scrolled card.
        let viewport = self.viewport_rect();
        if point.0 < viewport.x || point.0 > viewport.right() {
            return None;
        }
        for index in 0..self.cards.len() {
            if let Some(card) = self.positioned_card(index) {
                match card.hit_test(point) {
                    Some(PreviewCardHit::Close) => {
                        return Some(PreviewCarouselHit::CardClose(index));
                    }
                    Some(PreviewCardHit::Card) => return Some(PreviewCarouselHit::Card(index)),
                    None => {}
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cards(n: usize) -> Vec<PreviewCard> {
        (0..n)
            .map(|i| PreviewCard::new(Rect::new(0.0, 0.0, 0.0, 0.0), format!("term-{i}")))
            .collect()
    }

    fn carousel(n: usize) -> PreviewCarousel {
        PreviewCarousel::new(Rect::new(0.0, 0.0, 1000.0, PreviewCard::HEIGHT_PX))
            .with_cards(cards(n))
    }

    #[test]
    fn viewport_sits_between_the_nav_buttons() {
        let c = carousel(7);
        let inset = PreviewCarousel::NAV_BUTTON_WIDTH_PX + PreviewCarousel::NAV_GAP_PX;
        assert_eq!(c.viewport_rect().x, inset);
        assert_eq!(c.viewport_rect().width, 1000.0 - inset * 2.0);
    }

    #[test]
    fn card_width_matches_the_spec_formula() {
        let c = carousel(7);
        let n = PreviewCarousel::VISIBLE_COUNT as f32;
        let expected =
            (c.viewport_rect().width - (n - 1.0) * PreviewCarousel::CARD_GAP_PX) / n;
        assert_eq!(c.card_width(), expected);
    }

    #[test]
    fn exactly_five_cards_span_the_viewport() {
        let c = carousel(5);
        let first = c.card_rect(0).unwrap();
        let last = c.card_rect(4).unwrap();
        let viewport = c.viewport_rect();
        assert_eq!(first.x, viewport.x);
        assert!((last.right() - viewport.right()).abs() < 0.01);
    }

    #[test]
    fn translate_x_shifts_by_one_card_plus_gap_per_index() {
        let c = carousel(8).with_leftmost_index(2);
        assert_eq!(
            c.translate_x(),
            -2.0 * (c.card_width() + PreviewCarousel::CARD_GAP_PX)
        );
    }

    #[test]
    fn leftmost_index_is_clamped_to_the_last_full_page() {
        let c = carousel(7).with_leftmost_index(99);
        assert_eq!(c.leftmost_index, 2);
        assert_eq!(c.max_leftmost_index(), 2);
    }

    #[test]
    fn nav_is_disabled_when_every_card_already_fits() {
        let c = carousel(5);
        assert!(!c.can_scroll());
        assert_eq!(c.prev_button().state, InteractionState::Disabled);
        assert_eq!(c.next_button().state, InteractionState::Disabled);
    }

    #[test]
    fn nav_disables_only_at_the_edge_it_has_reached() {
        let at_start = carousel(8).with_leftmost_index(0);
        assert_eq!(at_start.prev_button().state, InteractionState::Disabled);
        assert_ne!(at_start.next_button().state, InteractionState::Disabled);

        let at_end = carousel(8).with_leftmost_index(3);
        assert_ne!(at_end.prev_button().state, InteractionState::Disabled);
        assert_eq!(at_end.next_button().state, InteractionState::Disabled);
    }

    #[test]
    fn hit_test_finds_the_nav_buttons_when_enabled() {
        let c = carousel(8).with_leftmost_index(1);
        let p = c.prev_button().rect;
        let n = c.next_button().rect;
        assert_eq!(
            c.hit_test((p.x + p.width / 2.0, p.y + p.height / 2.0)),
            Some(PreviewCarouselHit::Prev)
        );
        assert_eq!(
            c.hit_test((n.x + n.width / 2.0, n.y + n.height / 2.0)),
            Some(PreviewCarouselHit::Next)
        );
    }

    #[test]
    fn hit_test_ignores_a_disabled_nav_button() {
        let c = carousel(5);
        let p = c.prev_button().rect;
        assert_eq!(c.hit_test((p.x + p.width / 2.0, p.y + p.height / 2.0)), None);
    }

    #[test]
    fn hit_test_maps_cards_and_their_close_buttons_by_index() {
        let c = carousel(8);
        let card2 = c.positioned_card(2).unwrap();
        assert_eq!(
            c.hit_test((
                card2.rect.x + card2.rect.width / 2.0,
                card2.rect.bottom() - 20.0
            )),
            Some(PreviewCarouselHit::Card(2))
        );
        let close = card2.close_button().rect;
        assert_eq!(
            c.hit_test((close.x + close.width / 2.0, close.y + close.height / 2.0)),
            Some(PreviewCarouselHit::CardClose(2))
        );
    }

    #[test]
    fn hit_test_ignores_cards_scrolled_out_of_the_viewport() {
        let c = carousel(8).with_leftmost_index(3);
        let card0 = c.positioned_card(0).unwrap();
        // Card 0 is now left of the viewport.
        assert!(card0.rect.right() < c.viewport_rect().x);
        assert_eq!(
            c.hit_test((card0.rect.x + 10.0, card0.rect.y + 60.0)),
            None
        );
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery preview_carousel`
Expected: 11 tests PASS.

- [ ] **Step 3: `PreviewCarousel::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/preview_carousel.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, ElevationShadow};
    use crate::tokens::Palette;
    use crate::widgets::FakeGridSample;
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };

    impl PreviewCarousel {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            sample: &FakeGridSample,
            shadow: &ElevationShadow,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            self.prev_button().draw(ctx, fonts, palette, dpi_scale)?;
            self.next_button().draw(ctx, fonts, palette, dpi_scale)?;

            let viewport = self.viewport_rect();
            // The viewport clip is generous vertically so each card's
            // Level 1 shadow is not sheared off at the top and bottom.
            let clip = D2D_RECT_F {
                left: viewport.x,
                top: viewport.y - 24.0,
                right: viewport.right(),
                bottom: viewport.bottom() + 24.0,
            };
            unsafe { ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
            let mut result = Ok(());
            for index in 0..self.cards.len() {
                if let Some(card) = self.positioned_card(index) {
                    // Skip cards entirely outside the viewport — the clip
                    // would hide them anyway, and each one costs a scaled
                    // grid draw.
                    if card.rect.right() < viewport.x || card.rect.x > viewport.right() {
                        continue;
                    }
                    result = card.draw(ctx, fonts, palette, sample, shadow, dpi_scale);
                    if result.is_err() {
                        break;
                    }
                }
            }
            unsafe { ctx.PopAxisAlignedClip() };
            result
        }
    }
}
```

- [ ] **Step 4: `widgets/mod.rs` に登録**

Add `pub mod preview_carousel;` and
`pub use preview_carousel::{PreviewCarousel, PreviewCarouselHit};`.

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/preview_carousel.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add PreviewCarousel with spec 4.3 fit-5 layout and nav gating"
```

---

## Task 12: `MainTerminalContainer`

### 目的

画面下段のフル解像度ターミナル窓 (spec §3.2 #12) — 暗色 `Radius::Default` の枠 +
44px ヘッダ (セッション名 pill + `✕`) + フル解像度 grid + TerminalGlow shadow +
1px `terminal_border`。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/main_terminal_container.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs`

**Interfaces:**
- Consumes:
  - `crate::primitives::{Rect, RoundedRect, StrokeSpec, Text, IconName, ElevationShadow, InteractionState, DrawError, hit_test_rounded_rect}`
  - `crate::widgets::{IconButton, IconButtonSize, IconButtonVariant, FakeGridSample, ScaledTerminalRenderer, approx_text_width}`
  - `crate::tokens::{Palette, Radius, TextStyle}`
  - `crate::fonts::FontLoader`
- Produces:
  - `MainTerminalContainerHit` enum `{ Close, Body }`
  - `MainTerminalContainer { rect, session_name, close_state }`
  - consts `HEADER_HEIGHT_PX = 44.0`, `PAD_X = 16.0`, `NAME_PILL_HEIGHT_PX = 26.0`, `NAME_PILL_PAD_X = 12.0`
  - `MainTerminalContainer::new(rect, session_name) -> Self`, `with_close_state`
  - `header_rect()`, `body_rect()`, `name_pill_rect()`, `close_button()`, `terminal_renderer()`
  - `hit_test(&self, point) -> Option<MainTerminalContainerHit>`
  - `draw(&self, ctx, fonts, palette, sample: &FakeGridSample, glow: &ElevationShadow, dpi_scale) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: `main_terminal_container.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/main_terminal_container.rs`:

```rust
//! The focused terminal window (spec §3.2 #12). Same dark card language
//! as PreviewCard but at full resolution, with a taller header carrying
//! the session name as a teal pill.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::{Radius, TextStyle};
use crate::widgets::{
    IconButton, IconButtonSize, IconButtonVariant, ScaledTerminalRenderer, approx_text_width,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTerminalContainerHit {
    Close,
    /// The terminal viewport — P3 routes clicks here into selection /
    /// mouse-reporting.
    Body,
}

#[derive(Debug, Clone)]
pub struct MainTerminalContainer {
    pub rect: Rect,
    pub session_name: String,
    pub close_state: InteractionState,
}

impl MainTerminalContainer {
    /// Mockup's `h-11`.
    pub const HEADER_HEIGHT_PX: f32 = 44.0;
    pub const PAD_X: f32 = 16.0;
    pub const NAME_PILL_HEIGHT_PX: f32 = 26.0;
    pub const NAME_PILL_PAD_X: f32 = 12.0;
    pub const RADIUS: Radius = Radius::Default;
    pub const NAME_STYLE: TextStyle = TextStyle::LabelMd;

    pub fn new(rect: Rect, session_name: impl Into<String>) -> Self {
        Self {
            rect,
            session_name: session_name.into(),
            close_state: InteractionState::Idle,
        }
    }

    pub fn with_close_state(mut self, state: InteractionState) -> Self {
        self.close_state = state;
        self
    }

    pub fn header_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y,
            self.rect.width,
            Self::HEADER_HEIGHT_PX,
        )
    }

    pub fn body_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y + Self::HEADER_HEIGHT_PX,
            self.rect.width,
            (self.rect.height - Self::HEADER_HEIGHT_PX).max(0.0),
        )
    }

    pub fn name_pill_rect(&self) -> Rect {
        let header = self.header_rect();
        let width =
            approx_text_width(Self::NAME_STYLE, &self.session_name) + Self::NAME_PILL_PAD_X * 2.0;
        Rect::new(
            header.x + Self::PAD_X,
            header.y + (header.height - Self::NAME_PILL_HEIGHT_PX) / 2.0,
            width,
            Self::NAME_PILL_HEIGHT_PX,
        )
    }

    pub fn close_button(&self) -> IconButton {
        let header = self.header_rect();
        let dim = IconButtonSize::Sm.dim_px();
        IconButton::new(
            Rect::new(
                header.right() - Self::PAD_X - dim,
                header.y + (header.height - dim) / 2.0,
                dim,
                dim,
            ),
            IconName::Close,
        )
        .with_size(IconButtonSize::Sm)
        .with_variant(IconButtonVariant::Ghost)
        .with_state(self.close_state)
    }

    /// Full resolution — this is the focused terminal.
    pub fn terminal_renderer(&self) -> ScaledTerminalRenderer {
        ScaledTerminalRenderer::new(self.body_rect(), 1.0)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<MainTerminalContainerHit> {
        let close = self.close_button().rect;
        if hit_test_rounded_rect(&close, Radius::Full.px(close.height), point) {
            return Some(MainTerminalContainerHit::Close);
        }
        let body = self.body_rect();
        if point.0 >= body.x
            && point.0 <= body.right()
            && point.1 >= body.y
            && point.1 <= body.bottom()
        {
            return Some(MainTerminalContainerHit::Body);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn container() -> MainTerminalContainer {
        MainTerminalContainer::new(Rect::new(0.0, 0.0, 900.0, 500.0), "Next.js :3000")
    }

    #[test]
    fn header_and_body_tile_the_container() {
        let c = container();
        assert_eq!(c.header_rect().height, MainTerminalContainer::HEADER_HEIGHT_PX);
        assert_eq!(c.header_rect().bottom(), c.body_rect().y);
        assert_eq!(c.body_rect().bottom(), c.rect.bottom());
    }

    #[test]
    fn name_pill_hugs_the_label_with_padding_on_both_sides() {
        let c = container();
        let pill = c.name_pill_rect();
        let text = approx_text_width(
            MainTerminalContainer::NAME_STYLE,
            "Next.js :3000",
        );
        assert_eq!(
            pill.width,
            text + MainTerminalContainer::NAME_PILL_PAD_X * 2.0
        );
        assert_eq!(pill.x, MainTerminalContainer::PAD_X);
    }

    #[test]
    fn close_button_sits_at_the_right_of_the_header() {
        let c = container();
        let b = c.close_button().rect;
        assert_eq!(b.right(), 900.0 - MainTerminalContainer::PAD_X);
        assert!(b.y >= c.header_rect().y && b.bottom() <= c.header_rect().bottom());
    }

    #[test]
    fn terminal_renderer_is_unscaled_and_fills_the_body() {
        let c = container();
        assert_eq!(c.terminal_renderer().scale, 1.0);
        assert_eq!(c.terminal_renderer().rect, c.body_rect());
    }

    #[test]
    fn hit_test_close_beats_body_and_the_header_is_inert() {
        let c = container();
        let b = c.close_button().rect;
        assert_eq!(
            c.hit_test((b.x + b.width / 2.0, b.y + b.height / 2.0)),
            Some(MainTerminalContainerHit::Close)
        );
        assert_eq!(
            c.hit_test((400.0, 300.0)),
            Some(MainTerminalContainerHit::Body)
        );
        // Header, but not on the close button: nothing to click.
        assert_eq!(c.hit_test((400.0, 10.0)), None);
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery main_terminal_container`
Expected: 5 tests PASS.

- [ ] **Step 3: `MainTerminalContainer::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/main_terminal_container.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, ElevationShadow, RoundedRect, StrokeSpec, Text};
    use crate::tokens::Palette;
    use crate::widgets::FakeGridSample;
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };

    impl MainTerminalContainer {
        /// Same clip-then-paint-the-whole-card idiom as PreviewCard, so
        /// the header band inherits the container's rounded top corners.
        fn draw_header_band(
            &self,
            ctx: &ID2D1DeviceContext,
            palette: &Palette,
        ) -> Result<(), DrawError> {
            let header = self.header_rect();
            let clip = D2D_RECT_F {
                left: header.x,
                top: header.y,
                right: header.right(),
                bottom: header.bottom(),
            };
            unsafe { ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
            let result = RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some((palette.terminal_header, 1.0)),
                stroke: None,
            }
            .draw(ctx);
            unsafe { ctx.PopAxisAlignedClip() };
            result
        }

        /// `glow` must be an `Elevation::TerminalGlow` shadow baked at
        /// `Radius::Default` (20px) before the frame started.
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            sample: &FakeGridSample,
            glow: &ElevationShadow,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            glow.draw(ctx, self.rect)?;
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: Some((palette.terminal_bg, 1.0)),
                stroke: None,
            }
            .draw(ctx)?;

            self.terminal_renderer()
                .draw(ctx, fonts, palette, sample, dpi_scale)?;

            self.draw_header_band(ctx, palette)?;

            // Session-name pill: dark teal chip with a teal hairline,
            // matching the mockup's `bg-teal-950/80 border-teal-500/40`.
            let pill = self.name_pill_rect();
            RoundedRect {
                rect: pill,
                radius: Radius::Full,
                fill: Some((palette.on_teal, 0.8)),
                stroke: Some(StrokeSpec {
                    color: palette.primary_teal,
                    alpha: 0.4,
                    width_px: 1.0,
                }),
            }
            .draw(ctx)?;
            let lh = Self::NAME_STYLE.line_height_px();
            Text::new(
                Rect::new(
                    pill.x + Self::NAME_PILL_PAD_X,
                    pill.y + (pill.height - lh) / 2.0,
                    (pill.width - Self::NAME_PILL_PAD_X * 2.0).max(0.0),
                    lh,
                ),
                self.session_name.clone(),
                Self::NAME_STYLE,
                palette.primary_teal_soft,
            )
            .draw(ctx, fonts, dpi_scale)?;

            self.close_button()
                .with_tint(palette.terminal_fg)
                .draw(ctx, fonts, palette, dpi_scale)?;

            // Border last so it sits over both the band and the grid.
            RoundedRect {
                rect: self.rect,
                radius: Self::RADIUS,
                fill: None,
                stroke: Some(StrokeSpec {
                    color: palette.terminal_border,
                    alpha: 1.0,
                    width_px: 1.0,
                }),
            }
            .draw(ctx)?;
            Ok(())
        }
    }
}
```

- [ ] **Step 4: `widgets/mod.rs` に登録**

Add `pub mod main_terminal_container;` and
`pub use main_terminal_container::{MainTerminalContainer, MainTerminalContainerHit};`.

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/main_terminal_container.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add MainTerminalContainer widget with glow and name pill"
```

---

## Task 13: `Splitter`

### 目的

Sidebar と RightSide の間の縦仕切り (spec §3.2 #13、drag 挙動は spec §4.4)。
6px 幅の hit region + 中央の 3 dot + drag 状態機械。

**シグネチャ上の注意:** この widget だけ `draw(&self, ctx, palette)` で
`fonts` / `dpi_scale` を取らない — 描くのが dot だけでテキストもアイコンも
無いため。他 widget との揃えのためだけに未使用引数を足すことはしない。

**Files:**
- Create: `crates/noriba-gallery/src/widgets/splitter.rs`
- Modify: `crates/noriba-gallery/src/widgets/mod.rs`

**Interfaces:**
- Consumes:
  - `crate::primitives::{Rect, RoundedRect, InteractionState, DrawError}`
  - `crate::widgets::Sidebar` (Task 7 — for `MIN_WIDTH_PX` / `MAX_WIDTH_PX`)
  - `crate::tokens::{Palette, Radius}`
- Produces:
  - `SplitterDragState { dragging: bool, start_mouse_x: f32, start_width: f32 }`
    - `SplitterDragState::idle() -> Self`
    - `begin(&mut self, mouse_x: f32, sidebar_width: f32)`
    - `sidebar_width_at(&self, mouse_x: f32) -> Option<f32>` — clamped, `None` when not dragging
    - `end(&mut self)`
    - `is_dragging(&self) -> bool`
  - `Splitter { rect, state, drag }`
  - consts `WIDTH_PX = 6.0`, `DOT_SIZE_PX = 3.0`, `DOT_GAP_PX = 4.0`
  - `Splitter::new(rect) -> Self`, `with_state`, `with_drag`
  - `dot_rects(&self) -> [Rect; 3]`
  - `wants_resize_cursor(&self) -> bool`
  - `hit_test(&self, point) -> bool`
  - `draw(&self, ctx, palette) -> Result<(), DrawError>` (Windows-only)

### Steps

- [ ] **Step 1: `splitter.rs` の pure-data 部分 + TDD tests を書く**

Create `crates/noriba-gallery/src/widgets/splitter.rs`:

```rust
//! The sidebar/right-side splitter (spec §3.2 #13, drag rules in
//! spec §4.4). A 6px column that is mostly invisible until hovered; the
//! grip is three small dots at the vertical centre.

// NOTE: `Radius` is imported inside `win_impl`, not here — only the
// drawing code uses it, and an unused import in the pure-data half would
// fail the non-Windows CI job under `clippy -D warnings`.
use crate::primitives::{InteractionState, Rect};
use crate::widgets::Sidebar;

/// Drag bookkeeping for one splitter (spec §4.4). Pure arithmetic — the
/// window-level `SetCapture` / cursor handling is P3's job.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitterDragState {
    pub dragging: bool,
    pub start_mouse_x: f32,
    /// Sidebar width at the moment the drag began.
    pub start_width: f32,
}

impl SplitterDragState {
    pub fn idle() -> Self {
        Self {
            dragging: false,
            start_mouse_x: 0.0,
            start_width: Sidebar::DEFAULT_WIDTH_PX,
        }
    }

    pub fn begin(&mut self, mouse_x: f32, sidebar_width: f32) {
        self.dragging = true;
        self.start_mouse_x = mouse_x;
        self.start_width = sidebar_width;
    }

    /// The sidebar width implied by the pointer being at `mouse_x`,
    /// clamped to spec §4.4's 200..=500 range. `None` when no drag is in
    /// progress, so callers can't accidentally resize on a stray move.
    pub fn sidebar_width_at(&self, mouse_x: f32) -> Option<f32> {
        if !self.dragging {
            return None;
        }
        Some(
            (self.start_width + (mouse_x - self.start_mouse_x))
                .clamp(Sidebar::MIN_WIDTH_PX, Sidebar::MAX_WIDTH_PX),
        )
    }

    pub fn end(&mut self) {
        self.dragging = false;
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }
}

impl Default for SplitterDragState {
    fn default() -> Self {
        Self::idle()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Splitter {
    pub rect: Rect,
    pub state: InteractionState,
    pub drag: SplitterDragState,
}

impl Splitter {
    pub const WIDTH_PX: f32 = 6.0;
    pub const DOT_SIZE_PX: f32 = 3.0;
    pub const DOT_GAP_PX: f32 = 4.0;
    pub const DOT_COUNT: usize = 3;

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            state: InteractionState::Idle,
            drag: SplitterDragState::idle(),
        }
    }

    pub fn with_state(mut self, state: InteractionState) -> Self {
        self.state = state;
        self
    }

    pub fn with_drag(mut self, drag: SplitterDragState) -> Self {
        self.drag = drag;
        self
    }

    /// Three dots stacked at the vertical centre of the column.
    pub fn dot_rects(&self) -> [Rect; Self::DOT_COUNT] {
        let span = Self::DOT_SIZE_PX * Self::DOT_COUNT as f32
            + Self::DOT_GAP_PX * (Self::DOT_COUNT - 1) as f32;
        let top = self.rect.y + (self.rect.height - span) / 2.0;
        let x = self.rect.x + (self.rect.width - Self::DOT_SIZE_PX) / 2.0;
        std::array::from_fn(|i| {
            Rect::new(
                x,
                top + i as f32 * (Self::DOT_SIZE_PX + Self::DOT_GAP_PX),
                Self::DOT_SIZE_PX,
                Self::DOT_SIZE_PX,
            )
        })
    }

    /// True while the pointer should show `IDC_SIZEWE` (spec §4.4).
    pub fn wants_resize_cursor(&self) -> bool {
        self.drag.is_dragging()
            || matches!(
                self.state,
                InteractionState::Hover | InteractionState::Pressed
            )
    }

    /// Square hit region — the column is too narrow for corner rounding
    /// to matter, and a forgiving target beats a pretty one here.
    pub fn hit_test(&self, point: (f32, f32)) -> bool {
        point.0 >= self.rect.x
            && point.0 <= self.rect.right()
            && point.1 >= self.rect.y
            && point.1 <= self.rect.bottom()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn splitter() -> Splitter {
        Splitter::new(Rect::new(288.0, 0.0, Splitter::WIDTH_PX, 600.0))
    }

    #[test]
    fn drag_starts_idle_at_the_default_sidebar_width() {
        let d = SplitterDragState::idle();
        assert!(!d.is_dragging());
        assert_eq!(d.start_width, Sidebar::DEFAULT_WIDTH_PX);
        assert_eq!(d.sidebar_width_at(400.0), None);
    }

    #[test]
    fn dragging_right_widens_by_the_pointer_delta() {
        let mut d = SplitterDragState::idle();
        d.begin(288.0, 288.0);
        assert_eq!(d.sidebar_width_at(338.0), Some(338.0));
        assert_eq!(d.sidebar_width_at(238.0), Some(238.0));
    }

    #[test]
    fn width_is_clamped_to_the_spec_range() {
        let mut d = SplitterDragState::idle();
        d.begin(288.0, 288.0);
        assert_eq!(d.sidebar_width_at(-10_000.0), Some(Sidebar::MIN_WIDTH_PX));
        assert_eq!(d.sidebar_width_at(10_000.0), Some(Sidebar::MAX_WIDTH_PX));
    }

    #[test]
    fn ending_a_drag_stops_reporting_widths() {
        let mut d = SplitterDragState::idle();
        d.begin(288.0, 288.0);
        d.end();
        assert!(!d.is_dragging());
        assert_eq!(d.sidebar_width_at(400.0), None);
    }

    #[test]
    fn dots_are_centred_and_evenly_spaced() {
        let dots = splitter().dot_rects();
        let span = dots[2].bottom() - dots[0].y;
        // Centred vertically in a 600px column.
        assert!((dots[0].y + span / 2.0 - 300.0).abs() < 0.01);
        assert_eq!(
            dots[1].y - dots[0].y,
            Splitter::DOT_SIZE_PX + Splitter::DOT_GAP_PX
        );
        // Centred horizontally in the 6px column.
        assert_eq!(dots[0].x, 288.0 + (Splitter::WIDTH_PX - Splitter::DOT_SIZE_PX) / 2.0);
    }

    #[test]
    fn hit_test_covers_the_column_and_nothing_else() {
        let s = splitter();
        assert!(s.hit_test((290.0, 300.0)));
        assert!(!s.hit_test((287.0, 300.0)));
        assert!(!s.hit_test((295.0, 300.0)));
    }

    #[test]
    fn resize_cursor_shows_on_hover_and_throughout_a_drag() {
        assert!(!splitter().wants_resize_cursor());
        assert!(
            splitter()
                .with_state(InteractionState::Hover)
                .wants_resize_cursor()
        );
        let mut d = SplitterDragState::idle();
        d.begin(288.0, 288.0);
        // Still true even though the pointer has left the column.
        assert!(splitter().with_drag(d).wants_resize_cursor());
    }
}
```

- [ ] **Step 2: pure-data test を実行**

Run: `cargo test -p noriba-gallery splitter`
Expected: 7 tests PASS.

- [ ] **Step 3: `Splitter::draw` の Windows-only impl を書く**

Append to `crates/noriba-gallery/src/widgets/splitter.rs`:

```rust
#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::primitives::{DrawError, RoundedRect};
    use crate::tokens::{Palette, Radius};
    use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

    impl Splitter {
        /// No `fonts` / `dpi_scale` parameters: the splitter draws only
        /// dots, so requiring them would be dead weight at every call site.
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            palette: &Palette,
        ) -> Result<(), DrawError> {
            // Track: invisible at rest, mint while hovered, teal-soft
            // while actually dragging.
            let track = if self.drag.is_dragging() {
                Some((palette.primary_teal_soft, 0.9))
            } else if matches!(
                self.state,
                InteractionState::Hover | InteractionState::Pressed
            ) {
                Some((palette.surface_mint_subtle, 1.0))
            } else {
                None
            };
            if track.is_some() {
                RoundedRect {
                    rect: self.rect,
                    radius: Radius::Full,
                    fill: track,
                    stroke: None,
                }
                .draw(ctx)?;
            }

            let dot_color = if self.drag.is_dragging() {
                palette.primary_teal
            } else {
                palette.outline_variant
            };
            for dot in self.dot_rects() {
                RoundedRect {
                    rect: dot,
                    radius: Radius::Full,
                    fill: Some((dot_color, 1.0)),
                    stroke: None,
                }
                .draw(ctx)?;
            }
            Ok(())
        }
    }
}
```

- [ ] **Step 4: `widgets/mod.rs` に登録 — 全 13 widget が揃う**

`crates/noriba-gallery/src/widgets/mod.rs` の最終形:

```rust
pub mod badge;
pub mod icon_button;
pub mod main_terminal_container;
pub mod pill_button;
pub mod preview_card;
pub mod preview_carousel;
pub mod project_header;
pub mod project_node;
pub mod scaled_terminal_renderer;
pub mod sidebar;
pub mod sidebar_header;
pub mod splitter;
pub mod terminal_list_item;

pub use badge::Badge;
pub use icon_button::{IconButton, IconButtonSize, IconButtonVariant};
pub use main_terminal_container::{MainTerminalContainer, MainTerminalContainerHit};
pub use pill_button::{PillButton, PillButtonVariant};
pub use preview_card::{PreviewCard, PreviewCardHit};
pub use preview_carousel::{PreviewCarousel, PreviewCarouselHit};
pub use project_header::{ProjectHeader, ProjectHeaderHit, ShellKind};
pub use project_node::{ProjectNode, ProjectNodeHit};
pub use scaled_terminal_renderer::{FakeGridSample, ScaledTerminalRenderer};
pub use sidebar::{Sidebar, SidebarHit};
pub use sidebar_header::{SidebarHeader, SidebarHeaderHit};
pub use splitter::{Splitter, SplitterDragState};
pub use terminal_list_item::TerminalListItem;
```

(`approx_text_width` は `pub(crate)` のままで再エクスポートしない。)

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-gallery/src/widgets/splitter.rs `
        crates/noriba-gallery/src/widgets/mod.rs
git commit -m "feat(gallery): add Splitter widget with clamped drag state machine"
```

---

## Task 14: Gallery viewer の Widgets ページ

### 目的

spec §3.3 の showcase レイアウトに沿って、13 widget 全部を gallery ウィンドウに
並べる。primitives ページ (P1) の下に continuous に繋げて 1 本のスクロール
キャンバスにする。**ここで初めて洋一郎さんが目視で mockup と突き合わせられる**
状態になる。

**Files:**
- Create: `crates/noriba-gallery/src/viewer/widget_sections.rs`
- Modify: `crates/noriba-gallery/src/viewer/sections.rs` — レイアウト定数と
  `draw_caption` を `pub(crate)` に昇格 (widget ページから再利用、DRY)
- Modify: `crates/noriba-gallery/src/viewer/mod.rs` — `pub mod widget_sections;`
- Modify: `crates/noriba-gallery/src/viewer/window.rs` — 2 ページ描画 +
  キャンバス高さの合算

**Interfaces:**
- Consumes: `crate::widgets::*` (Tasks 1-13), `crate::viewer::sections::{CANVAS_PAD_X, SECTION_GAP, CAPTION_HEIGHT, draw_caption}`
- Produces:
  - `viewer::sections::{CANVAS_PAD_X, SECTION_GAP, CAPTION_HEIGHT}` — `pub(crate)` 化
  - `viewer::sections::draw_caption(...)` — `pub(crate)` 化
  - `viewer::widget_sections::calculate_total_height() -> f32`
  - `viewer::widget_sections::draw_widgets_page(ctx, fonts, palette, elevation_shadows: &[ElevationShadow], canvas_width: f32, top_y: f32) -> Result<(), DrawError>`

### Steps

- [ ] **Step 1: `sections.rs` の定数と `draw_caption` を `pub(crate)` にする**

Edit `crates/noriba-gallery/src/viewer/sections.rs`:

```rust
pub(crate) const CANVAS_PAD_X: f32 = 32.0;
pub(crate) const SECTION_GAP: f32 = 32.0;
pub(crate) const CAPTION_HEIGHT: f32 = 32.0;
const SAMPLE_ROW_HEIGHT: f32 = 100.0;
```

and change `fn draw_caption(` to `pub(crate) fn draw_caption(` (body unchanged).

- [ ] **Step 2: `widget_sections.rs` を書く**

Create `crates/noriba-gallery/src/viewer/widget_sections.rs`:

```rust
//! The Widgets showcase page (spec §3.3). Stacked below the primitives
//! page on the same scrolling canvas.
//!
//! Every widget is drawn as one static snapshot per interesting state —
//! P2 has no mouse routing, so nothing here reacts to the pointer. The
//! point is pixel comparison against the Mint & Sky Studio mockup.

#![cfg(target_os = "windows")]

use crate::fonts::FontLoader;
use crate::primitives::{
    DrawError, ElevationShadow, IconName, InteractionState, Rect, Text,
};
use crate::tokens::{Palette, TextStyle};
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
use crate::widgets::{
    Badge, FakeGridSample, IconButton, IconButtonSize, IconButtonVariant,
    MainTerminalContainer, PillButton, PillButtonVariant, PreviewCard, PreviewCarousel,
    ProjectHeader, ProjectNode, ScaledTerminalRenderer, Sidebar, SidebarHeader, Splitter,
    SplitterDragState, TerminalListItem,
};
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

/// Every state a button-like widget is shown in, left to right.
const STATES: [InteractionState; 6] = [
    InteractionState::Idle,
    InteractionState::Hover,
    InteractionState::Pressed,
    InteractionState::Focused,
    InteractionState::Active,
    InteractionState::Disabled,
];

const BUTTON_ROW_H: f32 = 56.0;
const SIDEBAR_SAMPLE_H: f32 = 380.0;
const MAIN_TERMINAL_SAMPLE_H: f32 = 320.0;

/// Height of the widgets page. Hand-maintained alongside
/// `draw_widgets_page` — if you add a section, add its height here or
/// the canvas will clamp scrolling before the last section.
pub fn calculate_total_height() -> f32 {
    let header = 60.0;
    let buttons = CAPTION_HEIGHT + BUTTON_ROW_H * 3.0 + SECTION_GAP // PillButton
        + CAPTION_HEIGHT + BUTTON_ROW_H * 2.0 + SECTION_GAP          // IconButton
        + CAPTION_HEIGHT + BUTTON_ROW_H + SECTION_GAP;               // Badge
    let sidebar = CAPTION_HEIGHT + SidebarHeader::HEIGHT_PX + SECTION_GAP
        + CAPTION_HEIGHT + BUTTON_ROW_H + SECTION_GAP                 // TerminalListItem
        + CAPTION_HEIGHT + 200.0 + SECTION_GAP                        // ProjectNode
        + CAPTION_HEIGHT + SIDEBAR_SAMPLE_H + SECTION_GAP;            // Sidebar
    let right = CAPTION_HEIGHT + ProjectHeader::HEIGHT_PX + SECTION_GAP
        + CAPTION_HEIGHT + 160.0 + SECTION_GAP                        // ScaledTerminalRenderer
        + CAPTION_HEIGHT + PreviewCard::HEIGHT_PX + SECTION_GAP       // PreviewCard
        + CAPTION_HEIGHT + PreviewCard::HEIGHT_PX + SECTION_GAP       // PreviewCarousel
        + CAPTION_HEIGHT + MAIN_TERMINAL_SAMPLE_H + SECTION_GAP       // MainTerminalContainer
        + CAPTION_HEIGHT + 160.0 + SECTION_GAP;                       // Splitter
    header + buttons + sidebar + right + 80.0
}

/// `elevation_shadows` is the `Viewer`'s pre-baked array, indexed
/// `[0] = Level1`, `[1] = Level2`, `[2] = TerminalGlow`.
pub fn draw_widgets_page(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    elevation_shadows: &[ElevationShadow],
    canvas_width: f32,
    top_y: f32,
) -> Result<(), DrawError> {
    let level1 = &elevation_shadows[0];
    let glow = &elevation_shadows[2];
    let sample = FakeGridSample::dev_server();
    let content_w = canvas_width - CANVAS_PAD_X * 2.0;
    let mut y = top_y + 20.0;

    Text::new(
        Rect::new(CANVAS_PAD_X, y, content_w, 40.0),
        "Widgets (P2)",
        TextStyle::HeadlineMd,
        palette.on_surface,
    )
    .draw(ctx, fonts, 1.0)?;
    y += 60.0;

    // ── buttons & badges ──
    // The Active column looks identical to Idle on purpose: spec §6.5
    // scopes Active to list rows ("list item bg = ..."), and no pill in
    // this UI is a selection target. Said in the caption so visual QA
    // does not read it as a bug.
    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "PillButton — Primary / Secondary / Ghost × 6 states (Active = Idle by design, §6.5)",
    )?;
    y += CAPTION_HEIGHT;
    for (row, variant) in [
        PillButtonVariant::Primary,
        PillButtonVariant::Secondary,
        PillButtonVariant::Ghost,
    ]
    .into_iter()
    .enumerate()
    {
        let row_y = y + row as f32 * BUTTON_ROW_H;
        for (col, state) in STATES.into_iter().enumerate() {
            PillButton::new(
                Rect::new(CANVAS_PAD_X + col as f32 * 150.0, row_y, 132.0, 36.0),
                "New Project",
            )
            .with_variant(variant)
            .with_leading_icon(IconName::Add)
            .with_state(state)
            .draw(ctx, fonts, palette, 1.0)?;
        }
    }
    y += BUTTON_ROW_H * 3.0 + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "IconButton — Ghost (row 1) / Filled (row 2), Sm × 6 states")?;
    y += CAPTION_HEIGHT;
    for (row, variant) in [IconButtonVariant::Ghost, IconButtonVariant::Filled]
        .into_iter()
        .enumerate()
    {
        let row_y = y + row as f32 * BUTTON_ROW_H;
        for (col, state) in STATES.into_iter().enumerate() {
            IconButton::new(
                Rect::new(CANVAS_PAD_X + col as f32 * 60.0, row_y, 28.0, 28.0),
                IconName::Add,
            )
            .with_size(IconButtonSize::Sm)
            .with_variant(variant)
            .with_state(state)
            .draw(ctx, fonts, palette, 1.0)?;
        }
        // Every icon in the set, at Md, after the state run.
        for (col, icon) in [
            IconName::Edit,
            IconName::Delete,
            IconName::Close,
            IconName::ChevronLeft,
            IconName::ChevronRight,
            IconName::ChevronDown,
            IconName::Terminal,
        ]
        .into_iter()
        .enumerate()
        {
            IconButton::new(
                Rect::new(CANVAS_PAD_X + 400.0 + col as f32 * 52.0, row_y - 4.0, 36.0, 36.0),
                icon,
            )
            .with_size(IconButtonSize::Md)
            .with_variant(variant)
            .draw(ctx, fonts, palette, 1.0)?;
        }
    }
    y += BUTTON_ROW_H * 2.0 + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "Badge — count 1 / 10 / 999")?;
    y += CAPTION_HEIGHT;
    let mut badge_x = CANVAS_PAD_X;
    for count in [1u32, 10, 999] {
        let w = Badge::preferred_width(count);
        Badge::new(Rect::new(badge_x, y + 8.0, w, Badge::HEIGHT_PX), count)
            .draw(ctx, fonts, palette, 1.0)?;
        badge_x += w + 16.0;
    }
    y += BUTTON_ROW_H + SECTION_GAP;

    // ── sidebar family ──
    draw_caption(ctx, fonts, palette, y, "SidebarHeader — label + Filled add button")?;
    y += CAPTION_HEIGHT;
    SidebarHeader::new(Rect::new(
        CANVAS_PAD_X,
        y,
        Sidebar::DEFAULT_WIDTH_PX,
        SidebarHeader::HEIGHT_PX,
    ))
    .draw(ctx, fonts, palette, 1.0)?;
    y += SidebarHeader::HEIGHT_PX + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "TerminalListItem — idle / hover / active / focused")?;
    y += CAPTION_HEIGHT;
    for (col, state) in [
        InteractionState::Idle,
        InteractionState::Hover,
        InteractionState::Active,
        InteractionState::Focused,
    ]
    .into_iter()
    .enumerate()
    {
        TerminalListItem::new(
            Rect::new(
                CANVAS_PAD_X + col as f32 * 240.0,
                y + 8.0,
                220.0,
                TerminalListItem::HEIGHT_PX,
            ),
            "Next.js (:3000)",
        )
        .with_state(state)
        .draw(ctx, fonts, palette, 1.0)?;
    }
    y += BUTTON_ROW_H + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "ProjectNode — collapsed / expanded / hover / Default project")?;
    y += CAPTION_HEIGHT;
    let node_items = || {
        vec![
            TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Next.js (:3000)")
                .with_state(InteractionState::Active),
            TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Go Gin API (:8080)"),
            TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Redis Worker"),
        ]
    };
    // Left to right: collapsed, expanded+active, hover, Default project.
    let variants: [ProjectNode; 4] = [
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "AI Inference"),
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "NextGen E-Commerce")
            .with_expanded(true)
            .with_state(InteractionState::Active),
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Infra & DevOps")
            .with_state(InteractionState::Hover),
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Default")
            .with_default_flag(true)
            .with_state(InteractionState::Hover),
    ];
    for (col, template) in variants.into_iter().enumerate() {
        let mut node = template.with_items(node_items());
        node.rect = Rect::new(CANVAS_PAD_X + col as f32 * 280.0, y, 264.0, 0.0);
        node.draw(ctx, fonts, palette, 1.0)?;
    }
    y += 200.0 + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "Sidebar — full container at 288px (mockup w-72)")?;
    y += CAPTION_HEIGHT;
    Sidebar::new(Rect::new(
        CANVAS_PAD_X,
        y,
        Sidebar::DEFAULT_WIDTH_PX,
        SIDEBAR_SAMPLE_H,
    ))
    .with_nodes(vec![
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "NextGen E-Commerce")
            .with_expanded(true)
            .with_state(InteractionState::Active)
            .with_items(node_items()),
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "AI Inference Service")
            .with_items(node_items()),
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Default")
            .with_default_flag(true)
            .with_items(node_items()),
    ])
    .draw(ctx, fonts, palette, level1, 1.0)?;
    y += SIDEBAR_SAMPLE_H + SECTION_GAP;

    // ── right side family ──
    draw_caption(ctx, fonts, palette, y, "ProjectHeader — name + rename/delete + [+ PS5][+ PS7][+ WSL]")?;
    y += CAPTION_HEIGHT;
    ProjectHeader::new(
        Rect::new(CANVAS_PAD_X, y, content_w, ProjectHeader::HEIGHT_PX),
        "NextGen E-Commerce",
    )
    .draw(ctx, fonts, palette, 1.0)?;
    y += ProjectHeader::HEIGHT_PX + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "ScaledTerminalRenderer — 0.4x / 0.5x / 0.6x")?;
    y += CAPTION_HEIGHT;
    for (col, scale) in [0.4f32, 0.5, 0.6].into_iter().enumerate() {
        ScaledTerminalRenderer::new(
            Rect::new(CANVAS_PAD_X + col as f32 * 300.0, y, 280.0, 150.0),
            scale,
        )
        .draw(ctx, fonts, palette, &sample, 1.0)?;
    }
    y += 160.0 + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "PreviewCard — idle / hover / active")?;
    y += CAPTION_HEIGHT;
    for (col, state) in [
        InteractionState::Idle,
        InteractionState::Hover,
        InteractionState::Active,
    ]
    .into_iter()
    .enumerate()
    {
        PreviewCard::new(
            Rect::new(
                CANVAS_PAD_X + col as f32 * 200.0,
                y,
                180.0,
                PreviewCard::HEIGHT_PX,
            ),
            "Next.js :3000",
        )
        .with_state(state)
        .draw(ctx, fonts, palette, &sample, level1, 1.0)?;
    }
    y += PreviewCard::HEIGHT_PX + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "PreviewCarousel — 7 cards, fit 5, scrolled to index 1")?;
    y += CAPTION_HEIGHT;
    let carousel_cards: Vec<PreviewCard> = [
        "Next.js :3000",
        "Go Gin :8080",
        "Redis Worker",
        "Postgres DB",
        "Jest Runner",
        "Stripe Webhook",
        "Storybook",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, name)| {
        let card = PreviewCard::new(Rect::new(0.0, 0.0, 0.0, 0.0), name);
        if i == 1 {
            card.with_state(InteractionState::Active)
        } else {
            card
        }
    })
    .collect();
    PreviewCarousel::new(Rect::new(CANVAS_PAD_X, y, content_w, PreviewCard::HEIGHT_PX))
        .with_cards(carousel_cards)
        .with_leftmost_index(1)
        .draw(ctx, fonts, palette, &sample, level1, 1.0)?;
    y += PreviewCard::HEIGHT_PX + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "MainTerminalContainer — full-resolution grid + TerminalGlow")?;
    y += CAPTION_HEIGHT;
    MainTerminalContainer::new(
        Rect::new(CANVAS_PAD_X, y, content_w, MAIN_TERMINAL_SAMPLE_H),
        "Next.js :3000",
    )
    .draw(ctx, fonts, palette, &sample, glow, 1.0)?;
    y += MAIN_TERMINAL_SAMPLE_H + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "Splitter — idle / hover / dragging")?;
    y += CAPTION_HEIGHT;
    let mut dragging = SplitterDragState::idle();
    dragging.begin(0.0, Sidebar::DEFAULT_WIDTH_PX);
    let splitters = [
        Splitter::new(Rect::new(CANVAS_PAD_X, y, Splitter::WIDTH_PX, 140.0)),
        Splitter::new(Rect::new(CANVAS_PAD_X + 80.0, y, Splitter::WIDTH_PX, 140.0))
            .with_state(InteractionState::Hover),
        Splitter::new(Rect::new(CANVAS_PAD_X + 160.0, y, Splitter::WIDTH_PX, 140.0))
            .with_drag(dragging),
    ];
    for s in splitters {
        s.draw(ctx, palette)?;
    }

    Ok(())
}
```

- [ ] **Step 3: `viewer/mod.rs` に登録**

Edit `crates/noriba-gallery/src/viewer/mod.rs`:

```rust
pub mod sections;
pub mod widget_sections;
pub mod window;

pub use window::run;
```

- [ ] **Step 4: `window.rs` で 2 ページを描く**

In `crates/noriba-gallery/src/viewer/window.rs`, change the canvas height in
`Viewer::new`:

```rust
            canvas_height_px: crate::viewer::sections::calculate_total_height()
                + crate::viewer::widget_sections::calculate_total_height(),
```

and, in `render`, draw the widgets page below the primitives page:

```rust
            let (cw, _) = self.client_size;
            // top_y is negated scroll so scrolling down moves content up.
            let top_y = -self.scroll_y_px;
            let _ = crate::viewer::sections::draw_primitives_page(
                ctx,
                &self.fonts,
                &self.palette,
                &self.elevation_shadows,
                cw as f32,
                top_y,
            );
            let _ = crate::viewer::widget_sections::draw_widgets_page(
                ctx,
                &self.fonts,
                &self.palette,
                &self.elevation_shadows,
                cw as f32,
                top_y + crate::viewer::sections::calculate_total_height(),
            );
```

- [ ] **Step 5: ビルド + test + fmt + clippy**

Run:
```powershell
cargo build -p noriba-gallery
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

Expected: 全部緑。

- [ ] **Step 6: 目視確認**

Run: `cargo run -p noriba-gallery`

Check, scrolling from top to bottom:
1. Primitives ページが P1 のときと変わらず出る (退行していない)
2. "Widgets (P2)" 見出しの下に 13 セクションが spec §3.3 の順で並ぶ
3. どのセクションも右端で切れていない / 次のセクションに重なっていない
4. 最下段の Splitter までスクロールできる (キャンバス高さが足りている)

If a section overlaps or scrolling stops short, fix the corresponding term in
`calculate_total_height` and re-run — that function is hand-maintained.

- [ ] **Step 7: コミット**

```powershell
git add crates/noriba-gallery/src/viewer/widget_sections.rs `
        crates/noriba-gallery/src/viewer/mod.rs `
        crates/noriba-gallery/src/viewer/sections.rs `
        crates/noriba-gallery/src/viewer/window.rs
git commit -m "feat(gallery): add Widgets showcase page to the viewer"
```

---

## Task 15: P2 完了検証 + 手動 QA ドキュメント + PR

### 目的

13 widget が spec §3.2 / §3.3 / §6 を満たしていることを検証し、洋一郎さんが
mockup と突き合わせるための QA doc を用意して、`feature/ui-reset-p2-widgets` を
main に PR する。spec §7.1 の P2 受け入れ条件は
**「全 widget が gallery で pixel-perfect マッチと洋一郎さん承認」** なので、
**PR の merge は洋一郎さんの承認が出るまで行わない**。

**Files:**
- Create: `docs/manual-qa-v0.3.0-rc.2.md`
- Modify: `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md` — §7.1 の P2 行に完了マーク

### Steps

- [ ] **Step 1: フル検証を回す**

Run:
```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace
```

Expected: 4 コマンドすべて exit code 0。1 つでも落ちたら **次に進まず** 直す。

- [ ] **Step 2: widget の網羅チェック**

Run: `cargo test -p noriba-gallery widgets::`

そのうえで spec §3.2 の 13 行と `crates/noriba-gallery/src/widgets/` の
ファイル一覧を突き合わせ、13 個すべて存在することを確認する:

`pill_button` / `icon_button` / `badge` / `sidebar_header` / `terminal_list_item` /
`project_node` / `sidebar` / `project_header` / `scaled_terminal_renderer` /
`preview_card` / `preview_carousel` / `main_terminal_container` / `splitter`

- [ ] **Step 3: QA doc を書く**

Create `docs/manual-qa-v0.3.0-rc.2.md`:

```markdown
# Manual QA — v0.3.0-rc.2 (UI Reset Phase 2: Composed Widgets)

対象: `noriba-gallery` の Widgets ページ (spec §3.2 の 13 widget)。
起動: `cargo run -p noriba-gallery` → マウスホイールで下方向にスクロール。

本フェーズでは `noriba-gui` (本体 app) に一切変更を入れていない。
`cargo run -p noriba-gui` の挙動が v0.3.0-rc.1 から変わっていないことも併せて確認する。

## 0. 前提チェック

- [ ] `cargo run -p noriba-gui` が従来どおり起動し、PowerShell セッションが使える
- [ ] `cargo run -p noriba-gallery` が起動し、Primitives ページが P1 と同じに見える

## 1. Buttons & Badges

- [ ] `PillButton` Primary / Secondary / Ghost の 3 行がある
- [ ] 各行に Idle / Hover / Pressed / Focused / Active / Disabled の 6 状態が並ぶ
- [ ] **Active 列が Idle 列と同じ見た目** — これは仕様通り。spec §6.5 の Active は
      「list item bg = ...」と list 行に限定されており、ボタンは選択対象ではない
      (`TerminalListItem` / `ProjectNode` の Active でのみ sky 系に変わる)
- [ ] すべて **pill 形状** (角が完全な半円)
- [ ] Hover は mint 系の薄いウォッシュ、Pressed はそれより濃い
- [ ] Focused に teal の枠 + 外側のハロが出ている
- [ ] Disabled が約 40% の不透明度に落ちている
- [ ] `IconButton` Ghost 行は Idle で背景なし、Filled 行は Idle でも teal-soft のチップが出る
- [ ] 右側のアイコン一覧 (edit / delete / close / chevron×3 / terminal) が
      **どれも豆腐 (□) になっていない**
- [ ] `Badge` の 1 / 10 / 999 が桁数に応じて横に伸びる、数字が中央に来ている

## 2. Sidebar family

- [ ] `SidebarHeader` に "PROJECTS" と右端の `+` ボタンがある
- [ ] ヘッダ下端に 1px の区切り線がある
- [ ] `TerminalListItem` の active だけが **sky 系の背景 + 水色の枠 + 濃い teal 文字**
- [ ] hover は mint ウォッシュ、idle は背景なし
- [ ] `ProjectNode` collapsed は chevron が右向き、expanded は下向き
- [ ] expanded の子ターミナル行が **2px の縦レール** の右にインデントして並ぶ
- [ ] hover 列にだけ赤い 🗑 が出ている
- [ ] **Default project 列には 🗑 が出ていない** (下の「判断確認」参照)
- [ ] `Sidebar` が白カード + teal の細枠 + やわらかい teal 影で、角丸が 20px
- [ ] Sidebar の中身が**カードの外にはみ出していない** (下端で切れている)

## 3. Right side family

- [ ] `ProjectHeader` にプロジェクト名 + ✎ + 🗑 + 右端に `+ PS5` `+ PS7` `+ WSL`
- [ ] 3 つの shell ボタンが右端で揃って終わっている
- [ ] `ScaledTerminalRenderer` の 0.4x / 0.5x / 0.6x で文字サイズが順に大きくなる
- [ ] どれも暗色背景 (`#0B0F17`) の上に読める文字が出ている
- [ ] `PreviewCard` の active だけ **下端に teal→sky→mint のグラデーションバー**がある
- [ ] グラデーションバーがカードの丸角からはみ出していない
- [ ] `PreviewCard` ヘッダの `✕` ボタンが**窮屈すぎないか** — Sm の IconButton (28px) が
      ヘッダ帯 (28px) を上下余白ゼロでちょうど埋める設計になっている。数値上は正しいが、
      見た目が詰まりすぎているなら `HEADER_HEIGHT_PX` を 30〜32 に上げるか、
      ✕ だけ別サイズにするかを判断してほしい (Task 10 レビューの指摘)
- [ ] active カードの枠が sky 色で 2px、idle は暗いグレー 1px
- [ ] `PreviewCarousel` に 5 枚ぴったり収まっている (6 枚目が見切れている状態ではない)
- [ ] `<` が押せない見た目 (index 1 なので `<` は有効、`>` も有効)
- [ ] カードがビューポートの外に漏れていない
- [ ] `MainTerminalContainer` の角丸が 20px、ヘッダ帯の**上端が丸い**
- [ ] セッション名が teal のピル型チップに入っている
- [ ] 窓の周囲に cyan 寄りのやわらかいグローがある
- [ ] `Splitter` の idle は点 3 つだけ、hover で薄い帯、dragging で teal の帯 + 濃い点

## 4. Design Language invariants (spec §6.7 の P2 版)

- [ ] 全ボタンが pill 形状
- [ ] 全カード / パネルの角丸が 20px
- [ ] canvas の地色が `#F4FAF8` (わずかにミント)
- [ ] Level 1 影が teal 寄り (青くない)
- [ ] ターミナル内部の暗色が `#0B0F17` (真っ黒ではない)
- [ ] Focused リングが teal 主体
- [ ] JetBrains Mono のセッション名が読みやすい

## 5. 洋一郎さんに判断してほしい項目 (P2 での設計判断)

1. **Default project の 🗑 / ✎ は「非表示」で良いか。**
   spec §3.2 #8 は非表示、spec §6.5 は「opacity 0.4 の Disabled」と書いており
   矛盾していた。P2 は非表示を採用 (絶対に有効化されないボタンはノイズのため)。
2. **SidebarHeader に背景の帯色を敷いていない。**
   mockup の `#f0fdfa` は白との差が 1% 未満で spec §6.1 に token が無く、
   最も近い `surface_mint_subtle` は明らかに濃すぎるため、1px の区切り線のみにした。
3. **ProjectHeader の shell ボタンは `IconButton` ではなく `PillButton`。**
   spec §3.2 #8 は `IconButton×3` と書きつつラベルを `[+ PS5]` 等と指定しており、
   アイコンのみでは区別できないため leading icon 付きの pill にした。
4. **ProjectHeader のプロジェクト名は `HeadlineSm` (18px)。**
   mockup は 14px bold 相当だが、spec §6.2 に 14px の太字 sans token が無い。
5. **`Palette` に `terminal_fg` (`#D1D5DB`) を追加した。**
   spec §6.1 にターミナル本文色の token が無く、ハードコード禁止の制約に抵触したため。
6. **PreviewCard の active グラデーションバーは全幅ではなく左右 16px インセット。**
   角丸 20px のカードでは全幅バーの両端が楔形に切れてしまうため。

## 6. 既知の P2 スコープ外

- マウス操作は一切効かない (P2 は静的スナップショットのみ、ルーティングは P3)
- アニメーション (hover fade / carousel translateX) は動かない (spec §4.5 は P3)
- テキストの省略記号トリミングは未実装 (長い名前は clip される)
- `noriba-gui` 本体の UI は従来のまま (spec §7.1: P0〜P2 は影響ゼロ)
```

- [ ] **Step 4: QA doc の内容で実際に目視 QA を回す**

Run: `cargo run -p noriba-gallery`

Step 3 のチェックリストを上から順に確認する。**落ちた項目は該当 widget の
タスクに戻って直し、その task の commit prefix (`fix(gallery):`) で個別に
コミットする** — QA の指摘をまとめて 1 コミットにしない。

- [ ] **Step 5: spec §7.1 に実装状況を追記**

§7.1 のテーブルは P0 / P1 完了時にも更新されていない (完了の記録は
`docs/manual-qa-v0.3.0-rc.0.md` / `-rc.1.md` の存在そのものが担っている)。
行の書式を後から変えるのではなく、**テーブルの直後に実装状況の一覧を足す**。

Edit `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md` — §7.1 の
テーブル (P5 行) の直後、`**マイグレーション戦略:**` の直前に以下を挿入する:

```markdown
**実装状況:**

| Phase | 状態 | 手動 QA |
|---|---|---|
| P0 | 完了 | [`docs/manual-qa-v0.3.0-rc.0.md`](../../manual-qa-v0.3.0-rc.0.md) |
| P1 | 完了 | [`docs/manual-qa-v0.3.0-rc.1.md`](../../manual-qa-v0.3.0-rc.1.md) |
| P2 | 完了 (2026-09-12) | [`docs/manual-qa-v0.3.0-rc.2.md`](../../manual-qa-v0.3.0-rc.2.md) |
| P3〜P5 | 未着手 | — |

```

相対パスは spec が `docs/superpowers/specs/` にあるので `../../` で `docs/` に戻る。
リンクが正しいことを確認してから次へ進む:

```powershell
Test-Path docs\manual-qa-v0.3.0-rc.0.md, docs\manual-qa-v0.3.0-rc.1.md, docs\manual-qa-v0.3.0-rc.2.md
```

Expected: `True` が 3 つ。

- [ ] **Step 6: 最終検証 + コミット**

Run:
```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Expected: 全部緑。

```powershell
git add docs/manual-qa-v0.3.0-rc.2.md `
        docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md
git commit -m "docs: add P2 manual QA checklist and mark P2 complete in the spec"
```

- [ ] **Step 7: PR を出す**

```powershell
git push -u origin feature/ui-reset-p2-widgets
gh pr create --base main --title "feat(gallery): UI Reset Phase 2 — 13 composed widgets" --body @'
## Summary

Implements spec §3.2's 13 composed widgets in `noriba-gallery`, each shown
in the gallery viewer's new Widgets page (spec §3.3). No changes to
`noriba-gui` — per spec §7.1, P0-P2 leave the shipping UI untouched.

## Widgets

PillButton, IconButton, Badge, SidebarHeader, TerminalListItem,
ProjectNode, Sidebar, ProjectHeader, ScaledTerminalRenderer, PreviewCard,
PreviewCarousel, MainTerminalContainer, Splitter.

## Design decisions needing review

See "5. 洋一郎さんに判断してほしい項目" in `docs/manual-qa-v0.3.0-rc.2.md`
— six points where the spec was ambiguous or the mockup had no matching
design token.

## Verification

- `cargo test --workspace`
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- Manual QA: `docs/manual-qa-v0.3.0-rc.2.md`
'@
```

- [ ] **Step 8: 洋一郎さんの承認を待つ**

spec §7.1 の P2 受け入れ条件は「全 widget が gallery で pixel-perfect マッチと
**洋一郎さん承認**」。`cargo run -p noriba-gallery` の画面を洋一郎さんに見て
もらい、QA doc の §5 の 6 項目に回答をもらう。

**承認が出るまで PR を merge しない。** 指摘があれば該当タスクに戻って修正し、
同じブランチに追加コミットする。
