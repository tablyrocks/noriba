//! What a browser page tells the App about itself (its URL, history, lock,
//! title and loading state) and the loads noriba itself starts in it.
//!
//! While a load is on its way the web view already names where it is
//! going, so the URL reported is the last committed one, without a lock,
//! until the new document commits or the load fails; nothing is reported
//! before a first document committed. A load noriba starts is tracked by
//! its `WKNavigation` (`HostLoad`): the page counts as "on its way" until
//! that very navigation commits, fails or becomes a download, whatever the
//! page does meanwhile, and only its own document or download gets the
//! credit of the download flood gate. A load that only moves inside the
//! document shown (a fragment) starts nothing and is never tracked.

use objc2::rc::Retained;
use objc2_foundation::{NSString, NSURL, NSURLRequest};
use objc2_web_kit::WKNavigation;

use noriba_viewer::web::WebUrl;

use super::{NoribaBrowserView, send_event, web_of};
use crate::browser::event::BrowserEvent;
use crate::browser::security::page_security;
use crate::browser::state::Security;
use crate::platform::macos::window::Window;
use crate::state::ids::TerminalId;

/// A load noriba started in a page that has not ended yet.
pub(super) struct HostLoad {
    /// WebKit's navigation for it (`None` only while the call that starts
    /// it is running).
    navigation: Option<Retained<WKNavigation>>,
    /// The URL it loads (`None`: a reload or a step in the history).
    pub(super) url: Option<String>,
    /// The web view's URL is the target's, not the document's: an opened
    /// URL. A reload or a history step may stay inside the document (no
    /// commit ever comes), so it is not held to be on its way.
    on_its_way: bool,
}

impl HostLoad {
    fn is(&self, navigation: Option<&WKNavigation>) -> bool {
        match (&self.navigation, navigation) {
            (Some(mine), Some(theirs)) => std::ptr::eq(&**mine, theirs),
            _ => false,
        }
    }
}

/// The URL noriba opened whose response is being turned into a download
/// (WebKit ends the navigation before it hands the download over).
pub(super) struct HostDownload {
    /// The URL that was opened.
    opened: String,
    /// The URL the response came from: the same, or where redirects led.
    /// WebKit builds the download from this one.
    response: Option<String>,
}

/// How noriba moves a page through its history.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Back,
    Forward,
    Reload,
}

/// Start loading `url` in `web`; `None`: nothing was started (the URL is
/// not one `NSURL` takes, or WebKit made no navigation of it).
fn load(web: &NoribaBrowserView, url: &str) -> Option<Retained<WKNavigation>> {
    let Some(ns_url) = NSURL::URLWithString(&NSString::from_str(url)) else {
        tracing::warn!("browser: the page URL is not valid for NSURL");
        return None;
    };
    // SAFETY: main thread; a live web view and a valid request.
    unsafe { web.loadRequest(&NSURLRequest::requestWithURL(&ns_url)) }
}

/// `url` without its fragment.
fn without_fragment(url: &str) -> &str {
    url.split_once('#').map_or(url, |(base, _)| base)
}

/// Whether loading `target` only moves inside the document shown at
/// `shown`: the same URL but for a fragment `target` has. WebKit scrolls
/// for that and starts no navigation (no start, commit or failure is ever
/// reported), so it must not be waited for.
pub(crate) fn stays_in_document(target: &str, shown: Option<&str>) -> bool {
    target.contains('#') && shown.is_some_and(|s| without_fragment(s) == without_fragment(target))
}

/// What a page reports as its address and lock, and whether a load is on
/// its way (then it gets no lock). `web_url`: what the web view names
/// now; `committed`: the URL of the document shown; `on_its_way`: a load
/// was started and has not committed; `loading`: the web view is loading;
/// `secure`: every resource of the page came over TLS. `None`: nothing to
/// tell (no document ever committed, so the only URL there is names a
/// place nothing was loaded from).
pub(crate) fn address_to_report(
    web_url: Option<&str>,
    committed: Option<&str>,
    on_its_way: bool,
    loading: bool,
    secure: bool,
) -> Option<(String, Security, bool)> {
    let committed = committed?;
    // A load the page starts changes the web view's URL before WebKit says
    // that it started, so a URL that differs from the document's while the
    // view is loading is a load on its way as well. (A same-document change
    // made while the document still loads is told when it is done: the
    // `loading` observation reports the state too.)
    let on_its_way = on_its_way || (loading && web_url != Some(committed));
    let url = match web_url {
        Some(url) if !on_its_way => url,
        _ => committed,
    };
    // The lock is the rule both hosts share (`browser::security`): while
    // a load is on its way the page gets none.
    let security = page_security(url, secure, on_its_way);
    Some((url.to_owned(), security, on_its_way))
}

/// The page's URL, history and lock changed (KVO, a commit, a failed
/// load): tell the App, once per distinct state.
pub(super) fn report_state(window: &Window, tid: TerminalId) {
    let Some((web, on_its_way, committed)) = window
        .with_browser_host(|h| {
            h.pages.get(&tid).map(|p| {
                (
                    p.web.clone(),
                    p.provisional || p.host_load.as_ref().is_some_and(|l| l.on_its_way),
                    p.committed_url.clone(),
                )
            })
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
    let Some((url, security, on_its_way)) = address_to_report(
        url.as_deref(),
        committed.as_deref(),
        on_its_way,
        loading,
        secure,
    ) else {
        return;
    };
    let ev = BrowserEvent::Navigated {
        url,
        can_go_back: back,
        can_go_forward: forward,
        security,
    };
    let fresh = window
        .with_browser_host(|h| {
            h.pages.get_mut(&tid).is_some_and(|p| {
                // The first report of a generation tells the App that the
                // URL it opened is the page now. While that load is still
                // on its way there is nothing to tell yet: naming the old
                // document would end the App's wait for the new one.
                if on_its_way && p.last_state.is_none() {
                    return false;
                }
                if !on_its_way && let BrowserEvent::Navigated { url, .. } = &ev {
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
        if !loading {
            // Nothing is loading any more: a load of noriba's that neither
            // committed nor failed (it stayed inside the document, or its
            // process ended) is over, so the page is not held "on its
            // way" for good.
            host_load_ended(window, tid, None);
        }
        send_event(window, tid, BrowserEvent::LoadingChanged(loading));
        // What `report_state` held back while the view was loading.
        report_state(window, tid);
    }
}

/// `didStartProvisionalNavigation`: a load is on its way.
pub(super) fn navigation_started(window: &Window, tid: TerminalId) {
    window.with_browser_host(|h| {
        if let Some(p) = h.pages.get_mut(&tid) {
            p.provisional = true;
        }
    });
}

/// The URL of the document `web` shows: its current history item's. (The
/// web view's own `URL` names a load noriba has just asked for instead,
/// even while another document commits.)
fn document_url(web: &NoribaBrowserView) -> Option<String> {
    // SAFETY: main thread; plain getters of a live web view.
    unsafe {
        web.backForwardList()
            .currentItem()
            .map(|item| item.URL())
            .or_else(|| web.URL())
    }
    .and_then(|u| u.absoluteString())
    .map(|u| u.to_string())
}

/// `didCommitNavigation`: a new document is shown. When it is the one of
/// the load noriba started that load is over, and the flood gate lets the
/// page start over; otherwise the page (or the user's press in it) brought
/// it, and a load of noriba's still on its way stays so.
pub(super) fn navigation_committed(
    window: &Window,
    tid: TerminalId,
    navigation: Option<&WKNavigation>,
) {
    let url = web_of(window, tid).and_then(|web| document_url(&web));
    let now = std::time::Instant::now();
    window.with_browser_host(|h| {
        let shown = !h.minimized;
        if let Some(p) = h.pages.get_mut(&tid) {
            let by_host = p.host_load.as_ref().is_some_and(|l| l.is(navigation));
            if by_host {
                p.host_load = None;
            }
            // A download that was set aside and never handed over is not
            // owed any more once another document is shown.
            if p.host_download.take().is_some() {
                p.flood.host_load_ended();
            }
            p.provisional = false;
            p.committed_url.clone_from(&url);
            p.document_url = url;
            p.flood
                .document_committed(shown && p.hidden == Some(false), now, by_host);
        }
    });
}

/// `didFailProvisionalNavigation`: the load `navigation` is over without a
/// document.
pub(super) fn navigation_failed(
    window: &Window,
    tid: TerminalId,
    navigation: Option<&WKNavigation>,
) {
    window.with_browser_host(|h| {
        if let Some(p) = h.pages.get_mut(&tid) {
            p.provisional = false;
        }
    });
    host_load_ended(window, tid, navigation);
}

/// The load noriba started in `tid`'s page is over without a document of
/// its own: `navigation` failed (`None`: whichever it was; nothing is
/// loading any more). What the flood gate owed it is gone, also when no
/// load is recorded any more, unless its download was set aside and is
/// about to be handed over (WebKit ends the navigation, and the loading,
/// just before).
pub(super) fn host_load_ended(window: &Window, tid: TerminalId, navigation: Option<&WKNavigation>) {
    window.with_browser_host(|h| {
        if let Some(p) = h.pages.get_mut(&tid) {
            let ended = match &p.host_load {
                Some(load) => navigation.is_none() || load.is(navigation),
                None => p.host_download.is_none(),
            };
            if ended {
                p.host_load = None;
                p.flood.host_load_ended();
            }
        }
    });
}

/// Whatever noriba had started in `tid`'s page is given up: the user
/// stopped it, or the page's process ended (a dead process reports no
/// failure). Nothing stays owed, a download set aside included.
pub(super) fn host_load_dropped(window: &Window, tid: TerminalId) {
    window.with_browser_host(|h| {
        if let Some(p) = h.pages.get_mut(&tid) {
            p.host_load = None;
            p.host_download = None;
            p.flood.host_load_ended();
        }
    });
}

/// The response of the outermost page, which came from `response_url`, is
/// being turned into a download. When that page load is the one noriba
/// started for a URL, the load ends here and the download about to be
/// handed over is its own: WebKit reports the navigation as failed before
/// it hands the download over, so what the load is owed is set aside now.
pub(super) fn host_load_becomes_download(
    window: &Window,
    tid: TerminalId,
    response_url: Option<String>,
) {
    window.with_browser_host(|h| {
        if let Some(p) = h.pages.get_mut(&tid)
            && let Some(load) = p.host_load.take_if(|l| l.url.is_some())
            && let Some(opened) = load.url
        {
            p.host_download = Some(HostDownload {
                opened,
                response: response_url,
            });
        }
    });
}

/// Whether two URLs are the same, as the URLs they are and not as text.
fn same_url(a: &str, b: &str) -> bool {
    let parse = |u: &str| WebUrl::parse_reporting(u).ok();
    match (parse(a), parse(b)) {
        (Some(a), Some(b)) => a.as_str() == b.as_str(),
        _ => false,
    }
}

impl HostDownload {
    /// Whether a download made from a request to `request_url` is the one
    /// set aside: for the URL noriba opened, or for the one its redirects
    /// led to (the response's), which is what WebKit makes it from.
    pub(crate) fn is(&self, request_url: Option<&str>) -> bool {
        request_url.is_some_and(|request| {
            same_url(request, &self.opened)
                || self
                    .response
                    .as_deref()
                    .is_some_and(|response| same_url(request, response))
        })
    }

    #[cfg(test)]
    fn new(opened: &str, response: Option<&str>) -> Self {
        Self {
            opened: opened.to_owned(),
            response: response.map(str::to_owned),
        }
    }
}

/// Record that noriba's load of `navigation` runs in `tid`'s page;
/// `asked`: the user asked for it, so the flood gate owes it a credit.
fn track(
    window: &Window,
    tid: TerminalId,
    navigation: Option<Retained<WKNavigation>>,
    url: Option<&str>,
    asked: bool,
) {
    window.with_browser_host(|h| {
        if let Some(p) = h.pages.get_mut(&tid) {
            // Whatever an earlier load was still owed is not this one's.
            p.host_download = None;
            match navigation {
                Some(navigation) => {
                    p.host_load = Some(HostLoad {
                        navigation: Some(navigation),
                        url: url.map(str::to_owned),
                        on_its_way: url.is_some(),
                    });
                    if asked {
                        p.flood.host_navigated();
                    } else {
                        // What an earlier load was owed is not this one's:
                        // a reload noriba makes by itself gets nothing.
                        p.flood.host_load_ended();
                    }
                }
                // Nothing was started: nothing to wait for.
                None => {
                    p.host_load = None;
                    p.flood.host_load_ended();
                }
            }
        }
    });
}

/// Load `url` in `tid`'s page for noriba; `asked`: the user asked for it
/// (an opened URL), as opposed to noriba repairing something.
pub(super) fn host_load(
    window: &Window,
    tid: TerminalId,
    web: &NoribaBrowserView,
    url: &str,
    asked: bool,
) {
    let shown = window
        .with_browser_host(|h| h.pages.get(&tid).and_then(|p| p.committed_url.clone()))
        .flatten();
    if stays_in_document(url, shown.as_deref()) {
        // Only a move inside the document shown: WebKit reports no
        // navigation for it, so there is nothing to wait for or to credit.
        drop(load(web, url));
        return;
    }
    // On its way from before the call: WebKit changes the web view's URL
    // (and reports it) inside `loadRequest:`.
    window.with_browser_host(|h| {
        if let Some(p) = h.pages.get_mut(&tid) {
            p.host_load = Some(HostLoad {
                navigation: None,
                url: Some(url.to_owned()),
                on_its_way: true,
            });
        }
    });
    let navigation = load(web, url);
    track(window, tid, navigation, Some(url), asked);
}

/// Move `tid`'s page `web` through its history for noriba. A reload with
/// nothing to reload (no document ever committed) loads `url` instead.
/// Reloading a page whose process ended starts a new one. `asked`: the
/// user asked for it (the header's buttons, the crashed page's Reload), as
/// opposed to noriba reloading by itself after a crash.
pub(super) fn host_step(
    window: &Window,
    tid: TerminalId,
    web: &NoribaBrowserView,
    step: Step,
    url: &str,
    asked: bool,
) {
    // SAFETY: main thread; a live web view.
    let navigation = unsafe {
        match step {
            Step::Back => web.goBack(),
            Step::Forward => web.goForward(),
            Step::Reload => web.reload(),
        }
    };
    match (navigation, step) {
        (None, Step::Reload) => host_load(window, tid, web, url, asked),
        (navigation, _) => track(window, tid, navigation, None, asked),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_fragment_of_the_document_shown_stays_in_it() {
        let shown = Some("https://site.example/docs?v=1");
        assert!(stays_in_document(
            "https://site.example/docs?v=1#install",
            shown
        ));
        assert!(stays_in_document(
            "https://site.example/docs?v=1#",
            Some("https://site.example/docs?v=1#old")
        ));
        // The same URL without a fragment is a real load (a reload).
        assert!(!stays_in_document("https://site.example/docs?v=1", shown));
        for other in [
            "https://site.example/docs?v=2#install",
            "https://site.example/other#install",
            "https://other.example/docs?v=1#install",
            "http://site.example/docs?v=1#install",
        ] {
            assert!(!stays_in_document(other, shown), "{other}");
        }
        // Nothing is shown yet: everything is a load.
        assert!(!stays_in_document("https://site.example/docs#x", None));
    }

    #[test]
    fn a_load_on_its_way_is_told_as_the_document_shown_without_a_lock() {
        let (a, b) = ("https://a.example/", "https://b.example/");
        let told = |web, committed, on_its_way, loading| {
            address_to_report(web, committed, on_its_way, loading, true)
                .map(|(url, security, _)| (url, security))
        };
        // Settled: the web view's URL, with its lock.
        assert_eq!(
            told(Some(a), Some(a), false, false),
            Some((a.to_owned(), Security::Https))
        );
        // Mixed content takes the lock away.
        assert_eq!(
            address_to_report(Some(a), Some(a), false, false, false).map(|r| r.1),
            Some(Security::Other)
        );
        // A load that was started: the document shown, no lock, although
        // both are https and fully secure.
        for loading in [false, true] {
            assert_eq!(
                told(Some(b), Some(a), true, loading),
                Some((a.to_owned(), Security::Other))
            );
        }
        // A load the page started that WebKit has not announced yet.
        assert_eq!(
            told(Some(b), Some(a), false, true),
            Some((a.to_owned(), Security::Other))
        );
        // A same-document change of a settled page is the page's address.
        let pushed = "https://a.example/pushed#f";
        assert_eq!(
            told(Some(pushed), Some(a), false, false),
            Some((pushed.to_owned(), Security::Https))
        );
        // The web view names nothing (its process ended): the document.
        assert_eq!(
            told(None, Some(a), false, false),
            Some((a.to_owned(), Security::Https))
        );
    }

    #[test]
    fn nothing_is_told_before_a_first_document_committed() {
        // The very first load, on its way or failed: its target is not a
        // page that was ever shown.
        for on_its_way in [false, true] {
            for loading in [false, true] {
                assert_eq!(
                    address_to_report(Some("https://b.example/"), None, on_its_way, loading, true),
                    None
                );
            }
        }
        assert_eq!(address_to_report(None, None, false, false, true), None);
    }

    #[test]
    fn only_the_download_of_the_url_noriba_opened_is_its_own() {
        let plain = HostDownload::new("https://host.example/a.zip", None);
        assert!(plain.is(Some("https://host.example/a.zip")));
        // The same URL as WebKit may spell it.
        assert!(plain.is(Some("HTTPS://Host.Example:443/a.zip")));
        for other in [
            "https://host.example/b.zip",
            "https://host.example/a.zip?x=1",
            "https://evil.example/a.zip",
            "blob:https://host.example/1234",
            "",
        ] {
            assert!(!plain.is(Some(other)), "{other}");
        }
        assert!(!plain.is(None));
    }

    #[test]
    fn a_download_from_where_the_redirects_led_is_its_own_too() {
        // A release link that redirects to a presigned CDN address: WebKit
        // makes the download from the address the response came from.
        let redirected = HostDownload::new(
            "https://github.example/o/r/releases/download/v1/x.zip",
            Some("https://objects.cdn.example/x.zip?sig=abc"),
        );
        assert!(redirected.is(Some("https://objects.cdn.example/x.zip?sig=abc")));
        assert!(redirected.is(Some(
            "https://github.example/o/r/releases/download/v1/x.zip"
        )));
        for other in [
            "https://objects.cdn.example/x.zip?sig=other",
            "https://objects.cdn.example/y.zip",
            "https://evil.example/x.zip?sig=abc",
        ] {
            assert!(!redirected.is(Some(other)), "{other}");
        }
    }
}
