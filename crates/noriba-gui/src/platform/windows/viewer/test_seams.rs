//! `#[doc(hidden)]` test entry points for the viewer host (v0.5.0 plan 2).
use std::cell::RefCell;

use windows::Win32::Foundation::HWND;

use super::host::{Phase, ViewerHost};

pub fn phase(hwnd: HWND) -> &'static str {
    super::with_host(hwnd, |h| match h.phase {
        Phase::Idle => "idle",
        Phase::Creating => "creating",
        Phase::Ready(_) => "ready",
        Phase::Failed(_) => "failed",
    })
    .unwrap_or("idle")
}

/// Why creating the WebView failed (`None` unless the phase is `"failed"`).
pub fn failure(hwnd: HWND) -> Option<String> {
    super::with_host(hwnd, |h| match &h.phase {
        Phase::Failed(msg) => Some(msg.clone()),
        _ => None,
    })
    .flatten()
}

/// The WebView2 Runtime version and the browser process id of a ready
/// WebView.
pub fn runtime(hwnd: HWND) -> Option<(String, u32)> {
    super::with_host(hwnd, |h| match &h.phase {
        Phase::Ready(wv) => Some((wv.runtime_version()?, wv.browser_process_id()?)),
        _ => None,
    })
    .flatten()
}

/// Run `js` in the ready page; `None` before the WebView exists.
pub fn eval_start(hwnd: HWND, js: &str) -> Option<u64> {
    super::with_host(hwnd, |h| h.eval_start(js)).flatten()
}

/// The JSON result of `eval_start(id)`, once it arrived.
pub fn eval_result(hwnd: HWND, id: u64) -> Option<String> {
    super::with_host(hwnd, |h| h.evals.get(&id).cloned().flatten()).flatten()
}

/// Whether the shell page posted `ready` since its last navigation.
pub fn page_ready(hwnd: HWND) -> bool {
    super::with_host(hwnd, |h| h.page_ready).unwrap_or(false)
}

pub fn visible(hwnd: HWND) -> Option<bool> {
    super::with_host(hwnd, |h| h.visible).flatten()
}

/// Queue `ev` for the App exactly as a WebView2 callback would.
pub fn push_event(hwnd: HWND, ev: super::ViewerEvent) {
    super::send_event(hwnd, ev);
}

/// The client-pixel rect the WebView's bounds last received.
pub fn bounds_px(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    super::with_host(hwnd, |h| h.bounds).flatten()
}

thread_local! {
    /// Hosts `leak_past_destroy` moved out; released only by this thread's
    /// TLS destructors, after `main` returns.
    static LEAKED: RefCell<Vec<ViewerHost>> = const { RefCell::new(Vec::new()) };
}

/// The exit test's control: keep this window's WebView alive past the
/// window's destruction until thread teardown, as before the fix (the
/// window's `WM_NCDESTROY` then finds no host to close).
pub fn leak_past_destroy(hwnd: HWND) {
    if let Some(h) = super::HOSTS.with(|m| m.borrow_mut().remove(&super::key(hwnd))) {
        LEAKED.with(|l| l.borrow_mut().push(h));
    }
}
