use std::path::Path;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AcceleratorKeyPressedEventHandler, CreateCoreWebView2CompositionControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, CursorChangedEventHandler,
    DownloadStartingEventHandler, ExecuteScriptCompletedHandler, FocusChangedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler, ProcessFailedEventHandler,
    WebMessageReceivedEventHandler, WebResourceRequestedEventHandler,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::DirectComposition::IDCompositionVisual;
use windows::core::{HSTRING, Interface, PCWSTR, PWSTR};

use super::Internal;

/// Which `remove_*` releases a registered event handler.
#[derive(Debug, Clone, Copy)]
enum Token {
    NavigationStarting,
    NewWindowRequested,
    DownloadStarting,
    WebMessageReceived,
    WebResourceRequested,
    CursorChanged,
    AcceleratorKeyPressed,
    GotFocus,
    LostFocus,
    ProcessFailed,
}

pub(super) struct WebView {
    hwnd: HWND,
    pub(super) env: ICoreWebView2Environment,
    pub(super) composition: ICoreWebView2CompositionController,
    pub(super) controller: ICoreWebView2Controller,
    pub(super) webview: ICoreWebView2,
    pub(super) visual: IDCompositionVisual,
    pub(super) dcomp: noriba_render::d2d::Composition,
    /// Event registrations, removed first in `close`.
    tokens: Vec<(Token, i64)>,
    closed: bool,
}

impl WebView {
    /// A WebView2 Runtime is installed (checked before creating anything).
    pub(super) fn runtime_available() -> bool {
        let mut version = PWSTR::null();
        let ok =
            unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version) }
                .is_ok()
                && !version.is_null();
        if !version.is_null() {
            drop(webview2_com::CoTaskMemPWSTR::from(version));
        }
        ok
    }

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
        hwnd: HWND,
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
            // A failure past this point closes the controller (and unhooks
            // the visual once it was added) before it is released: a
            // controller released without `Close()` stays alive until process
            // teardown, which raises the exit exception (spike 2).
            let abandon = |err: String, visual: Option<&IDCompositionVisual>| {
                if let Some(visual) = visual {
                    let _ = composition.SetRootVisualTarget(None::<&windows::core::IUnknown>);
                    let _ = dcomp.root.RemoveVisual(visual);
                    let _ = dcomp.device.Commit();
                }
                let _ = controller.Close();
                err
            };
            let webview = controller
                .CoreWebView2()
                .map_err(|err| abandon(e("CoreWebView2")(err), None))?;
            let visual = dcomp
                .device
                .CreateVisual()
                .map_err(|err| abandon(e("CreateVisual")(err), None))?;
            let hooked = (|| -> Result<(), String> {
                dcomp
                    .root
                    .AddVisual(&visual, false, None::<&IDCompositionVisual>)
                    .map_err(e("AddVisual"))?;
                if super::test_seams::take_attach_failure(hwnd) {
                    return Err("injected: attach failed after AddVisual".into());
                }
                composition
                    .SetRootVisualTarget(&visual)
                    .map_err(e("SetRootVisualTarget"))?;
                controller.SetIsVisible(false).map_err(e("SetIsVisible"))?;
                dcomp.device.Commit().map_err(e("Commit"))?;
                Ok(())
            })();
            if let Err(err) = hooked {
                return Err(abandon(err, Some(&visual)));
            }
            let mut wv = WebView {
                hwnd,
                env,
                composition,
                controller,
                webview,
                visual,
                dcomp: dcomp.clone(),
                tokens: Vec::new(),
                closed: false,
            };
            // On failure `wv` drops here, which closes it (tokens included).
            wv.configure()?;
            Ok(wv)
        }
    }

    /// Lock the WebView down (spec 7.3) and register the page's events.
    fn configure(&mut self) -> Result<(), String> {
        fn e(what: &'static str) -> impl Fn(windows::core::Error) -> String {
            move |err| format!("{what}: {err}")
        }
        let raw = self.hwnd.0 as isize;
        let h = move || HWND(raw as *mut core::ffi::c_void);
        unsafe {
            let s = self.webview.Settings().map_err(e("Settings"))?;
            s.SetAreDefaultContextMenusEnabled(false)
                .map_err(e("ContextMenus"))?;
            s.SetAreDevToolsEnabled(cfg!(debug_assertions))
                .map_err(e("DevTools"))?;
            s.SetAreDefaultScriptDialogsEnabled(false)
                .map_err(e("ScriptDialogs"))?;
            s.SetIsStatusBarEnabled(false).map_err(e("StatusBar"))?;
            s.SetAreHostObjectsAllowed(false)
                .map_err(e("HostObjects"))?;
            s.SetIsZoomControlEnabled(false).map_err(e("Zoom"))?;
            let s3: ICoreWebView2Settings3 = s.cast().map_err(e("Settings3"))?;
            s3.SetAreBrowserAcceleratorKeysEnabled(false)
                .map_err(e("AcceleratorKeys"))?;
            let s4: ICoreWebView2Settings4 = s.cast().map_err(e("Settings4"))?;
            s4.SetIsGeneralAutofillEnabled(false)
                .map_err(e("Autofill"))?;
            s4.SetIsPasswordAutosaveEnabled(false)
                .map_err(e("PasswordAutosave"))?;
            let c4: ICoreWebView2Controller4 = self.controller.cast().map_err(e("Controller4"))?;
            c4.SetAllowExternalDrop(false).map_err(e("ExternalDrop"))?;

            // Only the shell may load (spec 7.3); links go through the page JS.
            let mut tok = 0i64;
            self.webview
                .add_NavigationStarting(
                    &NavigationStartingEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            let mut uri = PWSTR::null();
                            args.Uri(&mut uri)?;
                            let uri = webview2_com::take_pwstr(uri);
                            if !uri.starts_with(noriba_viewer::shell::WINDOWS_ORIGIN) {
                                args.SetCancel(true)?;
                            }
                        }
                        Ok(())
                    })),
                    &mut tok,
                )
                .map_err(e("NavigationStarting"))?;
            self.tokens.push((Token::NavigationStarting, tok));

            self.webview
                .add_NewWindowRequested(
                    &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                        if let Some(args) = args {
                            args.SetHandled(true)?;
                        }
                        Ok(())
                    })),
                    &mut tok,
                )
                .map_err(e("NewWindowRequested"))?;
            self.tokens.push((Token::NewWindowRequested, tok));

            let wv4: ICoreWebView2_4 = self.webview.cast().map_err(e("WebView2_4"))?;
            wv4.add_DownloadStarting(
                &DownloadStartingEventHandler::create(Box::new(|_, args| {
                    if let Some(args) = args {
                        args.SetCancel(true)?;
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("DownloadStarting"))?;
            self.tokens.push((Token::DownloadStarting, tok));

            // viewer.js posts strings (`postMessage(JSON.stringify(m))`).
            self.webview
                .add_WebMessageReceived(
                    &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            let mut s = PWSTR::null();
                            if args.TryGetWebMessageAsString(&mut s).is_ok() {
                                let s = webview2_com::take_pwstr(s);
                                super::queue_internal(h(), Internal::WebMessage(s));
                            }
                        }
                        Ok(())
                    })),
                    &mut tok,
                )
                .map_err(e("WebMessageReceived"))?;
            self.tokens.push((Token::WebMessageReceived, tok));

            let filter = HSTRING::from(format!("{}*", noriba_viewer::shell::WINDOWS_ORIGIN));
            self.webview
                .AddWebResourceRequestedFilter(&filter, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)
                .map_err(e("AddWebResourceRequestedFilter"))?;
            // The handler owns its own environment reference (see
            // `resources`); removing the handler releases it.
            let env = self.env.clone();
            self.webview
                .add_WebResourceRequested(
                    &WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            super::resources::on_request(h(), &env, &args);
                        }
                        Ok(())
                    })),
                    &mut tok,
                )
                .map_err(e("WebResourceRequested"))?;
            self.tokens.push((Token::WebResourceRequested, tok));

            // Visual hosting: the page cannot set the cursor itself, so the
            // window shows the one it asks for (`WinInputHost::set_cursor`).
            self.composition
                .add_CursorChanged(
                    &CursorChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(sender) = sender {
                            let mut hc =
                                windows::Win32::UI::WindowsAndMessaging::HCURSOR::default();
                            sender.Cursor(&mut hc)?;
                            super::queue_internal(h(), Internal::Cursor(hc));
                        }
                        Ok(())
                    })),
                    &mut tok,
                )
                .map_err(e("CursorChanged"))?;
            self.tokens.push((Token::CursorChanged, tok));

            // Keys: noriba's chords are taken from the page (decided
            // synchronously, `Handled` must be set before returning).
            self.controller
                .add_AcceleratorKeyPressed(
                    &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            super::input::on_accelerator(h(), &args)?;
                        }
                        Ok(())
                    })),
                    &mut tok,
                )
                .map_err(e("AcceleratorKeyPressed"))?;
            self.tokens.push((Token::AcceleratorKeyPressed, tok));

            // Real focus: the host notes it, the App follows it.
            self.controller
                .add_GotFocus(
                    &FocusChangedEventHandler::create(Box::new(move |_, _| {
                        super::queue_internal(h(), Internal::PageFocus(true));
                        Ok(())
                    })),
                    &mut tok,
                )
                .map_err(e("GotFocus"))?;
            self.tokens.push((Token::GotFocus, tok));
            self.controller
                .add_LostFocus(
                    &FocusChangedEventHandler::create(Box::new(move |_, _| {
                        super::queue_internal(h(), Internal::PageFocus(false));
                        Ok(())
                    })),
                    &mut tok,
                )
                .map_err(e("LostFocus"))?;
            self.tokens.push((Token::LostFocus, tok));

            // A dead browser or page process: the host reloads once, then
            // gives up (spec 7.4). Other helper processes recover on their own.
            // Known limit (roadmap Backlog 5.3): `RENDER_PROCESS_UNRESPONSIVE`
            // (a hung page) is ignored; the page stays frozen until it
            // recovers or its process exits.
            self.webview
                .add_ProcessFailed(
                    &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                            args.ProcessFailedKind(&mut kind)?;
                            if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                                // The controller is dead: reloading would stay blank.
                                super::queue_internal(h(), Internal::BrowserFailed);
                            } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED
                            {
                                super::queue_internal(h(), Internal::ProcessFailed);
                            }
                        }
                        Ok(())
                    })),
                    &mut tok,
                )
                .map_err(e("ProcessFailed"))?;
            self.tokens.push((Token::ProcessFailed, tok));
        }
        Ok(())
    }

    /// Load the shell page (served by `resources`).
    pub(super) fn navigate_shell(&self) {
        let url = HSTRING::from(format!(
            "{}index.html",
            noriba_viewer::shell::WINDOWS_ORIGIN
        ));
        if let Err(e) = unsafe { self.webview.Navigate(&url) } {
            tracing::warn!(error = %e, "viewer: Navigate failed");
        }
    }

    /// Run `js` in the page; with an `id`, its JSON result comes back as
    /// `Internal::ScriptResult`.
    pub(super) fn execute(&self, js: &str, id: Option<u64>) {
        let raw = self.hwnd.0 as isize;
        let handler = ExecuteScriptCompletedHandler::create(Box::new(move |result, json| {
            if let (Some(id), Ok(())) = (id, result) {
                super::queue_internal(
                    HWND(raw as *mut core::ffi::c_void),
                    Internal::ScriptResult { id, json },
                );
            }
            Ok(())
        }));
        let js = HSTRING::from(js);
        if let Err(e) = unsafe { self.webview.ExecuteScript(&js, &handler) } {
            tracing::debug!(error = %e, "viewer: ExecuteScript failed");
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

    /// The renderer processes of this WebView's environment (test
    /// diagnostics; a viewer has one page, so normally one renderer).
    pub(super) fn renderer_process_ids(&self) -> Vec<u32> {
        let Ok(env8) = self.env.cast::<ICoreWebView2Environment8>() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        unsafe {
            let Ok(infos) = env8.GetProcessInfos() else {
                return out;
            };
            let mut n = 0u32;
            if infos.Count(&mut n).is_err() {
                return out;
            }
            for i in 0..n {
                let Ok(info) = infos.GetValueAtIndex(i) else {
                    continue;
                };
                let mut kind = COREWEBVIEW2_PROCESS_KIND::default();
                let mut pid = 0i32;
                if info.Kind(&mut kind).is_ok()
                    && kind == COREWEBVIEW2_PROCESS_KIND_RENDERER
                    && info.ProcessId(&mut pid).is_ok()
                {
                    out.push(pid as u32);
                }
            }
        }
        out
    }

    /// Position and clip the page (spike 2: bounds and the visual offset must
    /// agree for mouse and IME positions). `px` = (l, t, r, b) client pixels.
    pub(super) fn set_bounds(&mut self, px: (i32, i32, i32, i32), scale: f32) {
        let (l, t, r, b) = px;
        let (w, h) = ((r - l) as f32, (b - t) as f32);
        let radius = noriba_gallery::widgets::ViewerContainer::BODY_RADIUS_PX * scale;
        unsafe {
            let bounds = windows::Win32::Foundation::RECT {
                left: l,
                top: t,
                right: r,
                bottom: b,
            };
            if let Err(e) = self.controller.SetBounds(bounds) {
                tracing::debug!(error = %e, "viewer: SetBounds failed");
            }
            let _ = self.visual.SetOffsetX2(l as f32);
            let _ = self.visual.SetOffsetY2(t as f32);
            if let Ok(clip) = self.dcomp.device.CreateRectangleClip() {
                let _ = clip.SetLeft2(0.0);
                let _ = clip.SetTop2(0.0);
                let _ = clip.SetRight2(w);
                let _ = clip.SetBottom2(h);
                let _ = clip.SetBottomLeftRadiusX2(radius);
                let _ = clip.SetBottomLeftRadiusY2(radius);
                let _ = clip.SetBottomRightRadiusX2(radius);
                let _ = clip.SetBottomRightRadiusY2(radius);
                let _ = self.visual.SetClip(&clip);
            }
            let _ = self.dcomp.device.Commit();
        }
    }

    /// The colour shown before the page paints (and behind it on overscroll).
    pub(super) fn set_background(&self, rgb: (u8, u8, u8)) {
        if let Ok(c2) = self.controller.cast::<ICoreWebView2Controller2>() {
            let color = COREWEBVIEW2_COLOR {
                A: 255,
                R: rgb.0,
                G: rgb.1,
                B: rgb.2,
            };
            unsafe {
                let _ = c2.SetDefaultBackgroundColor(color);
            }
        }
    }

    /// Give the page keyboard focus.
    pub(super) fn move_focus(&self) {
        if let Err(e) = unsafe {
            self.controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)
        } {
            tracing::debug!(error = %e, "viewer: MoveFocus failed");
        }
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
        super::resources::drop_pending(self.hwnd);
        for (token, value) in std::mem::take(&mut self.tokens) {
            let r = unsafe {
                match token {
                    Token::NavigationStarting => self.webview.remove_NavigationStarting(value),
                    Token::NewWindowRequested => self.webview.remove_NewWindowRequested(value),
                    Token::DownloadStarting => self
                        .webview
                        .cast::<ICoreWebView2_4>()
                        .and_then(|w| w.remove_DownloadStarting(value)),
                    Token::WebMessageReceived => self.webview.remove_WebMessageReceived(value),
                    Token::WebResourceRequested => self.webview.remove_WebResourceRequested(value),
                    Token::CursorChanged => self.composition.remove_CursorChanged(value),
                    Token::AcceleratorKeyPressed => {
                        self.controller.remove_AcceleratorKeyPressed(value)
                    }
                    Token::GotFocus => self.controller.remove_GotFocus(value),
                    Token::LostFocus => self.controller.remove_LostFocus(value),
                    Token::ProcessFailed => self.webview.remove_ProcessFailed(value),
                }
            };
            if let Err(e) = r {
                tracing::debug!(error = %e, ?token, "viewer: removing an event handler failed");
            }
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

/// Close a controller that never became a `WebView` (it arrived after its
/// host was gone): released without `Close()` it would outlive `main`.
pub(super) fn close_unattached(cc: &ICoreWebView2CompositionController) {
    if let Ok(controller) = cc.cast::<ICoreWebView2Controller>()
        && let Err(e) = unsafe { controller.Close() }
    {
        tracing::debug!(error = %e, "viewer: closing a queued controller failed");
    }
}

impl Drop for WebView {
    fn drop(&mut self) {
        self.close();
    }
}
