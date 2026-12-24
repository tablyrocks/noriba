//! The events one browser WebView registers (spec §5.7). Every handler only
//! queues (`Internal`, or an App-facing result) and posts; the navigation
//! checks that must answer synchronously (`SetCancel`, `SetHandled`,
//! `SetAction`) are decided here from the pure `scheme_policy`.
//!
//! Never registered, on purpose: the web-message and the resource-request
//! events. The page has no channel to noriba and the browser serves nothing
//! of its own; `tests/browser_windows.rs` checks this file for both.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    AcceleratorKeyPressedEventHandler, ContentLoadingEventHandler, CursorChangedEventHandler,
    DocumentTitleChangedEventHandler, FocusChangedEventHandler, HistoryChangedEventHandler,
    LaunchingExternalUriSchemeEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler, ProcessFailedEventHandler,
    ServerCertificateErrorDetectedEventHandler, SourceChangedEventHandler,
};
use windows::Win32::Foundation::HWND;
use windows::core::{BOOL, HSTRING, Interface, PWSTR};

use super::view::BrowserView;
use super::{Internal, ProcessKind};
use crate::browser::event::{BlockedKind, BrowserEvent};
use crate::browser::scheme_policy::{FrameKind, navigation_allowed};
use crate::platform::windows::viewer::ViewerEvent;
use crate::platform::windows::webview_common::input::{
    Accelerator, KeyFromPage, accelerator_decision,
};
use crate::state::ids::TerminalId;

/// What a handler needs of its view, without holding the view (a handler
/// that held COM objects of its own view would keep them alive in a cycle).
#[derive(Clone)]
pub(super) struct Ctx {
    pub(super) raw: isize,
    pub(super) tid: TerminalId,
    generation: Arc<AtomicU64>,
    cert_error: Arc<AtomicBool>,
    /// The allowed top-level navigations seen starting: a
    /// `NavigationCompleted` of one that a newer one superseded (an
    /// `OpenUrl` while it loaded) says nothing about the page now loading.
    nav_log: Arc<Mutex<NavLog>>,
    /// `BrowserView::on_its_way`: emptied when a document commits or the
    /// current navigation ends.
    on_its_way: Arc<Mutex<Option<String>>>,
    /// `BrowserView::reload_owed`.
    reload_owed: Arc<AtomicBool>,
    /// The view was parked (closed for the App, controller kept until its
    /// profile clears completed): the guards only deny and say nothing.
    parked: Arc<AtomicBool>,
}

impl Ctx {
    /// A context for a controller no page is shown through (the throwaway
    /// that clears the profile): parked from the start, so every guard only
    /// denies and reports nothing.
    pub(super) fn deny_only(hwnd: HWND, tid: TerminalId) -> Self {
        Ctx {
            raw: hwnd.0 as isize,
            tid,
            generation: Arc::new(AtomicU64::new(0)),
            cert_error: Arc::new(AtomicBool::new(false)),
            nav_log: Arc::default(),
            on_its_way: Arc::default(),
            reload_owed: Arc::default(),
            parked: Arc::new(AtomicBool::new(true)),
        }
    }

    pub(super) fn hwnd(&self) -> HWND {
        HWND(self.raw as *mut core::ffi::c_void)
    }

    /// A parked view is detached from the App.
    pub(super) fn is_parked(&self) -> bool {
        self.parked.load(Ordering::Acquire)
    }

    pub(super) fn send(&self, ev: BrowserEvent) {
        if self.is_parked() {
            return;
        }
        super::send_event(
            self.hwnd(),
            self.tid,
            self.generation.load(Ordering::Acquire),
            ev,
        );
    }
}

fn uri_of(args: &ICoreWebView2NavigationStartingEventArgs) -> windows::core::Result<String> {
    let mut uri = PWSTR::null();
    unsafe { args.Uri(&mut uri)? };
    Ok(webview2_com::take_pwstr(uri))
}

/// The decision of `NavigationStarting` (`TopLevel`: the outermost document
/// and its redirects) and `FrameNavigationStarting` (`Frame`): a URL the
/// policy refuses is cancelled and reported as `Blocked{Scheme}`; an allowed
/// top-level one starts a document (`NavigationStarting`); an allowed frame
/// one is no news. Fail closed: a URI that cannot be read is refused too.
fn on_navigation_starting(
    args: &ICoreWebView2NavigationStartingEventArgs,
    frame: FrameKind,
    parked: bool,
) -> Option<BrowserEvent> {
    let allowed = match uri_of(args) {
        // A parked page may only go to `about:blank` (what the host sent it
        // to); nothing a script starts after that is allowed.
        Ok(uri) if parked => uri.eq_ignore_ascii_case("about:blank"),
        Ok(uri) => navigation_allowed(&uri, frame),
        Err(e) => {
            tracing::warn!(error = %e, "browser: unreadable navigation URI, cancelling");
            false
        }
    };
    if allowed {
        return (frame == FrameKind::TopLevel).then_some(BrowserEvent::NavigationStarting);
    }
    if let Err(e) = unsafe { args.SetCancel(true) } {
        tracing::warn!(error = %e, "browser: SetCancel failed on a refused navigation");
    }
    Some(BrowserEvent::Blocked {
        what: BlockedKind::Scheme,
    })
}

/// `LaunchingExternalUriScheme`: always cancelled (Task 1 measured
/// `ms-settings:` launching an app without a prompt, also from an iframe).
fn on_external_uri(args: &ICoreWebView2LaunchingExternalUriSchemeEventArgs) -> BrowserEvent {
    if let Err(e) = unsafe { args.SetCancel(true) } {
        tracing::warn!(error = %e, "browser: SetCancel failed on an external app launch");
    }
    BrowserEvent::Blocked {
        what: BlockedKind::ExternalApp,
    }
}

/// A new window (`window.open`, `target=_blank`) is honoured only when the
/// user asked for it (`is_user_initiated`) and the frame that asked is the
/// page's own origin. A cross-origin frame (an ad, an embed) or a sandboxed /
/// `data:` one could otherwise replace the whole page with a click the user
/// aimed at the frame's own content.
pub(super) fn popup_allowed(is_user_initiated: bool, frame_source: &str, top_source: &str) -> bool {
    if !is_user_initiated {
        return false;
    }
    match (
        noriba_viewer::web::WebUrl::parse_reporting(frame_source),
        noriba_viewer::web::WebUrl::parse_reporting(top_source),
    ) {
        (Ok(frame), Ok(top)) => frame.origin() == top.origin(),
        // An opaque frame (`data:`, `about:srcdoc`, a blob) or an unreadable
        // source cannot be told to be the page's own.
        _ => false,
    }
}

/// Reads what `popup_allowed` needs from the event and the view. Anything
/// unreadable is a refusal.
fn popup_requested_by_the_user(
    args: &ICoreWebView2NewWindowRequestedEventArgs,
    sender: Option<&ICoreWebView2>,
) -> bool {
    use windows::core::Interface;
    let read = || -> windows::core::Result<bool> {
        let mut user = BOOL::default();
        unsafe { args.IsUserInitiated(&mut user)? };
        let frame = unsafe {
            args.cast::<ICoreWebView2NewWindowRequestedEventArgs3>()?
                .OriginalSourceFrameInfo()?
        };
        let mut raw = PWSTR::null();
        unsafe { frame.Source(&mut raw)? };
        let frame_source = webview2_com::take_pwstr(raw);
        let Some(sender) = sender else {
            return Ok(false);
        };
        let mut raw = PWSTR::null();
        unsafe { sender.Source(&mut raw)? };
        let top_source = webview2_com::take_pwstr(raw);
        Ok(popup_allowed(user.as_bool(), &frame_source, &top_source))
    };
    read().unwrap_or_else(|e| {
        tracing::warn!(error = %e, "browser: could not tell who asked for a new window");
        false
    })
}

/// The ids of the allowed top-level navigations seen starting, oldest first
/// (only the last few are kept).
#[derive(Default)]
pub(super) struct NavLog {
    seen: Vec<u64>,
}

impl NavLog {
    const KEPT: usize = 32;

    pub(super) fn started(&mut self, id: u64) {
        // A repeat of the newest id adds nothing (and must not push an older
        // one out).
        if self.seen.last() == Some(&id) {
            return;
        }
        self.seen.push(id);
        if self.seen.len() > Self::KEPT {
            self.seen.remove(0);
        }
    }
}

/// The end of navigation `completed` is ignored only when it was seen
/// starting and a newer one started since: it ends cancelled while the new
/// one is still in flight. An id that was never recorded (a navigation the
/// guard refused, or one whose start was not raised) is current, so its end
/// still stops the spinner.
pub(super) fn completion_is_current(completed: u64, log: &NavLog) -> bool {
    // By position in the order they started, not by the numbers.
    !log.seen
        .iter()
        .rposition(|&id| id == completed)
        .is_some_and(|at| at + 1 < log.seen.len())
}

/// A committed document starts its certificate state clean; a navigation
/// that does not commit (a download link, a 204, Stay, Stop) keeps the page
/// and so the certificate error it already had (the lock must not come back).
pub(super) fn reset_cert_error_on_commit(flag: &AtomicBool, committed: bool) {
    if committed {
        flag.store(false, Ordering::Release);
    }
}

/// Which failure of the WebView2 processes the host acts on. A process that
/// exited is a crash (reload once). `RENDER_PROCESS_UNRESPONSIVE` is not: a
/// page that is only busy (Sheets, Docs) would be reloaded and lose its
/// unsaved state, so it is ignored like the document viewer does and the user
/// can press Reload (spec §18 Known Limits).
pub(super) fn process_kind(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> Option<ProcessKind> {
    if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
        Some(ProcessKind::Browser)
    } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
        Some(ProcessKind::Render)
    } else {
        None
    }
}

/// The `Navigated` event for `sender`'s current state.
fn navigated(c: &Ctx, sender: &ICoreWebView2) -> windows::core::Result<()> {
    let mut src = PWSTR::null();
    unsafe { sender.Source(&mut src)? };
    let url = webview2_com::take_pwstr(src);
    let (mut back, mut forward) = (BOOL::default(), BOOL::default());
    unsafe {
        sender.CanGoBack(&mut back)?;
        sender.CanGoForward(&mut forward)?;
    }
    // A certificate error seen for this page removes the lock.
    let security =
        crate::browser::security::page_security(&url, !c.cert_error.load(Ordering::Acquire), false);
    c.send(BrowserEvent::Navigated {
        url,
        can_go_back: back.as_bool(),
        can_go_forward: forward.as_bool(),
        security,
    });
    Ok(())
}

fn viewer_event(key: KeyFromPage) -> ViewerEvent {
    match key {
        KeyFromPage::KeyDown { vk, mods, sys } => ViewerEvent::KeyDown { vk, mods, sys },
        KeyFromPage::KeyUp { vk } => ViewerEvent::KeyUp { vk },
    }
}

/// `AcceleratorKeyPressed`: noriba's chords are taken from the page (decided
/// synchronously, `Handled` must be set before returning) and queued for the
/// router; modifier releases are passed on without taking them.
fn on_accelerator(
    hwnd: HWND,
    args: &ICoreWebView2AcceleratorKeyPressedEventArgs,
) -> windows::core::Result<()> {
    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
    let mut vk = 0u32;
    unsafe {
        args.KeyEventKind(&mut kind)?;
        args.VirtualKey(&mut vk)?;
    }
    let scheme = crate::shortcut::ShortcutScheme::current();
    match accelerator_decision(kind, vk, crate::window::modifiers(), scheme) {
        Accelerator::Take(key) => {
            unsafe { args.SetHandled(true)? };
            super::send_key(hwnd, viewer_event(key));
        }
        Accelerator::Tell(key) => super::send_key(hwnd, viewer_event(key)),
        Accelerator::Leave => {}
    }
    Ok(())
}

impl BrowserView {
    fn ctx(&self) -> Ctx {
        Ctx {
            raw: self.hwnd.0 as isize,
            tid: self.tid,
            generation: self.generation.clone(),
            cert_error: self.cert_error.clone(),
            nav_log: self.nav_log.clone(),
            on_its_way: self.on_its_way.clone(),
            reload_owed: self.reload_owed.clone(),
            parked: self.parked.clone(),
        }
    }

    /// Register every handler; each one's removal is kept in `removers`.
    pub(super) fn register_events(&mut self) -> Result<(), String> {
        fn e(what: &'static str) -> impl Fn(windows::core::Error) -> String {
            move |err| format!("{what}: {err}")
        }
        let c = self.ctx();
        let wv = self.webview.clone();
        unsafe {
            let mut tok = 0i64;

            // The outermost document and its redirects.
            let cc = c.clone();
            wv.add_NavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    if let Some(ev) =
                        on_navigation_starting(&args, FrameKind::TopLevel, cc.is_parked())
                    {
                        // An allowed navigation. The document itself starts
                        // at its commit (`ContentLoading`), not here: a
                        // download, a 204 or an aborted navigation keeps the
                        // page and its script, and so its certificate state.
                        if ev == BrowserEvent::NavigationStarting {
                            let mut id = 0u64;
                            if args.NavigationId(&mut id).is_ok() {
                                cc.nav_log
                                    .lock()
                                    .unwrap_or_else(PoisonError::into_inner)
                                    .started(id);
                            }
                        } else {
                            cc.send(ev);
                        }
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("NavigationStarting"))?;
            let (w, t) = (wv.clone(), tok);
            self.guard_removers
                .push(Box::new(move || drop(w.remove_NavigationStarting(t))));

            // Frames, nested ones included.
            let cc = c.clone();
            wv.add_FrameNavigationStarting(
                &NavigationStartingEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    if let Some(ev) =
                        on_navigation_starting(&args, FrameKind::Frame, cc.is_parked())
                    {
                        cc.send(ev);
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("FrameNavigationStarting"))?;
            let (w, t) = (wv.clone(), tok);
            self.guard_removers
                .push(Box::new(move || drop(w.remove_FrameNavigationStarting(t))));

            // External app schemes (`mailto:`, `ms-settings:`, ...) always
            // cancel: Task 1 measured them launching an app without a prompt,
            // also from an iframe.
            let cc = c.clone();
            let wv18: ICoreWebView2_18 = wv.cast().map_err(e("WebView2_18"))?;
            wv18.add_LaunchingExternalUriScheme(
                &LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        cc.send(on_external_uri(&args));
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("LaunchingExternalUriScheme"))?;
            let t = tok;
            self.guard_removers.push(Box::new(move || {
                drop(wv18.remove_LaunchingExternalUriScheme(t))
            }));

            // `target=_blank` and `window.open` stay in this WebView.
            let cc = c.clone();
            wv.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |sender, args| {
                    let Some(args) = args else { return Ok(()) };
                    // Fail closed: when the window cannot be claimed there is
                    // nothing more to do than not navigate (no `?` here: a failure
                    // is reported below and the handler then returns).
                    if let Err(e) = args.SetHandled(true) {
                        // The window was not claimed: WebView2 may open its
                        // own, which no guard sees. Say so and do not
                        // navigate this page either.
                        tracing::warn!(error = %e, "browser: SetHandled failed on a new window");
                        if !cc.is_parked() {
                            cc.send(BrowserEvent::Blocked {
                                what: BlockedKind::Popup,
                            });
                        }
                        return Ok(());
                    }
                    if cc.is_parked() {
                        // Handled, no window, no navigation.
                        return Ok(());
                    }
                    let mut raw = PWSTR::null();
                    // Fail closed: an unreadable URI is a refused one.
                    let uri = match args.Uri(&mut raw) {
                        Ok(()) => webview2_com::take_pwstr(raw),
                        Err(e) => {
                            tracing::warn!(error = %e, "browser: unreadable window URI");
                            String::new()
                        }
                    };
                    if !popup_requested_by_the_user(&args, sender.as_ref()) {
                        cc.send(BrowserEvent::Blocked {
                            what: BlockedKind::Popup,
                        });
                    } else if !navigation_allowed(&uri, FrameKind::TopLevel) {
                        cc.send(BrowserEvent::Blocked {
                            what: BlockedKind::Scheme,
                        });
                    } else if !uri.eq_ignore_ascii_case("about:blank")
                        && let Some(sender) = sender
                        && let Err(e) = sender.Navigate(&HSTRING::from(uri))
                    {
                        // A blank popup would wipe this page for nothing.
                        tracing::warn!(error = %e, "browser: Navigate to a new window failed");
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("NewWindowRequested"))?;
            let (w, t) = (wv.clone(), tok);
            self.guard_removers
                .push(Box::new(move || drop(w.remove_NewWindowRequested(t))));

            // Where the page is, and what it can do.
            let cc = c.clone();
            wv.add_SourceChanged(
                &SourceChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(sender) = sender {
                        navigated(&cc, &sender)?;
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("SourceChanged"))?;
            let (w, t) = (wv.clone(), tok);
            self.removers
                .push(Box::new(move || drop(w.remove_SourceChanged(t))));

            let cc = c.clone();
            wv.add_HistoryChanged(
                &HistoryChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(sender) = sender {
                        navigated(&cc, &sender)?;
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("HistoryChanged"))?;
            let (w, t) = (wv.clone(), tok);
            self.removers
                .push(Box::new(move || drop(w.remove_HistoryChanged(t))));

            let cc = c.clone();
            wv.add_DocumentTitleChanged(
                &DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(sender) = sender {
                        let mut title = PWSTR::null();
                        sender.DocumentTitle(&mut title)?;
                        cc.send(BrowserEvent::TitleChanged(webview2_com::take_pwstr(title)));
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("DocumentTitleChanged"))?;
            let (w, t) = (wv.clone(), tok);
            self.removers
                .push(Box::new(move || drop(w.remove_DocumentTitleChanged(t))));

            let cc = c.clone();
            wv.add_ContentLoading(
                &ContentLoadingEventHandler::create(Box::new(move |_, args| {
                    // A new document committed (not raised for a
                    // same-document change): it starts the dialog and
                    // download counts afresh. An error page does not.
                    // Fail closed: an unreadable flag counts as no commit.
                    let mut error_page = BOOL::default();
                    let committed = args
                        .as_ref()
                        .is_some_and(|a| a.IsErrorPage(&mut error_page).is_ok())
                        && !error_page.as_bool();
                    reset_cert_error_on_commit(&cc.cert_error, committed);
                    // A document (or an error page) is in place: a reload
                    // now loads this one.
                    cc.on_its_way
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take();
                    // The document that ran with the old session is gone.
                    cc.reload_owed.store(false, Ordering::Release);
                    if committed {
                        cc.send(BrowserEvent::NavigationStarting);
                    }
                    cc.send(BrowserEvent::LoadingChanged(true));
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("ContentLoading"))?;
            let (w, t) = (wv.clone(), tok);
            self.removers
                .push(Box::new(move || drop(w.remove_ContentLoading(t))));

            let cc = c.clone();
            wv.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                    // The end of a navigation that a newer one superseded
                    // (an `OpenUrl` while it was loading) says nothing about
                    // the page now loading.
                    if let Some(args) = args {
                        let mut id = 0u64;
                        if args.NavigationId(&mut id).is_ok()
                            && !completion_is_current(
                                id,
                                &cc.nav_log.lock().unwrap_or_else(PoisonError::into_inner),
                            )
                        {
                            return Ok(());
                        }
                    }
                    // The current navigation ended, committed or not (a
                    // download must not be asked for again by a reload).
                    cc.on_its_way
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .take();
                    // A clear navigated again instead of reloading, and that
                    // navigation committed nothing: the document that ran
                    // with the old session is still shown. Reload it now.
                    if cc.reload_owed.swap(false, Ordering::AcqRel)
                        && let Some(sender) = sender.as_ref()
                        && let Err(e) = sender.Reload()
                    {
                        tracing::warn!(error = %e, "browser: the reload owed after a clear failed");
                    }
                    // A navigation that did not commit (cancelled by a
                    // beforeunload, Stop, a 204, a download) leaves the old
                    // page: report its real Source so the header stops
                    // waiting on the target. An unreadable Source must not
                    // keep the spinner on.
                    if let Some(sender) = sender
                        && let Err(e) = navigated(&cc, &sender)
                    {
                        tracing::warn!(error = %e, "browser: reading the Source failed");
                    }
                    cc.send(BrowserEvent::LoadingChanged(false));
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("NavigationCompleted"))?;
            let (w, t) = (wv.clone(), tok);
            self.removers
                .push(Box::new(move || drop(w.remove_NavigationCompleted(t))));

            // A certificate error always cancels (no "continue anyway").
            let cc = c.clone();
            let wv14: ICoreWebView2_14 = wv.cast().map_err(e("WebView2_14"))?;
            wv14.add_ServerCertificateErrorDetected(
                &ServerCertificateErrorDetectedEventHandler::create(Box::new(move |_, args| {
                    // The error is recorded and shown even when the cancel
                    // itself fails: the page is never marked secure.
                    if let Some(args) = args
                        && let Err(e) =
                            args.SetAction(COREWEBVIEW2_SERVER_CERTIFICATE_ERROR_ACTION_CANCEL)
                    {
                        tracing::warn!(error = %e, "browser: cancelling a certificate error failed");
                    }
                    cc.cert_error.store(true, Ordering::Release);
                    cc.send(BrowserEvent::Blocked {
                        what: BlockedKind::Certificate,
                    });
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("ServerCertificateErrorDetected"))?;
            let t = tok;
            self.guard_removers.push(Box::new(move || {
                drop(wv14.remove_ServerCertificateErrorDetected(t))
            }));

            // The page cannot set the cursor itself in visual hosting.
            let cc = c.clone();
            self.composition
                .add_CursorChanged(
                    &CursorChangedEventHandler::create(Box::new(move |sender, _| {
                        if let Some(sender) = sender {
                            let mut hc =
                                windows::Win32::UI::WindowsAndMessaging::HCURSOR::default();
                            sender.Cursor(&mut hc)?;
                            super::queue_internal(cc.hwnd(), Internal::Cursor(cc.tid, hc));
                        }
                        Ok(())
                    })),
                    &mut tok,
                )
                .map_err(e("CursorChanged"))?;
            let (comp, t) = (self.composition.clone(), tok);
            self.removers
                .push(Box::new(move || drop(comp.remove_CursorChanged(t))));

            // Keys: noriba's chords are taken from the page.
            let raw = c.raw;
            self.controller
                .add_AcceleratorKeyPressed(
                    &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                        if let Some(args) = args {
                            on_accelerator(HWND(raw as *mut core::ffi::c_void), &args)?;
                        }
                        Ok(())
                    })),
                    &mut tok,
                )
                .map_err(e("AcceleratorKeyPressed"))?;
            let (ctl, t) = (self.controller.clone(), tok);
            self.removers
                .push(Box::new(move || drop(ctl.remove_AcceleratorKeyPressed(t))));

            // Real focus: the host decides, the App follows.
            for (focused, name) in [(true, "GotFocus"), (false, "LostFocus")] {
                let cc = c.clone();
                let handler = FocusChangedEventHandler::create(Box::new(move |_, _| {
                    super::queue_internal(cc.hwnd(), Internal::PageFocus(cc.tid, focused));
                    Ok(())
                }));
                if focused {
                    self.controller.add_GotFocus(&handler, &mut tok)
                } else {
                    self.controller.add_LostFocus(&handler, &mut tok)
                }
                .map_err(e(name))?;
                let (ctl, t) = (self.controller.clone(), tok);
                self.removers.push(Box::new(move || {
                    drop(if focused {
                        ctl.remove_GotFocus(t)
                    } else {
                        ctl.remove_LostFocus(t)
                    })
                }));
            }

            self.register_downloads(&c)?;
            self.register_dialogs(&c)?;
            self.register_guards(&c)?;

            // A dead page or browser process (spec §5.7).
            let cc = c.clone();
            wv.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    args.ProcessFailedKind(&mut kind)?;
                    if let Some(kind) = process_kind(kind) {
                        super::queue_internal(cc.hwnd(), Internal::ProcessFailed(cc.tid, kind));
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(e("ProcessFailed"))?;
            let (w, t) = (wv.clone(), tok);
            self.removers
                .push(Box::new(move || drop(w.remove_ProcessFailed(t))));
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "events_tests.rs"]
mod events_tests;
