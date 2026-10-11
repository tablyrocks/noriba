//! v0.4.19 modal drawing, OS-neutral: the native modal window's draw
//! (`draw_modal_window`) fills its whole client area without a shadow and
//! registers the same hit regions as the inline modal; the inline modal
//! (macOS, and the Windows fallback) keeps its scrim; and a modal shown in
//! a native window adds no node to the main window's widget tree.

use std::rc::Rc;
use std::sync::Arc;

use noriba_gallery::primitives::Rect;
use noriba_gallery::tokens::Palette;
use noriba_gallery::ui_fonts::UiFonts;
use noriba_gui::animation::AnimationState;
use noriba_gui::hit_test::HitTestMap;
use noriba_gui::shadows::bake_all;
use noriba_gui::state::app_state::AppState;
use noriba_gui::state::modal::{Modal, ModalPresentation};
use noriba_gui::widget_id::WidgetId;
use noriba_gui::widget_tree::build::build_widget_tree;
use noriba_gui::widget_tree::draw::{draw_modal_window, walk_and_draw};
use noriba_gui::widget_tree::{WidgetNode, WidgetTree};
use noriba_render::{
    Bounds, DrawCmd, FakeFontLoader, RecordingCanvas, RenderError, ShadowFactory, ShadowId,
    ShadowSpec,
};

struct TestShadowFactory;
impl ShadowFactory for TestShadowFactory {
    fn create_shadow(&mut self, _spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
        Ok(ShadowId(1))
    }
}

fn fonts() -> UiFonts {
    UiFonts::new(Rc::new(FakeFontLoader::new())).expect("FakeFontLoader should register")
}

/// Draw `modal` as its native window would and return the recorded
/// commands plus the hit map.
fn draw_native(mut modal: Modal) -> (RecordingCanvas, HitTestMap, (f32, f32)) {
    let size = modal.desired_size();
    let form_view = modal.build_form_view(&[], Rect::new(0.0, 0.0, size.0, size.1));
    let mut canvas = RecordingCanvas::new(1.0);
    let mut hits = HitTestMap::new();
    draw_modal_window(
        &mut canvas,
        &fonts(),
        &Palette::for_theme(noriba_config::AppTheme::default()),
        &form_view,
        size,
        &mut hits,
    );
    (canvas, hits, size)
}

#[test]
fn a_native_modal_window_fills_its_client_area_and_draws_no_shadow() {
    let (canvas, _, (w, h)) = draw_native(Modal::new_project());
    match canvas.cmds.first().expect("commands") {
        DrawCmd::FillRect { bounds, .. } => {
            assert_eq!(bounds, &Bounds::from(Rect::new(0.0, 0.0, w, h)));
        }
        other => panic!("expected the background FillRect first, got {other:?}"),
    }
    assert!(
        !canvas
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::DrawShadow { .. })),
        "DWM draws the window's shadow"
    );
}

#[test]
fn a_native_name_entry_modal_registers_its_field_and_buttons_in_client_coordinates() {
    let (_, hits, (w, h)) = draw_native(Modal::new_project());
    assert_eq!(
        hits.rect_of(&WidgetId::ModalFrame),
        Some(Rect::new(0.0, 0.0, w, h))
    );
    for widget in [
        WidgetId::ModalTextField,
        WidgetId::ModalPasscodeField,
        WidgetId::ModalPrimaryButton,
        WidgetId::ModalSecondaryButton,
    ] {
        let rect = hits
            .rect_of(&widget)
            .unwrap_or_else(|| panic!("{widget:?} has a hit region"));
        assert!(rect.x >= 0.0 && rect.y >= 0.0 && rect.right() <= w && rect.bottom() <= h);
    }
}

#[test]
fn a_native_terminal_settings_modal_registers_both_list_scrollbars() {
    let terminal = noriba_config::settings::TerminalSettings::default();
    let fonts: Vec<String> = (0..12).map(|i| format!("Font {i:02}")).collect();
    let (_, hits, _) = draw_native(Modal::terminal_settings(&terminal, false, Arc::new(fonts)));
    for widget in [
        WidgetId::TerminalSettingsFontList,
        WidgetId::TerminalSettingsFontScrollbar,
        WidgetId::TerminalSettingsColorSchemeList,
        WidgetId::TerminalSettingsColorSchemeScrollbar,
        WidgetId::TerminalSettingsCopyOnSelect,
        WidgetId::TerminalSettingsRightClickPaste,
    ] {
        assert!(
            hits.rect_of(&widget).is_some(),
            "{widget:?} has a hit region"
        );
    }
    let bar = hits
        .rect_of(&WidgetId::TerminalSettingsFontScrollbar)
        .expect("scrollbar");
    assert_eq!(
        hits.query(bar.x + bar.width / 2.0, bar.y + bar.height / 2.0),
        Some(WidgetId::TerminalSettingsFontScrollbar),
        "the scrollbar wins over the rows under it"
    );
}

#[test]
fn an_inline_modal_still_dims_the_window_behind_a_scrim() {
    let shadows = bake_all(
        &mut TestShadowFactory,
        &Palette::for_theme(noriba_config::AppTheme::default()),
    )
    .expect("shadows bake");
    let mut hits = HitTestMap::new();
    let mut canvas = RecordingCanvas::new(1.0);
    let viewport = Rect::new(0.0, 0.0, 800.0, 600.0);
    let tree = WidgetTree {
        root_rect: viewport,
        nodes: vec![WidgetNode::Scrim {
            rect: viewport,
            opacity: 1.0,
            close_on_click: true,
        }],
    };
    walk_and_draw(
        &tree,
        &mut canvas,
        std::time::Instant::now(),
        &Palette::for_theme(noriba_config::AppTheme::default()),
        &fonts(),
        &shadows,
        &AnimationState::default(),
        None,
        &mut hits,
        true,
        None,
        false,
    );
    assert!(
        canvas
            .cmds
            .iter()
            .any(|cmd| matches!(cmd, DrawCmd::FillRect { bounds, .. } if *bounds == Bounds::from(viewport))),
        "the scrim covers the viewport: {:?}",
        canvas.cmds
    );
    assert_eq!(hits.query(10.0, 10.0), Some(WidgetId::ModalScrim));
}

fn modal_nodes(state: &mut AppState) -> usize {
    let tree = build_widget_tree(state, Rect::new(0.0, 0.0, 1280.0, 800.0), (8.0, 16.0));
    tree.nodes
        .iter()
        .filter(|n| matches!(n, WidgetNode::Scrim { .. } | WidgetNode::Modal { .. }))
        .count()
}

#[test]
fn a_modal_in_a_native_window_adds_no_node_to_the_main_widget_tree() {
    let mut state = AppState::new();
    state.modal_stack.push(Modal::new_project());
    assert_eq!(modal_nodes(&mut state), 2, "inline: scrim + modal");

    state.modal_presentation = ModalPresentation::NativeWindow;
    let caret_rect_before = state.modal_stack[0].text_field().map(|tf| tf.rect);
    assert_eq!(modal_nodes(&mut state), 0);
    assert_eq!(
        state.modal_stack[0].text_field().map(|tf| tf.rect),
        caret_rect_before,
        "the main window's layout pass leaves the modal's geometry alone"
    );
}
