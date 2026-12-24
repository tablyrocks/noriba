//! `BrowserView`: one terminal's WebView2 (visual hosting). Created in
//! `host.rs`, locked down in `configure`, wired to the host in `events.rs`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use webview2_com::ExecuteScriptCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::DirectComposition::IDCompositionVisual;
use windows::Win32::UI::WindowsAndMessaging::HCURSOR;
use windows::core::{HSTRING, Interface};

use super::Internal;
use crate::platform::windows::webview_common::visual;
use crate::state::ids::TerminalId;

/// Every interface the browser needs (downloads, dialogs, permissions,
/// certificates, the context menu and clearing data).
/// A Runtime missing any one of them is too old: no browser is created at all
/// (fail closed, spec §4 [WebView2 version]).
pub(super) const REQUIRED: &[&str] = &[
    "ICoreWebView2_4",
    "ICoreWebView2_5",
    "ICoreWebView2_10",
    "ICoreWebView2_11",
    "ICoreWebView2_13/Profile2",
    "ICoreWebView2_14",
    "ICoreWebView2_18",
    "ICoreWebView2_25",
    "ICoreWebView2_27",
    "ICoreWebView2Settings3",
    "ICoreWebView2Settings4",
    "ICoreWebView2Settings5",
    "ICoreWebView2Settings6",
    "ICoreWebView2Settings8",
    "ICoreWebView2Controller4",
];

/// The colour under a page that sets no background: the web's white base,
/// not the theme (#270).
const PAGE_BASE_BACKGROUND: (u8, u8, u8) = (255, 255, 255);

/// How long a forwarded mouse press counts as the user's own action for the
/// next `GotFocus`.
const USER_ACTION_WINDOW: Duration = Duration::from_secs(1);

/// Why a view could not be made.
pub(super) struct AttachFailure {
    pub log: String,
    /// The Runtime lacks a required interface (the body says to update it).
    pub update_runtime: bool,
}

impl AttachFailure {
    fn other(log: String) -> Self {
        Self {
            log,
            update_runtime: false,
        }
    }
}

/// A detached view's controller and the guard removers still to run.
pub(super) type Detached = (ICoreWebView2Controller, Vec<Box<dyn FnOnce()>>);

pub(super) struct BrowserView {
    pub(super) hwnd: HWND,
    pub(super) tid: TerminalId,
    pub(super) composition: ICoreWebView2CompositionController,
    pub(super) controller: ICoreWebView2Controller,
    pub(super) webview: ICoreWebView2,
    visual: IDCompositionVisual,
    dcomp: noriba_render::d2d::Composition,
    /// Event registrations that talk to the App, removed first in `close`
    /// and in `park`.
    pub(super) removers: Vec<Box<dyn FnOnce()>>,
    /// The guards (navigation, new windows, external apps, certificates,
    /// permissions, auth, downloads, dialogs, menu): they stay registered
    /// while the view is parked (deny-only, see `parked`) and go with the
    /// controller.
    pub(super) guard_removers: Vec<Box<dyn FnOnce()>>,
    /// Set by `park`: the guards stop talking to the App and deny whatever the
    /// old page still tries.
    pub(super) parked: Arc<AtomicBool>,
    closed: bool,
    /// The generation of the page shown; read by the callbacks so every
    /// event carries the page it belongs to.
    pub(super) generation: Arc<AtomicU64>,
    /// A certificate error was seen for the current navigation.
    pub(super) cert_error: Arc<AtomicBool>,
    /// The top-level navigations seen starting (see `events::NavLog`).
    pub(super) nav_log: Arc<Mutex<super::events::NavLog>>,
    /// The address of the last `navigate` whose navigation has neither
    /// committed a document nor ended yet. `Reload` then would cancel it and
    /// load the document before it again (a blank one on a first page).
    pub(super) on_its_way: Arc<Mutex<Option<String>>>,
    /// A profile clear navigated again instead of reloading, so the document
    /// shown still ran with the old session: it is reloaded if that
    /// navigation ends without committing a document (a download, a 204).
    pub(super) reload_owed: Arc<std::sync::atomic::AtomicBool>,
    /// What `SetIsVisible` last received.
    pub(super) visible: Option<bool>,
    /// The client-pixel rect `SetBounds` last received.
    pub(super) bounds: Option<(i32, i32, i32, i32)>,
    pub(super) cursor: Option<HCURSOR>,
    pub(super) pointer_inside: bool,
    /// The declared `focus` last applied to real focus; `None` before the
    /// first one.
    pub(super) focus_applied: Option<bool>,
    /// The page holds real focus (`GotFocus` since the last `LostFocus`).
    pub(super) page_has_focus: bool,
    /// `GotFocus` events seen (tests read it).
    pub(super) got_focus_count: u32,
    /// We called `MoveFocus` and its `GotFocus` has not arrived yet.
    pub(super) move_focus_pending: bool,
    /// The first page, held back until the profile clear started for this
    /// view finished (so it never loads with the old cookies).
    pub(super) pending_url: Option<String>,
    /// Ids of the profile clears started through this view and not completed
    /// yet. WebView2 never calls the completion of a clear whose controller
    /// was closed, so a view with any of these is parked, not closed
    /// (`BrowserView::park`), until they all arrived.
    pub(super) clears: Vec<u64>,
    /// A mouse press was forwarded to the page: the next `GotFocus` is the
    /// user's (spec §4 [focus]); consumed by it, expires on its own.
    user_action_at: Option<Instant>,
}

/// `url` without its fragment.
fn without_fragment(url: &str) -> &str {
    url.split_once('#').map_or(url, |(before, _)| before)
}

/// The address to navigate to again after a profile clear, or `None` to
/// reload the document shown. Only a navigation that replaces the document
/// is navigated to again: one to the address shown, or to a fragment of it,
/// would be a same-document move that loads nothing, and the document that
/// ran with the old session would stay.
fn navigate_again_after_clear<'a>(
    on_its_way: Option<&'a str>,
    shown: Option<&str>,
) -> Option<&'a str> {
    let url = on_its_way?;
    let shown = shown?;
    (without_fragment(url) != without_fragment(shown)).then_some(url)
}

impl BrowserView {
    /// Turn a created composition controller into a locked-down view. A
    /// failure closes the controller (and unhooks the visual once it was
    /// added) before it is released: a controller released without `Close()`
    /// stays alive until process teardown, which raises the exit exception
    /// (spike 2).
    pub(super) fn attach(
        hwnd: HWND,
        tid: TerminalId,
        composition: ICoreWebView2CompositionController,
        dcomp: &noriba_render::d2d::Composition,
        generation: u64,
    ) -> Result<BrowserView, AttachFailure> {
        fn e(what: &'static str) -> impl Fn(windows::core::Error) -> String {
            move |err| format!("{what}: {err}")
        }
        let controller: ICoreWebView2Controller = composition
            .cast()
            .map_err(|err| AttachFailure::other(e("Controller")(err)))?;
        let abandon = |failure: AttachFailure| {
            let _ = unsafe { controller.Close() };
            failure
        };
        let webview = unsafe { controller.CoreWebView2() }
            .map_err(|err| abandon(AttachFailure::other(e("CoreWebView2")(err))))?;
        if let Err(missing) = require_interfaces(hwnd, &webview, &controller) {
            return Err(abandon(AttachFailure {
                log: format!("missing interface {missing}"),
                update_runtime: true,
            }));
        }
        let visual = visual::hook_visual(
            || super::test_seams::take_attach_failure(hwnd),
            &composition,
            &controller,
            dcomp,
        )
        .map_err(|err| abandon(AttachFailure::other(err)))?;
        let mut view = BrowserView {
            hwnd,
            tid,
            composition,
            controller,
            webview,
            visual,
            dcomp: dcomp.clone(),
            removers: Vec::new(),
            guard_removers: Vec::new(),
            parked: Arc::new(AtomicBool::new(false)),
            closed: false,
            generation: Arc::new(AtomicU64::new(generation)),
            cert_error: Arc::new(AtomicBool::new(false)),
            nav_log: Arc::default(),
            on_its_way: Arc::default(),
            reload_owed: Arc::default(),
            visible: None,
            bounds: None,
            cursor: None,
            pointer_inside: false,
            focus_applied: None,
            page_has_focus: false,
            got_focus_count: 0,
            move_focus_pending: false,
            pending_url: None,
            clears: Vec::new(),
            user_action_at: None,
        };
        // On failure `view` drops here, which closes it (registrations too).
        view.configure().map_err(AttachFailure::other)?;
        view.register_events().map_err(AttachFailure::other)?;
        // WebView2 paints this under a page that sets no background, so it is
        // the web's white base (as in Chrome / Edge), never the theme (#270).
        visual::set_background(&view.controller, PAGE_BASE_BACKGROUND);
        Ok(view)
    }

    /// Lock the WebView down (spec §4): no host objects, no web-message
    /// channel, no browser shortcuts, no autofill or password saving, no
    /// swipe / pinch / zoom, no external drops, reputation checks on.
    fn configure(&self) -> Result<(), String> {
        configure_webview(&self.webview, &self.controller)
    }

    /// `false`: the navigation could not be started.
    pub(super) fn navigate(&self, url: &str) -> bool {
        *self
            .on_its_way
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(url.to_owned());
        let url = HSTRING::from(url);
        if let Err(e) = unsafe { self.webview.Navigate(&url) } {
            tracing::warn!(error = %e, "browser: Navigate failed");
            // Nothing is on its way: a reload must load the document shown.
            self.on_its_way
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            return false;
        }
        true
    }

    /// Load the page again after a profile clear. A page that is still on
    /// its way is navigated to again: a `Reload` would cancel it and bring
    /// the document before it back (#282). Everything else is reloaded, so
    /// the document that ran with the old session never stays.
    pub(super) fn reload_after_clear(&self) {
        let on_its_way = self
            .on_its_way
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let mut src = windows::core::PWSTR::null();
        // An unreadable Source counts as a document to reload.
        let shown = unsafe { self.webview.Source(&mut src) }
            .ok()
            .map(|()| webview2_com::take_pwstr(src));
        match navigate_again_after_clear(on_its_way.as_deref(), shown.as_deref()) {
            Some(url) => {
                // The document shown is still the old one until the new one
                // commits; the handlers reload it if none does.
                self.reload_owed
                    .store(true, std::sync::atomic::Ordering::Release);
                if !self.navigate(url) {
                    self.reload_owed
                        .store(false, std::sync::atomic::Ordering::Release);
                    self.reload();
                }
            }
            None => self.reload(),
        }
    }

    pub(super) fn go_back(&self) {
        if let Err(e) = unsafe { self.webview.GoBack() } {
            tracing::debug!(error = %e, "browser: GoBack failed");
        }
    }

    pub(super) fn go_forward(&self) {
        if let Err(e) = unsafe { self.webview.GoForward() } {
            tracing::debug!(error = %e, "browser: GoForward failed");
        }
    }

    pub(super) fn reload(&self) {
        if let Err(e) = unsafe { self.webview.Reload() } {
            tracing::debug!(error = %e, "browser: Reload failed");
        }
    }

    pub(super) fn stop(&self) {
        if let Err(e) = unsafe { self.webview.Stop() } {
            tracing::debug!(error = %e, "browser: Stop failed");
        }
    }

    /// Run `js` in the page; with an `id`, its JSON result comes back as
    /// `Internal::ScriptResult` (tests only).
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
            tracing::debug!(error = %e, "browser: ExecuteScript failed");
        }
    }

    pub(super) fn set_bounds(&mut self, px: (i32, i32, i32, i32), scale: f32) {
        visual::set_bounds(
            &self.controller,
            &self.visual,
            &self.dcomp,
            px,
            scale,
            "browser",
        );
    }

    /// The `DefaultBackgroundColor` the controller holds (tests read it).
    pub(super) fn default_background(&self) -> Option<(u8, u8, u8)> {
        visual::default_background(&self.controller)
    }

    pub(super) fn set_visible(&self, visible: bool) {
        visual::set_visible(&self.controller, visible);
    }

    /// Give the page keyboard focus.
    pub(super) fn move_focus(&self) {
        if let Err(e) = unsafe {
            self.controller
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)
        } {
            tracing::debug!(error = %e, "browser: MoveFocus failed");
        }
    }

    /// A mouse press went to the page: the focus that follows is the user's.
    pub(super) fn note_user_action(&mut self) {
        self.user_action_at = Some(Instant::now());
    }

    /// Consume the user-action mark (a stale one counts for nothing).
    pub(super) fn take_user_action(&mut self) -> bool {
        self.user_action_at
            .take()
            .is_some_and(|at| at.elapsed() < USER_ACTION_WINDOW)
    }

    /// Whether a mark is waiting (tests).
    pub(super) fn user_action_pending(&self) -> bool {
        self.user_action_at.is_some()
    }

    pub(super) fn drop_user_action(&mut self) {
        self.user_action_at = None;
    }

    /// Remove the event registrations, detach the visual, `Controller.Close()`;
    /// the COM references go with `self`.
    pub(super) fn close(&mut self) {
        if let Some((controller, guards)) = self.detach() {
            for remove in guards {
                remove();
            }
            if let Err(e) = unsafe { controller.Close() } {
                tracing::debug!(error = %e, "browser: Controller.Close failed");
            }
        }
    }

    /// Like `close`, but the controller is hidden and handed back still open
    /// together with its guard removers: a profile clear started through it
    /// can only complete while it lives. The guards stay registered and now
    /// only deny (`parked`), so the old page cannot download, open windows,
    /// navigate away or ask for anything meanwhile. The caller closes the
    /// controller (after the guard removers) once its clears arrived. `None`
    /// when the view was closed already.
    pub(super) fn park(&mut self) -> Option<Detached> {
        if self.closed {
            return None;
        }
        // Deny-only first, then stop the page and blank it (allowed) while
        // every guard still stands.
        self.parked.store(true, Ordering::Release);
        if !super::test_seams::parked_stays_live(self.hwnd) {
            if let Err(e) = unsafe { self.webview.Stop() } {
                tracing::debug!(error = %e, "browser: stopping a parked page failed");
            }
            if let Err(e) = unsafe { self.webview.Navigate(&HSTRING::from("about:blank")) } {
                tracing::debug!(error = %e, "browser: blanking a parked page failed");
            }
        }
        let (controller, guards) = self.detach()?;
        if let Err(e) = unsafe { controller.SetIsVisible(false) } {
            tracing::debug!(error = %e, "browser: hiding a parked controller failed");
        }
        Some((controller, guards))
    }

    /// Everything `close` does except removing the guards and
    /// `Controller.Close`; those are returned for the caller to run or park.
    fn detach(&mut self) -> Option<Detached> {
        if std::mem::replace(&mut self.closed, true) {
            return None;
        }
        // A held dialog or download is answered (automatically) before the
        // controller goes: no page script stays blocked on it.
        super::dialogs::complete_all(self.hwnd, self.tid);
        super::downloads::complete_all(self.hwnd, self.tid);
        for remove in std::mem::take(&mut self.removers) {
            remove();
        }
        visual::unhook_visual(&self.composition, &self.visual, &self.dcomp);
        Some((
            self.controller.clone(),
            std::mem::take(&mut self.guard_removers),
        ))
    }
}

impl Drop for BrowserView {
    fn drop(&mut self) {
        self.close();
    }
}

/// The lock-down of spec §4 for any controller of the browser environment,
/// also the never-shown throwaway one: no host objects, no web-message
/// channel, no browser shortcuts, no autofill or password saving, no swipe /
/// pinch / zoom, no external drops, reputation checks on.
pub(super) fn configure_webview(
    webview: &ICoreWebView2,
    controller: &ICoreWebView2Controller,
) -> Result<(), String> {
    fn e(what: &'static str) -> impl Fn(windows::core::Error) -> String {
        move |err| format!("{what}: {err}")
    }
    unsafe {
        let s = webview.Settings().map_err(e("Settings"))?;
        s.SetAreHostObjectsAllowed(false)
            .map_err(e("HostObjects"))?;
        // The page has no channel to noriba at all: no web-message
        // object is injected, and no host-side handler exists either.
        s.SetIsWebMessageEnabled(false).map_err(e("WebMessage"))?;
        s.SetAreDevToolsEnabled(cfg!(debug_assertions))
            .map_err(e("DevTools"))?;
        s.SetIsStatusBarEnabled(false).map_err(e("StatusBar"))?;
        s.SetIsZoomControlEnabled(false).map_err(e("Zoom"))?;
        s.SetAreDefaultScriptDialogsEnabled(false)
            .map_err(e("ScriptDialogs"))?;
        s.SetAreDefaultContextMenusEnabled(true)
            .map_err(e("ContextMenus"))?;
        let s3: ICoreWebView2Settings3 = s.cast().map_err(e("Settings3"))?;
        s3.SetAreBrowserAcceleratorKeysEnabled(false)
            .map_err(e("AcceleratorKeys"))?;
        let s4: ICoreWebView2Settings4 = s.cast().map_err(e("Settings4"))?;
        s4.SetIsGeneralAutofillEnabled(false)
            .map_err(e("Autofill"))?;
        s4.SetIsPasswordAutosaveEnabled(false)
            .map_err(e("PasswordAutosave"))?;
        let s5: ICoreWebView2Settings5 = s.cast().map_err(e("Settings5"))?;
        s5.SetIsPinchZoomEnabled(false).map_err(e("PinchZoom"))?;
        let s6: ICoreWebView2Settings6 = s.cast().map_err(e("Settings6"))?;
        s6.SetIsSwipeNavigationEnabled(false)
            .map_err(e("SwipeNavigation"))?;
        let s8: ICoreWebView2Settings8 = s.cast().map_err(e("Settings8"))?;
        s8.SetIsReputationCheckingRequired(true)
            .map_err(e("Reputation"))?;
        let c4: ICoreWebView2Controller4 = controller.cast().map_err(e("Controller4"))?;
        c4.SetAllowExternalDrop(false).map_err(e("ExternalDrop"))?;
    }
    Ok(())
}

/// Every entry of `REQUIRED` must be reachable (or the test seam says it is
/// not): the first missing one is returned.
fn require_interfaces(
    hwnd: HWND,
    webview: &ICoreWebView2,
    controller: &ICoreWebView2Controller,
) -> Result<(), &'static str> {
    let settings = unsafe { webview.Settings() }.ok();
    let has_settings = |ok: fn(&ICoreWebView2Settings) -> bool| settings.as_ref().is_some_and(ok);
    for &name in REQUIRED {
        let present = !super::test_seams::interface_failed(hwnd, name)
            && match name {
                "ICoreWebView2_4" => webview.cast::<ICoreWebView2_4>().is_ok(),
                "ICoreWebView2_5" => webview.cast::<ICoreWebView2_5>().is_ok(),
                "ICoreWebView2_10" => webview.cast::<ICoreWebView2_10>().is_ok(),
                "ICoreWebView2_11" => webview.cast::<ICoreWebView2_11>().is_ok(),
                "ICoreWebView2_13/Profile2" => webview
                    .cast::<ICoreWebView2_13>()
                    .ok()
                    .and_then(|w| unsafe { w.Profile() }.ok())
                    .is_some_and(|p| p.cast::<ICoreWebView2Profile2>().is_ok()),
                "ICoreWebView2_14" => webview.cast::<ICoreWebView2_14>().is_ok(),
                "ICoreWebView2_18" => webview.cast::<ICoreWebView2_18>().is_ok(),
                "ICoreWebView2_25" => webview.cast::<ICoreWebView2_25>().is_ok(),
                "ICoreWebView2_27" => webview.cast::<ICoreWebView2_27>().is_ok(),
                "ICoreWebView2Settings3" => {
                    has_settings(|s| s.cast::<ICoreWebView2Settings3>().is_ok())
                }
                "ICoreWebView2Settings4" => {
                    has_settings(|s| s.cast::<ICoreWebView2Settings4>().is_ok())
                }
                "ICoreWebView2Settings5" => {
                    has_settings(|s| s.cast::<ICoreWebView2Settings5>().is_ok())
                }
                "ICoreWebView2Settings6" => {
                    has_settings(|s| s.cast::<ICoreWebView2Settings6>().is_ok())
                }
                "ICoreWebView2Settings8" => {
                    has_settings(|s| s.cast::<ICoreWebView2Settings8>().is_ok())
                }
                "ICoreWebView2Controller4" => controller.cast::<ICoreWebView2Controller4>().is_ok(),
                // A name nobody can reach is as good as a missing interface.
                _ => false,
            };
        if !present {
            return Err(name);
        }
    }
    Ok(())
}

#[cfg(test)]
mod reload_after_clear_tests {
    use super::navigate_again_after_clear;

    #[test]
    fn a_page_on_its_way_to_another_document_is_navigated_to_again() {
        assert_eq!(
            navigate_again_after_clear(Some("http://h/p"), Some("about:blank")),
            Some("http://h/p")
        );
        assert_eq!(
            navigate_again_after_clear(Some("http://h/q#x"), Some("http://h/p")),
            Some("http://h/q#x")
        );
    }

    #[test]
    fn a_move_inside_the_document_shown_reloads_that_document() {
        // Navigating to a fragment of the page shown loads nothing: the
        // document must be reloaded, or it keeps running with the old session.
        assert_eq!(
            navigate_again_after_clear(Some("http://h/p#x"), Some("http://h/p")),
            None
        );
        assert_eq!(
            navigate_again_after_clear(Some("http://h/p"), Some("http://h/p#y")),
            None
        );
        assert_eq!(
            navigate_again_after_clear(Some("http://h/p"), Some("http://h/p")),
            None
        );
    }

    #[test]
    fn nothing_on_its_way_or_an_unreadable_source_reloads() {
        assert_eq!(navigate_again_after_clear(None, Some("http://h/p")), None);
        assert_eq!(navigate_again_after_clear(Some("http://h/q"), None), None);
    }
}
