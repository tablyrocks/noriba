//! Pre-baked elevation shadows shared across every frame's widget draws
//! (spec §6.4). Baking a Gaussian blur per shadow is too costly to redo
//! every frame once several cards each want their own drop shadow — see
//! `noriba_gallery::primitives::elevation_shadow`'s module doc — so `App`
//! bakes once at startup (`bake_all`) and again whenever the DPI changes
//! (`App::rescale`).

use noriba_gallery::primitives::{DrawError, ElevationShadow};
use noriba_gallery::tokens::{Elevation, Radius};
use noriba_render::GraphicsDevice;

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

/// Bake every shadow the P3 widget tree needs. Must not be called between
/// `RenderSurface::begin_draw` and `end_draw` — see
/// `ElevationShadow::new_baked`'s doc — so callers only reach this from
/// `App::new` and `App::rescale`, never from inside `App::render`.
pub fn bake_all(device: &GraphicsDevice) -> Result<PhaseShadows, DrawError> {
    let corner_radius = Radius::Default.px(0.0);
    Ok(PhaseShadows {
        level1: ElevationShadow::new_baked(device, Elevation::Level1, corner_radius)?,
        level2: ElevationShadow::new_baked(device, Elevation::Level2, corner_radius)?,
        terminal_glow: ElevationShadow::new_baked(device, Elevation::TerminalGlow, corner_radius)?,
    })
}
