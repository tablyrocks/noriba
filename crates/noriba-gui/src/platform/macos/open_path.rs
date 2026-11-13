//! `Window::open_path` and `platform_is_package` (issue #3), the macOS side
//! of the Windows `ShellExecuteW("open", path)`: Finder / the default app
//! through `NSWorkspace openURL:`. The call is recorded as
//! `SideEffect::OpenPath` while a test has record mode on. `show_in_folder`
//! (#169) only selects a file in Finder (`SideEffect::RevealPath`).

use std::path::{Path, PathBuf};

use objc2::rc::Retained;
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSArray, NSNumber, NSString, NSURL, NSURLIsPackageKey};

use super::side_effects::{self, SideEffect};
use super::window::Window;

impl Window {
    /// Open `path` with its default app (a folder in Finder). `is_dir` comes
    /// from the probe: no stat here, this runs on the UI thread. Best effort: a
    /// failure is only logged. A headless window only records it (when a
    /// test turned record mode on).
    pub fn open_path(&self, path: &Path, is_dir: bool) {
        if side_effects::note(SideEffect::OpenPath(path.to_path_buf())) {
            return;
        }
        if self.is_headless() {
            return;
        }
        let Some(s) = path.to_str() else {
            tracing::warn!(path = %path.display(), "not a valid file URL");
            return;
        };
        let url = NSURL::fileURLWithPath_isDirectory(&NSString::from_str(s), is_dir);
        if !NSWorkspace::sharedWorkspace().openURL(&url) {
            tracing::warn!(path = %path.display(), "NSWorkspace failed to open the path");
        }
    }

    /// Reveal `path` in Finder: its folder opens with the file selected
    /// (`activateFileViewerSelectingURLs:`). The file is never opened. A
    /// headless window only records it (when a test turned record mode on).
    pub fn show_in_folder(&self, path: &Path) {
        if side_effects::note(SideEffect::RevealPath(path.to_path_buf())) {
            return;
        }
        if self.is_headless() {
            return;
        }
        let Some(s) = path.to_str() else {
            tracing::warn!("show in folder: the path is not a valid file URL");
            return;
        };
        let url = NSURL::fileURLWithPath(&NSString::from_str(s));
        NSWorkspace::sharedWorkspace()
            .activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url]));
    }

    /// Test-only: the paths `show_in_folder` was asked to reveal (drains
    /// the recorder like `test_opened_paths`).
    #[doc(hidden)]
    pub fn test_shown_in_folder(&self) -> Vec<PathBuf> {
        side_effects::take_for_test()
            .into_iter()
            .filter_map(|e| match e {
                SideEffect::RevealPath(p) => Some(p),
                _ => None,
            })
            .collect()
    }

    /// Test-only: the paths `open_path` was asked to open (drains the
    /// recorder like `test_opened_urls`).
    #[doc(hidden)]
    pub fn test_opened_paths(&self) -> Vec<PathBuf> {
        side_effects::take_for_test()
            .into_iter()
            .filter_map(|e| match e {
                SideEffect::OpenPath(p) => Some(p),
                _ => None,
            })
            .collect()
    }

    /// WSL does not exist on macOS.
    pub fn wsl_default_distribution(&self) -> Option<String> {
        None
    }
}

/// Whether `path` is an app bundle or other file package
/// (`NSURLIsPackageKey` resource value; Foundation, so the probe thread may
/// call it). Non-UTF-8 paths and lookup errors are `false`.
pub fn platform_is_package(path: &Path) -> bool {
    let Some(s) = path.to_str() else {
        return false;
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(s));
    let mut value: Option<Retained<objc2::runtime::AnyObject>> = None;
    // SAFETY: `NSURLIsPackageKey` yields an NSNumber (or nothing); the type
    // is checked with `downcast_ref` before use.
    let ok = unsafe { url.getResourceValue_forKey_error(&mut value, NSURLIsPackageKey) };
    ok.is_ok()
        && value
            .as_ref()
            .and_then(|v| v.downcast_ref::<NSNumber>())
            .is_some_and(|n| n.boolValue())
}
