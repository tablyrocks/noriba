use std::path::Path;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CreateCoreWebView2CompositionControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::DirectComposition::IDCompositionVisual;
use windows::core::{HSTRING, Interface, PCWSTR};

use super::Internal;

pub(super) struct WebView {
    pub(super) env: ICoreWebView2Environment,
    pub(super) composition: ICoreWebView2CompositionController,
    pub(super) controller: ICoreWebView2Controller,
    pub(super) webview: ICoreWebView2,
    pub(super) visual: IDCompositionVisual,
    pub(super) dcomp: noriba_render::d2d::Composition,
    closed: bool,
}

impl WebView {
    pub(super) fn create_environment(hwnd: HWND, data_dir: &Path) -> Result<(), String> {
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
        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &dir, &options, &handler)
        }
        .map_err(|e| format!("CreateCoreWebView2EnvironmentWithOptions: {e}"))
    }

    pub(super) fn create_controller(
        hwnd: HWND,
        env: &ICoreWebView2Environment,
    ) -> Result<(), String> {
        let env3: ICoreWebView2Environment3 =
            env.cast().map_err(|e| format!("Environment3: {e}"))?;
        let hwnd_raw = hwnd.0 as isize;
        let handler = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(
            move |result, cc| {
                let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
                let item = match (result, cc) {
                    (Ok(()), Some(cc)) => Ok(cc),
                    (Err(e), _) => Err(format!("controller: {e}")),
                    (Ok(()), None) => Err("controller: none".to_string()),
                };
                super::queue_internal(hwnd, Internal::ControllerCreated(item));
                Ok(())
            },
        ));
        unsafe { env3.CreateCoreWebView2CompositionController(hwnd, &handler) }
            .map_err(|e| format!("CreateCoreWebView2CompositionController: {e}"))
    }

    /// Hang the WebView's visual under the window's root visual, below the
    /// toast overlay (insertAbove = false, no reference: the bottom child).
    pub(super) fn attach(
        _hwnd: HWND,
        env: ICoreWebView2Environment,
        composition: ICoreWebView2CompositionController,
        dcomp: &noriba_render::d2d::Composition,
    ) -> Result<WebView, String> {
        fn e(what: &'static str) -> impl Fn(windows::core::Error) -> String {
            move |err| format!("{what}: {err}")
        }
        unsafe {
            let controller: ICoreWebView2Controller =
                composition.cast().map_err(e("Controller"))?;
            let webview = controller.CoreWebView2().map_err(e("CoreWebView2"))?;
            let visual = dcomp.device.CreateVisual().map_err(e("CreateVisual"))?;
            dcomp
                .root
                .AddVisual(&visual, false, None::<&IDCompositionVisual>)
                .map_err(e("AddVisual"))?;
            composition
                .SetRootVisualTarget(&visual)
                .map_err(e("SetRootVisualTarget"))?;
            controller.SetIsVisible(false).map_err(e("SetIsVisible"))?;
            dcomp.device.Commit().map_err(e("Commit"))?;
            Ok(WebView {
                env,
                composition,
                controller,
                webview,
                visual,
                dcomp: dcomp.clone(),
                closed: false,
            })
        }
    }

    /// The WebView2 Runtime's version (test diagnostics).
    pub(super) fn runtime_version(&self) -> Option<String> {
        let mut v = windows::core::PWSTR::null();
        unsafe { self.env.BrowserVersionString(&mut v) }.ok()?;
        Some(webview2_com::take_pwstr(v))
    }

    /// The browser process behind this WebView (test diagnostics).
    pub(super) fn browser_process_id(&self) -> Option<u32> {
        let mut pid = 0u32;
        unsafe { self.webview.BrowserProcessId(&mut pid) }.ok()?;
        Some(pid)
    }

    pub(super) fn set_visible(&self, visible: bool) {
        if let Err(e) = unsafe { self.controller.SetIsVisible(visible) } {
            tracing::debug!(error = %e, "SetIsVisible failed");
        }
    }

    /// `Controller.Close()` and detach the visual; the COM references go
    /// with `self`.
    pub(super) fn close(&mut self) {
        if std::mem::replace(&mut self.closed, true) {
            return;
        }
        unsafe {
            let _ = self
                .composition
                .SetRootVisualTarget(None::<&windows::core::IUnknown>);
            let _ = self.dcomp.root.RemoveVisual(&self.visual);
            let _ = self.dcomp.device.Commit();
            if let Err(e) = self.controller.Close() {
                tracing::debug!(error = %e, "Controller.Close failed");
            }
        }
    }
}

impl Drop for WebView {
    fn drop(&mut self) {
        self.close();
    }
}
