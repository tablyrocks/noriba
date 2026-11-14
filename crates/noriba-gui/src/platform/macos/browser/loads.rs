//! What a browser page tells the App about itself (its URL, history, lock,
//! title and loading state) and the loads noriba itself starts in it.
//!
//! While a load is on its way the web view already names where it is
//! going, so the URL reported is the last committed one, without a lock,
//! until the new document commits or the load fails. A load noriba starts
//! is marked provisional before it begins (WebKit's own callback comes
//! later) and counts as asked for by the download flood gate.

use objc2_foundation::{NSString, NSURL, NSURLRequest};

use super::{NoribaBrowserView, send_event, web_of};
use crate::browser::event::BrowserEvent;
use crate::browser::security::page_security;
use crate::platform::macos::window::Window;
use crate::state::ids::TerminalId;

/// Start loading `url` in `web`.
pub(super) fn load(web: &NoribaBrowserView, url: &str) {
    let Some(ns_url) = NSURL::URLWithString(&NSString::from_str(url)) else {
        tracing::warn!("browser: the page URL is not valid for NSURL");
        return;
    };
    // SAFETY: main thread; a live web view and a valid request.
    unsafe { web.loadRequest(&NSURLRequest::requestWithURL(&ns_url)) };
}

/// The page's URL, history and lock changed (KVO, a commit, a failed
/// load): tell the App, once per distinct state.
pub(super) fn report_state(window: &Window, tid: TerminalId) {
    let Some((web, provisional, committed)) = window
        .with_browser_host(|h| {
            h.pages
                .get(&tid)
                .map(|p| (p.web.clone(), p.provisional, p.committed_url.clone()))
        })
        .flatten()
    else {
        return;
    };
    // SAFETY: main thread; plain getters of a live web view.
    let (url, back, forward, secure, loading) = unsafe {
        (
            web.URL().and_then(|u| u.absoluteString()),
            web.canGoBack(),
            web.canGoForward(),
            web.hasOnlySecureContent(),
            web.isLoading(),
        )
    };
    let url = url.map(|u| u.to_string());
    // While a load is on its way the web view already names where it is
    // going: the page shown is still the last committed one, and that is
    // the URL to tell (never an address nothing was loaded from yet). A
    // load the page starts changes the web view's URL before WebKit says
    // that it started, so a URL that differs from the document's while
    // the view is loading is a load on its way as well. (A same-document
    // change made while the document still loads is told when it is done:
    // the `loading` observation reports the state too.)
    let provisional = provisional || (loading && committed.is_some() && url != committed);
    let url = if provisional { committed } else { url };
    // No URL yet (nothing loaded, or the process just ended): no news.
    let Some(url) = url else {
        return;
    };
    // The lock is the rule both hosts share (`browser::security`): WebKit
    // says whether every resource came over TLS, and a URL still loading
    // is not the document's.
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
                if !provisional && let BrowserEvent::Navigated { url, .. } = &ev {
                    // The document's own URL (a same-document change
                    // included): what a later load is reported as until
                    // it commits.
                    p.committed_url = Some(url.clone());
                }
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

pub(super) fn report_title(window: &Window, tid: TerminalId) {
    if let Some(web) = web_of(window, tid) {
        // SAFETY: main thread; a plain getter of a live web view.
        let title = unsafe { web.title() }
            .map(|t| t.to_string())
            .unwrap_or_default();
        send_event(window, tid, BrowserEvent::TitleChanged(title));
    }
}

pub(super) fn report_loading(window: &Window, tid: TerminalId) {
    if let Some(web) = web_of(window, tid) {
        // SAFETY: main thread; a plain getter of a live web view.
        let loading = unsafe { web.isLoading() };
        send_event(window, tid, BrowserEvent::LoadingChanged(loading));
        // What `report_state` held back while the view was loading.
        report_state(window, tid);
    }
}

/// A load started or ended (`provisional`); `committed`: a new document
/// is shown, at the URL the web view names now. The flood gate decides
/// whether the page starts over with it.
pub(super) fn set_provisional(
    window: &Window,
    tid: TerminalId,
    provisional: bool,
    committed: bool,
) {
    let url = committed
        .then(|| web_of(window, tid))
        .flatten()
        // SAFETY: main thread; a plain getter of a live web view.
        .and_then(|web| unsafe { web.URL() })
        .and_then(|u| u.absoluteString())
        .map(|u| u.to_string());
    let now = std::time::Instant::now();
    window.with_browser_host(|h| {
        let shown = !h.minimized;
        if let Some(p) = h.pages.get_mut(&tid) {
            p.provisional = provisional;
            if committed {
                p.committed_url.clone_from(&url);
                p.document_url = url;
                p.flood
                    .document_committed(shown && p.hidden == Some(false), now);
            }
        }
    });
}

/// noriba itself starts a load in `tid`'s page (an opened URL, a reload,
/// a step in the history): it is asked for (the flood gate), and `loads`
/// says the web view's URL is not the document's from now on.
pub(super) fn host_navigates(window: &Window, tid: TerminalId, loads: bool) {
    window.with_browser_host(|h| {
        if let Some(p) = h.pages.get_mut(&tid) {
            p.flood.host_navigated();
            if loads {
                p.provisional = true;
            }
        }
    });
}

/// Load `url` in `tid`'s page for noriba (see [`host_navigates`]).
pub(super) fn host_load(window: &Window, tid: TerminalId, web: &NoribaBrowserView, url: &str) {
    host_navigates(window, tid, true);
    load(web, url);
}

/// Reload `tid`'s page `web` for noriba, or load `url` when no document
/// ever committed (nothing to reload). Reloading a page whose process
/// ended starts a new one.
pub(super) fn host_reload(window: &Window, tid: TerminalId, web: &NoribaBrowserView, url: &str) {
    host_navigates(window, tid, false);
    // SAFETY: main thread; a live web view.
    let reloaded = unsafe { web.reload() };
    if reloaded.is_none() {
        host_load(window, tid, web, url);
    }
}
