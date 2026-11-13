//! The browser's WebView2 environment and controllers. One environment per
//! window (one profile folder), always created with the same options: the
//! default `CoreWebView2EnvironmentOptions`, no extra browser arguments.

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

/// Start creating the environment on `data_dir`; the result is queued as
/// `Internal::EnvironmentCreated`.
pub(super) fn create(hwnd: HWND, data_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(data_dir).map_err(|e| format!("data folder: {e}"))?;
    let options: ICoreWebView2EnvironmentOptions =
        webview2_com::CoreWebView2EnvironmentOptions::default().into();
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
