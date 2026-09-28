//! Unit tests for the macOS platform layer (v0.5.0-mac.2 IME).
//! Compiled by `cargo check-mac`, executed on macOS hosts.

use objc2_foundation::NSString;

use super::event_loop::{TerminalViewIvars, ns_object_to_string};

#[test]
fn test_terminal_view_ivars_marked_text_lifecycle() {
    let ivars = TerminalViewIvars::default();

    // 1. Initial state: marked text is empty
    assert!(
        ivars.marked_text.borrow().is_empty(),
        "initial marked_text must be empty"
    );
    assert_eq!(*ivars.marked_text.borrow(), "");

    // 2. Simulating IME composition start (setMarkedText:)
    *ivars.marked_text.borrow_mut() = "こんにちは".to_string();
    assert!(
        !ivars.marked_text.borrow().is_empty(),
        "marked_text must not be empty during composition"
    );
    assert_eq!(*ivars.marked_text.borrow(), "こんにちは");

    // 3. Simulating IME composition change/conversion (setMarkedText:)
    *ivars.marked_text.borrow_mut() = "今日は".to_string();
    assert_eq!(*ivars.marked_text.borrow(), "今日は");

    // 4. Simulating IME commit (insertText:) or cancel (unmarkText:)
    ivars.marked_text.borrow_mut().clear();
    assert!(
        ivars.marked_text.borrow().is_empty(),
        "marked_text must be empty after commit or cancellation"
    );
    assert_eq!(*ivars.marked_text.borrow(), "");
}

#[test]
fn test_ns_object_to_string_with_nsstring() {
    let test_str = "日本語のIMEテスト文字列 123";
    let ns_str = NSString::from_str(test_str);
    let extracted = ns_object_to_string(&ns_str);
    assert_eq!(extracted, test_str);

    let empty_ns_str = NSString::from_str("");
    let extracted_empty = ns_object_to_string(&empty_ns_str);
    assert_eq!(extracted_empty, "");
}

#[test]
fn test_marked_text_composition_char_count_and_utf16_length() {
    // Standard Japanese hiragana
    let text = "とうきょう";
    assert_eq!(text.chars().count(), 5);
    assert_eq!(text.encode_utf16().count(), 5);
    assert_eq!(text.len(), 15); // 3 bytes per hiragana char in UTF-8

    // Text containing surrogate pairs (e.g. U+29E3D 𩸽)
    let surrogate_text = "𩸽定食";
    assert_eq!(surrogate_text.chars().count(), 3);
    assert_eq!(surrogate_text.encode_utf16().count(), 4); // 2 + 1 + 1
}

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
