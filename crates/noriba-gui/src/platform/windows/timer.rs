//! Animation tick / cursor blink background threads and the sync-output
//! watchdog timer. Moved out of `platform/windows/mod.rs` verbatim during
//! the v0.4.5 platform split — `wnd_proc.rs` drives `run_event_loop`'s
//! background threads through `anim_tick_thread_body` and
//! `BLINK_INTERVAL_MS`.

use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_APP};

/// How often (ms) the blink tick fires. 400ms matches the DEC / xterm
/// convention and feels less busy than the Windows console's ~250ms default.
pub(super) const BLINK_INTERVAL_MS: u32 = 400;

/// Custom Windows message posted from background threads (e.g. the PTY reader
/// thread) to nudge the main event loop into repainting. `PostMessage` is one
/// of the few Win32 APIs that is safe to call from any thread.
pub const WM_NORIBA_WAKE: u32 = WM_APP + 1;

/// #148: `WM_NORIBA_WAKE`'s WPARAM from `Window::request_frame_after_render`;
/// `wnd_proc` marks the frame explicit when it dispatches it.
pub const WAKE_WPARAM_EXPLICIT: usize = 1;

/// #148: `WM_NORIBA_WAKE`'s WPARAM from `Window::request_wake_frame`; `wnd_proc`
/// marks the frame a wake when it dispatches it, so the render that asked
/// for it does not consume the mark.
pub const WAKE_WPARAM_DEFERRED_WAKE: usize = 2;

/// Cursor blink tick, posted from a dedicated background thread. `SetTimer`
/// silently fails to deliver either WM_TIMER or its TIMERPROC callback in
/// this app on Windows 11 for reasons that are not reproducible in isolation
/// (both the message and the callback fire in a fresh Win32 sample). Routing
/// the tick through `PostMessage` — the same path the WakeFn already uses
/// successfully — sidesteps the problem completely.
pub const WM_NORIBA_BLINK: u32 = WM_APP + 2;

/// Animation tick, posted from a dedicated background thread while
/// `AnimationState::is_active()` returns true. Same PostMessage
/// pattern as WM_NORIBA_BLINK for the same reason (SetTimer has
/// been observed to silently drop callbacks on Win11). See
/// `crates/noriba-gui/src/animation.rs` for the state machine.
pub const WM_NORIBA_ANIM_TICK: u32 = WM_APP + 3;

/// v0.5.0: WebView2 callbacks queued work for this window; `wnd_proc`
/// flushes the viewer host and hands App-facing events to the handler.
pub const WM_NORIBA_VIEWER: u32 = WM_APP + 4;

/// v0.5.2: a toast was clicked (queued by the WinRT `Activated` callback);
/// `wnd_proc` drains `os_notify::take_clicked` and hands the ids to the handler.
pub const WM_NORIBA_OS_NOTIFY: u32 = WM_APP + 5;

/// v0.5.10: a deadline asked for by `Window::request_frame_at` was reached
/// (posted by the thread in `deadline.rs`); `wnd_proc` hands it to
/// `WindowHandler::on_deadline`.
pub const WM_NORIBA_DEADLINE: u32 = WM_APP + 6;

/// #144: the notification-area icon's callback (`uCallbackMessage`); `wnd_proc` turns a click
/// into `WindowHandler::on_status_item_input`.
pub const WM_NORIBA_TRAY: u32 = WM_APP + 7;

/// #169: browser WebView2 callbacks queued work for this window; `wnd_proc`
/// flushes the browser host and hands App-facing results to the handler.
pub const WM_NORIBA_BROWSER: u32 = WM_APP + 8;

/// Wake state for the animation tick thread. The thread spawned by
/// `run_event_loop` sleeps on the condvar until `awake` becomes true;
/// while awake it posts WM_NORIBA_ANIM_TICK every 16ms.
/// Runners set this via `set_anim_tick_awake` when their
/// `AnimationState::is_active()` transitions.
static ANIM_TICK_WAKE: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

/// Wake or park the animation tick thread. Called by a `WindowHandler`
/// (typically from `on_anim_tick` or wherever `AnimationState`
/// transitions) once P2+ starts driving real animations; unused in the
/// Phase 0 scaffold since `AnimationState::is_active()` always returns
/// `false`.
#[allow(dead_code)]
pub fn set_anim_tick_awake(awake: bool) {
    let (lock, cvar) = &ANIM_TICK_WAKE;
    let mut state = lock.lock().unwrap();
    *state = awake;
    if awake {
        cvar.notify_all();
    }
}

/// Test-only: whether the animation tick thread is currently woken
/// (the last `set_anim_tick_awake` value).
#[doc(hidden)]
pub fn anim_tick_is_awake() -> bool {
    *ANIM_TICK_WAKE.0.lock().unwrap()
}

/// Body of the dedicated animation-tick thread spawned by
/// `run_event_loop`. Sleeps on `ANIM_TICK_WAKE` until woken, then posts
/// `WM_NORIBA_ANIM_TICK` every 16ms until put back to sleep.
pub(super) fn anim_tick_thread_body(hwnd_isize: isize) {
    let (lock, cvar) = &ANIM_TICK_WAKE;
    loop {
        // Sleep until awake.
        {
            let state = lock.lock().unwrap();
            let _guard = cvar.wait_while(state, |awake| !*awake).unwrap();
        }
        // While awake: post WM_NORIBA_ANIM_TICK every 16ms.
        loop {
            thread::sleep(Duration::from_millis(16));
            let state = lock.lock().unwrap();
            if !*state {
                break; // back to outer sleep
            }
            drop(state);
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_isize as *mut _)),
                    WM_NORIBA_ANIM_TICK,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

/// Wake state for the cursor-blink tick thread. Mirrors `ANIM_TICK_WAKE`
/// (v0.4.5 pattern). Boot default is `true` so blink continues normally
/// until `App::new`'s initial `refresh_blink_tick_awake()` call decides
/// otherwise — prevents a startup regression where blink would be off
/// for the first frame before the first WM_ACTIVATE lands.
static BLINK_TICK_WAKE: (Mutex<bool>, Condvar) = (Mutex::new(true), Condvar::new());

/// Wake or park the blink-tick thread. Called by `App::refresh_blink_tick_awake`
/// whenever any input to the `should_blink_tick()` composite predicate
/// changes (focus, minimize, modal open/close, cursor_blinking setting,
/// active_terminal presence).
pub fn set_blink_tick_awake(awake: bool) {
    let (lock, cvar) = &BLINK_TICK_WAKE;
    let mut state = lock.lock().unwrap();
    *state = awake;
    if awake {
        cvar.notify_all();
    }
}

/// Body of the cursor-blink tick thread spawned by `run_event_loop`.
/// Sleeps on `BLINK_TICK_WAKE` when parked, wakes and posts
/// `WM_NORIBA_BLINK` every `BLINK_INTERVAL_MS` while awake.
pub(super) fn blink_tick_thread_body(hwnd_isize: isize) {
    let (lock, cvar) = &BLINK_TICK_WAKE;
    loop {
        // Sleep until awake.
        {
            let state = lock.lock().unwrap();
            let _guard = cvar.wait_while(state, |awake| !*awake).unwrap();
        }
        // While awake: post WM_NORIBA_BLINK every BLINK_INTERVAL_MS ms.
        loop {
            thread::sleep(Duration::from_millis(BLINK_INTERVAL_MS as u64));
            let state = lock.lock().unwrap();
            if !*state {
                break; // back to outer sleep
            }
            drop(state);
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(hwnd_isize as *mut _)),
                    WM_NORIBA_BLINK,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
    }
}

/// Timer id used for the `?2026` sync-output watchdog, passed to
/// `SetTimer` / `KillTimer` and compared against `wparam.0` in the
/// `WM_TIMER` arm of `wnd_proc`. NOTE: `SetTimer` has previously been
/// observed to silently fail to deliver `WM_TIMER` in this app on some
/// Windows 11 machines for reasons not reproducible in isolation (see
/// the `WM_NORIBA_BLINK` doc comment above, which routes around it via a
/// background-thread `PostMessage` instead). This watchdog uses
/// `SetTimer` anyway because a missed tick only delays the eventual
/// unblock (the next real PTY write still drives a repaint via
/// `WM_NORIBA_WAKE`) rather than losing state — confirm with a manual
/// smoke test that exercises a `?2026` block if you touch this path.
pub const WM_NORIBA_SYNC_TIMER_ID: usize = 1;

/// Arm the sync-watchdog timer so the next tick (50ms) re-invalidates the
/// window, giving `App::render` another chance to notice the 150ms
/// deadline has passed even if the child never sends the closing ESU.
pub fn arm_sync_watchdog(hwnd: HWND) {
    unsafe {
        let _ = SetTimer(Some(hwnd), WM_NORIBA_SYNC_TIMER_ID, 50, None);
    }
}

/// Cancel the sync-watchdog timer. Called once a paint actually succeeds
/// so the timer doesn't keep firing after the sync block has ended.
pub fn cancel_sync_watchdog(hwnd: HWND) {
    unsafe {
        let _ = KillTimer(Some(hwnd), WM_NORIBA_SYNC_TIMER_ID);
    }
}
