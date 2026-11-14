//! The cancelling handlers of `events.rs`, run over fake args objects (no
//! WebView2): they must cancel and name the right notice.

use std::cell::Cell;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::System::Com::CoTaskMemAlloc;
use windows::core::{BOOL, PWSTR, implement};

use super::{
    NavLog, completion_is_current, on_external_uri, on_navigation_starting, popup_allowed,
    process_kind, reset_cert_error_on_commit,
};
use crate::browser::event::{BlockedKind, BrowserEvent};
use crate::browser::scheme_policy::FrameKind;
use crate::platform::windows::browser::ProcessKind;

/// A `PWSTR` the callee frees with `CoTaskMemFree`, as `take_pwstr` does.
fn co_string(s: &str) -> PWSTR {
    let wide: Vec<u16> = s.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let p = CoTaskMemAlloc(wide.len() * 2) as *mut u16;
        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
        PWSTR(p)
    }
}

#[implement(ICoreWebView2NavigationStartingEventArgs)]
struct FakeNav {
    /// `None`: `Uri()` fails.
    uri: Option<&'static str>,
    cancelled: Cell<bool>,
}

impl ICoreWebView2NavigationStartingEventArgs_Impl for FakeNav_Impl {
    fn Uri(&self, uri: *mut PWSTR) -> windows::core::Result<()> {
        // A real failure code (`Error::empty()` would read as success).
        let text = self.uri.ok_or_else(|| {
            windows::core::Error::from(windows::core::HRESULT(0x8000_4005_u32 as i32))
        })?;
        unsafe { *uri = co_string(text) };
        Ok(())
    }
    fn IsUserInitiated(&self, _: *mut BOOL) -> windows::core::Result<()> {
        Ok(())
    }
    fn IsRedirected(&self, _: *mut BOOL) -> windows::core::Result<()> {
        Ok(())
    }
    fn RequestHeaders(&self) -> windows::core::Result<ICoreWebView2HttpRequestHeaders> {
        Err(windows::core::Error::empty())
    }
    fn Cancel(&self, cancel: *mut BOOL) -> windows::core::Result<()> {
        unsafe { *cancel = self.cancelled.get().into() };
        Ok(())
    }
    fn SetCancel(&self, cancel: BOOL) -> windows::core::Result<()> {
        self.cancelled.set(cancel.as_bool());
        Ok(())
    }
    fn NavigationId(&self, _: *mut u64) -> windows::core::Result<()> {
        Ok(())
    }
}

#[implement(ICoreWebView2LaunchingExternalUriSchemeEventArgs)]
struct FakeExternal {
    cancelled: Cell<bool>,
}

impl ICoreWebView2LaunchingExternalUriSchemeEventArgs_Impl for FakeExternal_Impl {
    fn Uri(&self, value: *mut PWSTR) -> windows::core::Result<()> {
        unsafe { *value = co_string("ms-settings:") };
        Ok(())
    }
    fn InitiatingOrigin(&self, _: *mut PWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn IsUserInitiated(&self, _: *mut BOOL) -> windows::core::Result<()> {
        Ok(())
    }
    fn Cancel(&self, value: *mut BOOL) -> windows::core::Result<()> {
        unsafe { *value = self.cancelled.get().into() };
        Ok(())
    }
    fn SetCancel(&self, value: BOOL) -> windows::core::Result<()> {
        self.cancelled.set(value.as_bool());
        Ok(())
    }
    fn GetDeferral(&self) -> windows::core::Result<ICoreWebView2Deferral> {
        Err(windows::core::Error::empty())
    }
}

fn nav(uri: &'static str, frame: FrameKind) -> (Option<BrowserEvent>, bool) {
    nav_maybe(Some(uri), frame)
}

fn nav_maybe(uri: Option<&'static str>, frame: FrameKind) -> (Option<BrowserEvent>, bool) {
    let iface: ICoreWebView2NavigationStartingEventArgs = FakeNav {
        uri,
        cancelled: Cell::new(false),
    }
    .into();
    let ev = on_navigation_starting(&iface, frame, false);
    let mut cancel = BOOL::default();
    unsafe { iface.Cancel(&mut cancel).unwrap() };
    (ev, cancel.as_bool())
}

/// The decision for a parked view (only `about:blank` may start).
fn nav_parked(uri: &'static str, frame: FrameKind) -> bool {
    let iface: ICoreWebView2NavigationStartingEventArgs = FakeNav {
        uri: Some(uri),
        cancelled: Cell::new(false),
    }
    .into();
    on_navigation_starting(&iface, frame, true);
    let mut cancel = BOOL::default();
    unsafe { iface.Cancel(&mut cancel).unwrap() };
    cancel.as_bool()
}

#[test]
fn a_parked_view_may_only_go_to_about_blank() {
    for frame in [FrameKind::TopLevel, FrameKind::Frame] {
        assert!(!nav_parked("about:blank", frame));
        assert!(!nav_parked("ABOUT:BLANK", frame));
        for uri in [
            "https://example.com/",
            "http://localhost/x",
            "about:srcdoc",
            "data:text/html,x",
            "blob:https://a/1",
            "file:///c:/x",
        ] {
            assert!(nav_parked(uri, frame), "{uri} {frame:?}");
        }
    }
}

#[test]
fn an_external_uri_is_always_cancelled_and_reported_as_an_app_request() {
    let iface: ICoreWebView2LaunchingExternalUriSchemeEventArgs = FakeExternal {
        cancelled: Cell::new(false),
    }
    .into();
    let ev = on_external_uri(&iface);
    let mut cancel = BOOL::default();
    unsafe { iface.Cancel(&mut cancel).unwrap() };
    assert!(cancel.as_bool(), "an external app launch was not cancelled");
    assert_eq!(
        ev,
        BrowserEvent::Blocked {
            what: BlockedKind::ExternalApp
        }
    );
}

#[test]
fn a_non_web_scheme_is_cancelled_at_top_level_and_in_a_frame() {
    for frame in [FrameKind::TopLevel, FrameKind::Frame] {
        let (ev, cancelled) = nav("ftp://127.0.0.1/", frame);
        assert!(cancelled, "{frame:?}: not cancelled");
        assert_eq!(
            ev,
            Some(BrowserEvent::Blocked {
                what: BlockedKind::Scheme
            })
        );
    }
    // Only a frame may hold `data:`; the top level may not.
    assert!(nav("data:text/html,x", FrameKind::TopLevel).1);
    assert!(!nav("data:text/html,x", FrameKind::Frame).1);
}

#[test]
fn a_web_url_is_not_cancelled_and_only_the_top_level_starts_a_document() {
    let (ev, cancelled) = nav("https://example.org/", FrameKind::TopLevel);
    assert!(!cancelled);
    assert_eq!(ev, Some(BrowserEvent::NavigationStarting));
    let (ev, cancelled) = nav("https://example.org/", FrameKind::Frame);
    assert!(!cancelled);
    assert_eq!(ev, None);
}

/// Fail closed: a URI that cannot be read is never waved through.
#[test]
fn an_unreadable_uri_is_cancelled_at_top_level_and_in_a_frame() {
    for frame in [FrameKind::TopLevel, FrameKind::Frame] {
        let (ev, cancelled) = nav_maybe(None, frame);
        assert!(cancelled, "{frame:?}: an unreadable URI went through");
        assert_eq!(
            ev,
            Some(BrowserEvent::Blocked {
                what: BlockedKind::Scheme
            })
        );
    }
}

#[test]
fn only_an_exited_process_is_a_failure_and_a_hung_page_is_not() {
    assert!(matches!(
        process_kind(COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED),
        Some(ProcessKind::Browser)
    ));
    assert!(matches!(
        process_kind(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED),
        Some(ProcessKind::Render)
    ));
    assert!(
        process_kind(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE).is_none(),
        "a busy page must not be reloaded (it would lose its state)"
    );
    assert!(process_kind(COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED).is_none());
}

#[test]
fn a_popup_needs_a_user_gesture_and_the_pages_own_origin() {
    let top = "https://site.example/page";
    assert!(popup_allowed(true, top, top));
    assert!(popup_allowed(true, "https://site.example/frame?x=1", top));
    // No gesture: refused even for the page's own frame.
    assert!(!popup_allowed(false, top, top));
    // A cross-origin frame (ad, embed), a sibling host, another scheme or port.
    assert!(!popup_allowed(true, "https://ads.example/x", top));
    assert!(!popup_allowed(true, "https://sub.site.example/x", top));
    assert!(!popup_allowed(true, "http://site.example/x", top));
    assert!(!popup_allowed(true, "https://site.example:8443/x", top));
    // Opaque and unreadable frames are not the page's own.
    assert!(!popup_allowed(true, "data:text/html,x", top));
    assert!(!popup_allowed(true, "about:srcdoc", top));
    assert!(!popup_allowed(true, "", top));
}

#[test]
fn a_certificate_error_survives_a_navigation_that_does_not_commit() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let flag = AtomicBool::new(true);
    reset_cert_error_on_commit(&flag, false);
    assert!(flag.load(Ordering::Acquire), "a 204 / Stay / Stop keeps it");
    reset_cert_error_on_commit(&flag, true);
    assert!(
        !flag.load(Ordering::Acquire),
        "a committed document starts clean"
    );
}

#[test]
fn only_the_newest_navigations_completion_is_reported() {
    let mut log = NavLog::default();
    log.started(6);
    assert!(completion_is_current(6, &log), "the only one is current");
    log.started(7);
    assert!(completion_is_current(7, &log));
    assert!(
        !completion_is_current(6, &log),
        "the cancelled end of a superseded navigation must not clear pending or the spinner"
    );
    assert!(
        completion_is_current(5, &log),
        "an id never seen starting (refused, or a Stay) still ends the spinner"
    );
}

#[test]
fn superseded_is_decided_by_start_order_and_a_repeat_pushes_nothing_out() {
    let mut log = NavLog::default();
    log.started(9);
    log.started(3);
    assert!(
        !completion_is_current(9, &log),
        "9 started before 3, whatever the numbers"
    );
    assert!(completion_is_current(3, &log));
    // A long redirect chain repeating the newest id cannot push an older one out.
    let mut log = NavLog::default();
    log.started(1);
    for _ in 0..100 {
        log.started(2);
    }
    assert!(!completion_is_current(1, &log), "1 is still remembered");
}
