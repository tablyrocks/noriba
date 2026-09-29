//! Unit tests for the macOS platform layer.
//! Compiled by `cargo check-mac`, executed on macOS hosts.

// ---------------------------------------------------------------------
// Platform services (pure parts only — AppKit's main thread never runs
// under `cargo test`, spec §2.6).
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

// ---------------------------------------------------------------------
// `TerminalView` hosting (spec §2.5 / §4.5 / §4.6).
// ---------------------------------------------------------------------

use std::cell::RefCell;
use std::collections::VecDeque;

use objc2_app_kit::NSEventModifierFlags;

use super::event_loop::{MacHost, MacInputHost, PendingInput, drain_pending};
use super::input::{MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT, ns_modifiers_to_mods};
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
// Mouse / hover / wheel adapter (spec §4.1).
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

// ---------------------------------------------------------------------
// Keyboard & IME adapter (spec §4.2 / §4.3).
// ---------------------------------------------------------------------

use objc2_foundation::{NSAttributedString, NSString};

use super::event_loop::{ImeSnapshot, KeyDownInput, key_down_input};
use super::ime::{marked_attrs_and_cursor, ns_object_to_string};
use super::input::{ctrl_control_char, translate_key_down};
use crate::app::KeyRouted;

const NO_FLAGS: NSEventModifierFlags = NSEventModifierFlags::empty();

fn vk_of(key_code: u16, chars: &str) -> Option<u32> {
    translate_key_down(key_code, Some(chars), NO_FLAGS).map(|(vk, _)| vk)
}

#[test]
fn translate_key_down_letters_follow_the_layout_character() {
    // US: kVK_ANSI_T produces "t".
    assert_eq!(vk_of(0x11, "t"), Some(0x54));
    // Dvorak: the physical ANSI "K" key produces "t" → still VK_T.
    assert_eq!(vk_of(0x28, "t"), Some(0x54));
    // AZERTY: the physical ANSI "Q" key produces "a" → VK_A.
    assert_eq!(vk_of(0x0C, "a"), Some(0x41));
    // Shift keeps `charactersIgnoringModifiers` uppercase; same VK.
    assert_eq!(
        translate_key_down(0x11, Some("T"), NSEventModifierFlags::Shift),
        Some((0x54, MOD_SHIFT))
    );
    // A non-Latin layout (Cyrillic "е" on the ANSI "T" key) falls back to
    // the key's ANSI position, like Win32 VKs on a Russian layout.
    assert_eq!(vk_of(0x11, "е"), Some(0x54));
}

#[test]
fn translate_key_down_digits_survive_shift_and_azerty() {
    assert_eq!(vk_of(0x12, "1"), Some(0x31));
    assert_eq!(vk_of(0x1D, "0"), Some(0x30));
    // US Shift+1 reports "!" — the digit comes from the key position so
    // Ctrl+Shift+1..9 still selects a terminal.
    assert_eq!(
        translate_key_down(
            0x12,
            Some("!"),
            NSEventModifierFlags::Control | NSEventModifierFlags::Shift
        ),
        Some((0x31, MOD_CTRL | MOD_SHIFT))
    );
    // AZERTY's unshifted top row is "&", still VK_1 (Win32 parity).
    assert_eq!(vk_of(0x12, "&"), Some(0x31));
}

#[test]
fn translate_key_down_maps_non_character_keys_by_key_code() {
    let table: &[(u16, u32)] = &[
        (0x24, 0x0D), // Return
        (0x4C, 0x0D), // keypad Enter
        (0x30, 0x09), // Tab
        (0x31, 0x20), // Space
        (0x33, 0x08), // Delete (backspace)
        (0x75, 0x2E), // ForwardDelete
        (0x35, 0x1B), // Escape
        (0x7B, 0x25), // Left
        (0x7E, 0x26), // Up
        (0x7C, 0x27), // Right
        (0x7D, 0x28), // Down
        (0x73, 0x24), // Home
        (0x77, 0x23), // End
        (0x74, 0x21), // PageUp
        (0x79, 0x22), // PageDown
        (0x7A, 0x70), // F1
        (0x78, 0x71), // F2
        (0x63, 0x72), // F3
        (0x76, 0x73), // F4
        (0x60, 0x74), // F5
        (0x61, 0x75), // F6
        (0x62, 0x76), // F7
        (0x64, 0x77), // F8
        (0x65, 0x78), // F9
        (0x6D, 0x79), // F10
        (0x67, 0x7A), // F11
        (0x6F, 0x7B), // F12
    ];
    for &(key_code, vk) in table {
        // The characters AppKit reports for these keys (private-use
        // function-key code points, "\r", ...) never override the table.
        assert_eq!(
            translate_key_down(key_code, Some("\u{F700}"), NO_FLAGS),
            Some((vk, 0)),
            "kVK 0x{key_code:02X}"
        );
        assert_eq!(translate_key_down(key_code, None, NO_FLAGS), Some((vk, 0)));
    }
}

#[test]
fn translate_key_down_modifiers_follow_d13() {
    assert_eq!(
        translate_key_down(
            0x7B,
            None,
            NSEventModifierFlags::Control | NSEventModifierFlags::Shift
        ),
        Some((0x25, MOD_CTRL | MOD_SHIFT))
    );
    // Option sets MOD_ALT (mac.4 §1-4).
    assert_eq!(
        translate_key_down(0x11, Some("t"), NSEventModifierFlags::Option),
        Some((0x54, MOD_ALT))
    );
    // mac.4 §1-1: Command sets MOD_CMD.
    assert_eq!(
        translate_key_down(0x11, Some("t"), NSEventModifierFlags::Command),
        Some((0x54, MOD_CMD))
    );
    // Ctrl+, opens Terminal Settings: "," → VK_OEM_COMMA.
    assert_eq!(
        translate_key_down(0x2B, Some(","), NSEventModifierFlags::Control),
        Some((0xBC, MOD_CTRL))
    );
}

#[test]
fn translate_key_down_unknown_keys_are_none() {
    // ISO section key with a character outside the tables.
    assert_eq!(translate_key_down(0x0A, Some("§"), NO_FLAGS), None);
    assert_eq!(translate_key_down(0x0A, None, NO_FLAGS), None);
}

#[test]
fn ctrl_letter_synthesizes_a_control_character() {
    assert_eq!(ctrl_control_char(Some("c"), MOD_CTRL), Some('\u{3}'));
    assert_eq!(
        ctrl_control_char(Some("C"), MOD_CTRL | MOD_SHIFT),
        Some('\u{3}')
    );
    assert_eq!(ctrl_control_char(Some("d"), MOD_CTRL), Some('\u{4}'));
    assert_eq!(ctrl_control_char(Some("["), MOD_CTRL), Some('\u{1b}'));
    assert_eq!(ctrl_control_char(Some("\\"), MOD_CTRL), Some('\u{1c}'));
    assert_eq!(ctrl_control_char(Some("_"), MOD_CTRL), Some('\u{1f}'));
    // NUL (Ctrl+@) is dropped.
    assert_eq!(ctrl_control_char(Some("@"), MOD_CTRL), None);
    // Outside `@A-Z[\]^_`, without Ctrl, or no characters: nothing.
    assert_eq!(ctrl_control_char(Some("1"), MOD_CTRL), None);
    assert_eq!(ctrl_control_char(Some("é"), MOD_CTRL), None);
    assert_eq!(ctrl_control_char(Some("c"), 0), None);
    assert_eq!(ctrl_control_char(Some("c"), MOD_SHIFT), None);
    assert_eq!(ctrl_control_char(Some("cd"), MOD_CTRL), None);
    assert_eq!(ctrl_control_char(None, MOD_CTRL), None);
}

#[test]
fn marked_selection_maps_to_target_attrs_and_utf16_cursor() {
    // Typing: caret at the end, nothing converted.
    assert_eq!(marked_attrs_and_cursor(4, 4, 0), (vec![0; 4], 4));
    // Converting the middle clause: target attrs, caret after it.
    assert_eq!(marked_attrs_and_cursor(4, 1, 2), (vec![0, 1, 1, 0], 3));
    // NSNotFound / out-of-range selections clamp to the string.
    assert_eq!(marked_attrs_and_cursor(4, usize::MAX, 0), (vec![0; 4], 4));
    assert_eq!(marked_attrs_and_cursor(4, 3, 5), (vec![0, 0, 0, 1], 4));
    assert_eq!(marked_attrs_and_cursor(0, 0, 0), (vec![], 0));
}

#[test]
fn ns_object_to_string_reads_plain_and_attributed_strings() {
    let text = "日本語のIMEテスト文字列 123";
    assert_eq!(ns_object_to_string(&NSString::from_str(text)), text);
    assert_eq!(ns_object_to_string(&NSString::from_str("")), "");
    let attributed = NSAttributedString::from_nsstring(&NSString::from_str("𩸽定食"));
    assert_eq!(ns_object_to_string(&attributed), "𩸽定食");
}

#[test]
fn ime_snapshot_defaults_to_no_marked_text() {
    let snap = ImeSnapshot::default();
    assert_eq!(snap.marked_len_utf16, None);
}

fn seeded_host() -> Option<(MacHost, Arc<Mutex<noriba_pty::FakePty>>)> {
    let mut host = test_host()?;
    let (_tid, fake) = host.app.test_seed_fake_session();
    Some((host, fake))
}

fn outgoing(fake: &Mutex<noriba_pty::FakePty>) -> Vec<u8> {
    fake.lock().unwrap().outgoing().to_vec()
}

#[test]
fn mac_host_key_down_routes_special_keys_and_ctrl_chars() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    let enter = KeyDownInput {
        vk: Some(0x0D),
        mods: 0,
        ctrl_char: None,
        modifier_flags: 0,
        base_char: None,
        meta_exempt: false,
    };
    assert_eq!(host.key_down(enter), KeyRouted::Consumed);
    assert_eq!(outgoing(&fake), b"\r");

    // Ctrl+C: not a shortcut → the synthesized ETX reaches the PTY.
    let ctrl_c = KeyDownInput {
        vk: Some(0x43),
        mods: MOD_CTRL,
        ctrl_char: Some('\u{3}'),
        modifier_flags: 0,
        base_char: None,
        meta_exempt: false,
    };
    assert_eq!(host.key_down(ctrl_c), KeyRouted::Consumed);
    assert_eq!(outgoing(&fake), b"\r\x03");

    // A plain letter is left to `interpretKeyEvents:`.
    let letter = KeyDownInput {
        vk: Some(0x41),
        mods: 0,
        ctrl_char: None,
        modifier_flags: 0,
        base_char: None,
        meta_exempt: false,
    };
    assert_eq!(host.key_down(letter), KeyRouted::NotConsumed);
    assert_eq!(outgoing(&fake), b"\r\x03");
}

#[test]
fn mac_host_ime_marks_then_commits_to_the_terminal() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.apply(PendingInput::ImeSetMarked {
        text: "にほん".into(),
        selected: (3, 0),
    });
    assert_eq!(host.app.ime_marked_utf16_len(), Some(3));
    assert!(host.app.composition().is_some());
    assert!(outgoing(&fake).is_empty(), "preedit never reaches the PTY");

    host.apply(PendingInput::ImeInsert("日本".into()));
    assert_eq!(host.app.ime_marked_utf16_len(), None);
    assert!(host.app.composition().is_none());
    assert_eq!(outgoing(&fake), "日本".as_bytes());

    // Without marked text, inserted text goes scalar by scalar.
    host.apply(PendingInput::ImeInsert("ab".into()));
    assert_eq!(outgoing(&fake), "日本ab".as_bytes());
}

#[test]
fn mac_host_emptied_preedit_cancels_the_composition() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.apply(PendingInput::ImeSetMarked {
        text: "か".into(),
        selected: (1, 0),
    });
    host.apply(PendingInput::ImeSetMarked {
        text: String::new(),
        selected: (0, 0),
    });
    assert!(host.app.composition().is_none());
    assert!(outgoing(&fake).is_empty(), "setMarkedText:\"\" is a cancel");
}

#[test]
fn mac_host_unmark_commits_the_terminal_preedit() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.apply(PendingInput::ImeSetMarked {
        text: "かな".into(),
        selected: (2, 0),
    });
    // Apple: unmarkText accepts the marked text as if inserted normally.
    host.apply(PendingInput::ImeUnmark);
    assert!(host.app.composition().is_none());
    assert_eq!(host.app.ime_marked_utf16_len(), None);
    assert_eq!(outgoing(&fake), "かな".as_bytes());
    // Nothing left to commit: a second unmark is a no-op.
    host.apply(PendingInput::ImeUnmark);
    assert_eq!(outgoing(&fake), "かな".as_bytes());
}

#[test]
fn mac_host_unmark_commits_the_text_field_preedit() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.app
        .push_modal(crate::state::modal::Modal::new_project());
    host.apply(PendingInput::ImeSetMarked {
        text: "あ".into(),
        selected: (1, 0),
    });
    host.apply(PendingInput::ImeUnmark);
    assert_eq!(host.app.ime_marked_utf16_len(), None);
    let typed = host.app.modal_stack()[0]
        .text_field()
        .map(|tf| tf.text.clone());
    assert_eq!(typed.as_deref(), Some("あ"));
    assert!(outgoing(&fake).is_empty(), "the modal traps the commit");
}

#[test]
fn mac_host_unmark_in_a_button_focused_modal_is_a_no_op() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.app.push_modal(crate::state::modal::Modal::exit_app(1));
    // The modal arm cancels this preedit (`discardMarkedText`), so the
    // re-entrant unmark finds nothing to commit and must not recurse.
    host.apply(PendingInput::ImeSetMarked {
        text: "あ".into(),
        selected: (1, 0),
    });
    host.apply(PendingInput::ImeUnmark);
    assert_eq!(host.app.ime_marked_utf16_len(), None);
    assert!(host.app.composition().is_none());
    assert!(outgoing(&fake).is_empty());
}

#[test]
fn key_down_ctrl_underscore_reaches_the_pty_as_unit_separator() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    // US Ctrl+Shift+- : charactersIgnoringModifiers is "_", and no VK is
    // derivable for kVK_ANSI_Minus + "_".
    let input = key_down_input(
        0x1B,
        Some("_"),
        NSEventModifierFlags::Control | NSEventModifierFlags::Shift,
    )
    .expect("Ctrl+_ must be routed");
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    // Ctrl+^ where the layout types "^" unshifted (German: the ISO key,
    // no VK) → RS.
    let input = key_down_input(0x0A, Some("^"), NSEventModifierFlags::Control)
        .expect("Ctrl+^ must be routed");
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    assert_eq!(outgoing(&fake), b"\x1f\x1e");
    // mac.4 Q3: Ctrl+Shift+6 is no longer SelectTerminalByIndex(6) on the
    // Mac scheme, so it sends RS like any other Ctrl+^.
    let input = key_down_input(
        0x16,
        Some("^"),
        NSEventModifierFlags::Control | NSEventModifierFlags::Shift,
    )
    .unwrap();
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    assert_eq!(outgoing(&fake), b"\x1f\x1e\x1e");
}

#[test]
fn key_down_ctrl_without_a_control_char_inserts_nothing() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    // Ctrl+1 (not a shortcut without Shift), Ctrl+-, and a Ctrl'd key no
    // table knows: Windows produces no WM_CHAR for any of them, so none
    // may fall through to `interpretKeyEvents:`.
    for (key_code, chars) in [(0x12, "1"), (0x1B, "-"), (0x0A, "§")] {
        let input = key_down_input(key_code, Some(chars), NSEventModifierFlags::Control)
            .unwrap_or_else(|| panic!("Ctrl+{chars} must not reach interpretKeyEvents:"));
        assert_eq!(host.key_down(input), KeyRouted::Consumed, "Ctrl+{chars}");
    }
    assert!(outgoing(&fake).is_empty());
    // Without Ctrl an unknown key still goes to `interpretKeyEvents:`.
    assert_eq!(key_down_input(0x0A, Some("§"), NO_FLAGS), None);
    // A plain letter is still left to the character path.
    let letter = key_down_input(0x00, Some("a"), NO_FLAGS).unwrap();
    assert_eq!(host.key_down(letter), KeyRouted::NotConsumed);
}

#[test]
fn mac_host_ctrl_release_is_forwarded_as_vk_control() {
    let Some((mut host, _fake)) = seeded_host() else {
        return;
    };
    // Nothing to commit; must simply not panic.
    host.apply(PendingInput::KeyUp(0x11));
    host.apply(PendingInput::Key(KeyDownInput {
        vk: Some(0x0D),
        mods: 0,
        ctrl_char: None,
        modifier_flags: 0,
        base_char: None,
        meta_exempt: false,
    }));
}

#[test]
fn mac_host_cmd_shortcut_is_consumed_by_the_router() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    let input = key_down_input(0x2D, Some("n"), NSEventModifierFlags::Command)
        .expect("Cmd+N must be routed");
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    assert_eq!(
        host.app.modal_stack().last().map(|m| m.form.kind_name()),
        Some("NewProject")
    );
    assert!(outgoing(&fake).is_empty());
}

#[test]
fn mac_host_unbound_cmd_chords_are_left_to_appkit() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    // ⌘H (Hide), ⌃⌘F (Enter Full Screen: must not become ACK), ⌘Home.
    for (key_code, chars, flags) in [
        (0x04, "h", NSEventModifierFlags::Command),
        (
            0x03,
            "f",
            NSEventModifierFlags::Command | NSEventModifierFlags::Control,
        ),
        (0x73, "", NSEventModifierFlags::Command),
    ] {
        let input = key_down_input(key_code, Some(chars), flags).expect("routed");
        assert_eq!(host.key_down(input), KeyRouted::NotConsumed, "{chars:?}");
    }
    assert!(outgoing(&fake).is_empty());
}

#[test]
fn mac_host_ctrl_shift_letter_reaches_the_pty() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    // Q3: Ctrl+Shift+T is DC4 on the Mac, not "new terminal".
    let input = key_down_input(
        0x11,
        Some("T"),
        NSEventModifierFlags::Control | NSEventModifierFlags::Shift,
    )
    .unwrap();
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    assert_eq!(outgoing(&fake), b"\x14");
    assert!(host.app.modal_stack().is_empty());
}

#[test]
fn mac_host_command_release_commits_a_project_cycle() {
    let Some((mut host, _fake)) = seeded_host() else {
        return;
    };
    host.app.test_state_mut().add_project("B".into());
    let snapshot = host.app.snapshot_project_ids();
    let down = key_down_input(0x7D, None, NSEventModifierFlags::Command).unwrap();
    assert_eq!(host.key_down(down), KeyRouted::Consumed);
    let target = host.app.state().active_project.unwrap();
    assert_ne!(target, snapshot[0], "Cmd+Down must preview another project");
    assert_eq!(host.app.snapshot_project_ids(), snapshot);
    host.apply(PendingInput::KeyUp(
        crate::shortcut::ShortcutScheme::Mac.primary_release_vk(),
    ));
    assert_eq!(host.app.snapshot_project_ids()[0], target);
}

#[test]
fn mac_host_cmd_v_during_marked_text_pastes_and_keeps_the_preedit() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    // Headless window: in-memory clipboard shared by `App::window()` clones.
    assert!(host.app.window().write_clipboard_text("pasted"));
    host.app.begin_composition();
    host.app.update_composition("かな".into(), vec![0, 0], 2);
    // kVK_ANSI_V with Command, as `performKeyEquivalent:` hands it over;
    // `keyDown:`'s "marked text → interpretKeyEvents:" skip is never reached.
    let input = key_down_input(0x09, Some("v"), NSEventModifierFlags::Command)
        .expect("Cmd+V must be routed");
    assert_eq!(host.key_down(input), KeyRouted::Consumed);
    // Only the clipboard reaches the PTY — never the preedit.
    assert_eq!(outgoing(&fake), b"pasted");
    // The composition is not silently dropped: still marked for the IME.
    assert_eq!(
        host.app.composition().map(|c| c.text.as_str()),
        Some("かな")
    );
    assert_eq!(host.app.ime_marked_utf16_len(), Some(2));
}

use super::input::{
    NX_DEVICELALTKEYMASK, NX_DEVICERALTKEYMASK, meta_exempt_key, option_meta_applies,
};
use noriba_config::OptionAsMeta;

const OPT: usize = NSEventModifierFlags::Option.0;

fn opt_flags(device: usize) -> NSEventModifierFlags {
    NSEventModifierFlags(OPT | device)
}

#[test]
fn option_meta_applies_matrix() {
    let left = OPT | NX_DEVICELALTKEYMASK;
    let right = OPT | NX_DEVICERALTKEYMASK;
    let both = OPT | NX_DEVICELALTKEYMASK | NX_DEVICERALTKEYMASK;
    for flags in [left, right, both] {
        assert!(!option_meta_applies(flags, OptionAsMeta::Off), "{flags:#x}");
        assert!(option_meta_applies(flags, OptionAsMeta::Both), "{flags:#x}");
    }
    assert!(option_meta_applies(left, OptionAsMeta::Left));
    assert!(!option_meta_applies(right, OptionAsMeta::Left));
    assert!(option_meta_applies(both, OptionAsMeta::Left));
    // No Option at all, or a stale device bit without the Option flag.
    for setting in [OptionAsMeta::Off, OptionAsMeta::Left, OptionAsMeta::Both] {
        assert!(!option_meta_applies(0, setting));
        assert!(!option_meta_applies(NX_DEVICELALTKEYMASK, setting));
    }
}

#[test]
fn only_the_jis_yen_key_is_meta_exempt() {
    assert!(meta_exempt_key(0x5D));
    assert!(!meta_exempt_key(0x0B)); // B
    assert!(!meta_exempt_key(0x2A)); // ANSI backslash
}

fn seeded_host_with(setting: OptionAsMeta) -> Option<(MacHost, Arc<Mutex<noriba_pty::FakePty>>)> {
    let settings = noriba_config::settings::SettingsState {
        keyboard: noriba_config::KeyboardSettings {
            option_as_meta: setting,
        },
        ..Default::default()
    };
    let app = match App::new_test_app_with_settings(settings) {
        Ok(app) => app,
        Err(e) => {
            noriba_render::metal::test_support::report_missing_metal(
                "macos::tests::seeded_host_with",
                &format!("App::new_test_app_with_settings failed: {e:?}"),
            );
            return None;
        }
    };
    let mut host = MacHost::new(
        app,
        MacInputHost::new(RedrawScheduler::with_post(local_queue().0), 1.0),
    );
    let (_tid, fake) = host.app.test_seed_fake_session();
    Some((host, fake))
}

fn press(host: &mut MacHost, key_code: u16, chars: &str, flags: NSEventModifierFlags) -> KeyRouted {
    let input = key_down_input(key_code, Some(chars), flags).expect("Option keys are routed");
    host.key_down(input)
}

#[test]
fn left_option_letter_is_meta_by_default() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    assert_eq!(
        press(&mut host, 0x0B, "b", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake), b"\x1bb");
}

#[test]
fn right_option_letter_is_left_to_appkit_under_left() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    assert_eq!(
        press(&mut host, 0x0B, "b", opt_flags(NX_DEVICERALTKEYMASK)),
        KeyRouted::NotConsumed
    );
    assert!(outgoing(&fake).is_empty());
}

#[test]
fn right_option_letter_is_meta_under_both_and_nothing_is_under_off() {
    let Some((mut both, fake_both)) = seeded_host_with(OptionAsMeta::Both) else {
        return;
    };
    assert_eq!(
        press(&mut both, 0x03, "f", opt_flags(NX_DEVICERALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake_both), b"\x1bf");
    let Some((mut off, fake_off)) = seeded_host_with(OptionAsMeta::Off) else {
        return;
    };
    assert_eq!(
        press(&mut off, 0x0B, "b", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::NotConsumed
    );
    assert!(outgoing(&fake_off).is_empty());
}

#[test]
fn option_arrows_are_word_motion_whatever_the_setting() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Off) else {
        return;
    };
    assert_eq!(
        press(&mut host, 0x7B, "", opt_flags(NX_DEVICERALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(
        press(&mut host, 0x7C, "", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake), b"\x1bb\x1bf");
}

#[test]
fn meta_backspace_sends_esc_del_and_non_meta_arrow_up_stays_plain() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    // readline backward-kill-word.
    assert_eq!(
        press(&mut host, 0x33, "\u{7f}", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::Consumed
    );
    // A non-Meta Option leaves special keys exactly as in mac.3.
    assert_eq!(
        press(&mut host, 0x7E, "", opt_flags(NX_DEVICERALTKEYMASK)),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake), b"\x1b\x7f\x1b[A");
}

#[test]
fn left_option_shift_letter_sends_esc_uppercase_and_right_option_shift_stays_with_appkit() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    // `charactersIgnoringModifiers` keeps Shift, so ⌥⇧B reports "B".
    // Left Option is Meta → ESC + uppercase B (readline M-B), no Shift
    // modifier encoding on top.
    assert_eq!(
        press(
            &mut host,
            0x0B,
            "B",
            opt_flags(NX_DEVICELALTKEYMASK) | NSEventModifierFlags::Shift
        ),
        KeyRouted::Consumed
    );
    assert_eq!(outgoing(&fake), b"\x1bB");
    // Right Option under `left` is not Meta even with Shift: MOD_ALT is
    // stripped, the router leaves the letter alone, and `keyDown:` falls
    // through to `interpretKeyEvents:` (AppKit composes e.g. "ı").
    assert_eq!(
        press(
            &mut host,
            0x0B,
            "B",
            opt_flags(NX_DEVICERALTKEYMASK) | NSEventModifierFlags::Shift
        ),
        KeyRouted::NotConsumed
    );
    assert_eq!(outgoing(&fake), b"\x1bB", "nothing more reached the PTY");
}

#[test]
fn option_yen_is_never_meta() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Both) else {
        return;
    };
    // JIS Option+¥ types "\" through interpretKeyEvents: (Q4).
    assert_eq!(
        press(&mut host, 0x5D, "¥", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::NotConsumed
    );
    assert!(outgoing(&fake).is_empty());
}

#[test]
fn left_option_letter_is_left_to_appkit_while_a_modal_is_open() {
    let Some((mut host, fake)) = seeded_host_with(OptionAsMeta::Left) else {
        return;
    };
    host.app
        .push_modal(crate::state::modal::Modal::new_project());
    // Left Option+E is the dead-key accent: `interpretKeyEvents:` must
    // compose it in the text field instead of the router inserting "e".
    assert_eq!(
        press(&mut host, 0x0E, "e", opt_flags(NX_DEVICELALTKEYMASK)),
        KeyRouted::NotConsumed
    );
    let typed = host.app.modal_stack()[0]
        .text_field()
        .map(|tf| tf.text.clone());
    assert_eq!(typed.as_deref(), Some(""));
    assert!(outgoing(&fake).is_empty(), "the modal traps the key");
}

// ---------------------------------------------------------------------
// Main menu plumbing (v0.5.0-mac.4 Task 5, spec §2-2).
// ---------------------------------------------------------------------

use crate::app::MenuCommand;

#[test]
fn mac_host_menu_paste_reaches_the_pty_through_the_clipboard() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    assert!(host.app.window().write_clipboard_text("echo hi"));
    host.apply(PendingInput::Menu(MenuCommand::Paste));
    assert_eq!(outgoing(&fake), b"echo hi");
}

#[test]
fn mac_host_menu_copy_without_selection_leaves_the_clipboard_alone() {
    let Some((mut host, _fake)) = seeded_host() else {
        return;
    };
    assert!(host.app.window().write_clipboard_text("keep"));
    host.apply(PendingInput::Menu(MenuCommand::Copy));
    assert_eq!(
        host.app.window().read_clipboard_text().as_deref(),
        Some("keep")
    );
}

#[test]
fn mac_host_menu_command_is_ignored_while_a_modal_is_open() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    assert!(host.app.window().write_clipboard_text("echo hi"));
    host.app
        .push_modal(crate::state::modal::Modal::new_project());
    host.apply(PendingInput::Menu(MenuCommand::Paste));
    assert!(outgoing(&fake).is_empty(), "the modal owns all input");
}

// ---------------------------------------------------------------------
// Quit flow (v0.5.0-mac.4 Task 6, spec §2-3).
// ---------------------------------------------------------------------

use super::window::{
    QUIT_CONFIRMED, TerminateReply, close_request_brings_app_forward, terminate_reply,
};

#[test]
fn terminate_reply_lets_only_a_confirmed_quit_through() {
    assert_eq!(terminate_reply(true), TerminateReply::Now);
    assert_eq!(
        terminate_reply(false),
        TerminateReply::CancelAndRequestClose
    );
}

#[test]
fn close_request_brings_the_app_forward_only_for_a_visible_answer() {
    // ExitApp (or the modal that blocked the quit) must be seen, even
    // after Dock ▸ Quit / logout while noriba is hidden or minimized.
    assert!(close_request_brings_app_forward(Some(true), false));
    // A busy host still has the request queued: it may show ExitApp.
    assert!(close_request_brings_app_forward(None, false));
    // Nothing to show, or the quit is already on its way.
    assert!(!close_request_brings_app_forward(Some(false), false));
    assert!(!close_request_brings_app_forward(Some(true), true));
    assert!(!close_request_brings_app_forward(None, true));
}

#[test]
fn headless_post_quit_never_arms_the_terminate_gate() {
    // No test creates an AppKit-backed `Window`, so nothing else in this
    // binary can set the flag.
    Window::headless().post_quit();
    assert!(!QUIT_CONFIRMED.load(std::sync::atomic::Ordering::SeqCst));
}

#[test]
fn close_request_while_a_modal_is_open_does_nothing() {
    // The ⌘Q cancel path re-enters `App::on_close_request` through
    // `PendingInput::CloseRequest`; with a modal up it must be a no-op
    // (Windows parity: ✕ under a modal is ignored).
    let Some(mut host) = test_host() else { return };
    host.app.test_seed_active_terminal();
    host.app
        .push_modal(crate::state::modal::Modal::new_project());

    host.apply(PendingInput::CloseRequest);

    assert_eq!(host.app.modal_stack().len(), 1);
    assert_eq!(
        host.app.modal().map(|m| m.form.kind_name()),
        Some("NewProject")
    );
}

#[test]
fn second_cmd_q_while_exit_app_is_open_neither_stacks_nor_quits() {
    // ⌘Q #1 → applicationShouldTerminate: cancels and re-asks through
    // CloseRequest → ExitApp modal. ⌘Q #2 arrives while that modal is
    // still open: the gate must cancel again (nothing called post_quit)
    // and the re-asked on_close_request must be a no-op — no second
    // ExitApp is stacked and the app does not quit.
    let Some(mut host) = test_host() else { return };
    host.app.test_seed_active_terminal();

    // ⌘Q #1.
    assert_eq!(
        terminate_reply(QUIT_CONFIRMED.load(std::sync::atomic::Ordering::SeqCst)),
        TerminateReply::CancelAndRequestClose
    );
    host.apply(PendingInput::CloseRequest);
    assert_eq!(host.app.modal_stack().len(), 1);
    assert_eq!(
        host.app.modal().map(|m| m.form.kind_name()),
        Some("ExitApp")
    );

    // ⌘Q #2, ExitApp still up.
    assert_eq!(
        terminate_reply(QUIT_CONFIRMED.load(std::sync::atomic::Ordering::SeqCst)),
        TerminateReply::CancelAndRequestClose
    );
    host.apply(PendingInput::CloseRequest);
    assert_eq!(host.app.modal_stack().len(), 1, "no second ExitApp stacked");
    assert_eq!(
        host.app.modal().map(|m| m.form.kind_name()),
        Some("ExitApp")
    );
    assert!(
        !QUIT_CONFIRMED.load(std::sync::atomic::Ordering::SeqCst),
        "the repeated ⌘Q must not confirm a quit"
    );
}

// ---------------------------------------------------------------------
// Window geometry persistence (v0.5.0-mac.4 D2, spec §3-2 / §3-3).
// ---------------------------------------------------------------------

use noriba_config::settings::{SettingsState, WindowGeometry, WindowShowState};
use objc2_foundation::{NSPoint, NSRect, NSSize};

use super::geometry::{cocoa_frame, ns_rect};
use crate::cocoa_geometry::CocoaFrame;

#[test]
fn cocoa_frame_and_ns_rect_round_trip() {
    let rect = NSRect::new(NSPoint::new(10.5, -20.0), NSSize::new(1024.0, 640.0));
    let frame = cocoa_frame(rect);
    assert_eq!(frame, CocoaFrame::new(10.5, -20.0, 1024.0, 640.0));
    assert_eq!(ns_rect(frame), rect);
}

#[test]
fn headless_window_geometry_hooks_are_no_ops() {
    let window = Window::headless();
    window.note_will_zoom();
    window.note_will_enter_full_screen();
    window.note_did_exit_full_screen();
    assert!(window.geometry().is_none());
}

#[test]
fn mac_host_geometry_change_persists_settings_to_the_configured_path() {
    let Some(backend) = noriba_render::metal::test_support::metal_backend(
        "mac_host_geometry_change_persists_settings_to_the_configured_path",
    ) else {
        return;
    };
    let dir = tempfile::TempDir::new().expect("tempdir");
    let paths = crate::app::boot::BootPaths {
        workspace: dir.path().join("workspace.toml"),
        settings: dir.path().join("settings.toml"),
    };
    let saved = WindowGeometry {
        normal_x: 10,
        normal_y: 20,
        normal_width: 900,
        normal_height: 600,
        show_state: WindowShowState::Maximized,
    };
    let settings = SettingsState {
        window: Some(saved.clone()),
        ..SettingsState::default()
    };
    let workspace = noriba_config::workspace::WorkspaceState {
        schema_version: noriba_config::workspace::CURRENT_WORKSPACE_SCHEMA_VERSION,
        sidebar_width: 288.0,
        active_project: None,
        active_terminal: None,
        expanded_projects: Vec::new(),
        projects: Vec::new(),
    };
    let app = App::new_macos(
        backend,
        Window::headless(),
        Arc::new(|| {}),
        &noriba_config::Config::default(),
        1.0,
        Some(workspace),
        None,
        settings,
        crate::cli::Cli::parse_from(["noriba"]),
        Vec::new(),
        paths.persistence(),
    )
    .expect("App::new_macos");
    let mut host = MacHost::new(
        app,
        MacInputHost::new(RedrawScheduler::with_post(local_queue().0), 1.0),
    );

    host.apply(PendingInput::GeometryChanged);
    host.app
        .settings_save
        .take()
        .expect("persistence enabled")
        .flush_and_join();

    let written = noriba_config::settings_io::load(&paths.settings).expect("settings.toml");
    // Headless `Window::geometry()` is `None`, so `mark_settings_dirty`
    // carries the loaded `[window]` over unchanged.
    assert_eq!(written.window, Some(saved));
}

// ---------------------------------------------------------------------
// File drag-and-drop from Finder (v0.5.0-mac.4 spec §4-1).
// ---------------------------------------------------------------------

use std::path::PathBuf;

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSDragOperation, NSPasteboard, NSPasteboardWriting};
use objc2_foundation::{NSArray, NSURL};

use super::dnd::{drag_operation, file_paths_from_pasteboard, file_url_to_path};

#[test]
fn drag_operation_is_copy_when_accepted_and_none_when_refused() {
    assert_eq!(drag_operation(Some(true)), NSDragOperation::Copy);
    assert_eq!(drag_operation(Some(false)), NSDragOperation::None);
}

#[test]
fn drag_operation_is_optimistic_while_the_host_is_busy() {
    // `App::on_drop_files` re-runs the gate when the queued drop applies,
    // so an optimistic answer can never inject a refused drop.
    assert_eq!(drag_operation(None), NSDragOperation::Copy);
}

#[test]
fn file_url_maps_to_its_path_with_spaces_and_japanese() {
    let path = "/tmp/noriba dnd/日本語 (1).txt";
    let url = NSURL::from_file_path(path).expect("file URL");
    assert_eq!(file_url_to_path(&url), Some(PathBuf::from(path)));
}

#[test]
fn non_file_url_has_no_path() {
    let url = NSURL::URLWithString(&NSString::from_str("https://example.com/x")).expect("URL");
    assert_eq!(file_url_to_path(&url), None);
}

#[test]
fn pasteboard_file_urls_read_back_in_order_and_skip_web_urls() {
    let pasteboard = NSPasteboard::pasteboardWithUniqueName();
    pasteboard.clearContents();
    let a = NSURL::from_file_path("/tmp/a b.txt").expect("file URL");
    let web = NSURL::URLWithString(&NSString::from_str("https://example.com/x")).expect("URL");
    let c = NSURL::from_file_path("/tmp/c.txt").expect("file URL");
    let objects: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = vec![
        ProtocolObject::from_retained(a),
        ProtocolObject::from_retained(web),
        ProtocolObject::from_retained(c),
    ];
    assert!(pasteboard.writeObjects(&NSArray::from_retained_slice(&objects)));

    assert_eq!(
        file_paths_from_pasteboard(&pasteboard),
        vec![PathBuf::from("/tmp/a b.txt"), PathBuf::from("/tmp/c.txt")]
    );

    // SAFETY: `releaseGlobally` takes no arguments and returns void; it
    // frees this test's uniquely named pasteboard in the pasteboard server.
    let _: () = unsafe { msg_send![&*pasteboard, releaseGlobally] };
}

#[test]
fn mac_host_drop_files_goes_through_on_drop_files() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.render();
    let body = host
        .app
        .main_terminal_body_rect()
        .expect("body rect after the first frame");
    let scale = host.app.present_scale();
    let x = ((body.x + body.width / 2.0) * scale) as i32;
    let y = ((body.y + body.height / 2.0) * scale) as i32;
    assert!(host.app.drop_would_accept(x, y));

    host.apply(PendingInput::DropFiles {
        paths: vec![PathBuf::from("/tmp/a b.txt")],
        x,
        y,
    });

    assert_eq!(outgoing(&fake), b"/tmp/a\\ b.txt");
}

#[test]
fn mac_host_drop_files_outside_the_body_is_ignored() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.render();
    host.apply(PendingInput::DropFiles {
        paths: vec![PathBuf::from("/tmp/a.txt")],
        x: 0,
        y: 0,
    });
    assert!(outgoing(&fake).is_empty());
}

// ---------------------------------------------------------------------
// v0.5.0-mac.4 F2: attributed preedit (NSMarkedClauseSegment / NSUnderlineStyle)
// ---------------------------------------------------------------------

use objc2_app_kit::{
    NSMarkedClauseSegmentAttributeName, NSUnderlineStyle, NSUnderlineStyleAttributeName,
};
use objc2_foundation::{NSMutableAttributedString, NSNumber, NSRange};

use super::ime::marked_segments;
use crate::composition::{
    MarkedDecoration, MarkedSegment, NS_UNDERLINE_STYLE_THICK, marked_decoration,
};

/// "変換候補" as Kotoeri sends it mid-conversion: clause 0 thick, clause 1 single.
fn kotoeri_preedit() -> objc2::rc::Retained<NSMutableAttributedString> {
    let s = NSMutableAttributedString::from_nsstring(&NSString::from_str("変換候補"));
    // SAFETY: AppKit's exported attribute-name statics; NSNumber is the
    // documented value type for both keys; every range lies inside the
    // 4-unit string.
    unsafe {
        s.addAttribute_value_range(
            NSMarkedClauseSegmentAttributeName,
            &NSNumber::new_isize(0),
            NSRange::new(0, 2),
        );
        s.addAttribute_value_range(
            NSMarkedClauseSegmentAttributeName,
            &NSNumber::new_isize(1),
            NSRange::new(2, 2),
        );
        s.addAttribute_value_range(
            NSUnderlineStyleAttributeName,
            &NSNumber::new_isize(NSUnderlineStyle::Thick.0),
            NSRange::new(0, 2),
        );
        s.addAttribute_value_range(
            NSUnderlineStyleAttributeName,
            &NSNumber::new_isize(NSUnderlineStyle::Single.0),
            NSRange::new(2, 2),
        );
    }
    s
}

#[test]
fn thick_constant_matches_appkit() {
    assert_eq!(NS_UNDERLINE_STYLE_THICK, NSUnderlineStyle::Thick.0);
}

#[test]
fn marked_segments_walk_clause_and_underline_runs() {
    let s = kotoeri_preedit();
    assert_eq!(
        marked_segments(&s),
        vec![
            MarkedSegment {
                start: 0,
                len: 2,
                clause: Some(0),
                underline: NSUnderlineStyle::Thick.0
            },
            MarkedSegment {
                start: 2,
                len: 2,
                clause: Some(1),
                underline: NSUnderlineStyle::Single.0
            },
        ]
    );
    let d = marked_decoration(4, &marked_segments(&s));
    assert_eq!(d.attrs, Some(vec![1, 1, 0, 0]));
    assert_eq!(d.clauses, vec![0, 2, 4]);
}

#[test]
fn an_attribute_less_attributed_string_has_no_decoration() {
    let s = NSAttributedString::from_nsstring(&NSString::from_str("にほん"));
    assert_eq!(
        marked_decoration(3, &marked_segments(&s)),
        MarkedDecoration::default()
    );
    let empty = NSAttributedString::from_nsstring(&NSString::from_str(""));
    assert!(marked_segments(&empty).is_empty());
}

#[test]
fn mac_host_decorated_marked_text_reaches_the_composition_with_clauses() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.apply(PendingInput::ImeSetMarkedDecorated {
        text: "変換候補".into(),
        selected: (0, 2),
        decoration: MarkedDecoration {
            attrs: Some(vec![1, 1, 0, 0]),
            clauses: vec![0, 2, 4],
        },
    });
    let state = host.app.composition().expect("terminal composition");
    assert_eq!(state.attrs, vec![1, 1, 0, 0]);
    assert_eq!(state.clauses, vec![0, 2, 4]);
    assert_eq!(state.cursor_wchar, 2);
    assert!(outgoing(&fake).is_empty(), "preedit never reaches the PTY");

    // No thick run → the selectedRange estimate still marks the target.
    host.apply(PendingInput::ImeSetMarkedDecorated {
        text: "変換候補".into(),
        selected: (2, 2),
        decoration: MarkedDecoration {
            attrs: None,
            clauses: vec![0, 2, 4],
        },
    });
    let state = host.app.composition().expect("still composing");
    assert_eq!(state.attrs, vec![0, 0, 1, 1]);
    assert_eq!(state.clauses, vec![0, 2, 4]);
}
