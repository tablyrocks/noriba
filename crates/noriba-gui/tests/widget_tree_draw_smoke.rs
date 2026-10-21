//! End-to-end smoke test for the widget-tree draw pipeline, on every OS
//! (`widget_tree::draw` was ungated ahead of the mac.3 GUI-core work —
//! see `crates/noriba-gui/src/widget_tree/mod.rs`). Builds a real
//! `WidgetTree` from a seeded `AppState`, draws it through
//! `walk_and_draw` into a `RecordingCanvas`, and checks the draw walk
//! produced output and the resulting `HitTestMap` resolves a click over
//! the sidebar — all without a real render backend or device.

use std::rc::Rc;
use std::time::Instant;

use noriba_gallery::primitives::Rect;
use noriba_gallery::tokens::Palette;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_render::{
    FakeFontLoader, RecordingCanvas, RenderError, ShadowFactory, ShadowId, ShadowSpec,
};

use noriba_gui::animation::AnimationState;
use noriba_gui::hit_test::HitTestMap;
use noriba_gui::shadows::bake_all;
use noriba_gui::state::app_state::AppState;
use noriba_gui::widget_id::WidgetId;
use noriba_gui::widget_tree::build::build_widget_tree;
use noriba_gui::widget_tree::draw::walk_and_draw;

/// Hands out sequential ids without baking anything real — same shape as
/// the `RecordingFactory` in `noriba-gallery`'s `elevation_shadow` tests.
struct TestShadowFactory(u32);

impl ShadowFactory for TestShadowFactory {
    fn create_shadow(&mut self, _spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
        self.0 += 1;
        Ok(ShadowId(self.0))
    }
}

#[test]
fn widget_tree_draws_and_hit_tests_sidebar() {
    let (mut state, _pid) = AppState::seeded();
    let viewport = Rect::new(0.0, 0.0, 1280.0, 800.0);
    let tree = build_widget_tree(&mut state, viewport, (8.0, 16.0));

    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new()))
        .expect("FakeFontLoader never fails to register");
    let palette = Palette::for_theme(noriba_config::AppTheme::default());
    let animations = AnimationState::new();
    let mut factory = TestShadowFactory(0);
    let shadows = bake_all(&mut factory, &palette).expect("TestShadowFactory never fails");

    let mut canvas = RecordingCanvas::new(2.0);
    let mut hits = HitTestMap::new();
    walk_and_draw(
        &tree,
        &mut canvas,
        Instant::now(),
        &palette,
        &fonts,
        &shadows,
        &animations,
        None,
        &mut hits,
        false,
        None,
        false,
    );

    assert!(
        !canvas.cmds.is_empty(),
        "walk_and_draw should have recorded at least one draw command"
    );
    // The sidebar spans (0,0) to (sidebar_width, viewport height). Its rail
    // (left 48px) holds the tile and the bottom buttons; the seeded project
    // has no terminal, so the panel right of it is empty — only the card's
    // own background hit remains there.
    assert_eq!(hits.query(200.0, 400.0), Some(WidgetId::Sidebar));
    assert_eq!(
        hits.query(10.0, 780.0),
        Some(WidgetId::SidebarCollapseButton)
    );
}
