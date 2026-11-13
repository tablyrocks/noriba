//! "Clear browser data" (spec §4 [where logins are kept]): a window-level
//! request that works with no terminal. The shared profile is cleared through
//! a live WebView; with an environment but no page open, through a throwaway
//! controller made only for that; with no environment ever made the folder is
//! deleted. The profile folder is never deleted under a live environment (the
//! browser process has its files open).

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::HWND;
use windows::core::Interface;

use super::Internal;
use crate::state::ids::TerminalId;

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
/// queued as `Internal::ClearCompleted(who, ..)`.
pub(super) fn start_clear(hwnd: HWND, webview: &ICoreWebView2, who: Option<TerminalId>) {
    if super::test_seams::take_clear_failure(hwnd) {
        return super::queue_internal(
            hwnd,
            Internal::ClearCompleted(who, Err("test failure".into())),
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
                    Internal::ClearCompleted(who, result.map_err(|e| e.to_string())),
                );
                Ok(())
            }));
        unsafe { profile2.ClearBrowsingDataAll(&handler) }
    })();
    if let Err(e) = started {
        super::queue_internal(
            hwnd,
            Internal::ClearCompleted(who, Err(format!("could not start clearing: {e}"))),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
