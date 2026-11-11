use crate::app::App;
use crate::dispatch::WidgetAction;
use crate::viewer::state::ViewMode;
use crate::widget_id::WidgetId;
use noriba_viewer::quote::CopyFormat;

fn app_with_viewer() -> (App, crate::state::ids::TerminalId) {
    app_with_viewer_on("/w/a.md")
}

fn app_with_viewer_on(path: &str) -> (App, crate::state::ids::TerminalId) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .viewer
        .open(tid, std::path::PathBuf::from(path), true);
    // Wide enough that every header control fits.
    app.resize(1600, 900);
    app.render().expect("render");
    (app, tid)
}

#[test]
fn header_clicks_switch_mode_copy_format_and_close() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_viewer();
    app.dispatch(WidgetAction::ViewerSetMode(tid, ViewMode::Raw));
    assert_eq!(app.state().viewer.get(tid).unwrap().mode, ViewMode::Raw);
    app.dispatch(WidgetAction::ViewerSetCopyFormat(CopyFormat::Plain));
    assert_eq!(
        app.settings().viewer.copy_format,
        noriba_config::settings::PersistedCopyFormat::Plain
    );
    assert_eq!(app.state().viewer.copy_format, CopyFormat::Plain);
    app.dispatch(WidgetAction::ViewerFocusBody);
    assert!(app.state().viewer.focused);
    app.dispatch(WidgetAction::ViewerClose(tid));
    assert!(app.state().viewer.get(tid).is_none());
    assert!(!app.state().viewer.focused);
    app.test_layout_frame();
    assert!(app.test_viewer_split().is_none());
}

#[test]
fn the_header_hit_map_has_the_segments_and_close() {
    let _guard = super::viewer_test_guard();
    let (app, tid) = app_with_viewer();
    for id in [
        WidgetId::ViewerModeSegment(tid, 1),
        WidgetId::ViewerCopySegment(tid, 1),
        WidgetId::ViewerClose(tid),
        WidgetId::ViewerBody(tid),
    ] {
        assert!(app.test_widget_rect(&id).is_some(), "{id:?}");
    }
}

#[test]
fn segment_ids_resolve_to_actions() {
    use crate::dispatch::{ClickCtx, widget_id_to_action};
    let tid = crate::state::ids::TerminalId::new();
    let ctx = ClickCtx {
        button: crate::dispatch::MouseButton::Left,
        click_count: 1,
        mods: 0,
    };
    let a = |id| widget_id_to_action(id, 0.0, 0.0, None, &ctx);
    assert_eq!(
        a(WidgetId::ViewerModeSegment(tid, 0)),
        Some(WidgetAction::ViewerSetMode(tid, ViewMode::Preview))
    );
    assert_eq!(
        a(WidgetId::ViewerModeSegment(tid, 1)),
        Some(WidgetAction::ViewerSetMode(tid, ViewMode::Raw))
    );
    assert_eq!(
        a(WidgetId::ViewerCopySegment(tid, 0)),
        Some(WidgetAction::ViewerSetCopyFormat(CopyFormat::Quote))
    );
    assert_eq!(
        a(WidgetId::ViewerClose(tid)),
        Some(WidgetAction::ViewerClose(tid))
    );
    assert_eq!(
        a(WidgetId::ViewerBody(tid)),
        Some(WidgetAction::ViewerFocusBody)
    );
}

#[test]
fn a_pdf_header_has_the_copy_segments_and_no_mode_segments() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .viewer
        .open(tid, std::path::PathBuf::from("/w/report.pdf"), true);
    app.resize(1600, 900);
    app.render().expect("render");
    assert!(
        app.test_widget_rect(&WidgetId::ViewerCopySegment(tid, 0))
            .is_some()
    );
    assert!(
        app.test_widget_rect(&WidgetId::ViewerModeSegment(tid, 0))
            .is_none(),
        "no Preview | Raw for a PDF"
    );
}

#[test]
fn a_code_header_has_the_copy_segments_and_no_mode_segments() {
    let _guard = super::viewer_test_guard();
    let (app, tid) = app_with_viewer_on("/w/main.rs");
    assert!(
        app.test_widget_rect(&WidgetId::ViewerModeSegment(tid, 1))
            .is_none()
    );
    assert!(
        app.test_widget_rect(&WidgetId::ViewerCopySegment(tid, 1))
            .is_some()
    );
    let view = app.test_viewer_header_view(tid).expect("header");
    assert_eq!(view.language.as_deref(), Some("Rust"));
    assert_eq!(view.kind, Some(noriba_viewer::resolve::DocumentKind::Code));
}

#[test]
fn an_image_header_shows_the_label_and_the_zoom_instead_of_the_mode_segments() {
    let _guard = super::viewer_test_guard();
    use crate::viewer::state::ImageView;
    use noriba_viewer::resolve::DocumentKind;
    let (mut app, tid) = app_with_viewer_on("/w/diagram.png");
    assert!(
        app.test_widget_rect(&WidgetId::ViewerModeSegment(tid, 0))
            .is_none()
    );
    let view = app.test_viewer_header_view(tid).expect("header");
    assert_eq!(
        (view.kind, view.language.as_deref()),
        (Some(DocumentKind::Image), Some("PNG"))
    );
    app.test_state_mut().viewer.get_mut(tid).unwrap().image_view = Some(ImageView {
        width: 10,
        height: 5,
        zoom: Some(0.75),
        x_ratio: 0.0,
        y_ratio: 0.0,
    });
    app.render().expect("render");
    assert_eq!(
        app.test_viewer_header_view(tid)
            .unwrap()
            .language
            .as_deref(),
        Some("PNG 75%")
    );
}
