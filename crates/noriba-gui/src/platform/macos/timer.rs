//! Animation tick / cursor blink background threads and the `?2026`
//! sync-output watchdog (spec §2.6, D12).
//!
//! A port of `platform/windows/timer.rs`: two condvar-parked threads
//! (anim 16ms, blink 400ms) whose only OS-specific step is the delivery —
//! each tick posts a coalesced block to the GCD main queue instead of a
//! `PostMessage`. The watchdog is a one-shot `dispatch_after(50ms)` guarded
//! by a generation counter; Windows uses a repeating `SetTimer`, but the
//! router re-arms on every `SyncPending` frame, so one-shot is equivalent.
//!
//! `CAMetalDisplayLink`-driven ticks are deferred to the mac.5 power
//! optimization, where they can be measured together with partial redraw.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, Once, PoisonError};
use std::thread;
use std::time::Duration;

use dispatch2::{DispatchQueue, DispatchTime};
use objc2_foundation::MainThreadMarker;

use super::redraw::{CoalescedMainCall, RedrawScheduler, main_queue_post};

/// Animation tick period (matches Windows).
const ANIM_INTERVAL: Duration = Duration::from_millis(16);
/// Cursor blink period — the DEC / xterm 400ms convention (matches Windows).
const BLINK_INTERVAL: Duration = Duration::from_millis(400);
/// Delay before the sync watchdog re-requests a redraw (matches Windows).
const SYNC_WATCHDOG_DELAY: Duration = Duration::from_millis(50);

#[derive(Debug)]
struct TickState {
    awake: bool,
    stopped: bool,
}

/// Park / wake switch for one tick thread.
#[derive(Debug)]
pub struct TickWake {
    state: Mutex<TickState>,
    cvar: Condvar,
    /// Bumped by `tick_thread_body` every time it stops ticking and is
    /// about to re-enter its parked wait. Test-only: lets a test wait for
    /// the thread to have actually parked (`parked_count()` change)
    /// instead of sleeping a fixed duration and racing the thread's
    /// last in-flight tick.
    #[cfg(test)]
    parked_count: AtomicU64,
}

impl TickWake {
    pub const fn new(awake: bool) -> Self {
        Self {
            state: Mutex::new(TickState {
                awake,
                stopped: false,
            }),
            cvar: Condvar::new(),
            #[cfg(test)]
            parked_count: AtomicU64::new(0),
        }
    }

    /// Wake (`true`) or park (`false`) the thread driven by this switch.
    pub fn set_awake(&self, awake: bool) {
        let mut state = self.lock();
        state.awake = awake;
        if awake {
            self.cvar.notify_all();
        }
    }

    pub fn is_awake(&self) -> bool {
        self.lock().awake
    }

    /// Make `tick_thread_body` return. The production threads run for the
    /// process lifetime; only tests stop theirs.
    #[cfg(test)]
    pub fn stop(&self) {
        self.lock().stopped = true;
        self.cvar.notify_all();
    }

    /// Number of times the thread has stopped ticking and re-entered its
    /// parked wait. Test-only.
    #[cfg(test)]
    pub fn parked_count(&self) -> u64 {
        self.parked_count.load(Ordering::SeqCst)
    }

    #[cfg(test)]
    fn mark_parked(&self) {
        self.parked_count.fetch_add(1, Ordering::SeqCst);
    }

    fn lock(&self) -> MutexGuard<'_, TickState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Body of a tick thread: sleeps on `wake` while parked, and calls
/// `on_tick` every `interval` while awake (mirror of the Windows
/// `anim_tick_thread_body` / `blink_tick_thread_body`).
pub fn tick_thread_body(wake: &TickWake, interval: Duration, mut on_tick: impl FnMut()) {
    loop {
        {
            let state = wake.lock();
            let state = wake
                .cvar
                .wait_while(state, |s| !s.awake && !s.stopped)
                .unwrap_or_else(PoisonError::into_inner);
            if state.stopped {
                return;
            }
        }
        loop {
            thread::sleep(interval);
            let state = wake.lock();
            if state.stopped {
                return;
            }
            if !state.awake {
                #[cfg(test)]
                wake.mark_parked();
                break;
            }
            drop(state);
            on_tick();
        }
    }
}

/// Starts parked; `App` wakes it when an animation begins.
static ANIM_TICK_WAKE: TickWake = TickWake::new(false);
/// Boot default `true`, as on Windows, so the cursor blinks before the
/// first `App::refresh_blink_tick_awake` decides otherwise.
static BLINK_TICK_WAKE: TickWake = TickWake::new(true);

/// Coalesced main-queue deliveries for the two ticks. Statics are never
/// dropped, so their `MainThreadBound` callback slots never hop threads.
static ANIM_TICK_CALL: LazyLock<CoalescedMainCall> =
    LazyLock::new(|| CoalescedMainCall::new(main_queue_post()));
static BLINK_TICK_CALL: LazyLock<CoalescedMainCall> =
    LazyLock::new(|| CoalescedMainCall::new(main_queue_post()));

static TICK_THREADS: Once = Once::new();

/// Wake or park the animation tick thread.
pub fn set_anim_tick_awake(awake: bool) {
    ANIM_TICK_WAKE.set_awake(awake);
}

/// Test-only: whether the animation tick thread is currently woken.
#[doc(hidden)]
pub fn anim_tick_is_awake() -> bool {
    ANIM_TICK_WAKE.is_awake()
}

/// Wake or park the cursor-blink tick thread. Called by
/// `App::refresh_blink_tick_awake`.
pub fn set_blink_tick_awake(awake: bool) {
    BLINK_TICK_WAKE.set_awake(awake);
}

/// Register the main-thread tick handlers (`TerminalView::install_callbacks`
/// wires them to dispatch `PendingInput::{AnimTick, BlinkTick}`, which
/// `InputRouter::{on_anim_tick, on_blink_tick}` handle) and spawn the two
/// tick threads on the first call. Calling again replaces the handlers; the
/// threads are spawned only once per process. A tick that fires while a
/// previous tick block is still queued is coalesced into it.
pub fn start_tick_threads(
    mtm: MainThreadMarker,
    on_anim_tick: Box<dyn Fn()>,
    on_blink_tick: Box<dyn Fn()>,
) {
    ANIM_TICK_CALL.set_callback(mtm, on_anim_tick);
    BLINK_TICK_CALL.set_callback(mtm, on_blink_tick);
    TICK_THREADS.call_once(|| {
        let anim = ANIM_TICK_CALL.requester();
        let blink = BLINK_TICK_CALL.requester();
        spawn_tick_thread(
            "noriba-anim-tick",
            &ANIM_TICK_WAKE,
            ANIM_INTERVAL,
            move || anim.request(),
        );
        spawn_tick_thread(
            "noriba-blink-tick",
            &BLINK_TICK_WAKE,
            BLINK_INTERVAL,
            move || blink.request(),
        );
    });
}

/// Unregister the tick handlers (e.g. before the view hosting `App` is
/// torn down). Queued tick blocks become no-ops; the threads keep running.
pub fn clear_tick_callbacks(mtm: MainThreadMarker) {
    ANIM_TICK_CALL.clear_callback(mtm);
    BLINK_TICK_CALL.clear_callback(mtm);
}

fn spawn_tick_thread(
    name: &str,
    wake: &'static TickWake,
    interval: Duration,
    on_tick: impl FnMut() + Send + 'static,
) {
    let spawned = thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || tick_thread_body(wake, interval, on_tick));
    if let Err(e) = spawned {
        tracing::error!("failed to spawn {name} thread: {e}");
    }
}

/// Generation counter behind the one-shot sync watchdog: every `arm` and
/// `cancel` bumps the generation, so only the most recent arm's delayed
/// block still matches when it fires.
#[derive(Debug, Default)]
pub struct SyncWatchdog {
    generation: AtomicU64,
}

impl SyncWatchdog {
    pub const fn new() -> Self {
        Self {
            generation: AtomicU64::new(0),
        }
    }

    /// Start a new deadline; returns the token its delayed block must hold.
    pub fn arm(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// Invalidate every outstanding token.
    pub fn cancel(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }

    /// Run `f` only if `token` came from the latest `arm` and no `cancel`
    /// happened since.
    pub fn fire_if_current(&self, token: u64, f: impl FnOnce()) {
        if self.generation.load(Ordering::Acquire) == token {
            f();
        }
    }
}

static SYNC_WATCHDOG: SyncWatchdog = SyncWatchdog::new();

/// Request one more redraw 50ms from now so `App::render` can notice the
/// `?2026` deadline even if the child never sends the closing ESU. Re-arming
/// supersedes the previous deadline (like Windows' `SetTimer` on the same id).
pub fn arm_sync_watchdog(redraw: &RedrawScheduler) {
    let token = SYNC_WATCHDOG.arm();
    let requester = redraw.requester();
    let Ok(when) = DispatchTime::try_from(SYNC_WATCHDOG_DELAY) else {
        // Unreachable for a 50ms constant; fall back to an immediate redraw.
        requester.request();
        return;
    };
    let queued = DispatchQueue::main().after(when, move || {
        SYNC_WATCHDOG.fire_if_current(token, || requester.request());
    });
    if let Err(e) = queued {
        tracing::warn!("failed to arm the sync watchdog: {e:?}");
    }
}

/// Cancel the pending sync watchdog, if any. Called once a paint succeeds.
pub fn cancel_sync_watchdog() {
    SYNC_WATCHDOG.cancel();
}
