//! v0.5.14: the controller hold seam the controller-queued exit role relies
//! on (`viewer_exit_windows.rs`, VIEW-043). A fast browser process can
//! complete `CreateCoreWebView2Controller` inside the call, so the same
//! flush would apply the result; held, it stays queued through every pump,
//! and released, it is applied into a ready WebView.
#![cfg(target_os = "windows")]

#[path = "support/webview_fixture.rs"]
mod fixture;

use fixture::Fixture;

#[test]
fn a_held_controller_stays_queued_and_its_release_makes_the_webview_ready() {
    let mut f = Fixture::open_file_without_waiting("a.md", b"# held\n");
    f.window.test_viewer_hold_controller();
    f.until("the controller's result queued", |f| {
        f.window.test_viewer_internal_pending() > 0 && f.window.test_viewer_awaiting_controller()
    });
    // Frames and WM_NORIBA_VIEWER keep running; the hold holds.
    let mut pumps = 0;
    f.until("twenty more pumps", |f| {
        assert_eq!(f.window.test_viewer_phase(), "creating");
        assert!(f.window.test_viewer_awaiting_controller());
        assert!(f.window.test_viewer_internal_pending() > 0);
        pumps += 1;
        pumps >= 20
    });
    f.window.test_viewer_release_controller();
    f.until("WebView2 ready after the release", |f| {
        f.window.test_viewer_phase() == "ready"
    });
    f.ready_page();
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent ?? ''",
        "\"held\"",
    );
    let tid = f.tid;
    assert_eq!(f.window.test_viewer_pushed().map(|(t, _)| t), Some(tid));
}

/// The seam is inert unless armed: the same setup with no hold reaches a
/// ready WebView showing the document.
#[test]
fn without_a_hold_the_controller_is_applied_as_it_arrives() {
    let mut f = Fixture::open_file(
        "b.md", b"# free
",
    );
    f.ready_page();
    f.until_eval(
        "document.querySelector('#doc h1')?.textContent ?? ''",
        "\"free\"",
    );
    let (tid, doc) = (f.tid, f.dir.path().join("doc").join("b.md"));
    assert_eq!(
        f.app().state().viewer.get(tid).map(|v| v.path.clone()),
        Some(doc)
    );
}
