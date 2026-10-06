//! v0.5.0 plan 3: the viewer WKWebView in the real window stack. The page
//! is checked through its DOM (evaluateJavaScript), never pixels (§9.4).

use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::test_synth::{HarnessDir, MacHarness};
use noriba_gui::state::ids::TerminalId;
use objc2::ClassType;
use objc2_app_kit::NSView;
use objc2_quartz_core::CACornerMask;

/// A harness with the viewer enabled and `md` open in the active terminal
/// (`<dir>/doc/a.md`), once the page exists.
pub fn open_viewer(md: &str) -> (MacHarness, std::path::PathBuf, TerminalId) {
    let dir = HarnessDir::new();
    let doc_dir = dir.path().join("doc");
    std::fs::create_dir_all(&doc_dir).unwrap();
    let doc = doc_dir.join("a.md");
    std::fs::write(&doc, md).unwrap();
    let h = MacHarness::boot_with_viewer(dir);
    let tid = h.with_app(|a| a.test_seed_active_terminal());
    h.with_app(|a| a.open_viewer(tid, doc.clone()));
    h.render();
    h.pump_until("page created", |h| {
        h.main_window_services().test_viewer_page().is_some()
    });
    (h, doc, tid)
}

pub fn viewer_page_is_created_in_the_container_above_the_terminal() {
    let (h, _, _) = open_viewer("# Hello\n");
    let page = h.main_window_services().test_viewer_page().unwrap();
    let subviews = h.main.container.subviews();
    assert_eq!(subviews.count(), 2, "the terminal and the page");
    let terminal: &NSView = h.main.view.as_super();
    let page_view: &NSView = page.as_super();
    assert!(std::ptr::eq(&*subviews.objectAtIndex(0), terminal));
    assert!(std::ptr::eq(&*subviews.objectAtIndex(1), page_view));
    let spec = h.main_window_services().test_viewer_surface().unwrap();
    let f = h.main_window_services().test_viewer_frame().unwrap();
    assert_eq!(
        (f.origin.x, f.origin.y),
        (
            f64::from(spec.body_rect_dip.x),
            f64::from(spec.body_rect_dip.y)
        )
    );
    assert_eq!(
        (f.size.width, f.size.height),
        (
            f64::from(spec.body_rect_dip.width),
            f64::from(spec.body_rect_dip.height)
        )
    );
    assert_eq!(h.main_window_services().test_viewer_hidden(), Some(false));
    // Only the body's two bottom corners are rounded. The page renders
    // flipped inside the flipped container, so its MaxY edge is the bottom.
    let layer = page.layer().expect("a layer-backed page");
    assert!(layer.contentsAreFlipped());
    assert_eq!(layer.cornerRadius(), 8.0);
    assert!(layer.masksToBounds());
    assert_eq!(
        layer.maskedCorners(),
        CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner
    );
    // The App heard about the page.
    assert!(h.take_dispatched().contains(&PendingInput::ViewerCreated));
}

pub fn closing_the_viewer_hides_the_page_without_destroying_it() {
    let (h, _, tid) = open_viewer("# Hide\n");
    let page = h.main_window_services().test_viewer_page().unwrap();
    h.with_app(|a| a.close_viewer(tid));
    h.render();
    h.pump_until("hidden", |h| {
        h.main_window_services().test_viewer_hidden() == Some(true)
    });
    let again = h.main_window_services().test_viewer_page().unwrap();
    assert!(
        std::ptr::eq(&*page, &*again),
        "the same WKWebView is reused"
    );
    assert_eq!(
        h.main.container.subviews().count(),
        2,
        "still in the container"
    );
}

pub fn without_the_viewer_enabled_no_page_is_created() {
    let h = MacHarness::new();
    let tid = h.with_app(|a| a.test_seed_active_terminal());
    let dir = HarnessDir::new();
    let doc = dir.path().join("a.md");
    std::fs::write(&doc, "x").unwrap();
    h.with_app(|a| a.open_viewer(tid, doc));
    h.render();
    h.pump();
    assert!(h.main_window_services().test_viewer_surface().is_some());
    assert!(h.main_window_services().test_viewer_page().is_none());
    assert_eq!(h.main.container.subviews().count(), 1);
}

pub fn a_turn_queued_before_shutdown_does_not_recreate_the_page() {
    let dir = HarnessDir::new();
    let doc = dir.path().join("a.md");
    std::fs::write(&doc, "# Queued\n").unwrap();
    let h = MacHarness::boot_with_viewer(dir);
    let tid = h.with_app(|a| a.test_seed_active_terminal());
    h.with_app(|a| a.open_viewer(tid, doc));
    // Declares a visible surface and queues an `apply_viewer` turn, which
    // has not run yet.
    h.render();
    assert!(h.main_window_services().test_viewer_surface().is_some());
    h.shutdown_viewer();
    h.pump();
    h.pump();
    assert!(h.main_window_services().test_viewer_page().is_none());
    assert_eq!(h.main.container.subviews().count(), 1, "only the terminal");
    assert!(!h.take_dispatched().contains(&PendingInput::ViewerCreated));
}
