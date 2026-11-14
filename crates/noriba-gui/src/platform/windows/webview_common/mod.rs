//! WebView2 parts shared by every visually hosted page of this window: COM
//! setup, the visual under the window's root visual, mouse and key decisions
//! and the focus decision. They hold no per-page state and queue nothing, so
//! the viewer and the browser keep their own hosts and callbacks.

pub(in crate::platform::windows) mod env_scrub;
pub(in crate::platform::windows) mod focus;
pub(in crate::platform::windows) mod input;
pub(in crate::platform::windows) mod settle;
pub(in crate::platform::windows) mod visual;

use std::cell::Cell;

thread_local! {
    /// `CoInitializeEx` succeeded on this thread (balanced in `release_com`).
    static COM_INITIALIZED: Cell<bool> = const { Cell::new(false) };
}

/// `CoInitializeEx(COINIT_APARTMENTTHREADED)` once on this thread.
pub(in crate::platform::windows) fn ensure_com() -> Result<(), String> {
    if COM_INITIALIZED.with(Cell::get) {
        return Ok(());
    }
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|e| format!("CoInitializeEx: {e}"))?;
    COM_INITIALIZED.with(|c| c.set(true));
    Ok(())
}

/// Balance `ensure_com`: `CoUninitialize` once if it succeeded on this thread.
pub(in crate::platform::windows) fn release_com() {
    if COM_INITIALIZED.with(|c| c.replace(false)) {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
}

/// A WebView2 Runtime is installed (checked before creating anything).
pub(in crate::platform::windows) fn runtime_available() -> bool {
    // The check and the creation must see the same environment.
    let scrub = env_scrub::begin();
    let ok = runtime_present();
    scrub.end();
    ok
}

fn runtime_present() -> bool {
    use windows::core::{PCWSTR, PWSTR};
    let mut version = PWSTR::null();
    let ok = unsafe {
        webview2_com::Microsoft::Web::WebView2::Win32::GetAvailableCoreWebView2BrowserVersionString(
            PCWSTR::null(),
            &mut version,
        )
    }
    .is_ok()
        && !version.is_null();
    if !version.is_null() {
        drop(webview2_com::CoTaskMemPWSTR::from(version));
    }
    ok
}

/// Close a controller that never became a hosted WebView (it arrived after
/// its host was gone): released without `Close()` it would outlive `main`.
pub(in crate::platform::windows) fn close_unattached(
    cc: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CompositionController,
    who: &'static str,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller;
    use windows::core::Interface;
    if let Ok(controller) = cc.cast::<ICoreWebView2Controller>()
        && let Err(e) = unsafe { controller.Close() }
    {
        tracing::debug!(error = %e, "{who}: closing a queued controller failed");
    }
}
