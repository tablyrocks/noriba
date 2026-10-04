//! v0.4.20: modal sheets through the real main window and run loop.

use objc2_app_kit::{NSEventModifierFlags as F, NSScreen, NSWindow};

use noriba_gui::platform::macos::event_loop::PendingInput;
use noriba_gui::platform::macos::test_synth::{
    MacHarness,
    events::{self, kc},
};
use noriba_gui::state::modal::{Modal, ModalPresentation};
use noriba_gui::widget_id::WidgetId;

fn open_new_project(h: &MacHarness) {
    let ev = events::key_down(h.window_number(), F::Command, "n", "n", kc::N);
    assert!(h.main.window.performKeyEquivalent(&ev), "Cmd+N consumed");
    h.wait_for_sheets(1);
}

/// Frames presented by the sheet at `index` (0 when it does not exist).
fn sheet_frames(h: &MacHarness, index: usize) -> u64 {
    h.with_app(|app| app.window().test_modal_present_count(index))
        .unwrap_or(0)
}

/// Ruling R4: no harness window (main or sheet) overlaps a real screen.
fn assert_off_screen(h: &MacHarness, window: &NSWindow, what: &str) {
    let frame = window.frame();
    for screen in NSScreen::screens(h.mtm).iter() {
        let s = screen.frame();
        let overlaps = frame.origin.x < s.origin.x + s.size.width
            && s.origin.x < frame.origin.x + frame.size.width
            && frame.origin.y < s.origin.y + s.size.height
            && s.origin.y < frame.origin.y + frame.size.height;
        assert!(!overlaps, "{what} {frame:?} overlaps screen {s:?}");
    }
}

pub fn mev017_cmd_n_attaches_a_sheet_and_the_main_tree_has_no_modal() {
    let h = MacHarness::new();
    h.seed_fake_session();
    open_new_project(&h);
    let sheet = h.sheet(0).expect("sheet");
    assert!(
        sheet
            .sheetParent()
            .is_some_and(|p| std::ptr::eq(&*p, &*h.main.window)),
        "the sheet is attached to the main window"
    );
    assert!(
        sheet.canBecomeKeyWindow(),
        "titled sheet can take key input (spec §3.3)"
    );
    assert_off_screen(&h, &h.main.window, "the main window");
    assert_off_screen(&h, &sheet, "the sheet");
    h.with_app(|app| {
        assert!(app.modal_is_native());
        assert_eq!(
            app.state().modal_presentation,
            ModalPresentation::NativeWindow
        );
    });
    h.render();
    assert!(
        h.with_app(|app| app.test_widget_rect_px(&WidgetId::ModalFrame))
            .is_none(),
        "the main window lays out no modal"
    );
}

pub fn mev017_popping_the_modal_detaches_the_sheet() {
    let h = MacHarness::new();
    open_new_project(&h);
    h.with_app(|app| app.close_top_modal_cancel());
    h.pump_until("modal popped and sheet detached", |h| {
        h.render();
        h.with_app(|app| app.modal_stack().is_empty()) && h.main.window.attachedSheet().is_none()
    });
    assert!(h.sheet(0).is_none(), "no live sheet is left");
    assert_off_screen(&h, &h.main.window, "the main window after endSheet:");
}

pub fn mev017_the_sheet_paints_and_feeds_the_hit_map() {
    let h = MacHarness::new();
    open_new_project(&h);
    h.pump_until("first sheet frame", |h| {
        h.with_app(|app| {
            app.test_modal_widget_center_px(&WidgetId::ModalFrame)
                .is_some()
        })
    });
    assert!(sheet_frames(&h, 0) > 0, "the sheet's own backend presented");
}

pub fn modal011_a_failed_sheet_falls_back_to_inline() {
    let h = MacHarness::new();
    h.with_app(|app| app.window().test_fail_next_modal_surface());
    let ev = events::key_down(h.window_number(), F::Command, "n", "n", kc::N);
    assert!(h.main.window.performKeyEquivalent(&ev));
    h.pump_until("fallback applied", |h| {
        h.with_app(|app| !app.modal_is_native())
    });
    assert!(h.main.window.attachedSheet().is_none());
    h.with_app(|app| {
        assert_eq!(app.modal_stack().len(), 1, "the modal itself stays open");
        assert_eq!(app.state().modal_presentation, ModalPresentation::Inline);
    });
    h.render();
    assert!(
        h.with_app(|app| app.test_widget_rect_px(&WidgetId::ModalFrame))
            .is_some(),
        "the fallback modal is drawn inline in the main window"
    );
}

pub fn modal010_a_stacked_modal_is_a_sheet_on_the_sheet_below() {
    let h = MacHarness::new();
    open_new_project(&h);
    h.with_app(|app| app.push_modal(Modal::new_project()));
    h.wait_for_sheets(2);
    let (lower, upper) = (h.sheet(0).expect("lower"), h.sheet(1).expect("upper"));
    assert!(
        upper
            .sheetParent()
            .is_some_and(|p| std::ptr::eq(&*p, &*lower)),
        "the upper sheet is attached to the lower one (spec §3.4)"
    );
    assert_off_screen(&h, &h.main.window, "the main window");
    assert_off_screen(&h, &lower, "the lower sheet");
    assert_off_screen(&h, &upper, "the upper sheet");
    h.with_app(|app| {
        app.pop_modal();
    });
    h.pump_until("upper sheet ended, lower kept", |h| {
        h.sheet(1).is_none() && h.sheet(0).is_some()
    });
    assert!(lower.attachedSheet().is_none(), "the upper sheet was ended");
    assert_off_screen(&h, &h.main.window, "the main window after endSheet:");
    assert_off_screen(&h, &lower, "the lower sheet after endSheet:");
}

pub fn modal013_dropping_the_app_ends_the_sheet() {
    let h = MacHarness::new();
    open_new_project(&h);
    let sheet = h.sheet(0).expect("sheet");
    let mut host = h.main.view.test_take_host().expect("a booted host");
    host.app.test_shutdown_saves();
    drop(host);
    assert!(sheet.sheetParent().is_none(), "App drop ended the sheet");
    assert!(!sheet.isVisible(), "the ended sheet is ordered out");
    assert!(h.main.window.attachedSheet().is_none());
}

/// Ruling R6: sheet frames are skipped while the main window is hidden
/// (`render_modal_surface`), so the sheet must be repainted once the main
/// window is shown again: minimized -> restored, then occluded -> visible.
pub fn modal_sheets_repaint_when_the_main_window_is_restored() {
    let h = MacHarness::new();
    open_new_project(&h);
    h.pump_until("first sheet frame, no modal animation", |h| {
        h.render();
        sheet_frames(h, 0) > 0 && !h.with_app(|app| app.is_modal_animating())
    });
    for (hide, show) in [
        (
            PendingInput::Minimized(true),
            PendingInput::Minimized(false),
        ),
        (PendingInput::Occluded(true), PendingInput::Occluded(false)),
    ] {
        h.main.view.test_dispatch(hide);
        h.pump();
        let hidden = sheet_frames(&h, 0);
        h.with_app(|app| app.window().invalidate_modal_surfaces());
        h.pump();
        h.pump();
        assert_eq!(
            sheet_frames(&h, 0),
            hidden,
            "no sheet frame while the main window is hidden"
        );
        h.main.view.test_dispatch(show);
        h.pump_until("a sheet frame once the main window is shown", |h| {
            sheet_frames(h, 0) > hidden
        });
    }
}
