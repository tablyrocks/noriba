//! Unit tests for the macOS platform layer.
//! Compiled by `cargo check-mac`, executed on macOS hosts.

// ---------------------------------------------------------------------
// v0.5.0-mac.3 Task 7: platform services (pure parts only — AppKit's
// main thread never runs under `cargo test`, spec §2.6).
// ---------------------------------------------------------------------

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use super::geometry::{physical_size, resolve_backing_scale};
use super::redraw::{PostFn, RedrawScheduler};
use super::timer::{SyncWatchdog, TickWake, tick_thread_body};
use super::window::Window;

type Block = Box<dyn FnOnce() + Send>;

/// A stand-in for the GCD main queue: collects posted blocks so the
/// test decides when they "run".
fn local_queue() -> (Arc<PostFn>, Arc<Mutex<Vec<Block>>>) {
    let queue: Arc<Mutex<Vec<Block>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = queue.clone();
    let post: Arc<PostFn> = Arc::new(move |block| sink.lock().unwrap().push(block));
    (post, queue)
}

fn drain(queue: &Mutex<Vec<Block>>) -> usize {
    let blocks: Vec<Block> = std::mem::take(&mut *queue.lock().unwrap());
    let n = blocks.len();
    for block in blocks {
        block();
    }
    n
}

#[test]
fn redraw_scheduler_coalesces_requests_until_the_block_runs() {
    let (post, queue) = local_queue();
    let scheduler = RedrawScheduler::with_post(post);

    for _ in 0..10 {
        scheduler.request();
    }
    assert_eq!(
        queue.lock().unwrap().len(),
        1,
        "N requests -> exactly 1 post"
    );

    assert_eq!(drain(&queue), 1);
    scheduler.request();
    assert_eq!(
        queue.lock().unwrap().len(),
        1,
        "after the block ran, the next request posts again"
    );
}

#[test]
fn redraw_requester_shares_the_pending_flag_across_threads() {
    let (post, queue) = local_queue();
    let scheduler = RedrawScheduler::with_post(post);
    let requester = scheduler.requester();

    let handles: Vec<_> = (0..8)
        .map(|_| {
            let r = requester.clone();
            thread::spawn(move || {
                for _ in 0..100 {
                    r.request();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    scheduler.request();
    assert_eq!(queue.lock().unwrap().len(), 1);
}

#[test]
fn redraw_block_is_a_noop_after_the_scheduler_is_dropped() {
    let (post, queue) = local_queue();
    let scheduler = RedrawScheduler::with_post(post);
    let requester = scheduler.requester();
    requester.request();
    drop(scheduler);
    // Must neither panic nor touch AppKit: the callback slot is gone.
    assert_eq!(drain(&queue), 1);
}

#[test]
fn tick_thread_parks_fires_and_parks_again() {
    let wake = Arc::new(TickWake::new(false));
    let ticks = Arc::new(AtomicUsize::new(0));
    let handle = {
        let wake = wake.clone();
        let ticks = ticks.clone();
        thread::spawn(move || {
            tick_thread_body(&wake, Duration::from_millis(5), || {
                ticks.fetch_add(1, Ordering::SeqCst);
            })
        })
    };

    thread::sleep(Duration::from_millis(60));
    assert_eq!(
        ticks.load(Ordering::SeqCst),
        0,
        "parked while awake == false"
    );

    wake.set_awake(true);
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while ticks.load(Ordering::SeqCst) < 3 && std::time::Instant::now() < deadline {
        thread::sleep(Duration::from_millis(5));
    }
    assert!(
        ticks.load(Ordering::SeqCst) >= 3,
        "fires repeatedly while awake == true"
    );

    wake.set_awake(false);
    thread::sleep(Duration::from_millis(30));
    let parked_at = ticks.load(Ordering::SeqCst);
    thread::sleep(Duration::from_millis(60));
    assert_eq!(
        ticks.load(Ordering::SeqCst),
        parked_at,
        "parks again once awake flips back to false"
    );

    wake.stop();
    handle.join().unwrap();
}

#[test]
fn tick_wake_reports_its_state() {
    let wake = TickWake::new(true);
    assert!(wake.is_awake());
    wake.set_awake(false);
    assert!(!wake.is_awake());
}

#[test]
fn sync_watchdog_cancel_turns_the_delayed_block_into_a_noop() {
    let watchdog = SyncWatchdog::new();
    let fired = AtomicUsize::new(0);

    let token = watchdog.arm();
    watchdog.cancel();
    watchdog.fire_if_current(token, || {
        fired.fetch_add(1, Ordering::SeqCst);
    });
    assert_eq!(fired.load(Ordering::SeqCst), 0, "arm -> cancel -> no-op");

    let token = watchdog.arm();
    watchdog.fire_if_current(token, || {
        fired.fetch_add(1, Ordering::SeqCst);
    });
    assert_eq!(fired.load(Ordering::SeqCst), 1, "arm -> fire runs");
}

#[test]
fn sync_watchdog_rearm_supersedes_the_previous_deadline() {
    let watchdog = SyncWatchdog::new();
    let fired = AtomicUsize::new(0);
    let first = watchdog.arm();
    let second = watchdog.arm();
    watchdog.fire_if_current(first, || {
        fired.fetch_add(1, Ordering::SeqCst);
    });
    assert_eq!(fired.load(Ordering::SeqCst), 0, "stale token is ignored");
    watchdog.fire_if_current(second, || {
        fired.fetch_add(1, Ordering::SeqCst);
    });
    assert_eq!(fired.load(Ordering::SeqCst), 1);
}

#[test]
fn headless_window_has_an_in_memory_clipboard_shared_by_clones() {
    let window = Window::headless();
    assert_eq!(window.read_clipboard_text(), None);
    assert!(window.write_clipboard_text("こんにちは"));
    let clone = window.clone();
    assert_eq!(clone.read_clipboard_text().as_deref(), Some("こんにちは"));
}

#[test]
fn headless_window_reports_active_and_never_touches_appkit() {
    let window = Window::headless();
    assert!(window.is_window_active());
    window.invalidate();
    (window.make_wake_fn())();
    assert_eq!(window.get_update_rect(2.0), None);
    assert!(window.geometry().is_none());
    assert_eq!(window.client_size(), (800, 600));
}

#[test]
fn backing_scale_prefers_window_then_screen_then_one() {
    assert_eq!(resolve_backing_scale(Some(2.0), Some(1.0)), 2.0);
    assert_eq!(resolve_backing_scale(None, Some(3.0)), 3.0);
    assert_eq!(resolve_backing_scale(None, None), 1.0);
    // Degenerate values from a half-initialised window fall through.
    assert_eq!(resolve_backing_scale(Some(0.0), Some(2.0)), 2.0);
    assert_eq!(resolve_backing_scale(Some(f64::NAN), None), 1.0);
}

#[test]
fn physical_size_scales_rounds_and_clamps_to_one() {
    assert_eq!(physical_size(1024.0, 640.0, 2.0), (2048, 1280));
    assert_eq!(physical_size(100.4, 50.6, 1.0), (100, 51));
    assert_eq!(physical_size(0.0, 0.0, 2.0), (1, 1));
}

// ---------------------------------------------------------------------
// v0.5.0-mac.3 Task 8: `TerminalView` hosting (spec §2.5 / §4.5 / §4.6).
// ---------------------------------------------------------------------

use std::cell::RefCell;
use std::collections::VecDeque;

use objc2_app_kit::NSEventModifierFlags;

use super::event_loop::{MacHost, MacInputHost, PendingInput, drain_pending};
use super::input::{MOD_ALT, MOD_CTRL, MOD_SHIFT, ns_modifiers_to_mods};
use crate::app::{App, InputHost};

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
fn ns_modifiers_map_control_and_shift_only() {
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
    // D13: Option is left to AppKit's character generation and Command is
    // never forwarded, so neither sets a bit.
    let opt_cmd = NSEventModifierFlags::Option | NSEventModifierFlags::Command;
    assert_eq!(ns_modifiers_to_mods(opt_cmd), 0);
    assert_eq!(ns_modifiers_to_mods(opt_cmd) & MOD_ALT, 0);
}

#[test]
fn mac_input_host_slop_is_four_dip_in_physical_px() {
    let host = MacInputHost::new(RedrawScheduler::with_post(local_queue().0), 2.0);
    assert_eq!(host.double_click_slop(), (8, 8));
    let host = MacInputHost::new(RedrawScheduler::with_post(local_queue().0), 1.0);
    assert_eq!(host.double_click_slop(), (4, 4));
}

fn test_host() -> Option<MacHost> {
    match App::new_test_app() {
        Ok(app) => Some(MacHost::new(
            app,
            MacInputHost::new(RedrawScheduler::with_post(local_queue().0), 1.0),
        )),
        Err(e) => {
            noriba_render::metal::test_support::report_missing_metal(
                "macos::tests::test_host",
                &format!("App::new_test_app failed: {e:?}"),
            );
            None
        }
    }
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

// ---------------------------------------------------------------------
// v0.5.0-mac.3 Task 9: mouse / hover / wheel adapter (spec §4.1).
// ---------------------------------------------------------------------

use super::geometry::view_point_to_px;
use super::input::{MB_LEFT, MB_MIDDLE, MB_RIGHT, pressed_buttons_to_mask, wheel_delta_to_raw};

/// Feed `deltas` through the converter and return the summed raw delta.
fn raw_sum(deltas: &[f64], precise: bool, cell_h: f32, lines: u32, carry: &mut f64) -> i32 {
    deltas
        .iter()
        .map(|d| wheel_delta_to_raw(*d, precise, cell_h, lines, carry))
        .sum()
}

#[test]
fn wheel_line_deltas_map_to_wheel_delta_units() {
    let mut carry = 0.0;
    assert_eq!(wheel_delta_to_raw(1.0, false, 16.0, 3, &mut carry), 120);
    assert_eq!(wheel_delta_to_raw(-1.0, false, 16.0, 3, &mut carry), -120);
    assert_eq!(wheel_delta_to_raw(2.5, false, 16.0, 3, &mut carry), 300);
    assert_eq!(wheel_delta_to_raw(0.1, false, 16.0, 3, &mut carry), 12);
    assert_eq!(carry, 0.0, "line deltas never leave a precise remainder");
}

#[test]
fn wheel_precise_deltas_reach_one_notch_per_scroll_lines_cells() {
    // cell 16 DIP × 3 lines = 48 DIP of trackpad travel per 120 units.
    let mut carry = 0.0;
    assert_eq!(wheel_delta_to_raw(48.0, true, 16.0, 3, &mut carry), 120);
    assert_eq!(raw_sum(&[12.0; 4], true, 16.0, 3, &mut carry), 120);
    // 1 DIP = 2.5 units: the fractional half must carry, not truncate.
    assert_eq!(raw_sum(&[1.0; 48], true, 16.0, 3, &mut carry), 120);
    assert_eq!(raw_sum(&[1.0; 96], true, 20.0, 1, &mut carry), 576);
}

#[test]
fn wheel_precise_sign_is_preserved_and_reversal_drops_carry() {
    let mut carry = 0.0;
    assert_eq!(raw_sum(&[-1.0; 48], true, 16.0, 3, &mut carry), -120);
    // Leave +0.5 in the carry, then reverse: the stale half is dropped
    // (mirrors `wheel::accumulate_wheel`'s reversal reset).
    assert_eq!(wheel_delta_to_raw(1.0, true, 16.0, 3, &mut carry), 2);
    assert!(carry > 0.0);
    assert_eq!(wheel_delta_to_raw(-1.0, true, 16.0, 3, &mut carry), -2);
    assert!(carry < 0.0);
}

#[test]
fn wheel_precise_guards_degenerate_metrics() {
    let mut carry = 0.0;
    let raw = wheel_delta_to_raw(10.0, true, 0.0, 0, &mut carry);
    assert!(carry.is_finite());
    assert_eq!(raw, 1200, "zero cell height / lines clamp to 1");
    assert_eq!(wheel_delta_to_raw(f64::NAN, true, 16.0, 3, &mut carry), 0);
    assert!(carry.is_finite());
}

#[test]
fn pressed_buttons_map_to_mb_bits() {
    assert_eq!(pressed_buttons_to_mask(0), 0);
    assert_eq!(pressed_buttons_to_mask(1 << 0), MB_LEFT);
    assert_eq!(pressed_buttons_to_mask(1 << 1), MB_RIGHT);
    assert_eq!(pressed_buttons_to_mask(1 << 2), MB_MIDDLE);
    assert_eq!(
        pressed_buttons_to_mask(0b111 | 1 << 3),
        MB_LEFT | MB_RIGHT | MB_MIDDLE
    );
}

#[test]
fn view_point_scales_to_physical_px_without_y_flip() {
    assert_eq!(view_point_to_px(10.25, 20.75, 2.0), (20, 41));
    assert_eq!(view_point_to_px(10.25, 20.75, 1.0), (10, 20));
    assert_eq!(view_point_to_px(0.0, 0.0, 2.0), (0, 0));
}

#[test]
fn mac_host_mouse_down_counts_double_clicks() {
    let Some(mut host) = test_host() else { return };

    host.apply(PendingInput::MouseDown {
        x: 100,
        y: 100,
        mods: 0,
    });
    host.apply(PendingInput::MouseUp { x: 100, y: 100 });
    assert_eq!(host.router.test_click_count(), 1);
    host.apply(PendingInput::MouseDown {
        x: 102,
        y: 101,
        mods: 0,
    });
    host.apply(PendingInput::MouseUp { x: 102, y: 101 });
    assert_eq!(host.router.test_click_count(), 2);
}

#[test]
fn mac_host_wheel_carries_the_precise_remainder() {
    let Some(mut host) = test_host() else { return };
    let wheel = |delta_y| PendingInput::Wheel {
        delta_y,
        precise: true,
        x: 10,
        y: 10,
        mods: 0,
    };

    host.apply(wheel(0.01));
    assert!(host.wheel_carry > 0.0, "sub-unit delta must be carried");
    host.apply(PendingInput::Wheel {
        delta_y: 1.0,
        precise: false,
        x: 10,
        y: 10,
        mods: 0,
    });
    assert_eq!(host.wheel_carry, 0.0);
    host.apply(PendingInput::MouseLeave);
}
