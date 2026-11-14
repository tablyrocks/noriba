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

/// A creation failure a test asks for instead of the real WebView2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerFailure {
    RuntimeMissing,
    CreateFailed,
}

thread_local! {
    static INJECTED: RefCell<std::collections::HashMap<isize, ViewerFailure>> =
        RefCell::new(std::collections::HashMap::new());
}

/// Make the next WebView creation of this window fail as `f` says.
pub fn inject_failure(hwnd: HWND, f: ViewerFailure) {
    INJECTED.with(|m| m.borrow_mut().insert(super::key(hwnd), f));
}

pub(super) fn take_injected_failure(hwnd: HWND) -> Option<ViewerFailure> {
    INJECTED.with(|m| m.borrow_mut().remove(&super::key(hwnd)))
}

thread_local! {
    static FAIL_ATTACH: RefCell<std::collections::HashSet<isize>> =
        RefCell::new(std::collections::HashSet::new());
}

/// Make the next `WebView::attach` of this window fail right after its
/// visual was added (the cleanup path of a half-made WebView).
pub fn inject_attach_failure(hwnd: HWND) {
    FAIL_ATTACH.with(|s| s.borrow_mut().insert(super::key(hwnd)));
}

pub(in crate::platform::windows) fn take_attach_failure(hwnd: HWND) -> bool {
    FAIL_ATTACH.with(|s| s.borrow_mut().remove(&super::key(hwnd)))
}

/// Queue a `ProcessFailed` exactly as the WebView2 callback would.
pub fn process_failed(hwnd: HWND) {
    super::queue_internal(hwnd, super::Internal::ProcessFailed);
}

/// Callback results queued for this window and not yet applied.
pub fn internal_pending(hwnd: HWND) -> usize {
    super::INTERNAL.with(|q| {
        q.borrow()
            .iter()
            .filter(|(k, _)| *k == super::key(hwnd))
            .count()
    })
}

/// Queue a browser-process failure exactly as the callback would.
pub fn browser_failed(hwnd: HWND) {
    super::queue_internal(hwnd, super::Internal::BrowserFailed);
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

/// Move real focus into the ready page as a click would, without a
/// declaration: the page's `GotFocus` is then the only news the App gets.
pub fn move_focus_unannounced(hwnd: HWND) {
    super::with_host(hwnd, |h| {
        if let Phase::Ready(wv) = &h.phase {
            wv.move_focus();
        }
    });
}

/// Apply what is queued for this window now (as `WM_NORIBA_VIEWER` would,
/// without handing events to the App).
pub fn flush(hwnd: HWND) {
    super::flush(hwnd);
}

/// Run `f` while this window's host is taken out, as during a COM call
/// made from `with_host` that pumps messages.
pub fn with_host_out(hwnd: HWND, f: impl FnOnce()) {
    super::with_host(hwnd, |_| f());
}

/// The environment exists and its controller has not been applied yet.
pub fn awaiting_controller(hwnd: HWND) -> bool {
    super::with_host(hwnd, |h| h.pending_env.is_some()).unwrap_or(false)
}

/// The process ids of the ready WebView's renderer processes.
pub fn renderer_pids(hwnd: HWND) -> Vec<u32> {
    super::with_host(hwnd, |h| match &h.phase {
        Phase::Ready(wv) => wv.renderer_process_ids(),
        _ => Vec::new(),
    })
    .unwrap_or_default()
}

thread_local! {
    /// Windows whose controller creation result stays queued (unapplied)
    /// until `release_controller`.
    static HOLD_CONTROLLER: RefCell<std::collections::HashSet<isize>> =
        RefCell::new(std::collections::HashSet::new());
}

/// Keep this window's `ControllerCreated` queued when it arrives, even if
/// it is queued inside the very `flush` whose COM call asked for it (a
/// fast browser process completes during `CreateCoreWebView2Controller`).
pub fn hold_controller(hwnd: HWND) {
    HOLD_CONTROLLER.with(|s| s.borrow_mut().insert(super::key(hwnd)));
}

/// Stop holding this window's controller and apply what is queued.
pub fn release_controller(hwnd: HWND) {
    HOLD_CONTROLLER.with(|s| s.borrow_mut().remove(&super::key(hwnd)));
    super::flush(hwnd);
}

/// The next queued item of this window is a held controller result:
/// `flush` stops draining before it.
pub(super) fn controller_held_next(hwnd: HWND) -> bool {
    if !HOLD_CONTROLLER.with(|s| s.borrow().contains(&super::key(hwnd))) {
        return false;
    }
    super::INTERNAL.with(|q| {
        q.borrow()
            .iter()
            .find(|(k, _)| *k == super::key(hwnd))
            .is_some_and(|(_, item)| matches!(item, super::Internal::ControllerCreated(_)))
    })
}

/// Shutdown applies or closes every controller: no hold survives it.
pub(super) fn clear_holds() {
    HOLD_CONTROLLER.with(|s| s.borrow_mut().clear());
}

pub(super) fn clear_hold(hwnd: HWND) {
    HOLD_CONTROLLER.with(|s| s.borrow_mut().remove(&super::key(hwnd)));
}
