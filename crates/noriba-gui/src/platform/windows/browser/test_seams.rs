//! `#[doc(hidden)]` test entry points for the browser host (#169).
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use windows::Win32::Foundation::HWND;

use super::host::ViewSlot;
use super::{Internal, ProcessKind, key};
use crate::state::ids::TerminalId;

pub fn phase(hwnd: HWND, tid: TerminalId) -> &'static str {
    super::with_host(hwnd, |h| match h.views.get(&tid) {
        None if h.is_unavailable() => "failed",
        None => "idle",
        Some(ViewSlot::Creating { .. }) => "creating",
        Some(ViewSlot::Ready(_)) => "ready",
    })
    .unwrap_or("idle")
}

pub fn throwaway_probe(hwnd: HWND) -> Option<(bool, usize)> {
    super::with_host(hwnd, |h| h.throwaway_probe()).flatten()
}

pub fn view_count(hwnd: HWND) -> usize {
    super::with_host(hwnd, |h| h.views.len()).unwrap_or(0)
}

pub fn visible(hwnd: HWND, tid: TerminalId) -> Option<bool> {
    super::with_host(hwnd, |h| match h.views.get(&tid) {
        Some(ViewSlot::Ready(v)) => v.visible,
        _ => None,
    })
    .flatten()
}

/// The controller's real `DefaultBackgroundColor` for `tid`'s ready view.
pub fn default_background(hwnd: HWND, tid: TerminalId) -> Option<(u8, u8, u8)> {
    super::with_host(hwnd, |h| match h.views.get(&tid) {
        Some(ViewSlot::Ready(v)) => v.default_background(),
        _ => None,
    })
    .flatten()
}

/// Run `js` in `tid`'s ready page; `None` before the WebView exists.
pub fn eval_start(hwnd: HWND, tid: TerminalId, js: &str) -> Option<u64> {
    super::with_host(hwnd, |h| h.eval_start(tid, js)).flatten()
}

pub fn eval_result(hwnd: HWND, id: u64) -> Option<String> {
    super::with_host(hwnd, |h| h.eval_result(id)).flatten()
}

thread_local! {
    static FAILED_INTERFACE: RefCell<HashMap<isize, &'static str>> = RefCell::new(HashMap::new());
    static FAIL_ATTACH: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    static FAIL_CLEAR: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    /// Windows whose parked pages are not stopped and blanked (so a test can
    /// prove the guards alone hold a page that keeps running).
    static KEEP_PARKED_LIVE: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    /// Windows whose outside-handler flushes are held back.
    static HOLD_FLUSH: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    /// Windows whose clear completions are held back; what was held.
    static HOLD_CLEAR: RefCell<HashMap<isize, Vec<HeldClear>>> = RefCell::new(HashMap::new());
}

/// Make `name` (an entry of `REQUIRED`) look missing for this window.
pub fn fail_interface(hwnd: HWND, name: &'static str) {
    FAILED_INTERFACE.with(|m| m.borrow_mut().insert(key(hwnd), name));
}

pub(super) fn interface_failed(hwnd: HWND, name: &str) -> bool {
    FAILED_INTERFACE.with(|m| m.borrow().get(&key(hwnd)).is_some_and(|n| *n == name))
}

/// Make the next attach of this window fail right after its visual was added
/// (the cleanup path of a half-made WebView). The browser's own seam: it
/// never reads the viewer's.
pub fn inject_attach_failure(hwnd: HWND) {
    FAIL_ATTACH.with(|s| s.borrow_mut().insert(key(hwnd)));
}

pub(super) fn take_attach_failure(hwnd: HWND) -> bool {
    FAIL_ATTACH.with(|s| s.borrow_mut().remove(&key(hwnd)))
}

/// Move real focus into `tid`'s ready page as a script would, without a
/// declaration or a mouse press.
pub fn move_focus_unannounced(hwnd: HWND, tid: TerminalId) {
    super::with_host(hwnd, |h| {
        if let Some(ViewSlot::Ready(v)) = h.views.get(&tid) {
            v.move_focus();
        }
    });
}

/// Queue a `ProcessFailed` exactly as the WebView2 callback would.
pub fn process_failed(hwnd: HWND, tid: TerminalId, browser_process: bool) {
    let kind = if browser_process {
        ProcessKind::Browser
    } else {
        ProcessKind::Render
    };
    super::queue_internal(hwnd, Internal::ProcessFailed(tid, kind));
}

/// Make the next profile clear of this window fail.
pub fn fail_next_clear(hwnd: HWND) {
    FAIL_CLEAR.with(|s| s.borrow_mut().insert(key(hwnd)));
}

pub(super) fn take_clear_failure(hwnd: HWND) -> bool {
    FAIL_CLEAR.with(|s| s.borrow_mut().remove(&key(hwnd)))
}

type HeldClear = (super::profile::ClearVia, Result<(), String>);

/// Do not stop and blank a page when its view is parked.
pub fn keep_parked_live(hwnd: HWND) {
    KEEP_PARKED_LIVE.with(|s| s.borrow_mut().insert(key(hwnd)));
}

pub(super) fn parked_stays_live(hwnd: HWND) -> bool {
    KEEP_PARKED_LIVE.with(|s| s.borrow().contains(&key(hwnd)))
}

/// Hold every `flush_outside_handler` of `hwnd` back (as a running handler
/// does) until `release_flushes`: what is declared and queued meanwhile
/// reaches one `apply`.
pub fn hold_flushes(hwnd: HWND) {
    HOLD_FLUSH.with(|s| s.borrow_mut().insert(key(hwnd)));
}

/// Stop holding flushes back and run the one that was held.
pub fn release_flushes(hwnd: HWND) {
    HOLD_FLUSH.with(|s| s.borrow_mut().remove(&key(hwnd)));
    super::flush(hwnd);
}

pub(super) fn flushes_held(hwnd: HWND) -> bool {
    HOLD_FLUSH.with(|s| s.borrow().contains(&key(hwnd)))
}

/// Hold every clear completion of this window until `release_clear`.
pub fn hold_clear(hwnd: HWND) {
    HOLD_CLEAR.with(|m| {
        m.borrow_mut().entry(key(hwnd)).or_default();
    });
}

/// `Some(completion)` to handle now; `None` when the seam kept it.
pub(super) fn held_clear(
    hwnd: HWND,
    via: super::profile::ClearVia,
    result: Result<(), String>,
) -> Option<HeldClear> {
    HOLD_CLEAR.with(|m| match m.borrow_mut().get_mut(&key(hwnd)) {
        Some(held) => {
            held.push((via, result));
            None
        }
        None => Some((via, result)),
    })
}

/// Stop holding and hand what was held to the host, in order.
pub fn release_clear(hwnd: HWND) {
    let held = HOLD_CLEAR
        .with(|m| m.borrow_mut().remove(&key(hwnd)))
        .unwrap_or_default();
    for (via, result) in held {
        super::queue_internal(hwnd, Internal::ClearCompleted(via, result));
    }
}

/// The same, but the completions of held first pages go first: the order in
/// which the profile finishes two clears is not fixed.
pub fn release_clear_first_loads_first(hwnd: HWND) {
    let mut held = HOLD_CLEAR
        .with(|m| m.borrow_mut().remove(&key(hwnd)))
        .unwrap_or_default();
    held.sort_by_key(|(via, _)| !matches!(via, super::profile::ClearVia::FirstLoad(_)));
    for (via, result) in held {
        super::queue_internal(hwnd, Internal::ClearCompleted(via, result));
    }
}

/// A destroyed window keeps no seam.
pub(super) fn clear_window(hwnd: HWND) {
    HOLD_CLEAR.with(|m| m.borrow_mut().remove(&key(hwnd)));
    KEEP_PARKED_LIVE.with(|s| s.borrow_mut().remove(&key(hwnd)));
    FAIL_CLEAR.with(|s| s.borrow_mut().remove(&key(hwnd)));
    FAILED_INTERFACE.with(|m| m.borrow_mut().remove(&key(hwnd)));
    FAIL_ATTACH.with(|s| s.borrow_mut().remove(&key(hwnd)));
}

/// A mouse press went to `tid`'s page (the user's action for its next focus).
pub fn note_user_action(hwnd: HWND, tid: TerminalId) {
    super::with_host(hwnd, |h| {
        if let Some(ViewSlot::Ready(v)) = h.views.get_mut(&tid) {
            v.note_user_action();
        }
    });
}

/// The page holds real focus as far as the host knows.
pub fn page_has_focus(hwnd: HWND, tid: TerminalId) -> bool {
    super::with_host(hwnd, |h| match h.views.get(&tid) {
        Some(ViewSlot::Ready(v)) => v.page_has_focus,
        _ => false,
    })
    .unwrap_or(false)
}

/// How many `GotFocus` events the host has seen for `tid`'s page (a focus
/// test that never gets one proves nothing).
pub fn got_focus_count(hwnd: HWND, tid: TerminalId) -> u32 {
    super::with_host(hwnd, |h| match h.views.get(&tid) {
        Some(ViewSlot::Ready(v)) => v.got_focus_count,
        _ => 0,
    })
    .unwrap_or(0)
}

/// How many times the host handed keyboard focus back to the window.
pub fn focus_handbacks(hwnd: HWND) -> u32 {
    super::with_host(hwnd, |h| h.handbacks()).unwrap_or(0)
}

/// A mouse-press mark is still waiting for a `GotFocus`.
pub fn user_action_pending(hwnd: HWND, tid: TerminalId) -> bool {
    super::with_host(hwnd, |h| match h.views.get(&tid) {
        Some(ViewSlot::Ready(v)) => v.user_action_pending(),
        _ => false,
    })
    .unwrap_or(false)
}

/// Ask `tid`'s page for its "Save as" UI (`ShowSaveAsUI`); the host's
/// `SaveAsUIShowing` handler must cancel it.
pub fn show_save_as(hwnd: HWND, tid: TerminalId) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_25;
    use windows::core::Interface;
    super::with_host(hwnd, |h| {
        if let Some(ViewSlot::Ready(v)) = h.views.get(&tid)
            && let Ok(wv) = v.webview.cast::<ICoreWebView2_25>()
        {
            let handler =
                webview2_com::ShowSaveAsUICompletedHandler::create(Box::new(|_, _| Ok(())));
            drop(unsafe { wv.ShowSaveAsUI(&handler) });
        }
    });
}

/// `Controller4::AllowExternalDrop` of `tid`'s page.
pub fn allow_external_drop(hwnd: HWND, tid: TerminalId) -> Option<bool> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Controller4;
    use windows::core::{BOOL, Interface};
    super::with_host(hwnd, |h| match h.views.get(&tid) {
        Some(ViewSlot::Ready(v)) => {
            let c4 = v.controller.cast::<ICoreWebView2Controller4>().ok()?;
            let mut b = BOOL::default();
            unsafe { c4.AllowExternalDrop(&mut b) }.ok()?;
            Some(b.as_bool())
        }
        _ => None,
    })
    .flatten()
}

/// Completions the hold seam is keeping right now.
pub fn held_clears(hwnd: HWND) -> usize {
    HOLD_CLEAR.with(|m| m.borrow().get(&key(hwnd)).map_or(0, |h| h.len()))
}

/// The address each parked controller shows now.
pub fn parked_sources(hwnd: HWND) -> Vec<String> {
    super::with_host(hwnd, |h| h.parked_sources()).unwrap_or_default()
}

/// Closed views whose controllers wait for their clears.
pub fn parked_views(hwnd: HWND) -> usize {
    super::with_host(hwnd, |h| h.parked_views()).unwrap_or(0)
}

/// Profile clears started and not completed yet.
pub fn clears_in_flight(hwnd: HWND) -> usize {
    super::with_host(hwnd, |h| h.clears_in_flight()).unwrap_or(0)
}

/// A confirmed clear (queued in the slot or held by the host) is not done.
pub fn clear_pending(hwnd: HWND) -> bool {
    super::api::of(hwnd).clear_data_requests() > 0
        || super::with_host(hwnd, |h| h.clear_pending()).unwrap_or(false)
}
