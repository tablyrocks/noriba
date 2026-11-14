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

/// Start creating the environment on `data_dir`; the result is queued as
/// `Internal::EnvironmentCreated`.
pub(super) fn create(hwnd: HWND, data_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| format!("data folder: {e}"))?;
    let options = webview2_com::CoreWebView2EnvironmentOptions::default();
    // SAFETY: `options` is not shared yet.
    unsafe { options.set_additional_browser_arguments(BROWSER_ARGUMENTS.to_owned()) };
    let options: ICoreWebView2EnvironmentOptions = options.into();
    let hwnd_raw = hwnd.0 as isize;
    let handler =
        CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, env| {
            // The runtime has read its environment: the user's variables
            // go back to the process (terminals spawned from now on).
            crate::platform::windows::webview_common::env_scrub::end();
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
    // Set the inherited `WEBVIEW2_*` variables aside while the runtime starts
    // (see `env_scrub`); the completion above puts them back.
    crate::platform::windows::webview_common::env_scrub::begin();
    unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &dir, &options, &handler) }
        .inspect_err(|_| crate::platform::windows::webview_common::env_scrub::end())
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
