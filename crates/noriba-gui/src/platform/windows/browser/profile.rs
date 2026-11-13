//! "Clear browser data" (spec §4 [where logins are kept]): a window-level
//! request that works with no terminal. The shared profile is cleared through
//! a live WebView; with no WebView and no environment ever made the folder is
//! deleted; with an environment but no WebView nothing is touched.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::core::Interface;

/// What the host does with a confirmed request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ClearPlan {
    /// `Profile2::ClearBrowsingDataAll` through a ready WebView.
    Profile,
    /// Nothing uses the profile folder: delete it.
    DeleteFolder,
    /// An environment exists (or is being made) but no WebView is ready to
    /// clear through: the browser process has the profile files open, so
    /// deleting them would fail half-way or corrupt the profile. Left alone.
    Skip,
}

pub(super) fn clear_plan(has_ready_view: bool, environment_made: bool) -> ClearPlan {
    if has_ready_view {
        ClearPlan::Profile
    } else if environment_made {
        ClearPlan::Skip
    } else {
        ClearPlan::DeleteFolder
    }
}

/// Start clearing everything the profile of `webview` keeps.
pub(super) fn clear_profile(webview: &ICoreWebView2) {
    let started = (|| -> windows::core::Result<()> {
        let profile = unsafe { webview.cast::<ICoreWebView2_13>()?.Profile()? };
        let profile2: ICoreWebView2Profile2 = profile.cast()?;
        let handler = webview2_com::ClearBrowsingDataCompletedHandler::create(Box::new(|result| {
            if let Err(e) = result {
                tracing::warn!(error = %e, "browser: clearing the profile failed");
            }
            Ok(())
        }));
        unsafe { profile2.ClearBrowsingDataAll(&handler) }
    })();
    if let Err(e) = started {
        tracing::warn!(error = %e, "browser: could not start clearing the profile");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ready_view_clears_the_profile_through_itself() {
        assert_eq!(clear_plan(true, true), ClearPlan::Profile);
    }

    #[test]
    fn no_environment_means_the_folder_goes() {
        assert_eq!(clear_plan(false, false), ClearPlan::DeleteFolder);
    }

    #[test]
    fn an_environment_without_a_view_is_never_deleted_under() {
        assert_eq!(clear_plan(false, true), ClearPlan::Skip);
    }
}
