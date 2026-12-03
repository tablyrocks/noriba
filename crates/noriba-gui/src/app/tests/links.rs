//! Issue #3 Task 7: what a click on a path / URL does, end to end (resolve ->
//! probe thread -> classify -> act), with no file-system read on the UI thread.

use noriba_terminal::LinkTarget;
use noriba_viewer::link::{ExternalKind, canonical_link_path};
use noriba_viewer::protocol::JumpTarget;

use crate::app::App;
use crate::state::modal::ModalForm;

fn notices(app: &App) -> Vec<String> {
    app.state()
        .active_notice
        .iter()
        .map(|n| n.text.clone())
        .collect()
}

fn path(text: &str, line: Option<u32>) -> LinkTarget {
    LinkTarget::Path {
        text: text.into(),
        line,
    }
}

/// The path a probe reports for an existing `p` (symlinks resolved).
fn canonical(p: &std::path::Path) -> std::path::PathBuf {
    canonical_link_path(p).expect("an existing path")
}

fn open_external_count(app: &App) -> usize {
    app.modal_stack()
        .iter()
        .filter(|m| matches!(m.form, ModalForm::OpenExternal { .. }))
        .count()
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
    assert_eq!(v.path, canonical(&dir.path().join("a.md")));
    match &v.jump.as_ref().expect("a jump was set").target {
        JumpTarget::Lines { first, last, .. } => assert_eq!((*first, *last), (3, 3)),
        other => panic!("unexpected jump {other:?}"),
    }
    assert!(app.modal_stack().is_empty());
}

#[test]
fn clicking_an_image_path_opens_the_viewer_without_asking_and_drops_the_line() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.png"), b"\x89PNG").unwrap();
    let (mut app, tid) = app_in(dir.path());
    app.activate_link(tid, path("a.png", Some(12)));
    app.test_wait_link_probes();
    assert_eq!(open_external_count(&app), 0);
    assert!(app.modal_stack().is_empty());
    let v = app.state().viewer.get(tid).expect("the viewer opened");
    assert_eq!(v.path, canonical(&dir.path().join("a.png")));
    assert!(v.jump.is_none(), "an image has no line to jump to");
}

#[test]
fn clicking_a_url_asks_first() {
    let mut app = App::new_test_app().unwrap();
    // #169: noriba's own browser is the default; the OS-browser route asks.
    app.settings.browser.open_links_in = noriba_config::browser::OpenLinksIn::System;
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
    let shown = canonical(&dir.path().join("a.exe")).display().to_string();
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

#[test]
fn two_quick_clicks_on_a_path_open_one_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.zip"), b"PK\x03\x04\0\0zip").unwrap();
    let (mut app, tid) = app_in(dir.path());
    app.activate_link(tid, path("a.zip", None));
    app.activate_link(tid, path("a.zip", None));
    app.test_wait_link_probes();
    assert_eq!(open_external_count(&app), 1);
    // A click whose probe lands while the same confirmation is up adds none.
    app.activate_link(tid, path("a.zip", None));
    app.test_wait_link_probes();
    assert_eq!(open_external_count(&app), 1);
}

#[test]
fn two_clicks_on_a_url_open_one_confirmation() {
    let mut app = App::new_test_app().unwrap();
    app.settings.browser.open_links_in = noriba_config::browser::OpenLinksIn::System;
    let (tid, _fake) = app.test_seed_fake_session();
    app.activate_link(tid, LinkTarget::Url("https://example.com/x".into()));
    app.activate_link(tid, LinkTarget::Url("https://example.com/x".into()));
    assert_eq!(open_external_count(&app), 1);
}

#[test]
fn a_click_while_the_same_confirmation_is_closing_opens_a_new_one() {
    let mut app = App::new_test_app().unwrap();
    app.settings.browser.open_links_in = noriba_config::browser::OpenLinksIn::System;
    let (tid, _fake) = app.test_seed_fake_session();
    app.activate_link(tid, LinkTarget::Url("https://example.com/x".into()));
    // The confirmation is dismissed: it stays on the stack while it fades.
    app.close_top_modal_cancel();
    assert!(matches!(
        app.modal_stack()
            .last()
            .expect("the closing modal")
            .animation,
        crate::state::modal::ModalAnimation::Closing { .. }
    ));
    // Clicking the same link again during the fade asks again.
    app.activate_link(tid, LinkTarget::Url("https://example.com/x".into()));
    let top = app.modal_stack().last().expect("a modal");
    assert!(
        matches!(&top.form, ModalForm::OpenExternal { target, .. } if target == "https://example.com/x"),
        "expected a new OpenExternal confirmation on top"
    );
    assert!(!matches!(
        top.animation,
        crate::state::modal::ModalAnimation::Closing { .. }
    ));
}

#[test]
fn a_url_hiding_its_host_is_refused() {
    let mut app = App::new_test_app().unwrap();
    let (tid, _fake) = app.test_seed_fake_session();
    let padded = format!(
        "https://www.google.com%2F{}@evil.example/x",
        "a".repeat(160)
    );
    for url in [
        padded.as_str(),
        "https://user:pw@a.example/",
        "https://a.example/\u{202E}gpj.exe",
        "https://a\u{200B}.example/",
    ] {
        app.activate_link(tid, LinkTarget::Url(url.into()));
        assert!(app.modal_stack().is_empty(), "{url:?}");
    }
}

/// Makes `link -> target`; `false` (and a message) when this host does not
/// allow it (Windows without the symlink privilege / developer mode).
fn symlink_file(target: &std::path::Path, link: &std::path::Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    match made {
        Ok(()) => true,
        Err(e) => {
            eprintln!("skipped: cannot create a symlink here ({e})");
            false
        }
    }
}

#[test]
fn a_symlink_is_confirmed_and_opened_as_its_target() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    std::fs::write(d.join("payload"), b"\xcf\xfa\xed\xfe\0\0binary").unwrap();
    std::fs::write(d.join("real.mp4"), b"\0\0\0\x18ftypmp42").unwrap();
    if !symlink_file(&d.join("payload"), &d.join("demo.mp4"))
        || !symlink_file(&d.join("real.mp4"), &d.join("clip.bin"))
    {
        return;
    }
    let (mut app, tid) = app_in(d);
    // A program behind an allowlisted name is refused under its real name.
    app.activate_link(tid, path("demo.mp4", None));
    app.test_wait_link_probes();
    let payload = canonical(&d.join("payload")).display().to_string();
    assert_eq!(
        notices(&app),
        vec![format!("This file type is not opened: {payload}")]
    );
    assert!(app.modal_stack().is_empty());
    // An allowlisted target is confirmed, shown and opened by its real path.
    app.activate_link(tid, path("clip.bin", None));
    app.test_wait_link_probes();
    let real = canonical(&d.join("real.mp4"));
    match &app.modal_stack().last().expect("a confirmation").form {
        ModalForm::OpenExternal { kind, target } => {
            assert_eq!(*kind, ExternalKind::File);
            assert_eq!(*target, real.display().to_string());
        }
        _ => panic!("expected the OpenExternal modal"),
    }
    // The Windows test window records what `open_path` received.
    #[cfg(target_os = "windows")]
    {
        app.state_mut().modal_stack.last_mut().unwrap().focus_next();
        app.confirm_top_modal();
        for _ in 0..200 {
            app.drive_modal_animation();
            if app.modal_stack().is_empty() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(app.window().test_opened_paths(), vec![real]);
    }
}

#[test]
fn activating_a_tilde_link_resolves_against_app_home_dir() {
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join("notes.md"), "# notes\n").unwrap();
    // The cwd is elsewhere so only the home can find the file.
    let cwd = tempfile::tempdir().unwrap();
    let (mut app, tid) = app_in(cwd.path());
    app.home_dir = Some(home.path().to_path_buf());
    app.activate_link(tid, path("~/notes.md", None));
    app.test_wait_link_probes();
    let v = app.state().viewer.get(tid).expect("the viewer opened");
    assert_eq!(v.path, canonical(&home.path().join("notes.md")));
    assert!(notices(&app).is_empty());
}

#[test]
fn activating_a_tilde_link_with_no_known_home_does_nothing() {
    let cwd = tempfile::tempdir().unwrap();
    std::fs::write(cwd.path().join("notes.md"), "# notes\n").unwrap();
    let (mut app, tid) = app_in(cwd.path());
    app.home_dir = None;
    app.activate_link(tid, path("~/notes.md", None));
    app.test_wait_link_probes();
    assert!(app.state().viewer.get(tid).is_none());
    assert!(notices(&app).is_empty());
    assert!(app.modal_stack().is_empty());
}

#[test]
fn activating_a_tilde_link_in_wsl_is_ignored_when_home_is_unknown() {
    use crate::state::shell_choice::ShellChoice;
    // The host home must never stand in for the Linux home of a WSL session,
    // even one shaped like a Linux path (it would become a WSL UNC path).
    let mut app = App::new_test_app().unwrap();
    let (tid, _fake) = app.test_seed_fake_session();
    app.home_dir = Some(std::path::PathBuf::from("/home/u"));
    let wsl = ShellChoice::Wsl {
        distribution: Some("Ubuntu".into()),
    };
    app.state_mut().find_terminal_mut(tid).unwrap().shell = wsl.clone();
    app.note_wsl_distro(tid, &wsl);
    app.test_set_terminal_cwd(tid, "/home/u");
    app.activate_link(tid, path("~/notes.md", None));
    app.test_wait_link_probes();
    assert!(app.state().viewer.get(tid).is_none());
    assert!(notices(&app).is_empty());
    assert!(app.modal_stack().is_empty());
}
