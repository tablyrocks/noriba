//! #148: why the next frame was asked for, so `App::render` can tell a frame
//! that only background output woke (deferrable to the ambient tick) from one
//! somebody explicitly requested (never deferred).

use std::sync::atomic::{AtomicBool, Ordering};

/// What asked for a frame since the last [`FrameCauseFlags::take`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameCause {
    /// The `WakeFn` fired (PTY output, an exit, a messaging event), or a
    /// `request_wake_frame` (a background backlog) was dispatched.
    pub wake: bool,
    /// An explicit request: `invalidate`, a body-rect invalidate, a deadline
    /// wake or `request_frame_after_render`.
    pub explicit: bool,
}

/// The flags behind [`FrameCause`], shared by a window and its `WakeFn`.
#[derive(Debug, Default)]
pub(crate) struct FrameCauseFlags {
    wake: AtomicBool,
    explicit: AtomicBool,
}

impl FrameCauseFlags {
    /// Record a wake; called by the `WakeFn` from any thread.
    pub(crate) fn note_wake(&self) {
        self.wake.store(true, Ordering::Release);
    }

    /// Record an explicit request; called on the UI thread.
    pub(crate) fn note_explicit(&self) {
        self.explicit.store(true, Ordering::Release);
    }

    /// Forget an explicit request (Windows: the post-paint `ValidateRect`
    /// wipes one made inside `render`).
    #[cfg(target_os = "windows")]
    pub(crate) fn clear_explicit(&self) {
        self.explicit.store(false, Ordering::Release);
    }

    /// Read and clear both flags.
    pub(crate) fn take(&self) -> FrameCause {
        FrameCause {
            wake: self.wake.swap(false, Ordering::AcqRel),
            explicit: self.explicit.swap(false, Ordering::AcqRel),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn take_reads_and_clears_both_flags() {
        let f = FrameCauseFlags::default();
        f.note_wake();
        assert_eq!(
            f.take(),
            FrameCause {
                wake: true,
                explicit: false
            }
        );
        assert_eq!(f.take(), FrameCause::default());
        f.note_explicit();
        f.note_wake();
        assert_eq!(
            f.take(),
            FrameCause {
                wake: true,
                explicit: true
            }
        );
    }
}
