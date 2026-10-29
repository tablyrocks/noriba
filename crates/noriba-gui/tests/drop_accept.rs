//! v0.5.0-mac.4 (spec §4-1): `App::drop_would_accept` answers the drop
//! gate without side effects (macOS `draggingEntered:` / `draggingUpdated:`
//! feedback), and `App::on_drop_files` quotes with `DropQuoting::current()`.
//! Runs on both OSes against a headless test `App` with a `FakePty` session.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use noriba_gui::app::App;
use noriba_gui::state::modal::Modal;
use noriba_gui::widget_id::WidgetId;
use noriba_pty::FakePty;

/// A test app with one active FakePty-backed terminal and one rendered
/// frame, so `main_terminal_body_rect` (the gate's geometry) exists.
fn rendered_app() -> (App, Arc<Mutex<FakePty>>) {
    let mut app = App::new_test_app().expect("test app");
    let (_tid, fake) = app.test_seed_fake_session();
    let _ = app.render();
    (app, fake)
}

/// The centre of the main terminal body, in client physical px.
fn body_center_px(app: &App) -> (i32, i32) {
    let r = app
        .main_terminal_body_rect()
        .expect("body rect after the first frame");
    let s = app.present_scale();
    (
        ((r.x + r.width / 2.0) * s) as i32,
        ((r.y + r.height / 2.0) * s) as i32,
    )
}

fn outgoing(fake: &Mutex<FakePty>) -> Vec<u8> {
    fake.lock().unwrap().outgoing().to_vec()
}

#[test]
fn drop_would_accept_inside_main_terminal_body() {
    let (app, _fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    assert!(app.drop_would_accept(x, y));
}

#[test]
fn drop_would_accept_rejects_outside_main_terminal_body() {
    let (app, _fake) = rendered_app();
    // The window's top-left corner is padding / sidebar, never the body.
    assert!(!app.drop_would_accept(0, 0));
}

#[test]
fn drop_would_accept_rejects_while_a_modal_is_open() {
    let (mut app, _fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    app.push_modal(Modal::new_project());
    assert!(!app.drop_would_accept(x, y));
}

#[test]
fn drop_would_accept_rejects_without_an_active_terminal() {
    let mut app = App::new_test_app().expect("test app");
    let _ = app.render();
    assert!(app.main_terminal_body_rect().is_none());
    assert!(!app.drop_would_accept(400, 300));
}

#[test]
fn drop_would_accept_has_no_side_effects() {
    let (app, fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    for _ in 0..3 {
        let _ = app.drop_would_accept(x, y);
    }
    assert!(outgoing(&fake).is_empty());
    assert!(app.modal_stack().is_empty());
}

#[test]
fn on_drop_files_sends_plain_path_verbatim() {
    let (mut app, fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    app.on_drop_files(vec![PathBuf::from("/tmp/plain.txt")], x, y);
    assert_eq!(outgoing(&fake), b"/tmp/plain.txt");
}

#[test]
fn on_drop_files_outside_body_sends_nothing() {
    let (mut app, fake) = rendered_app();
    app.on_drop_files(vec![PathBuf::from("/tmp/plain.txt")], 0, 0);
    assert!(outgoing(&fake).is_empty());
}

#[cfg(target_os = "macos")]
#[test]
fn on_drop_files_uses_backslash_quoting_on_macos() {
    let (mut app, fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    app.on_drop_files(
        vec![PathBuf::from("/tmp/a b.txt"), PathBuf::from("/tmp/it's")],
        x,
        y,
    );
    assert_eq!(outgoing(&fake), b"/tmp/a\\ b.txt /tmp/it\\'s");
}

#[cfg(target_os = "windows")]
#[test]
fn on_drop_files_keeps_double_quote_form_on_windows() {
    let (mut app, fake) = rendered_app();
    let (x, y) = body_center_px(&app);
    app.on_drop_files(vec![PathBuf::from("C:\\a b.txt")], x, y);
    assert_eq!(outgoing(&fake), b"\"C:\\a b.txt\"");
}

// ---- MENU-006: a drop arrives as one bracketed paste, never with Enter -----

#[test]
fn drop_into_a_bracketed_paste_app_is_one_wrapped_paste_without_enter() {
    let (mut app, fake) = rendered_app();
    fake.lock().unwrap().push_incoming(b"\x1b[?2004h");
    app.test_pump_all_sessions();
    let (x, y) = body_center_px(&app);

    app.on_drop_files(vec![PathBuf::from("/tmp/a b.txt")], x, y);

    let sent = outgoing(&fake);
    assert!(sent.starts_with(b"\x1b[200~"), "opens the paste: {sent:?}");
    assert!(sent.ends_with(b"\x1b[201~"), "closes the paste: {sent:?}");
    let inner = &sent[6..sent.len() - 6];
    assert!(!inner.is_empty(), "the path sits between the markers");
    assert!(
        !inner.contains(&b'\r') && !inner.contains(&b'\n'),
        "no Enter is sent: {sent:?}"
    );
}

// ---- MENU-010: the drop gate accepts the terminal body and nothing else ----

/// Which panel a widget belongs to, for the three regions the QA item names.
fn panel_of(id: &WidgetId) -> Option<&'static str> {
    match id {
        WidgetId::Sidebar
        | WidgetId::SidebarProject(_)
        | WidgetId::TerminalListItem(_)
        | WidgetId::NewProjectButton
        | WidgetId::SidebarCollapseButton
        | WidgetId::SidebarExpandButton => Some("Sidebar"),
        WidgetId::PreviewCarousel | WidgetId::PreviewCard(_) => Some("PreviewCarousel"),
        WidgetId::ProjectHeader | WidgetId::NewTerminalButton => Some("ProjectHeaderBar"),
        _ => None,
    }
}

#[test]
fn drops_over_the_sidebar_carousel_and_header_are_refused_and_send_nothing() {
    let (mut app, fake) = rendered_app();
    // #139: one row shows no carousel, so a second terminal brings it.
    app.test_seed_fake_session_inactive();
    let _ = app.render();
    let scale = app.present_scale();
    let body = app.main_terminal_body_rect().expect("body rect");
    let mut first_point: std::collections::BTreeMap<&str, (i32, i32)> = Default::default();

    // Scan the whole client area: only the body accepts a drop.
    for py in (0..600).step_by(6) {
        for px in (0..800).step_by(6) {
            let (dx, dy) = (px as f32 / scale, py as f32 / scale);
            let in_body = dx >= body.x
                && dx < body.x + body.width
                && dy >= body.y
                && dy < body.y + body.height;
            assert_eq!(
                app.drop_would_accept(px, py),
                in_body,
                "drop gate at ({px}, {py})"
            );
            if let Some(panel) = app.hit_test_at(dx, dy).as_ref().and_then(panel_of) {
                first_point.entry(panel).or_insert((px, py));
            }
        }
    }

    for panel in ["Sidebar", "PreviewCarousel", "ProjectHeaderBar"] {
        let (x, y) = *first_point
            .get(panel)
            .unwrap_or_else(|| panic!("the scan found no point over the {panel}"));
        assert!(!app.drop_would_accept(x, y), "{panel} must refuse");
        app.on_drop_files(vec![PathBuf::from("/tmp/plain.txt")], x, y);
        assert!(outgoing(&fake).is_empty(), "{panel} drop sent bytes");
    }
}

// ---- MENU-013: Windows drop into a WSL terminal translates the path --------

#[cfg(target_os = "windows")]
#[test]
fn on_drop_files_translates_to_a_quoted_mnt_path_for_wsl_when_enabled() {
    use noriba_gui::state::shell_choice::ShellChoice;

    let (mut app, fake) = rendered_app();
    app.settings.drag_drop.wsl_translate_paths = true;
    let active = app.state().active_terminal.expect("active terminal");
    for project in app.state_mut().projects.iter_mut() {
        for t in project.terminals.iter_mut().filter(|t| t.id == active) {
            t.shell = ShellChoice::Wsl { distribution: None };
        }
    }
    let (x, y) = body_center_px(&app);

    app.on_drop_files(vec![PathBuf::from("C:\\tmp\\my file.txt")], x, y);

    assert_eq!(outgoing(&fake), b"\"/mnt/c/tmp/my file.txt\"");
}
