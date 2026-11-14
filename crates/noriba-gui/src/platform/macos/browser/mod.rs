//! #169: the browser WKWebViews behind `Window::set_browser_surface`: one
//! `BrowserHost` per main window, one page (a `NoribaBrowserView`) per
//! terminal that opened a URL, all on one persistent data store
//! (`config`). Only the declared terminal's page is shown.
//!
//! Lifetime (spec §5.7, Task 1 measurement: A): a page is released when
//! its terminal's web slot closes (`BrowserCommand::Close`): its observer,
//! delegates and held handlers are detached first, so the WebContent
//! process ends and its memory comes back.
//!
//! Web views are created, moved, focused and released only on `apply`'s
//! own main-queue turn, never while the App is borrowed (`invariants.md`
//! §7). WebKit callbacks decide what must be decided at once and otherwise
//! only queue: results for the App go through
//! `TerminalView::dispatch(PendingInput::Browser)`. No `BrowserHost`
//! borrow is ever held across an AppKit / WebKit call (§6): callbacks can
//! arrive inside any of them.
//!
//! Logging: never a `BrowserEvent` with `?ev`, never a URL beyond
//! `WebUrl::redacted()` (events carry URLs and titles).

mod clear;
mod config;
mod download;
mod download_delegate;
mod kvo;
mod navigation;
mod test_seams;
mod ui;
mod web_view;
mod window_api;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use objc2::rc::{Retained, Weak, autoreleasepool};
use objc2::runtime::ProtocolObject;
use objc2::{ClassType, MainThreadOnly, Message};
use objc2_app_kit::{NSColor, NSOpenPanel, NSResponder};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString, NSURL, NSURLRequest};

use crate::browser::download_flood::DownloadFlood;
use crate::browser::event::{BrowserCommand, BrowserEvent};
use crate::browser::state::Security;
use crate::browser::surface::BrowserSurfaceSpec;
use crate::platform::macos::event_loop::{ContainerView, PendingInput, TerminalView};
use crate::platform::macos::os_state;
use crate::platform::macos::webview_common::{FlagsMonitor, edit, focus_view, place_in_container};
use crate::platform::macos::window::Window;
use crate::state::ids::TerminalId;

pub use config::test_use_data_store;
pub use test_seams::{
    test_data_store, test_probe_menus, test_remove_data_store, test_take_probed_menus,
    test_trim_menu,
};
pub use web_view::MAC_ALLOWED_MENU_TAGS;
pub use web_view::MenuSeen;
pub(crate) use web_view::NoribaBrowserView;

/// What the body shows when the WKWebView cannot be created (spec §5.10).
pub(crate) const UNAVAILABLE_TEXT: &str = "Browser unavailable (could not create the WebView)";

/// Closed pages remembered so a stale declaration does not remake them.
const SUPPRESSED_MAX: usize = 16;

/// What a page's delegates and observer know of it: the terminal view (to
/// reach the window services and the App's queue) and whose page it is.
pub struct PageCtx {
    terminal: Weak<TerminalView>,
    tid: TerminalId,
}

impl PageCtx {
    fn new(terminal: &TerminalView, tid: TerminalId) -> Self {
        Self {
            terminal: Weak::new(terminal),
            tid,
        }
    }

    /// The main window's services (`None` once the terminal view is gone).
    fn window(&self) -> Option<Window> {
        self.terminal
            .load()
            .and_then(|t| t.window_services_handle())
    }

    /// Queue `ev` for the App as an event of this page.
    fn send(&self, ev: BrowserEvent) {
        if let Some(window) = self.window() {
            send_event(&window, self.tid, ev);
        }
    }
}

/// One terminal's page: the web view and what was last applied to it.
pub(crate) struct BrowserPage {
    web: Retained<NoribaBrowserView>,
    /// Kept alive here: WebKit holds its delegates weakly.
    _navigation: Retained<navigation::NavDelegate>,
    _ui: Retained<ui::UiDelegate>,
    downloads: Retained<download::DownloadDelegate>,
    observer: Retained<kvo::PageObserver>,
    /// The App's generation of the page shown in this view (`OpenUrl`
    /// bumps it); every event carries it.
    generation: u64,
    /// The URL last asked for (what a reload falls back to).
    url: String,
    frame: Option<NSRect>,
    hidden: Option<bool>,
    background: Option<(u8, u8, u8)>,
    /// The page's real focus as last applied or reported by the view.
    focus_applied: Option<bool>,
    /// A declaration was made after the page last reported gaining focus
    /// (the App has seen it): only then may `focus: false` take it back.
    focus_settled: bool,
    /// The first load, held while browser data is being cleared.
    held_url: Option<String>,
    /// A load has started and not committed yet: the URL shown is not the
    /// document's, so it gets no lock.
    provisional: bool,
    /// The last `Navigated` sent (unchanged ones are not repeated).
    last_state: Option<BrowserEvent>,
    /// The downloads of the current document and the user's last press.
    flood: DownloadFlood,
}

/// The browser pages of one main window (`Window`'s AppKit backing).
#[derive(Default)]
pub(crate) struct BrowserHost {
    pages: HashMap<TerminalId, BrowserPage>,
    /// The latest declaration.
    declared: Option<BrowserSurfaceSpec>,
    /// An `apply` turn is already queued.
    queued: bool,
    minimized: bool,
    /// Why no page can be made any more (the body shows it); set once.
    unavailable: Option<String>,
    /// `shutdown` ran: nothing is created again.
    shut: bool,
    /// Pages that must not be made again from the declaration still in the
    /// slot (their view was closed); a newer generation or a `Reload` does.
    suppressed: Vec<(TerminalId, u64)>,
    /// "Clear browser data" removals in flight.
    clears_running: u32,
    /// The dialogs pages are waiting on, by request.
    dialogs: HashMap<u64, ui::PendingDialog>,
    downloads: download::Downloads,
    /// The file panels open for pages.
    panels: Vec<(TerminalId, Retained<NSOpenPanel>)>,
    /// The last request id given to a dialog or a download.
    last_request: u64,
    /// Hands flagsChanged to the terminal while a page has focus; lives as
    /// long as any page does.
    flags: Option<FlagsMonitor>,
    /// Test-only seams (`test_seams.rs`).
    seams: test_seams::Seams,
}

impl BrowserHost {
    fn next_request(&mut self) -> u64 {
        self.last_request += 1;
        self.last_request
    }

    fn suppress(&mut self, tid: TerminalId, generation: u64) {
        self.suppressed.push((tid, generation));
        let excess = self.suppressed.len().saturating_sub(SUPPRESSED_MAX);
        self.suppressed.drain(..excess);
    }

    /// A new declaration arrived: any focus a page reported has been seen
    /// by the App. Returns whether this settled a pending report.
    fn settle_focus(&mut self) -> bool {
        let mut settled = false;
        for p in self.pages.values_mut() {
            settled |= !std::mem::replace(&mut p.focus_settled, true);
        }
        settled
    }
}

/// The lock a page gets: only a committed `https` document whose every
/// resource came over TLS. A URL still loading is not the document's.
pub(crate) fn page_security(url: &str, only_secure_content: bool, provisional: bool) -> Security {
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") && only_secure_content && !provisional {
        Security::Https
    } else if lower.starts_with("http://") {
        Security::Http
    } else {
        Security::Other
    }
}

/// Queue `ev` for the App as an event of `tid`'s current page (dropped when
/// the page is gone).
fn send_event(window: &Window, tid: TerminalId, ev: BrowserEvent) {
    let generation = window
        .with_browser_host(|h| h.pages.get(&tid).map(|p| p.generation))
        .flatten();
    if let (Some(generation), Some(terminal)) = (generation, window.terminal_view()) {
        terminal.dispatch(PendingInput::Browser {
            tid,
            generation,
            event: ev,
        });
    }
}

fn web_of(window: &Window, tid: TerminalId) -> Option<Retained<NoribaBrowserView>> {
    window
        .with_browser_host(|h| h.pages.get(&tid).map(|p| p.web.clone()))
        .flatten()
}

/// The page's URL, history and lock changed (KVO, a commit, a failed
/// load): tell the App, once per distinct state.
fn report_state(window: &Window, tid: TerminalId) {
    let Some((web, provisional)) = window
        .with_browser_host(|h| h.pages.get(&tid).map(|p| (p.web.clone(), p.provisional)))
        .flatten()
    else {
        return;
    };
    // SAFETY: main thread; plain getters of a live web view.
    let (url, back, forward, secure) = unsafe {
        (
            web.URL().and_then(|u| u.absoluteString()),
            web.canGoBack(),
            web.canGoForward(),
            web.hasOnlySecureContent(),
        )
    };
    // No URL yet (nothing loaded, or the process just ended): no news.
    let Some(url) = url.map(|u| u.to_string()) else {
        return;
    };
    let security = page_security(&url, secure, provisional);
    let ev = BrowserEvent::Navigated {
        url,
        can_go_back: back,
        can_go_forward: forward,
        security,
    };
    let fresh = window
        .with_browser_host(|h| {
            h.pages.get_mut(&tid).is_some_and(|p| {
                let fresh = p.last_state.as_ref() != Some(&ev);
                if fresh {
                    p.last_state = Some(ev.clone());
                }
                fresh
            })
        })
        .unwrap_or(false);
    if fresh {
        send_event(window, tid, ev);
    }
}

fn report_title(window: &Window, tid: TerminalId) {
    if let Some(web) = web_of(window, tid) {
        // SAFETY: main thread; a plain getter of a live web view.
        let title = unsafe { web.title() }
            .map(|t| t.to_string())
            .unwrap_or_default();
        send_event(window, tid, BrowserEvent::TitleChanged(title));
    }
}

fn report_loading(window: &Window, tid: TerminalId) {
    if let Some(web) = web_of(window, tid) {
        // SAFETY: main thread; a plain getter of a live web view.
        let loading = unsafe { web.isLoading() };
        send_event(window, tid, BrowserEvent::LoadingChanged(loading));
    }
}

/// A load started or ended (`provisional`); `committed`: a new document
/// is shown, which gets a first download of its own.
fn set_provisional(window: &Window, tid: TerminalId, provisional: bool, committed: bool) {
    window.with_browser_host(|h| {
        if let Some(p) = h.pages.get_mut(&tid) {
            p.provisional = provisional;
            if committed {
                p.flood.document_committed();
            }
        }
    });
}

/// Reload `web`, or load `url` when no document ever committed (nothing to
/// reload). Reloading a page whose process ended starts a new one.
fn reload(web: &NoribaBrowserView, url: &str) {
    // SAFETY: main thread; a live web view.
    let reloaded = unsafe { web.reload() };
    if reloaded.is_none() {
        load(web, url);
    }
}

/// Keep `dialog` until the App answers it. `Err`: there is no page to hold
/// it for (the dialog comes back when it was not consumed).
fn hold_dialog(
    window: &Window,
    dialog: ui::PendingDialog,
) -> Result<u64, Option<ui::PendingDialog>> {
    let tid = dialog.tid;
    let mut slot = Some(dialog);
    let request = window
        .with_browser_host(|h| {
            if !h.pages.contains_key(&tid) {
                return None;
            }
            let request = h.next_request();
            h.dialogs.insert(request, slot.take()?);
            Some(request)
        })
        .flatten();
    request.ok_or(slot)
}

/// Answer every dialog held for `tid` (`None`: for every page) with the
/// answer that changes nothing. Each handler is called exactly once.
fn complete_dialogs(window: &Window, tid: Option<TerminalId>) {
    let mine: Vec<ui::PendingDialog> = window
        .with_browser_host(|h| {
            let keys: Vec<u64> = h
                .dialogs
                .iter()
                .filter(|(_, d)| tid.is_none_or(|t| d.tid == t))
                .map(|(k, _)| *k)
                .collect();
            keys.into_iter()
                .filter_map(|k| h.dialogs.remove(&k))
                .collect()
        })
        .unwrap_or_default();
    for dialog in mine {
        dialog.finish_auto();
    }
}

fn hold_panel(window: &Window, tid: TerminalId, panel: &NSOpenPanel) {
    window.with_browser_host(|h| h.panels.push((tid, panel.retain())));
}

fn forget_panel(window: &Window, panel: &NSOpenPanel) {
    // Taken out inside the borrow, released after it.
    let gone: Vec<_> = window
        .with_browser_host(|h| {
            let (gone, kept) = std::mem::take(&mut h.panels)
                .into_iter()
                .partition(|(_, p)| std::ptr::eq(&**p, panel));
            h.panels = kept;
            gone
        })
        .unwrap_or_default();
    drop(gone);
}

/// Cancel the file panels open for `tid` (`None`: for every page): each
/// one's completion answers its page with nothing chosen.
fn close_panels(window: &Window, tid: Option<TerminalId>) {
    let mine: Vec<Retained<NSOpenPanel>> = window
        .with_browser_host(|h| {
            h.panels
                .iter()
                .filter(|(t, _)| tid.is_none_or(|x| *t == x))
                .map(|(_, p)| p.clone())
                .collect()
        })
        .unwrap_or_default();
    for panel in mine {
        // SAFETY: main thread; cancelling a panel (shown or not) has no
        // preconditions.
        unsafe { panel.cancel(None) };
    }
}

/// `webViewWebContentProcessDidTerminate:`: nothing of the dead page may
/// keep waiting, then the App decides (reload once, then give up).
fn process_terminated(window: &Window, tid: TerminalId) {
    complete_dialogs(window, Some(tid));
    download::complete_held(window, Some(tid));
    close_panels(window, Some(tid));
    tracing::warn!("browser WebContent process terminated");
    send_event(window, tid, BrowserEvent::Crashed);
}

/// Whether `responder` is a browser page or a view inside one.
pub(crate) fn responder_in_browser(container: &ContainerView, responder: &NSResponder) -> bool {
    // A page is a direct subview of the container (`create_page`).
    container.subviews().iter().any(|v| {
        v.downcast_ref::<NoribaBrowserView>()
            .is_some_and(|b| b.holds(responder))
    })
}

fn page_has_focus(container: &ContainerView, web: &NoribaBrowserView) -> bool {
    container
        .window()
        .and_then(|w| w.firstResponder())
        .is_some_and(|r| web.holds(&r))
}

/// The body rect in the (flipped) container's points: DIP on macOS.
fn body_frame(spec: &BrowserSurfaceSpec) -> NSRect {
    let r = spec.body_rect_dip;
    NSRect::new(
        NSPoint::new(f64::from(r.x), f64::from(r.y)),
        NSSize::new(f64::from(r.width), f64::from(r.height)),
    )
}

/// Start loading `url` in `web`.
fn load(web: &NoribaBrowserView, url: &str) {
    let Some(ns_url) = NSURL::URLWithString(&NSString::from_str(url)) else {
        tracing::warn!("browser: the page URL is not valid for NSURL");
        return;
    };
    // SAFETY: main thread; a live web view and a valid request.
    unsafe { web.loadRequest(&NSURLRequest::requestWithURL(&ns_url)) };
}

/// Build the page of `spec.terminal`: a `NoribaBrowserView` on the shared
/// data store, hidden at a zero frame right above the terminal, with its
/// delegates and observer attached. Nothing is loaded yet.
fn create_page(
    container: &ContainerView,
    terminal: &TerminalView,
    spec: &BrowserSurfaceSpec,
) -> Result<BrowserPage, String> {
    let mtm: MainThreadMarker = container.mtm();
    let tid = spec.terminal;
    let config = config::configuration(mtm)?;
    let web = NoribaBrowserView::new(mtm, NSRect::ZERO, &config, terminal, tid)
        .ok_or("WKWebView initWithFrame:configuration: returned nil")?;
    let nav = navigation::NavDelegate::new(mtm, PageCtx::new(terminal, tid));
    let ui = ui::UiDelegate::new(mtm, PageCtx::new(terminal, tid));
    let downloads = download::DownloadDelegate::new(mtm, PageCtx::new(terminal, tid));
    let observer = kvo::PageObserver::new(mtm, terminal, tid);
    // SAFETY: main thread; the delegates are live and kept alive by the
    // page for as long as the web view exists; plain BOOL properties.
    unsafe {
        web.setNavigationDelegate(Some(ProtocolObject::from_ref(&*nav)));
        web.setUIDelegate(Some(ProtocolObject::from_ref(&*ui)));
        // A Force click on a link would open WebKit's link preview, which
        // loads the URL in a web view of its own, outside every guard here.
        web.setAllowsLinkPreview(false);
        // Web Inspector only in a debug build (which has its own store).
        web.setInspectable(cfg!(debug_assertions));
    }
    // A file dragged onto the page is not delivered to it (spec §4): the
    // view accepts no drag at all.
    web.unregisterDraggedTypes();
    if let Err(e) = place_in_container(container, terminal, web.as_view()) {
        // SAFETY: main thread; detaching delegates has no preconditions.
        unsafe {
            web.setNavigationDelegate(None);
            web.setUIDelegate(None);
        }
        web.removeFromSuperview();
        return Err(e);
    }
    observer.observe(web.as_web());
    Ok(BrowserPage {
        web,
        _navigation: nav,
        _ui: ui,
        downloads,
        observer,
        generation: spec.generation,
        url: spec.url.as_str().to_owned(),
        frame: None,
        hidden: Some(true),
        background: None,
        focus_applied: None,
        focus_settled: true,
        held_url: None,
        provisional: false,
        last_state: None,
        flood: DownloadFlood::default(),
    })
}

/// Detach everything that refers to the page's web view and let it go, so
/// WebKit can end its WebContent process: the observer, both delegates,
/// then the view itself, inside a pool so nothing autoreleased keeps it.
fn release_page(page: BrowserPage) {
    autoreleasepool(|_| {
        page.observer.unobserve(page.web.as_web());
        // SAFETY: main thread; stopping and detaching have no preconditions.
        unsafe {
            page.web.stopLoading();
            page.web.setNavigationDelegate(None);
            page.web.setUIDelegate(None);
        }
        page.web.removeFromSuperview();
        drop(page);
    });
}

/// Make the declared page when it does not exist yet, tell the App, and
/// start its first load (held while browser data is being cleared).
fn ensure_page(
    window: &Window,
    container: &ContainerView,
    terminal: &TerminalView,
    spec: &BrowserSurfaceSpec,
) {
    let tid = spec.terminal;
    let Some(fail) = window
        .with_browser_host(|h| {
            let needed = !h.shut
                && h.unavailable.is_none()
                && !h.pages.contains_key(&tid)
                && !h.suppressed.contains(&(tid, spec.generation));
            needed.then(|| std::mem::take(&mut h.seams.fail_next))
        })
        .flatten()
    else {
        return;
    };
    let created = if fail {
        Err("injected: create failed".to_string())
    } else {
        create_page(container, terminal, spec)
    };
    let generation = spec.generation;
    let report = |event| {
        terminal.dispatch(PendingInput::Browser {
            tid,
            generation,
            event,
        });
    };
    match created {
        Ok(mut page) => {
            let web = page.web.clone();
            let needs_flags = window
                .with_browser_host(|h| h.flags.is_none())
                .unwrap_or(false);
            let flags = needs_flags
                .then(|| {
                    FlagsMonitor::install(
                        terminal,
                        container,
                        ContainerView::browser_page_has_focus,
                    )
                })
                .flatten();
            // A monitor that turns out not to be needed comes back out of
            // the borrow and is removed after it (`removeMonitor:`).
            let (held, unused_flags) = window
                .with_browser_host(|h| {
                    let held = h.clears_running > 0;
                    if held {
                        page.held_url = Some(page.url.clone());
                    }
                    h.pages.insert(tid, page);
                    let unused = if h.flags.is_none() {
                        h.flags = flags;
                        None
                    } else {
                        flags
                    };
                    h.seams.store_used = true;
                    (held, unused)
                })
                .unwrap_or((false, None));
            drop(unused_flags);
            report(BrowserEvent::Created);
            if !held {
                load(&web, spec.url.as_str());
            }
        }
        Err(e) => {
            tracing::warn!(error = %e, "browser WKWebView unavailable");
            window.with_browser_host(|h| h.unavailable = Some(e));
            report(BrowserEvent::Unavailable(UNAVAILABLE_TEXT.into()));
        }
    }
}

/// Close `tid`'s page for good: whatever it holds is answered, a focused
/// page gives the keyboard back to the terminal, then the view is released.
fn close_page(
    window: &Window,
    container: &ContainerView,
    terminal: &TerminalView,
    tid: TerminalId,
) {
    complete_dialogs(window, Some(tid));
    download::cancel_all(window, Some(tid));
    close_panels(window, Some(tid));
    let taken = window.with_browser_host(|h| {
        let page = h.pages.remove(&tid);
        // The declaration still in the slot must not remake it.
        let generation = page.as_ref().map(|p| p.generation).or_else(|| {
            h.declared
                .as_ref()
                .filter(|s| s.terminal == tid)
                .map(|s| s.generation)
        });
        if let Some(generation) = generation {
            h.suppress(tid, generation);
        }
        let flags = if h.pages.is_empty() {
            h.flags.take()
        } else {
            None
        };
        (page, flags)
    });
    let Some((page, flags)) = taken else {
        return;
    };
    if let Some(page) = page {
        if page_has_focus(container, &page.web) {
            focus_view(container, terminal.as_super());
        }
        release_page(page);
    }
    drop(flags);
}

/// Apply the commands the App queued, oldest first.
fn run_commands(window: &Window, container: &ContainerView, terminal: &TerminalView) {
    for (tid, cmd) in window.browser.take_commands() {
        match cmd {
            BrowserCommand::Back => {
                if let Some(web) = web_of(window, tid) {
                    // SAFETY: main thread; a live web view.
                    drop(unsafe { web.goBack() });
                }
            }
            BrowserCommand::Forward => {
                if let Some(web) = web_of(window, tid) {
                    // SAFETY: main thread; a live web view.
                    drop(unsafe { web.goForward() });
                }
            }
            BrowserCommand::Stop => {
                if let Some(web) = web_of(window, tid) {
                    // SAFETY: main thread; a live web view.
                    unsafe { web.stopLoading() };
                }
            }
            BrowserCommand::Reload => {
                let page = window
                    .with_browser_host(|h| {
                        h.suppressed.retain(|(t, _)| *t != tid);
                        // A first load still held for a data clear stays
                        // held: reloading must not start it early.
                        h.pages
                            .get(&tid)
                            .filter(|p| p.held_url.is_none())
                            .map(|p| (p.web.clone(), p.url.clone()))
                    })
                    .flatten();
                if let Some((web, url)) = page {
                    reload(&web, &url);
                }
            }
            BrowserCommand::Close => close_page(window, container, terminal, tid),
            BrowserCommand::AnswerDialog { request, answer } => {
                let dialog = window
                    .with_browser_host(|h| h.dialogs.remove(&request))
                    .flatten();
                match dialog {
                    Some(dialog) => dialog.finish(&answer),
                    None => tracing::debug!("browser: an answer for a dialog that is gone"),
                }
            }
            BrowserCommand::ResolveDownload { request, keep } => {
                if !download::resolve(window, request, keep) {
                    tracing::debug!("browser: an answer for a download that is gone");
                }
            }
        }
    }
}

/// Place, show / hide and focus `tid`'s page for the declaration.
fn apply_page(
    window: &Window,
    container: &ContainerView,
    terminal: &TerminalView,
    tid: TerminalId,
    declared: Option<&BrowserSurfaceSpec>,
    want: bool,
) {
    let Some((web, generation, frame, hidden, background, focus_applied, focus_settled)) = window
        .with_browser_host(|h| {
            h.pages.get(&tid).map(|p| {
                (
                    p.web.clone(),
                    p.generation,
                    p.frame,
                    p.hidden,
                    p.background,
                    p.focus_applied,
                    p.focus_settled,
                )
            })
        })
        .flatten()
    else {
        return;
    };
    let spec = declared.filter(|s| s.terminal == tid);
    // A body text (crashed, unavailable) is drawn by the App under the
    // page: the page must not cover it or take its clicks.
    let show = want && spec.is_some_and(|s| s.status_text.is_none());
    if let Some(spec) = spec.filter(|s| s.generation > generation) {
        // A new `OpenUrl` in the same view: what the old page still waits
        // on is answered, then the new URL loads (or replaces a held one).
        let held = window
            .with_browser_host(|h| {
                h.pages.get_mut(&tid).is_some_and(|p| {
                    p.generation = spec.generation;
                    p.url = spec.url.as_str().to_owned();
                    p.last_state = None;
                    match p.held_url.as_mut() {
                        Some(held) => {
                            held.clone_from(&p.url);
                            true
                        }
                        None => false,
                    }
                })
            })
            .unwrap_or(false);
        complete_dialogs(window, Some(tid));
        download::complete_held(window, Some(tid));
        close_panels(window, Some(tid));
        if !held {
            load(&web, spec.url.as_str());
        }
    }
    let set_focus_applied = |focus: bool| {
        window.with_browser_host(|h| {
            if let Some(p) = h.pages.get_mut(&tid) {
                p.focus_applied = Some(focus);
            }
        });
    };
    // The declared focus becomes the real first responder, once per change.
    // A press in the page focuses it before the App re-renders: until a
    // declaration made after that report (`focus_settled`), `focus: false`
    // is the old one and must not take it back. A page that is not shown
    // never keeps the keyboard: it goes to the terminal before the page is
    // hidden.
    let want_focus = show && spec.is_some_and(|s| s.focus);
    if !want_focus && (!show || (focus_applied != Some(false) && focus_settled)) {
        if page_has_focus(container, &web) {
            focus_view(container, terminal.as_super());
        }
        set_focus_applied(false);
    }
    if let Some(spec) = spec {
        let f = body_frame(spec);
        if frame != Some(f) {
            web.setFrame(f);
        }
        if background != Some(spec.background) {
            let (r, g, b) = spec.background;
            let c = |v: u8| f64::from(v) / 255.0;
            let color = NSColor::colorWithSRGBRed_green_blue_alpha(c(r), c(g), c(b), 1.0);
            // SAFETY: main thread; a valid colour (macOS 12+).
            unsafe { web.setUnderPageBackgroundColor(Some(&color)) };
        }
        window.with_browser_host(|h| {
            if let Some(p) = h.pages.get_mut(&tid) {
                p.frame = Some(f);
                p.background = Some(spec.background);
            }
        });
    }
    if hidden != Some(!show) {
        web.setHidden(!show);
        window.with_browser_host(|h| {
            if let Some(p) = h.pages.get_mut(&tid) {
                p.hidden = Some(!show);
            }
        });
    }
    if want_focus && focus_applied != Some(true) && web.focus_for_host() {
        set_focus_applied(true);
    }
}

/// One main-queue turn: the queued commands, a pending data clear, then the
/// declaration (create the declared page, show it, hide the others). Never
/// called with the App borrowed.
fn apply(window: &Window, container: &ContainerView, terminal: &TerminalView) {
    window.with_browser_host(|h| h.queued = false);
    run_commands(window, container, terminal);
    clear::run(window, container.mtm());
    let declared = window.browser.last();
    let minimized = window
        .with_browser_host(|h| {
            h.declared.clone_from(&declared);
            h.minimized
        })
        .unwrap_or(false);
    let want = !minimized && declared.as_ref().is_some_and(|s| s.visible);
    if let Some(spec) = declared.as_ref().filter(|_| want) {
        ensure_page(window, container, terminal, spec);
    }
    let tids: Vec<TerminalId> = window
        .with_browser_host(|h| h.pages.keys().copied().collect())
        .unwrap_or_default();
    for tid in tids {
        apply_page(window, container, terminal, tid, declared.as_ref(), want);
    }
}

/// Release every page (`applicationWillTerminate:` and the test harness's
/// teardown): each held dialog and download is answered exactly once, every
/// running download cancelled, then the views are released. Nothing is
/// created again afterwards, so a turn still queued finds nothing to do.
/// The host borrow ends before any AppKit / WebKit call.
///
/// For exit / teardown only: it does not hand a focused page's focus back
/// to the terminal.
pub(crate) fn shutdown(window: &Window) {
    window.with_browser_host(|h| {
        h.shut = true;
        h.declared = None;
    });
    complete_dialogs(window, None);
    download::cancel_all(window, None);
    close_panels(window, None);
    let taken = window.with_browser_host(|h| {
        let pages: Vec<BrowserPage> = h.pages.drain().map(|(_, p)| p).collect();
        (pages, h.flags.take())
    });
    if let Some((pages, flags)) = taken {
        for page in pages {
            release_page(page);
        }
        drop(flags);
    }
}

/// Whether a browser page of `view`'s window takes `cmd` as one of its edit
/// actions (Copy / Paste): the menu item stays enabled and goes to the
/// page, not to noriba's own command. Never while a modal is in front
/// (see [`edit_target`]).
pub(crate) fn owns_edit(view: &TerminalView, cmd: crate::app::MenuCommand) -> bool {
    edit::edit_selector(cmd).is_some() && edit_target(view).is_some()
}

/// Send `cmd`'s edit action to the focused browser page. `true`: the page
/// took it (the App's own command must not run as well).
pub(crate) fn take_edit(view: &TerminalView, cmd: crate::app::MenuCommand) -> bool {
    match (edit::edit_selector(cmd), edit_target(view)) {
        (Some(sel), Some(first)) => {
            edit::send_edit_action(&first, sel);
            true
        }
        _ => false,
    }
}

/// Where an edit action for a web page goes: the first responder of
/// `view`'s window when it is (inside) a browser page. `None` while a modal
/// is in front of the page (a sheet attached to the window, or a native
/// modal surface declared and about to be): the page stays the main
/// window's first responder behind it, but the keyboard and the Edit menu
/// then belong to the modal (`invariants.md` §8, the modal focus trap).
pub(crate) fn edit_target(view: &TerminalView) -> Option<Retained<NSResponder>> {
    let window = view.window()?;
    let modal_in_front = os_state::has_attached_sheet(&window)
        || view
            .window_services_handle()
            .is_some_and(|w| w.modal_surface_is_native());
    if modal_in_front {
        return None;
    }
    // SAFETY: the terminal's superview is the window's content view, kept
    // alive by the window; it is retained here before any other call.
    let container = unsafe { view.superview() }?
        .downcast::<ContainerView>()
        .ok()?;
    let first = window.firstResponder()?;
    responder_in_browser(&container, &first).then_some(first)
}

/// The shared evaluation results of the test seams.
type Evals = Rc<RefCell<HashMap<u64, String>>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_committed_fully_secure_https_document_gets_the_lock() {
        assert_eq!(
            page_security("https://example.com/", true, false),
            Security::Https
        );
        assert_eq!(
            page_security("HTTPS://EXAMPLE.COM/", true, false),
            Security::Https
        );
        // Still loading: the URL is not the document's yet.
        assert_eq!(
            page_security("https://example.com/", true, true),
            Security::Other
        );
        // Mixed content, or a load that never got a secure document.
        assert_eq!(
            page_security("https://example.com/", false, false),
            Security::Other
        );
        assert_eq!(
            page_security("http://example.com/", false, false),
            Security::Http
        );
        assert_eq!(page_security("about:blank", true, false), Security::Other);
    }
}
