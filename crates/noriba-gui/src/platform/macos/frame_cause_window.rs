//! #148: the frame-cause half of [`Window`] (why the next frame was asked
//! for), kept apart from `window.rs` for the file size guideline.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use dispatch2::DispatchQueue;
use noriba_pty::WakeFn;

use super::window::{Inner, Window};
use crate::platform::frame_cause::FrameCause;

impl Window {
    /// A [`WakeFn`] that queues a coalesced render from any thread. It
    /// holds only a weak requester, so a PTY reader thread outliving the
    /// view never drops main-thread state.
    pub fn make_wake_fn(&self) -> WakeFn {
        let flags = Arc::clone(&self.frame_cause);
        match self.inner() {
            Inner::AppKit { redraw, .. } => {
                let requester = redraw.requester();
                Arc::new(move || {
                    flags.note_wake();
                    requester.request()
                })
            }
            Inner::Headless { .. } => Arc::new(move || flags.note_wake()),
        }
    }

    /// #148: mark the next frame explicit without queueing a redraw, for a
    /// caller that renders synchronously right after (resize, DPI change).
    pub fn note_explicit_frame(&self) {
        self.frame_cause.note_explicit();
    }

    /// #148: ask for one more frame as a wake, the kind the `WakeFn` asks
    /// for (deferrable to the ambient tick). A main-queue block marks the
    /// wake and requests the redraw once the current render has returned, so
    /// that render cannot consume the mark.
    pub fn request_wake_frame(&self) {
        match self.inner() {
            Inner::AppKit { redraw, .. } => {
                let flags = Arc::clone(&self.frame_cause);
                let requester = redraw.requester();
                DispatchQueue::main().exec_async(move || {
                    flags.note_wake();
                    requester.request();
                });
            }
            Inner::Headless { wake_requests, .. } => {
                wake_requests.fetch_add(1, Ordering::AcqRel);
            }
        }
    }

    /// #148: read and clear why the frame being rendered was asked for.
    pub fn take_frame_cause(&self) -> FrameCause {
        self.frame_cause.take()
    }

    /// #148: call at every exit of a render. A no-op here: `RedrawScheduler`
    /// keeps a request made during render, so no mark needs forgetting.
    pub fn end_render(&self) {}

    /// Test seam: record a wake as the `WakeFn` would, without requesting.
    #[doc(hidden)]
    pub fn test_note_wake(&self) {
        self.frame_cause.note_wake();
    }

    /// Test seam: mark the wake of each `request_wake_frame` a headless
    /// window recorded, as its main-queue block would when it runs.
    #[doc(hidden)]
    pub fn test_deliver_wake_requests(&self) {
        if let Inner::Headless { wake_requests, .. } = self.inner()
            && wake_requests.swap(0, Ordering::AcqRel) > 0
        {
            self.frame_cause.note_wake();
        }
    }
}
