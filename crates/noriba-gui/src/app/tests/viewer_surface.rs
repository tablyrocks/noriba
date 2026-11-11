use crate::app::App;
use crate::dispatch::WidgetAction;
use crate::widget_id::WidgetId;

fn app_with_viewer() -> (App, crate::state::ids::TerminalId) {
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.test_state_mut()
        .viewer
        .open(tid, "/w/a.md".into(), true);
    (app, tid)
}

#[test]
fn surface_is_declared_only_for_the_active_terminals_viewer() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    app.test_disable_viewer_watch();
    let tid = app.test_seed_active_terminal();
    app.render().unwrap();
    assert!(app.window().test_viewer_surface().is_none());
    app.test_state_mut()
        .viewer
        .open(tid, "/w/a.md".into(), true);
    app.render().unwrap();
    let s = app.window().test_viewer_surface().unwrap();
    assert_eq!(s.terminal, tid);
    assert!(s.visible);
    assert_eq!(
        s.body_rect_dip,
        app.test_widget_rect(&WidgetId::ViewerBody(tid)).unwrap()
    );
}

#[test]
fn an_inline_modal_hides_the_surface() {
    let _guard = super::viewer_test_guard();
    let (mut app, _tid) = app_with_viewer();
    app.test_force_inline_modals();
    app.render().unwrap();
    assert!(app.window().test_viewer_surface().unwrap().visible);
    app.dispatch(WidgetAction::NewProject);
    app.render().unwrap();
    assert!(!app.window().test_viewer_surface().unwrap().visible);
}

#[test]
fn changing_the_color_scheme_changes_the_theme_without_a_new_doc_version() {
    let _guard = super::viewer_test_guard();
    let (mut app, _tid) = app_with_viewer();
    app.test_set_color_scheme("one-half-dark");
    app.render().unwrap();
    let before = app.window().test_viewer_surface().unwrap();
    app.test_set_color_scheme("one-half-light");
    app.render().unwrap();
    let after = app.window().test_viewer_surface().unwrap();
    assert_eq!(after.doc_version, before.doc_version);
    assert!(before.theme.dark && !after.theme.dark);
    assert_ne!(before.theme.vars, after.theme.vars);
}

/// Changing the terminal font in Terminal Settings re-themes the page at
/// once (size and monospace family), without a new document version.
#[test]
fn changing_the_terminal_font_changes_the_page_font_without_a_new_doc_version() {
    let _guard = super::viewer_test_guard();
    let (mut app, _tid) = app_with_viewer();
    app.render().unwrap();
    let before = app.window().test_viewer_surface().unwrap();
    let mut t = app.settings().terminal.clone();
    t.font.size = 20.0;
    t.font.family = "Consolas".into();
    let wsl = app.settings().drag_drop.wsl_translate_paths;
    app.confirm_terminal_settings(t, wsl);
    app.render().unwrap();
    let after = app.window().test_viewer_surface().unwrap();
    assert_eq!(after.doc_version, before.doc_version);
    let get = |s: &crate::viewer::surface::ViewerSurfaceSpec, k: &str| {
        s.theme
            .vars
            .iter()
            .find(|(n, _)| *n == k)
            .map(|(_, v)| v.clone())
    };
    assert_eq!(get(&after, "--font-size").as_deref(), Some("20px"));
    assert!(
        get(&after, "--mono-font")
            .unwrap()
            .starts_with("\"Consolas\"")
    );
}

#[test]
fn copy_request_status_and_focus_are_declared() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_viewer();
    app.render().unwrap();
    let s = app.window().test_viewer_surface().unwrap();
    assert_eq!(s.copy_request, 0);
    assert_eq!(s.status_text, None);
    assert!(!s.focus);
    app.set_viewer_focused(true);
    app.test_state_mut().viewer.get_mut(tid).unwrap().status =
        crate::viewer::state::DocStatus::NotFound;
    app.on_viewer_message(r#"{"kind":"select-done"}"#);
    app.render().unwrap();
    let s = app.window().test_viewer_surface().unwrap();
    assert!(s.focus);
    assert_eq!(s.status_text.as_deref(), Some("Not found"));
}

#[test]
fn page_ready_makes_the_next_declaration_resend_the_document() {
    let _guard = super::viewer_test_guard();
    let (mut app, tid) = app_with_viewer();
    let v = app.state().viewer.get(tid).unwrap().version;
    app.render().unwrap();
    assert_eq!(app.window().test_viewer_pushed(), Some((tid, v)));
    app.on_viewer_message(r#"{"kind":"ready"}"#);
    assert_eq!(app.window().test_viewer_pushed(), None);
    app.render().unwrap();
    assert_eq!(app.window().test_viewer_pushed(), Some((tid, v)));
}

#[test]
fn the_surface_carries_the_document_folder_and_the_scale() {
    let _guard = super::viewer_test_guard();
    let (mut app, _tid) = app_with_viewer();
    app.render().unwrap();
    let s = app.window().test_viewer_surface().unwrap();
    assert_eq!(
        s.doc_dir.as_deref(),
        std::path::Path::new("/w/a.md").parent()
    );
    assert_eq!(s.scale, app.present_scale());
    assert!(s.scale > 0.0);
}

#[test]
fn a_platform_error_replaces_the_body_status() {
    let _guard = super::viewer_test_guard();
    let mut app = App::new_test_app().unwrap();
    let tid = app.test_seed_active_terminal();
    let tmp = tempfile::tempdir().unwrap();
    let doc = tmp.path().join("a.md");
    std::fs::write(&doc, "x").unwrap();
    app.open_viewer(tid, doc);
    app.set_viewer_platform_error(Some("WebView2 Runtime is required".into()));
    app.render().unwrap();
    assert_eq!(
        app.test_viewer_header_status().as_deref(),
        Some("WebView2 Runtime is required")
    );
    assert_eq!(
        app.window()
            .test_viewer_surface()
            .and_then(|s| s.status_text)
            .as_deref(),
        Some("WebView2 Runtime is required"),
        "the declared surface carries the same text"
    );
    app.on_viewer_webview_created();
    app.render().unwrap();
    assert_eq!(app.test_viewer_header_status(), None);
}

/// Gate 2 C-I1: the toast overlay presents only when what it shows changed
/// (toasts added or removed, a resize); an idle frame or one without toasts
/// leaves its last frame up, and the toast stays a hit target throughout.
#[cfg(target_os = "windows")]
#[test]
fn the_overlay_presents_only_when_its_toasts_change() {
    let _guard = super::viewer_test_guard();
    use crate::widget_id::ToastKind;
    let (mut app, tid) = app_with_viewer();
    app.on_viewer_webview_created();
    app.render().unwrap();
    let count = |app: &App| app.test_overlay_present_count().expect("an overlay");
    let first = count(&app);
    app.render().unwrap();
    app.render().unwrap();
    assert_eq!(count(&app), first, "idle frames without toasts");
    app.test_push_completion_toast(tid);
    app.render().unwrap();
    assert_eq!(count(&app), first + 1, "a new toast is drawn");
    let card = WidgetId::ToastCard(tid, ToastKind::Completion);
    assert!(app.test_widget_rect(&card).is_some());
    app.render().unwrap();
    assert_eq!(count(&app), first + 1, "the toast is unchanged");
    assert!(
        app.test_widget_rect(&card).is_some(),
        "a skipped overlay frame keeps the toast's hit target"
    );
    app.resize(1300, 820);
    app.render().unwrap();
    assert_eq!(count(&app), first + 2, "a resize redraws it");
    app.test_state_mut().completion_toasts.clear();
    app.render().unwrap();
    assert_eq!(count(&app), first + 3, "the dismissed toast is cleared");
    assert!(app.test_widget_rect(&card).is_none());
    app.render().unwrap();
    assert_eq!(count(&app), first + 3);
}
