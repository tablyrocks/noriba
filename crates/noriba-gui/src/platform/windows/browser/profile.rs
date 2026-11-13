//! "Clear browser data" (spec §4 [where logins are kept]): a window-level
//! request that works with no terminal. The shared profile is cleared through
//! a live WebView; with an environment but no page open, through a throwaway
//! controller made only for that; with no environment held now the folder is
//! deleted (also after the browser process exited or the browser failed: then
//! nothing else could clear it, and a delete that fails part way because the
//! old process still holds files is reported to the user). The folder is never
//! deleted under a live environment (the browser process has its files open).
//! A second noriba process on the same folder (`NORIBA_NO_SINGLE_INSTANCE`) is
//! outside this per-window check.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::HWND;
use windows::core::Interface;

use super::Internal;
use crate::state::ids::TerminalId;

/// Which clear a completion belongs to, so it releases only its own hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::platform::windows) enum ClearVia {
    /// Through a view that was already ready (the terminal it belongs to).
    Ready(TerminalId),
    /// Through the throwaway controller.
    Throwaway,
    /// Through a view whose first page waits for it: the terminal and the
    /// generation the view was made for.
    FirstLoad(TerminalId, u64),
}

impl ClearVia {
    /// Whether this completion ends the throwaway controller's job.
    pub(super) fn ends_throwaway(self) -> bool {
        matches!(self, ClearVia::Throwaway)
    }

    /// The terminal whose view this clear runs through, if it runs through one.
    pub(super) fn view_of(self) -> Option<TerminalId> {
        match self {
            ClearVia::Ready(t) | ClearVia::FirstLoad(t, _) => Some(t),
            ClearVia::Throwaway => None,
        }
    }

    /// Whether this completion releases the held first page of the view of
    /// `tid` that was made for generation `born` (a view of the same terminal
    /// made later has another one).
    pub(super) fn releases(self, tid: TerminalId, born: u64) -> bool {
        matches!(self, ClearVia::FirstLoad(t, g) if t == tid && g == born)
    }
}

/// What the host does with a confirmed request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ClearPlan {
    /// `Profile2::ClearBrowsingDataAll` through a ready WebView.
    Profile,
    /// A WebView is still being made: the request waits for it.
    Wait,
    /// An environment exists but no WebView does: make a throwaway,
    /// never-shown controller and clear through it.
    Throwaway,
    /// Nothing uses the profile folder: delete it.
    DeleteFolder,
}

/// `controllers_pending`: a view or the throwaway controller is being made
/// (or the environment itself is).
pub(super) fn clear_plan(
    has_ready_view: bool,
    controllers_pending: bool,
    environment_made: bool,
) -> ClearPlan {
    if has_ready_view {
        ClearPlan::Profile
    } else if controllers_pending {
        ClearPlan::Wait
    } else if environment_made {
        ClearPlan::Throwaway
    } else {
        ClearPlan::DeleteFolder
    }
}

/// Start clearing everything the profile of `webview` keeps; the outcome is
/// queued as `Internal::ClearCompleted(via, ..)`.
pub(super) fn start_clear(hwnd: HWND, webview: &ICoreWebView2, via: ClearVia) {
    if super::test_seams::take_clear_failure(hwnd) {
        return super::queue_internal(
            hwnd,
            Internal::ClearCompleted(via, Err("test failure".into())),
        );
    }
    let started = (|| -> windows::core::Result<()> {
        let profile = unsafe { webview.cast::<ICoreWebView2_13>()?.Profile()? };
        let profile2: ICoreWebView2Profile2 = profile.cast()?;
        let raw = hwnd.0 as isize;
        let handler =
            webview2_com::ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
                super::queue_internal(
                    HWND(raw as *mut core::ffi::c_void),
                    Internal::ClearCompleted(via, result.map_err(|e| e.to_string())),
                );
                Ok(())
            }));
        unsafe { profile2.ClearBrowsingDataAll(&handler) }
    })();
    if let Err(e) = started {
        super::queue_internal(
            hwnd,
            Internal::ClearCompleted(via, Err(format!("could not start clearing: {e}"))),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_completion_releases_only_its_own_hold() {
        let (t, other) = (TerminalId::new(), TerminalId::new());
        let via = ClearVia::FirstLoad(t, 3);
        assert!(via.releases(t, 3));
        assert!(!via.releases(t, 4), "a view made later was released");
        assert!(!via.releases(other, 3), "another terminal was released");
        assert!(!ClearVia::Ready(t).releases(t, 3));
        assert!(!ClearVia::Throwaway.releases(t, 3));
    }

    #[test]
    fn only_the_throwaways_own_completion_ends_it() {
        assert!(ClearVia::Throwaway.ends_throwaway());
        assert!(!ClearVia::Ready(TerminalId::new()).ends_throwaway());
        assert!(!ClearVia::FirstLoad(TerminalId::new(), 1).ends_throwaway());
    }

    #[test]
    fn a_ready_view_clears_the_profile_through_itself() {
        assert_eq!(clear_plan(true, true, true), ClearPlan::Profile);
    }

    #[test]
    fn no_environment_means_the_folder_goes() {
        assert_eq!(clear_plan(false, false, false), ClearPlan::DeleteFolder);
    }

    #[test]
    fn a_view_still_being_made_is_waited_for() {
        assert_eq!(clear_plan(false, true, true), ClearPlan::Wait);
    }

    #[test]
    fn an_environment_without_a_view_clears_through_a_throwaway_never_deleting() {
        assert_eq!(clear_plan(false, false, true), ClearPlan::Throwaway);
    }
}
