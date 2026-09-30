//! Platform services (pure parts only — AppKit's main thread never runs
//! under `cargo test`, spec §2.6).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use super::{Block, local_queue};
use crate::dirty_region::DirtyRegion;
use crate::platform::macos::geometry::{physical_size, resolve_backing_scale};
use crate::platform::macos::redraw::RedrawScheduler;
use crate::platform::macos::timer::{SyncWatchdog, TickWake, tick_thread_body};
use crate::platform::macos::window::Window;
use noriba_render::Rect;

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

    let parked_before = wake.parked_count();
    wake.set_awake(false);
    // Wait for the thread to actually re-enter its parked wait (rather
    // than sleeping a fixed duration) so a scheduling pause between
    // `on_tick()` and the next `awake` check can't land a tick after
    // `parked_at` is sampled below.
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while wake.parked_count() == parked_before && std::time::Instant::now() < deadline {
        thread::sleep(Duration::from_millis(2));
    }
    assert!(
        wake.parked_count() > parked_before,
        "tick thread failed to park within the deadline"
    );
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

#[test]
fn partial_then_take_yields_the_rect_and_resets() {
    let (post, queue) = local_queue();
    let s = RedrawScheduler::with_post(post);
    let r = Rect::new(1.0, 2.0, 3.0, 4.0);
    s.request_partial(r);
    assert_eq!(queue.lock().unwrap().len(), 1, "one block queued");
    assert_eq!(s.take_dirty(), DirtyRegion::Partial(r));
    assert_eq!(s.take_dirty(), DirtyRegion::Clean);
}

#[test]
fn request_after_partial_escalates_to_full() {
    let (post, queue) = local_queue();
    let s = RedrawScheduler::with_post(post);
    s.request_partial(Rect::new(1.0, 2.0, 3.0, 4.0));
    s.requester().request(); // e.g. the PTY wake fn
    assert_eq!(queue.lock().unwrap().len(), 1, "still one coalesced block");
    assert_eq!(s.take_dirty(), DirtyRegion::Full);
}

#[test]
fn headless_window_takes_partial_dirt_once() {
    let window = Window::headless();
    assert!(window.supports_partial_redraw());
    let r = Rect::new(4.0, 8.0, 10.0, 20.0);
    window.invalidate_body_rect(r, 2.0);
    assert_eq!(window.get_update_rect(2.0), Some(r));
    assert_eq!(window.get_update_rect(2.0), None, "taken");
}

#[test]
fn headless_full_invalidate_wins_over_partial() {
    let window = Window::headless();
    window.invalidate_body_rect(Rect::new(4.0, 8.0, 10.0, 20.0), 2.0);
    window.invalidate();
    assert_eq!(window.get_update_rect(2.0), None);
    // …and the full record was consumed too.
    window.invalidate_body_rect(Rect::new(0.0, 0.0, 1.0, 1.0), 2.0);
    assert_eq!(
        window.get_update_rect(2.0),
        Some(Rect::new(0.0, 0.0, 1.0, 1.0))
    );
}
