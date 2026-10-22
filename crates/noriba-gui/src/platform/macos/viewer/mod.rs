//! v0.5.0 plan 3: the viewer WKWebView behind `Window::set_viewer_surface`.
//! Created on the first visible declaration, then hidden and reused
//! (spike M8: destroying it gives no memory back). Everything here runs on
//! `apply_viewer`'s own main-queue turn or in WebKit callbacks, never while
//! the App is borrowed; results for the App go through
//! `TerminalView::dispatch(PendingInput::..)`. No `ViewerHost` borrow is
//! ever held across an AppKit / WebKit call.

mod delegates;
mod flags_monitor;
mod overlay_view;
mod page_view;
pub(crate) mod scheme;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{ClassType, MainThreadOnly, Message};
use objc2_app_kit::{NSColor, NSResponder, NSView, NSWindowOrderingMode};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSError, NSJSONSerialization, NSJSONWritingOptions, NSNumber,
    NSObjectNSKeyValueCoding, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL,
    NSURLRequest,
};
use objc2_quartz_core::{CACornerMask, CAMetalLayer};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration, WKWebsiteDataStore};

use noriba_gallery::widgets::ViewerContainer;

pub use overlay_view::OverlayView;

use crate::platform::macos::event_loop::{ContainerView, PendingInput, TerminalView};
use crate::platform::macos::window::Window;
use crate::viewer::crash::crash_gives_up;
use crate::viewer::page_sync::PageSync;
use crate::viewer::surface::{ViewerSurfaceSpec, parse_hex_rgb};

/// What the body shows when the WKWebView cannot be created (spec §4.7).
pub(crate) const UNAVAILABLE_TEXT: &str = "Viewer unavailable (could not create the WebView)";

/// What the body shows once a terminated page is given up on (spec §7.4).
pub(crate) const CRASHED_TEXT: &str = "Could not display";

/// The live page: the web view and what was last applied to it.
pub(crate) struct Page {
    pub(crate) web: Retained<page_view::NoribaPageView>,
    /// Kept alive here: WebKit holds its navigation delegate weakly.
    _delegate: Retained<delegates::NoribaPageDelegate>,
    /// The `noriba-viewer` scheme handler (the configuration retains it
    /// too); `apply_viewer` gives it the document folder.
    scheme: Retained<scheme::NoribaSchemeHandler>,
    /// The frame last set on `web` (container points).
    frame: Option<NSRect>,
    /// The `hidden` state last set on `web`.
    hidden: Option<bool>,
    /// The shell reported `ready` and has not (re)loaded since: only then
    /// is anything pushed into it.
    pub(crate) ready: bool,
    /// What the page has been sent (shared with Windows).
    pub(crate) sync: PageSync,
    /// The `--bg` last painted under the page.
    background: Option<String>,
    /// The page's real focus as last applied (`apply_viewer`) or reported
    /// by the page itself (a click into it); `None` until the first one.
    focus_applied: Option<bool>,
    /// A declaration was made after the page last reported gaining focus:
    /// a `focus: false` then answers that report (the App has seen it), so
    /// the focus may be taken back. Until then `focus: false` is only the
    /// declaration from before the click.
    focus_settled: bool,
    /// Hands flagsChanged to the terminal while the page has focus; removed
    /// with the page (`None`: AppKit gave no monitor).
    _flags: Option<flags_monitor::FlagsMonitor>,
    /// The toast overlay above the page (spec §4.7), created with it.
    pub(crate) overlay: Retained<OverlayView>,
    /// The overlay's layer, kept so the App can build its backend without
    /// asking AppKit for it while the App is borrowed.
    pub(crate) overlay_layer: Retained<CAMetalLayer>,
}

impl Page {
    /// The page as a plain `WKWebView`.
    pub(crate) fn web_view(&self) -> Retained<WKWebView> {
        Retained::into_super(self.web.clone())
    }
}

/// The viewer page of one main window (`Window`'s AppKit backing).
#[derive(Default)]
pub(crate) struct ViewerHost {
    /// The App asked for a WKWebView (`Window::enable_viewer`).
    pub(crate) enabled: bool,
    /// The latest declaration.
    pub(crate) declared: Option<ViewerSurfaceSpec>,
    pub(crate) page: Option<Page>,
    /// Why the page could not be created; never retried.
    pub(crate) failed: Option<String>,
    /// An `apply_viewer` turn is already queued.
    pub(crate) queued: bool,
    /// The window is minimized (`windowDidMiniaturize:`): the page is
    /// hidden. No declaration arrives meanwhile (the App renders nothing).
    pub(crate) minimized: bool,
    /// When the page was last reloaded after a WebContent termination.
    crash_reloaded_at: Option<Instant>,
    /// Test-only: the next page creation fails (`test_fail_next_viewer`).
    pub(crate) fail_next: bool,
    /// Test-only: `evaluateJavaScript` results by id (`test_eval`).
    evals: Rc<RefCell<HashMap<u64, String>>>,
    next_eval: u64,
}

impl ViewerHost {
    /// Whether a page exists that an `apply_viewer` turn could feed, and
    /// no turn is queued yet; marks one queued.
    pub(crate) fn wants_turn(&mut self) -> bool {
        self.enabled && self.page.is_some() && !std::mem::replace(&mut self.queued, true)
    }

    /// Whether the page is to be shown: declared visible, the window not
    /// minimized and the page not given up on.
    pub(crate) fn shows_page(&self) -> bool {
        self.declared.as_ref().is_some_and(|s| s.visible)
            && !self.minimized
            && self.failed.is_none()
    }

    /// A new declaration arrived: any focus the page reported has been
    /// seen by the App. Returns whether this settled a pending report.
    pub(crate) fn settle_focus(&mut self) -> bool {
        self.page
            .as_mut()
            .is_some_and(|p| !std::mem::replace(&mut p.focus_settled, true))
    }

    /// The page gained (`true`) or lost real focus by itself.
    pub(crate) fn focus_reported(&mut self, focused: bool) {
        if let Some(p) = self.page.as_mut() {
            p.focus_applied = Some(focused);
            if focused {
                p.focus_settled = false;
            }
        }
    }
}

/// One main-queue turn: create the page on the first visible declaration,
/// then place and show / hide it. Never called with the App borrowed.
pub(crate) fn apply_viewer(
    host: &RefCell<ViewerHost>,
    container: &ContainerView,
    terminal: &TerminalView,
) {
    // Take what is needed out of the RefCell before any AppKit / WebKit call.
    let (spec, visible, needs_page, fail) = {
        let mut h = host.borrow_mut();
        h.queued = false;
        let visible = h.shows_page();
        let needs = h.enabled && visible && h.page.is_none();
        let fail = needs && std::mem::take(&mut h.fail_next);
        (h.declared.clone(), visible, needs, fail)
    };
    if needs_page {
        let created = if fail {
            Err("injected: create failed".to_string())
        } else {
            create_page(container, terminal)
        };
        match created {
            Ok(page) => {
                host.borrow_mut().page = Some(page);
                terminal.dispatch(PendingInput::ViewerCreated);
            }
            Err(e) => {
                tracing::warn!(error = %e, "viewer WKWebView unavailable");
                host.borrow_mut().failed = Some(e);
                terminal.dispatch(PendingInput::ViewerUnavailable(UNAVAILABLE_TEXT.into()));
            }
        }
    }
    let Some((web, old_frame, old_hidden, focus_applied, focus_settled)) =
        host.borrow().page.as_ref().map(|p| {
            (
                p.web.clone(),
                p.frame,
                p.hidden,
                p.focus_applied,
                p.focus_settled,
            )
        })
    else {
        return;
    };
    // The declared focus becomes the real first responder, once per change.
    // A click into the page focuses it before the App re-renders: until a
    // declaration made after that report (`focus_settled`), `focus: false`
    // is the old one and must not take it back; after it, the reported
    // focus counts as applied, so `focus: false` takes it back even when
    // `true` and `false` were both declared before this turn. A hidden page
    // never keeps focus: it goes to the terminal before the page is hidden,
    // not to whatever AppKit picks as the next key view.
    let want_focus = visible && spec.as_ref().is_some_and(|s| s.focus);
    if !want_focus && (!visible || (focus_applied != Some(false) && focus_settled)) {
        if container.page_has_focus() {
            focus_view(container, terminal.as_super());
        }
        set_focus_applied(host, false);
    }
    if let Some(f) = spec.as_ref().map(body_frame)
        && old_frame != Some(f)
    {
        web.setFrame(f);
        if let Some(p) = host.borrow_mut().page.as_mut() {
            p.frame = Some(f);
        }
    }
    if old_hidden != Some(!visible) {
        web.setHidden(!visible);
        if let Some(p) = host.borrow_mut().page.as_mut() {
            p.hidden = Some(!visible);
        }
    }
    if want_focus && focus_applied != Some(true) && focus_view(container, web.as_super().as_super())
    {
        set_focus_applied(host, true);
    }
    // Feed the page (`PageSync`, shared with Windows): collected inside the
    // borrow, sent after it.
    let Some((scheme, scripts, background)) = host.borrow_mut().page.as_mut().map(|p| {
        let bg = spec
            .as_ref()
            .and_then(|s| s.theme.vars.iter().find(|(k, _)| *k == "--bg"))
            .map(|(_, v)| v.clone())
            .filter(|bg| p.background.as_ref() != Some(bg));
        if bg.is_some() {
            p.background.clone_from(&bg);
        }
        // Nothing declared (closed, or a terminal without a viewer): a PDF
        // in the hidden page is released (`PageSync::release`).
        let scripts = match &spec {
            Some(s) if p.ready && s.visible => p.sync.plan(s),
            None if p.ready => p.sync.release(),
            _ => Vec::new(),
        };
        (p.scheme.clone(), scripts, bg)
    }) else {
        return;
    };
    scheme.set_doc_dir(spec.as_ref().and_then(|s| s.doc_dir.clone()));
    scheme.set_pdf(spec.as_ref().and_then(|s| s.pdf.clone()));
    if let Some((r, g, b)) = background.as_deref().and_then(parse_hex_rgb) {
        let c = |v: u8| f64::from(v) / 255.0;
        let color = NSColor::colorWithSRGBRed_green_blue_alpha(c(r), c(g), c(b), 1.0);
        // SAFETY: main thread; a valid colour (macOS 12+, the minimum is 14).
        unsafe { web.setUnderPageBackgroundColor(Some(&color)) };
    }
    for js in scripts {
        // SAFETY: main thread; no completion handler (the page's own calls
        // report nothing back).
        unsafe { web.evaluateJavaScript_completionHandler(&NSString::from_str(&js), None) };
    }
}

/// `webViewWebContentProcessDidTerminate:` (spec §7.4): the page's
/// WebContent process is gone. The first time, the page is marked not
/// ready (nothing is pushed until the reloaded shell says `ready`) and
/// reloaded, after the host borrow ends. Another termination within
/// `CRASH_STABLE` of that reload (`crate::viewer::crash`, the rule shared
/// with Windows) gives up for good: the host is marked failed
/// (`apply_viewer` then hides the page, handing a focused page's focus to
/// the terminal first) and the App is told to show [`CRASHED_TEXT`]. A
/// termination after giving up changes nothing.
pub(crate) fn process_terminated(window: &Window) {
    enum Next {
        Nothing,
        Reload(Retained<page_view::NoribaPageView>),
        GiveUp { queue: bool },
    }
    let now = Instant::now();
    let next = window
        .with_viewer_host(|h| {
            if h.failed.is_some() {
                return Next::Nothing;
            }
            let reloaded_at = h.crash_reloaded_at;
            let Some(p) = h.page.as_mut() else {
                return Next::Nothing;
            };
            p.ready = false;
            p.sync.reset();
            if crash_gives_up(reloaded_at, now) {
                h.failed = Some("the page's WebContent process terminated again".into());
                Next::GiveUp {
                    queue: h.wants_turn(),
                }
            } else {
                h.crash_reloaded_at = Some(now);
                Next::Reload(p.web.clone())
            }
        })
        .unwrap_or(Next::Nothing);
    match next {
        Next::Nothing => {}
        Next::Reload(web) => {
            tracing::warn!("viewer WebContent process terminated, reloading once");
            // SAFETY: main thread; reloading a web view whose content
            // process ended starts a new one.
            let reloaded = unsafe { web.reload() };
            // Nothing to reload when the shell's first navigation never
            // committed (`reload` returns nil and does nothing): load the
            // shell again instead.
            if reloaded.is_none()
                && let Err(e) = load_shell(&web)
            {
                tracing::warn!(error = %e, "viewer shell could not be loaded again");
            }
        }
        Next::GiveUp { queue } => {
            tracing::warn!("viewer WebContent process terminated again, giving up");
            if queue {
                window.queue_apply_viewer();
            }
            if let Some(terminal) = window.terminal_view() {
                terminal.dispatch(PendingInput::ViewerUnavailable(CRASHED_TEXT.into()));
            }
        }
    }
}

/// Make `view` the container window's first responder (no host borrow is
/// held: the page's responder overrides dispatch to the App).
fn focus_view(container: &ContainerView, view: &NSView) -> bool {
    container
        .window()
        .is_some_and(|w| w.makeFirstResponder(Some(view)))
}

fn set_focus_applied(host: &RefCell<ViewerHost>, focus: bool) {
    if let Some(p) = host.borrow_mut().page.as_mut() {
        p.focus_applied = Some(focus);
    }
}

/// Whether `responder` is the viewer page or a view inside it (WebKit may
/// make an inner view first responder). Reads only the view hierarchy.
pub(crate) fn responder_in_page(responder: &NSResponder) -> bool {
    let mut view = responder.downcast_ref::<NSView>().map(Message::retain);
    while let Some(v) = view {
        if v.isKindOfClass(page_view::NoribaPageView::class()) {
            return true;
        }
        // SAFETY: AppKit does not retain a superview for its subview; the
        // chain is in a window's view hierarchy, which keeps it alive
        // on the main thread, and each superview is retained here before
        // any other call.
        view = unsafe { v.superview() };
    }
    false
}

/// The body rect in the (flipped) container's points: DIP on macOS.
pub(crate) fn body_frame(spec: &ViewerSurfaceSpec) -> NSRect {
    let r = spec.body_rect_dip;
    NSRect::new(
        NSPoint::new(f64::from(r.x), f64::from(r.y)),
        NSSize::new(f64::from(r.width), f64::from(r.height)),
    )
}

/// Build the WKWebView (non-persistent data store: nothing under
/// `~/Library`), put it in `container` right above `terminal`, transparent
/// and with the body's bottom corners rounded, and start loading the shell
/// from the `noriba-viewer` scheme. It starts hidden at a zero frame;
/// `apply_viewer` places and shows it. The toast overlay goes on top of
/// both, over the whole container.
fn create_page(container: &ContainerView, terminal: &TerminalView) -> Result<Page, String> {
    let mtm: MainThreadMarker = container.mtm();
    let scheme = scheme::NoribaSchemeHandler::new(mtm);
    let delegate = delegates::NoribaPageDelegate::new(mtm, terminal);
    // SAFETY: main thread (`mtm`); the configuration is fresh, so the data
    // store, the scheme handler (registered once, for a custom scheme) and
    // the message handler are all set before any web view is created from
    // it.
    let config = unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setWebsiteDataStore(&WKWebsiteDataStore::nonPersistentDataStore(mtm));
        config.setURLSchemeHandler_forURLScheme(
            Some(ProtocolObject::from_ref(&*scheme)),
            &NSString::from_str(scheme::SCHEME),
        );
        config.userContentController().addScriptMessageHandler_name(
            ProtocolObject::from_ref(&*delegate),
            &NSString::from_str(delegates::MESSAGE_HANDLER),
        );
        config
    };
    let Some(web) = page_view::NoribaPageView::new(mtm, NSRect::ZERO, &config, terminal) else {
        // SAFETY: main thread; the configuration retains the handler.
        unsafe {
            config
                .userContentController()
                .removeAllScriptMessageHandlers()
        };
        return Err("WKWebView initWithFrame:configuration: returned nil".into());
    };
    // SAFETY: `delegate` is a live WKNavigationDelegate, kept alive by
    // `Page` for as long as the web view exists.
    unsafe { web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
    // `drawsBackground` has no public setter; KVC reaches WebKit's private
    // `_setDrawsBackground:`. Setting a key the class does not answer raises
    // an Objective-C exception, so ask first: a WebKit without it only
    // shows the default white background behind the page.
    if web.respondsToSelector(objc2::sel!(_setDrawsBackground:)) {
        // SAFETY: the setter exists (checked above); the value is an
        // NSNumber BOOL.
        unsafe {
            web.setValue_forKey(
                Some(&NSNumber::new_bool(false)),
                &NSString::from_str("drawsBackground"),
            )
        };
    } else {
        tracing::warn!(
            "viewer: WKWebView has no drawsBackground; the page background may flash white"
        );
    }
    // A Force click / three-finger tap on a link would otherwise open
    // WebKit's link-preview popover, which loads the URL in a separate
    // web view outside `decidePolicyForNavigationAction` and the shell CSP
    // (spec §7.1 / §7.3).
    // SAFETY: main thread; a plain BOOL property of a live web view.
    unsafe { web.setAllowsLinkPreview(false) };
    web.setHidden(true);
    let view: &NSView = web.as_super().as_super();
    let terminal_view: &NSView = terminal.as_super();
    container.addSubview_positioned_relativeTo(
        view,
        NSWindowOrderingMode::Above,
        Some(terminal_view),
    );
    view.setWantsLayer(true);
    let Some(layer) = view.layer() else {
        release_web_view(&web);
        return Err("the WKWebView has no layer".into());
    };
    layer.setCornerRadius(f64::from(ViewerContainer::BODY_RADIUS_PX));
    layer.setMasksToBounds(true);
    // The corner mask is in the layer's own coordinates: its MinY edge is
    // the bottom on screen unless the layer renders flipped.
    let bottom = if layer.contentsAreFlipped() {
        CACornerMask::LayerMinXMaxYCorner | CACornerMask::LayerMaxXMaxYCorner
    } else {
        CACornerMask::LayerMinXMinYCorner | CACornerMask::LayerMaxXMinYCorner
    };
    layer.setMaskedCorners(bottom);
    // Navigation callbacks this triggers find no page in the host yet (it
    // is stored after this returns), which is fine: `ready` starts false.
    if let Err(e) = load_shell(&web) {
        release_web_view(&web);
        return Err(e);
    }
    let overlay = OverlayView::new(mtm, container.bounds(), terminal);
    container.addSubview(&overlay);
    let overlay_layer = overlay.metal_layer();
    overlay_layer.setContentsScale(container.window().map_or(1.0, |w| w.backingScaleFactor()));
    Ok(Page {
        web,
        _delegate: delegate,
        scheme,
        frame: None,
        hidden: Some(true),
        ready: false,
        sync: PageSync::default(),
        background: None,
        focus_applied: None,
        focus_settled: true,
        _flags: flags_monitor::FlagsMonitor::install(terminal, container),
        overlay,
        overlay_layer,
    })
}

/// Start loading the shell (`noriba-viewer://app/index.html`) in `web`.
fn load_shell(web: &page_view::NoribaPageView) -> Result<(), String> {
    let Some(url) = NSURL::URLWithString(&NSString::from_str(&scheme::index_url())) else {
        return Err("the shell URL is not valid".into());
    };
    // SAFETY: main thread; the web view's configuration registered the
    // scheme handler for the URL's scheme.
    unsafe { web.loadRequest(&NSURLRequest::requestWithURL(&url)) };
    Ok(())
}

/// Detach a web view: the message handlers (the user content controller
/// retains them), the navigation delegate, then the view itself.
fn release_web_view(web: &page_view::NoribaPageView) {
    // SAFETY: main thread; removing handlers and the delegate has no
    // preconditions.
    unsafe {
        web.configuration()
            .userContentController()
            .removeAllScriptMessageHandlers();
        web.setNavigationDelegate(None);
    }
    web.removeFromSuperview();
}

/// Release the page: take it out of the host, then stop its loading,
/// detach its message handlers and delegate, remove it and the toast
/// overlay from the view tree and drop the flagsChanged monitor
/// (`applicationWillTerminate:` and the test harness's teardown). The
/// viewer is also disabled and the declaration dropped in the same borrow,
/// so an `apply_viewer` turn still queued finds nothing to create. The
/// host borrow ends before the AppKit / WebKit calls.
///
/// For exit / teardown only: it does not hand a focused page's focus back
/// to the terminal (removing the page leaves the first responder to
/// AppKit), so it is not a way to close the viewer while noriba runs.
pub(crate) fn shutdown(window: &Window) {
    let page = window
        .with_viewer_host(|h| {
            h.enabled = false;
            h.declared = None;
            h.page.take()
        })
        .flatten();
    if let Some(page) = page {
        // Reads still in flight are discarded when they come back.
        page.scheme.forget_waiting();
        // SAFETY: main thread; stopping a web view has no preconditions.
        unsafe { page.web.stopLoading() };
        release_web_view(&page.web);
        page.overlay.removeFromSuperview();
        // Last: the flagsChanged monitor (`removeMonitor:`) goes with it.
        drop(page);
    }
}

thread_local! {
    /// Test-only: `applicationWillTerminate:` keeps the page.
    static SKIP_SHUTDOWN_ON_TERMINATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// `applicationWillTerminate:`: release the page before AppKit exits
/// (spec §9.4), unless a test asked to keep it.
pub(crate) fn shutdown_on_terminate(window: &Window) {
    if SKIP_SHUTDOWN_ON_TERMINATE.with(std::cell::Cell::get) {
        tracing::debug!("applicationWillTerminate: keeping the viewer page (test)");
        return;
    }
    shutdown(window);
}

/// Test-only: make `applicationWillTerminate:` skip releasing the page
/// (the exit test's record-only `leak` role). Never reset: the process
/// that calls it is about to quit.
#[doc(hidden)]
pub fn test_skip_shutdown_on_terminate() {
    SKIP_SHUTDOWN_ON_TERMINATE.with(|s| s.set(true));
}

/// Test-only: start evaluating `js` in the page; the JSON of its result
/// (`undefined` when there is none, `error: ..` when it threw) is read
/// with [`test_eval_result`]. No host borrow is held across the WebKit
/// call.
pub(crate) fn test_eval(window: &Window, js: &str) -> u64 {
    let Some((id, web, evals)) = window.with_viewer_host(|h| {
        h.next_eval += 1;
        let id = h.next_eval;
        (id, h.page.as_ref().map(|p| p.web.clone()), h.evals.clone())
    }) else {
        return 0;
    };
    let Some(web) = web else {
        evals.borrow_mut().insert(id, "error: no page".into());
        return id;
    };
    let sink = evals.clone();
    let block = RcBlock::new(move |result: *mut AnyObject, error: *mut NSError| {
        // SAFETY: WebKit passes either null or a valid object for each.
        let text = unsafe { eval_result_text(result.as_ref(), error.as_ref()) };
        sink.borrow_mut().insert(id, text);
    });
    // SAFETY: main thread; the block owns what it captures.
    unsafe { web.evaluateJavaScript_completionHandler(&NSString::from_str(js), Some(&block)) };
    id
}

/// Test-only: the result of [`test_eval`] `id`, once it arrived.
pub(crate) fn test_eval_result(window: &Window, id: u64) -> Option<String> {
    window
        .with_viewer_host(|h| h.evals.borrow_mut().remove(&id))
        .flatten()
}

/// The JSON text of an `evaluateJavaScript` result.
///
/// # Safety
///
/// `result` must be what WebKit returned (an `NSString` / `NSNumber` /
/// `NSNull` / `NSArray` / `NSDictionary`).
unsafe fn eval_result_text(result: Option<&AnyObject>, error: Option<&NSError>) -> String {
    if let Some(e) = error {
        return format!("error: {}", e.localizedDescription());
    }
    let Some(obj) = result else {
        return "undefined".into();
    };
    // `dataWithJSONObject` raises (it does not return an error) for an
    // object JSON cannot hold (a NaN, a date, ...). `isValidJSONObject`
    // checks a top-level array or dictionary only, so the result is checked
    // wrapped in an array.
    let wrapped = NSArray::<AnyObject>::from_slice(&[obj]);
    // SAFETY: a live array of WebKit result objects.
    if !unsafe { NSJSONSerialization::isValidJSONObject(&wrapped) } {
        return "error: the result is not JSON-serialisable".into();
    }
    // SAFETY: WebKit results are JSON-compatible objects (see above);
    // fragments allow a bare string / number at the top level; slashes stay
    // unescaped so a URL reads as JavaScript's `JSON.stringify` writes it.
    let data = unsafe {
        NSJSONSerialization::dataWithJSONObject_options_error(
            obj,
            NSJSONWritingOptions::FragmentsAllowed | NSJSONWritingOptions::WithoutEscapingSlashes,
        )
    };
    match data {
        Ok(d) => String::from_utf8_lossy(&d.to_vec()).into_owned(),
        Err(e) => format!("error: {}", e.localizedDescription()),
    }
}
