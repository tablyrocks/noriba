//! Issue #3 Task 7: what a click on a path / URL does, end to end (resolve ->
//! probe thread -> classify -> act), with no file-system read on the UI thread.

use noriba_terminal::LinkTarget;
use noriba_viewer::link::ExternalKind;
use noriba_viewer::protocol::JumpTarget;

use crate::app::App;
use crate::state::app_state::ToastItem;
use crate::state::modal::ModalForm;

fn notices(app: &App) -> Vec<String> {
    app.toasts()
        .iter()
        .filter_map(|t| match t {
            ToastItem::Notice { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn path(text: &str, line: Option<u32>) -> LinkTarget {
    LinkTarget::Path {
        text: text.into(),
        line,
    }
}

/// An app whose terminal has `dir` as its cwd.
fn app_in(dir: &std::path::Path) -> (App, crate::state::ids::TerminalId) {
    let mut app = App::new_test_app().unwrap();
    let (tid, _fake) = app.test_seed_fake_session();
    app.test_set_terminal_cwd(tid, dir.to_str().unwrap());
    (app, tid)
}

#[test]
fn clicking_a_markdown_path_opens_the_viewer_at_its_line() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), "# a\n\nb\nc\n").unwrap();
    let (mut app, tid) = app_in(dir.path());
    app.activate_link(tid, path("a.md", Some(3)));
    app.test_wait_link_probes();
    let v = app.state().viewer.get(tid).expect("the viewer opened");
    assert_eq!(v.path, dir.path().join("a.md"));
    match &v.jump.as_ref().expect("a jump was set").target {
        JumpTarget::Lines { first, last, .. } => assert_eq!((*first, *last), (3, 3)),
        other => panic!("unexpected jump {other:?}"),
    }
    assert!(app.modal_stack().is_empty());
}

#[test]
fn clicking_a_url_asks_first() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _fake) = app.test_seed_fake_session();
    app.activate_link(tid, LinkTarget::Url("https://example.com/x".into()));
    match &app.modal_stack().last().expect("a modal").form {
        ModalForm::OpenExternal { kind, target } => {
            assert_eq!(*kind, ExternalKind::Url);
            assert_eq!(target, "https://example.com/x");
        }
        _ => panic!("expected the OpenExternal modal"),
    }
    assert!(app.window().test_opened_urls().is_empty());
    // A URL the viewer's check refuses does nothing at all.
    let depth = app.modal_stack().len();
    app.activate_link(tid, LinkTarget::Url("javascript:alert(1)".into()));
    assert_eq!(app.modal_stack().len(), depth);
}

#[test]
fn clicking_a_missing_path_shows_a_notice() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, tid) = app_in(dir.path());
    app.activate_link(tid, path("nope.md", None));
    app.test_wait_link_probes();
    let shown = dir.path().join("nope.md").display().to_string();
    assert_eq!(notices(&app), vec![format!("File not found: {shown}")]);
    assert!(app.state().viewer.get(tid).is_none());
}

#[test]
fn clicking_an_exe_shows_unsupported_and_opens_nothing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.exe"), b"MZ\0\0binary").unwrap();
    let (mut app, tid) = app_in(dir.path());
    app.activate_link(tid, path("a.exe", None));
    app.test_wait_link_probes();
    let shown = dir.path().join("a.exe").display().to_string();
    assert_eq!(
        notices(&app),
        vec![format!("This file type is not opened: {shown}")]
    );
    assert!(app.modal_stack().is_empty());
    assert!(app.state().viewer.get(tid).is_none());
}

#[test]
fn a_probe_result_for_a_closed_terminal_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.md"), "# a\n").unwrap();
    let (mut app, tid) = app_in(dir.path());
    app.activate_link(tid, path("a.md", None));
    app.activate_link(tid, path("missing.md", None));
    app.close_terminal(tid);
    app.test_wait_link_probes();
    assert!(app.modal_stack().is_empty());
    assert!(app.state().viewer.get(tid).is_none());
    assert!(notices(&app).is_empty());
}

#[test]
fn a_path_that_cannot_be_resolved_does_nothing() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _fake) = app.test_seed_fake_session();
    // No cwd, relative path.
    app.state_mut().find_terminal_mut(tid).unwrap().cwd = None;
    app.activate_link(tid, path("a.md", None));
    app.test_wait_link_probes();
    assert!(notices(&app).is_empty());
    assert!(app.modal_stack().is_empty());
}

#[cfg(target_os = "windows")]
#[test]
fn wsl_distro_is_recorded_from_the_shell_choice() {
    use crate::state::shell_choice::ShellChoice;
    let mut app = App::new_test_app().unwrap();
    let (tid, _fake) = app.test_seed_fake_session();
    let wsl = ShellChoice::Wsl {
        distribution: Some("Ubuntu".into()),
    };
    app.state_mut().find_terminal_mut(tid).unwrap().shell = wsl.clone();
    app.note_wsl_distro(tid, &wsl);
    assert_eq!(app.test_wsl_distro(tid), Some("Ubuntu"));
    app.activate_link(tid, path("/home/u/a.md", None));
    app.test_wait_link_probes();
    assert_eq!(
        notices(&app),
        vec![format!(
            "File not found: {s}{s}wsl.localhost{s}Ubuntu{s}home{s}u{s}a.md",
            s = std::path::MAIN_SEPARATOR
        )]
    );
    // The default distribution comes from the window (a test window: the seam).
    app.window()
        .test_set_wsl_default_distribution(Some("Debian".into()));
    app.note_wsl_distro(tid, &ShellChoice::Wsl { distribution: None });
    assert_eq!(app.test_wsl_distro(tid), Some("Debian"));
    // Closing the terminal forgets it.
    app.close_terminal(tid);
    assert_eq!(app.test_wsl_distro(tid), None);
}
