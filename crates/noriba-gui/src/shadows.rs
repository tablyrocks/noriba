//! Pre-baked elevation shadows shared across every frame's widget draws
//! (spec §6.4). Baking a Gaussian blur per shadow is too costly to redo
//! every frame once several cards each want their own drop shadow — see
//! `noriba_gallery::primitives::elevation_shadow`'s module doc — so `App`
//! bakes once at startup (`bake_all`) and again whenever the DPI or the
//! app theme changes (`App::rebake_shadows`).

use noriba_gallery::primitives::ElevationShadow;
use noriba_gallery::tokens::{Elevation, Palette, Radius};
use noriba_render::{RenderError, ShadowFactory};

/// One baked shadow per elevation level the P3 widget tree uses. Every
/// card-shaped P3 widget (`Sidebar`, `MainTerminalContainer`,
/// `PreviewCard`) is built at `Radius::Default` (see each widget's
/// `RADIUS` constant), so a single bake per level covers all of them —
/// `ElevationShadow::draw` stretch-bakes the source into whatever target
/// rect it is handed.
// Fields are read from `noriba_gui::widget_tree::draw`'s dispatch
// functions, which only the lib target's `WidgetTree` consumer sees.
// `App` (bin target) only constructs/rebakes this until Task 5 wires
// `walk_and_draw` into `App::render`.
#[allow(dead_code)]
pub struct PhaseShadows {
    pub level1: ElevationShadow,
    pub level2: ElevationShadow,
    pub terminal_glow: ElevationShadow,
}

/// Bake every shadow the P3 widget tree needs through the backend's
/// `ShadowFactory`. A frame borrows the backend mutably, so this cannot
/// run mid-frame; callers reach it from `App::new` and
/// `App::rebake_shadows`. The factory dedupes by spec, so a DPI re-bake
/// returns the existing bitmaps instead of growing the store; the shadow
/// tint is part of the spec, so a theme change bakes new bitmaps (at most
/// 3 per theme, kept for the life of the backend; going back to a theme
/// reuses its bitmaps).
pub fn bake_all(
    factory: &mut dyn ShadowFactory,
    palette: &Palette,
) -> Result<PhaseShadows, RenderError> {
    let corner_radius = Radius::Default.px(0.0);
    Ok(PhaseShadows {
        level1: ElevationShadow::new_baked(factory, Elevation::Level1, corner_radius, palette)?,
        level2: ElevationShadow::new_baked(factory, Elevation::Level2, corner_radius, palette)?,
        terminal_glow: ElevationShadow::new_baked(
            factory,
            Elevation::TerminalGlow,
            corner_radius,
            palette,
        )?,
    })
}
