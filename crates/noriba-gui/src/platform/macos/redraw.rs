//! Coalesced main-thread callbacks (spec §2.4, D11).
//!
//! A layer-hosting `NSView` never gets `drawRect:` from `setNeedsDisplay`,
//! so repaints are requested explicitly: any thread calls `request()`, and
//! at most one block sits on the GCD main queue at a time. mac.2 learned
//! the hard way (`ls -R`) that one block per PTY chunk floods the main
//! queue and starves AppKit event dispatch.
//!
//! The main-thread callback is held in a `dispatch2::MainThreadBound`
//! (objc2 0.6.4 has no `MainThreadWeak`, and `objc2::rc::Weak<T>` is only
//! `Send` when `T: Send + Sync`, which a `MainThreadOnly` view is not).
//! Background threads only ever see a [`CoalescedRequester`], which holds
//! a `std::sync::Weak` to that slot: `MainThreadBound`'s `Drop` performs a
//! synchronous hop to the main queue, so the strong owner must stay on the
//! main thread and a PTY reader thread must never be the one to drop it.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, Weak};

use dispatch2::{DispatchQueue, MainThreadBound};
use objc2_foundation::MainThreadMarker;

/// Enqueues a block to run later. Production: the GCD main queue
/// ([`main_queue_post`]); tests inject a local queue.
pub type PostFn = dyn Fn(Box<dyn FnOnce() + Send>) + Send + Sync;

/// The production [`PostFn`]: `DispatchQueue::main().exec_async`.
pub fn main_queue_post() -> Arc<PostFn> {
    Arc::new(|block| DispatchQueue::main().exec_async(block))
}

type Callback = Rc<dyn Fn()>;
type CallbackSlot = OnceLock<MainThreadBound<RefCell<Option<Callback>>>>;

/// Owner of a coalesced main-thread callback. Keep it on the main thread
/// (see the module doc); hand [`CoalescedMainCall::requester`] to other
/// threads instead of a clone of this.
#[derive(Clone)]
pub struct CoalescedMainCall {
    requester: CoalescedRequester,
    slot: Arc<CallbackSlot>,
}

impl CoalescedMainCall {
    pub fn new(post: Arc<PostFn>) -> Self {
        let slot: Arc<CallbackSlot> = Arc::new(OnceLock::new());
        Self {
            requester: CoalescedRequester {
                pending: Arc::new(AtomicBool::new(false)),
                post,
                slot: Arc::downgrade(&slot),
            },
            slot,
        }
    }

    /// Install (or replace) the callback run by each posted block. Safe
    /// to call from inside the callback itself.
    pub fn set_callback(&self, mtm: MainThreadMarker, f: Box<dyn Fn()>) {
        self.cell(mtm).replace(Some(Rc::from(f)));
    }

    /// Drop the callback (e.g. before the view it captures goes away).
    /// Blocks that are already queued become no-ops.
    pub fn clear_callback(&self, mtm: MainThreadMarker) {
        self.cell(mtm).replace(None);
    }

    /// Thread-safe. Queues at most one block.
    pub fn request(&self) {
        self.requester.request();
    }

    /// A `Send + Sync` handle for background threads.
    pub fn requester(&self) -> CoalescedRequester {
        self.requester.clone()
    }

    fn cell(&self, mtm: MainThreadMarker) -> &RefCell<Option<Callback>> {
        self.slot
            .get_or_init(|| MainThreadBound::new(RefCell::new(None), mtm))
            .get(mtm)
    }
}

/// The thread-safe half of a [`CoalescedMainCall`]. Holding one never
/// keeps the main-thread callback alive.
#[derive(Clone)]
pub struct CoalescedRequester {
    /// True while a block is queued and has not started running yet.
    pending: Arc<AtomicBool>,
    post: Arc<PostFn>,
    slot: Weak<CallbackSlot>,
}

impl CoalescedRequester {
    /// Queue one block unless one is already queued. The block clears the
    /// pending flag BEFORE running the callback, so a request made during
    /// or after the callback schedules one more pass instead of being lost.
    pub fn request(&self) {
        if self.pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let pending = self.pending.clone();
        let slot = self.slot.clone();
        (self.post)(Box::new(move || {
            pending.store(false, Ordering::Release);
            run_callback(&slot);
        }));
    }
}

/// Runs on whatever thread the post fn executes blocks on. Without a
/// registered callback (tests, or before the view exists) this never
/// needs the main thread.
fn run_callback(slot: &Weak<CallbackSlot>) {
    let Some(slot) = slot.upgrade() else {
        return;
    };
    let Some(bound) = slot.get() else {
        return;
    };
    let Some(mtm) = MainThreadMarker::new() else {
        tracing::error!("coalesced main-thread callback ran off the main thread; skipped");
        return;
    };
    // Clone the `Rc` out so the `RefCell` is not borrowed while the
    // callback runs (it may re-register itself).
    let callback = bound.get(mtm).borrow().clone();
    if let Some(callback) = callback {
        callback();
    }
}

/// Main-thread-only redraw requester shared by the wake closure, the
/// sync watchdog and `Window::invalidate` (spec §2.4, D11). Task 8 wires
/// the render callback to `TerminalView::render_now`.
#[derive(Clone)]
pub struct RedrawScheduler(CoalescedMainCall);

impl RedrawScheduler {
    /// Production scheduler posting to the GCD main queue.
    pub fn new() -> Self {
        Self::with_post(main_queue_post())
    }

    /// Scheduler with an injected post fn (tests).
    pub fn with_post(post: Arc<PostFn>) -> Self {
        Self(CoalescedMainCall::new(post))
    }

    /// Main thread only. The view is `MainThreadOnly` and is never
    /// captured by the scheduler itself; the callback owns whatever
    /// handle it needs.
    pub fn set_render_callback(&self, mtm: MainThreadMarker, f: Box<dyn Fn()>) {
        self.0.set_callback(mtm, f);
    }

    /// Drop the render callback; queued blocks become no-ops.
    pub fn clear_render_callback(&self, mtm: MainThreadMarker) {
        self.0.clear_callback(mtm);
    }

    /// Thread-safe. Queues at most one render block on the main queue.
    pub fn request(&self) {
        self.0.request();
    }

    /// A `Send + Sync` handle for background threads (the PTY `WakeFn`,
    /// the sync watchdog).
    pub fn requester(&self) -> CoalescedRequester {
        self.0.requester()
    }
}

impl Default for RedrawScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for RedrawScheduler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RedrawScheduler")
            .field("pending", &self.0.requester.pending.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}
