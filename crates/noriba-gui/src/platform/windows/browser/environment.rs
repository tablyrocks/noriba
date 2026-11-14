//! The browser's WebView2 environment and controllers. One environment per
//! window (one profile folder), always created with the same options: the
//! same `CoreWebView2EnvironmentOptions` and the one fixed browser argument
//! below, so the profile folder is never opened with conflicting options.

use std::path::Path;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CreateCoreWebView2CompositionControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler,
};
use windows::Win32::Foundation::HWND;
use windows::core::{HSTRING, Interface, PCWSTR};

use super::Internal;
use crate::state::ids::TerminalId;

/// The one browser argument, always the same. The File System Access API
/// (`showSaveFilePicker`, `showOpenFilePicker`, `showDirectoryPicker`) is
/// switched off: a page could otherwise write a file wherever the user points
/// its Save dialog, with no executable-type question, no Mark of the Web
/// check and none of the download rules of spec §4 [downloads].
pub(super) const BROWSER_ARGUMENTS: &str = "--disable-features=FileSystemAccessAPI --disable-blink-features=FileSystemAccess,FileSystemAccessLocal";

/// Names of the environment variables WebView2 itself reads
/// (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER`,
/// `WEBVIEW2_USER_DATA_FOLDER`, ...). Windows names are case-insensitive.
fn webview2_variable_names(
    vars: impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
) -> Vec<std::ffi::OsString> {
    vars.map(|(name, _)| name)
        .filter(|name| {
            name.to_string_lossy()
                .get(..9)
                .is_some_and(|p| p.eq_ignore_ascii_case("WEBVIEW2_"))
        })
        .collect()
}

/// Remove the `WEBVIEW2_*` variables inherited from whatever launched noriba
/// before the browser environment is made. They apply to the environment
/// that holds the user's logins: a shell that set
/// `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=...` would
/// open that profile to every program of the user, and the options noriba
/// creates the environment with (spec §4) are meant to be the only ones. The
/// document viewer's environment is made the same way and is protected too.
pub(in crate::platform::windows) fn scrub_inherited_environment() {
    for name in webview2_variable_names(std::env::vars_os()) {
        tracing::debug!(name = %name.to_string_lossy(), "browser: dropping an inherited WebView2 variable");
        // SAFETY: called on the UI thread before the environment is made;
        // nothing of noriba reads these variables.
        unsafe { std::env::remove_var(&name) };
    }
}

/// Start creating the environment on `data_dir`; the result is queued as
/// `Internal::EnvironmentCreated`.
pub(super) fn create(hwnd: HWND, data_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| format!("data folder: {e}"))?;
    scrub_inherited_environment();
    let options = webview2_com::CoreWebView2EnvironmentOptions::default();
    // SAFETY: `options` is not shared yet.
    unsafe { options.set_additional_browser_arguments(BROWSER_ARGUMENTS.to_owned()) };
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let hwnd_raw = hwnd.0 as isize;
    let handler =
        CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, env| {
            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
            let item = match (result, env) {
                (Ok(()), Some(env)) => Ok(env),
                (Err(e), _) => Err(format!("environment: {e}")),
                (Ok(()), None) => Err("environment: none".to_string()),
            };
            super::queue_internal(hwnd, Internal::EnvironmentCreated(item));
            Ok(())
        }));
    let dir = HSTRING::from(data_dir.as_os_str());
    unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &dir, &options, &handler) }
        .map_err(|e| format!("CreateCoreWebView2EnvironmentWithOptions: {e}"))
}

/// Start creating `tid`'s composition controller; the result is queued as
/// `Internal::ControllerCreated`.
pub(super) fn create_controller(
    hwnd: HWND,
    tid: TerminalId,
    env: &ICoreWebView2Environment,
) -> Result<(), String> {
    let env3: ICoreWebView2Environment3 = env.cast().map_err(|e| format!("Environment3: {e}"))?;
    let hwnd_raw = hwnd.0 as isize;
    let handler = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(
        move |result, cc| {
            let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
            let item = match (result, cc) {
                (Ok(()), Some(cc)) => Ok(cc),
                (Err(e), _) => Err(format!("controller: {e}")),
                (Ok(()), None) => Err("controller: none".to_string()),
            };
            super::queue_internal(hwnd, Internal::ControllerCreated(tid, item));
            Ok(())
        },
    ));
    unsafe { env3.CreateCoreWebView2CompositionController(hwnd, &handler) }
        .map_err(|e| format!("CreateCoreWebView2CompositionController: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn only_webview2_variables_are_picked_whatever_their_case() {
        let vars = [
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "webview2_user_data_folder",
            "WebView2_Release_Channel_Preference",
            "PATH",
            "WEBVIEW",
            "WEBVIEW2",
            "MY_WEBVIEW2_X",
        ]
        .map(|n| (OsString::from(n), OsString::from("x")));
        let got = webview2_variable_names(vars.into_iter());
        assert_eq!(
            got,
            [
                "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
                "webview2_user_data_folder",
                "WebView2_Release_Channel_Preference"
            ]
            .map(OsString::from)
        );
    }

    #[test]
    fn scrubbing_removes_an_inherited_variable_from_the_process() {
        const NAME: &str = "WEBVIEW2_NORIBA_SCRUB_TEST_ONLY";
        // SAFETY: a name nothing else reads or writes.
        unsafe { std::env::set_var(NAME, "--remote-debugging-port=9222") };
        scrub_inherited_environment();
        assert!(std::env::var_os(NAME).is_none());
    }
}
