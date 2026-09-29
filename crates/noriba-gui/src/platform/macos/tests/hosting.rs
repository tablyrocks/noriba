//! `TerminalView` hosting: the pending queue and `MacHost::apply`
//! (spec §2.5 / §4.5 / §4.6).

use std::cell::RefCell;
use std::collections::VecDeque;

use objc2_app_kit::NSEventModifierFlags;

use super::{local_queue, test_host};
use crate::app::InputHost;
use crate::platform::macos::event_loop::{MacInputHost, PendingInput, drain_pending};
use crate::platform::macos::input::{MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT, ns_modifiers_to_mods};
use crate::platform::macos::redraw::RedrawScheduler;

#[test]
fn drain_pending_applies_in_fifo_order() {
    let queue = RefCell::new(VecDeque::from([1, 2, 3]));
    let host = RefCell::new(Vec::new());

    drain_pending(
        &queue,
        || host.try_borrow_mut().ok(),
        |h, item| h.push(item),
    );

    assert_eq!(*host.borrow(), vec![1, 2, 3]);
    assert!(queue.borrow().is_empty());
}

#[test]
fn drain_pending_picks_up_items_queued_while_applying() {
    // A re-entrant AppKit callback during `apply` pushes onto the queue;
    // the queue must not be borrowed across `apply`, and the new item
    // must be drained by the same call (spec §2.5 rule 2).
    let queue = RefCell::new(VecDeque::from([1]));
    let host = RefCell::new(Vec::new());

    drain_pending(
        &queue,
        || host.try_borrow_mut().ok(),
        |h, item| {
            if item == 1 {
                queue.borrow_mut().push_back(2);
            }
            h.push(item);
        },
    );

    assert_eq!(*host.borrow(), vec![1, 2]);
}

#[test]
fn drain_pending_keeps_the_queue_when_the_host_is_borrowed() {
    let queue = RefCell::new(VecDeque::from([1, 2]));
    let host: RefCell<Vec<i32>> = RefCell::new(Vec::new());
    let _outer = host.borrow_mut();

    drain_pending(
        &queue,
        || host.try_borrow_mut().ok(),
        |h, item| h.push(item),
    );

    assert_eq!(queue.borrow().len(), 2, "nothing may be dropped");
}

#[test]
fn ns_modifiers_map_control_shift_and_command() {
    assert_eq!(ns_modifiers_to_mods(NSEventModifierFlags::empty()), 0);
    assert_eq!(
        ns_modifiers_to_mods(NSEventModifierFlags::Control),
        MOD_CTRL
    );
    assert_eq!(ns_modifiers_to_mods(NSEventModifierFlags::Shift), MOD_SHIFT);
    assert_eq!(
        ns_modifiers_to_mods(NSEventModifierFlags::Control | NSEventModifierFlags::Shift),
        MOD_CTRL | MOD_SHIFT
    );
    // mac.4 §1-1: Command → MOD_CMD.
    assert_eq!(ns_modifiers_to_mods(NSEventModifierFlags::Command), MOD_CMD);
    // Option → MOD_ALT; whether it acts as Meta is decided per key (option_meta_applies).
    assert_eq!(ns_modifiers_to_mods(NSEventModifierFlags::Option), MOD_ALT);
}

#[test]
fn mac_input_host_slop_is_four_dip_in_physical_px() {
    let host = MacInputHost::new(RedrawScheduler::with_post(local_queue().0), 2.0);
    assert_eq!(host.double_click_slop(), (8, 8));
    let host = MacInputHost::new(RedrawScheduler::with_post(local_queue().0), 1.0);
    assert_eq!(host.double_click_slop(), (4, 4));
}

#[test]
fn mac_host_applies_focus_and_minimize() {
    let Some(mut host) = test_host() else { return };

    host.apply(PendingInput::Focus(false));
    assert!(!host.app.test_state_mut().window_state.focused);
    host.apply(PendingInput::Focus(true));
    assert!(host.app.test_state_mut().window_state.focused);

    host.apply(PendingInput::Minimized(true));
    assert!(host.app.test_state_mut().window_state.minimized);
    host.apply(PendingInput::Minimized(false));
    assert!(!host.app.test_state_mut().window_state.minimized);
}

#[test]
fn mac_host_backing_change_rescales_app_and_slop() {
    let Some(mut host) = test_host() else { return };

    host.apply(PendingInput::BackingChanged(2.0));

    assert_eq!(host.app.test_backend_dpi_scale(), 2.0);
    assert_eq!(host.app.present_scale(), 2.0);
    assert_eq!(host.host.double_click_slop(), (8, 8));
}

#[test]
fn mac_host_close_request_opens_exit_confirmation() {
    let Some(mut host) = test_host() else { return };
    host.app.test_seed_active_terminal();

    host.apply(PendingInput::CloseRequest);

    assert_eq!(host.app.modal_stack().len(), 1, "ExitApp modal expected");
}
