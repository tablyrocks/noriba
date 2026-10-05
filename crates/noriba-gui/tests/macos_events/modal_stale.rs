//! v0.4.20 final review: a sheet whose modal is gone (F1) drops input
//! until `endSheet:` runs, and the sheets are really released (F2).

use objc2::msg_send;
use objc2::rc::{Retained, Weak};
use objc2_app_kit::{NSApplication, NSEventModifierFlags as F, NSEventType, NSView, NSWindow};
use objc2_foundation::{NSPoint, NSRange, NSString};

use noriba_gui::platform::macos::event_loop::{ModalView, PendingInput};
use noriba_gui::platform::macos::test_synth::{
    MacHarness,
    events::{self, kc},
};
use noriba_gui::state::modal::Modal;

fn open_new_project(h: &MacHarness) {
    let ev = events::key_down(h.window_number(), F::Command, "n", "n", kc::N);
    assert!(h.main.window.performKeyEquivalent(&ev), "Cmd+N consumed");
    h.wait_for_sheets(1);
}

fn sheet_view(h: &MacHarness, index: usize) -> Retained<NSView> {
    h.sheet(index)
        .expect("sheet")
        .contentView()
        .expect("ModalView")
}

fn outgoing(fake: &std::sync::Mutex<noriba_pty::FakePty>) -> Vec<u8> {
    fake.lock().unwrap().outgoing().to_vec()
}

/// Everything a still-attached sheet can receive: a key, an `insertText:`,
/// a marked text and a left click at its centre.
fn hammer_sheet(h: &MacHarness, index: usize) {
    let sheet = h.sheet(index).expect("sheet still attached");
    let view = sheet_view(h, index);
    let ev = events::key_down(sheet.windowNumber(), F::empty(), "a", "a", kc::A);
    view.keyDown(&ev);
    let text = NSString::from_str("zz");
    let none = NSRange::new(usize::MAX >> 1, 0);
    // SAFETY: ModalView implements insertText:replacementRange: and
    // setMarkedText:selectedRange:replacementRange:.
    unsafe {
        let _: () = msg_send![&*view, insertText: &*text, replacementRange: none];
        let _: () = msg_send![&*view, setMarkedText: &*text, selectedRange: NSRange::new(2, 0), replacementRange: none];
    }
    let frame = view.frame();
    let p = view.convertPoint_toView(
        NSPoint::new(frame.size.width / 2.0, frame.size.height / 2.0),
        None,
    );
    for kind in [NSEventType::LeftMouseDown, NSEventType::LeftMouseUp] {
        sheet.sendEvent(&events::mouse(kind, sheet.windowNumber(), p, F::empty(), 1));
    }
}

fn assert_no_input_dispatched(h: &MacHarness) {
    let bad: Vec<_> = h
        .take_dispatched()
        .into_iter()
        .filter(|i| {
            matches!(
                i,
                PendingInput::MouseDown { .. }
                    | PendingInput::MouseUp { .. }
                    | PendingInput::ImeInsert(_)
                    | PendingInput::ImeSetMarked { .. }
                    | PendingInput::ImeUnmark
            )
        })
        .collect();
    assert!(bad.is_empty(), "a retired sheet forwarded {bad:?}");
}

/// The window between the modal being popped and `endSheet:` running: the
/// old sheet view must not feed the router (shell / main window).
pub fn stale_sheet_after_the_modal_is_popped_drops_all_input() {
    let h = MacHarness::new();
    let (_tid, fake) = h.seed_fake_session();
    open_new_project(&h);
    h.with_app(|app| app.close_top_modal_cancel());
    h.render();
    assert!(
        h.with_app(|app| app.modal_stack().is_empty()),
        "precondition: the modal is popped"
    );
    assert!(
        h.sheet(0).is_some(),
        "precondition: no pump, sheet attached"
    );
    let (projects, terminals) = h.with_app(|app| {
        (
            app.state().projects.len(),
            app.state()
                .projects
                .iter()
                .map(|p| p.terminals.len())
                .sum::<usize>(),
        )
    });
    h.take_dispatched();
    hammer_sheet(&h, 0);
    assert!(outgoing(&fake).is_empty(), "nothing reached the shell");
    assert_no_input_dispatched(&h);
    h.with_app(|app| {
        assert!(app.modal_stack().is_empty(), "no click opened a modal");
        assert_eq!(app.state().projects.len(), projects);
        assert_eq!(
            app.state()
                .projects
                .iter()
                .map(|p| p.terminals.len())
                .sum::<usize>(),
            terminals
        );
    });
    h.pump_until("sheet detached", |h| {
        h.render();
        h.main.window.attachedSheet().is_none()
    });
    assert!(outgoing(&fake).is_empty(), "still nothing at the shell");
}

/// A shrink [A, B] -> [A]: input to B's stale sheet must not reach A.
pub fn stale_upper_sheet_does_not_feed_the_modal_below() {
    let h = MacHarness::new();
    open_new_project(&h);
    h.with_app(|app| app.push_modal(Modal::new_project()));
    h.wait_for_sheets(2);
    h.with_app(|app| {
        app.pop_modal();
    });
    assert!(h.sheet(1).is_some(), "precondition: B's sheet is attached");
    h.take_dispatched();
    hammer_sheet(&h, 1);
    assert_no_input_dispatched(&h);
    let text = h.with_app(|app| {
        app.modal_stack()
            .last()
            .and_then(|m| m.text_field())
            .map(|t| t.text.clone())
            .unwrap_or_default()
    });
    assert_eq!(text, "", "A's field was not typed into");
    h.pump_until("upper sheet ended", |h| h.sheet(1).is_none());
}

/// R10: ended sheets are released (window and view), nothing lingers in
/// NSApp's window list.
pub fn closed_sheets_are_released() {
    let h = MacHarness::new();
    let app = NSApplication::sharedApplication(h.mtm);
    let baseline = app.windows().count();
    let mut weak_windows: Vec<Weak<NSWindow>> = Vec::new();
    let mut weak_views: Vec<Weak<ModalView>> = Vec::new();
    for _ in 0..3 {
        objc2::rc::autoreleasepool(|_| {
            open_new_project(&h);
            let sheet = h.sheet(0).expect("sheet");
            weak_windows.push(Weak::new(&sheet));
            let view = sheet.contentView().expect("view");
            let modal_view: Retained<ModalView> = view.downcast().expect("ModalView");
            weak_views.push(Weak::new(&modal_view));
            drop((sheet, modal_view));
            h.with_app(|app| app.close_top_modal_cancel());
            h.pump_until("sheet detached", |h| {
                h.render();
                h.with_app(|a| a.modal_stack().is_empty()) && h.sheet(0).is_none()
            });
        });
    }
    for _ in 0..25 {
        objc2::rc::autoreleasepool(|_| h.pump());
    }
    for (i, w) in weak_windows.iter().enumerate() {
        assert!(w.load().is_none(), "sheet window {i} was not released");
    }
    for (i, v) in weak_views.iter().enumerate() {
        assert!(v.load().is_none(), "ModalView {i} was not released");
    }
    assert_eq!(app.windows().count(), baseline, "NSApp window list");
}
