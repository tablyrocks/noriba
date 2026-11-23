//! #169: the browser WebView2s (visual hosting) behind
//! `Window::set_browser_surface`. One `BrowserHost` per window on the UI
//! thread, holding one environment and one WebView per terminal.
//!
//! WebView2 objects are created, moved and closed only outside any `App`
//! borrow: after the outermost `call_handler` (`flush_all`) and in the
//! `WM_NORIBA_BROWSER` arm (`invariants.md` §7). Callbacks only queue
//! (`Internal`, or an App-facing result in the outbox) and post
//! `WM_NORIBA_BROWSER`; nothing in a callback touches the App.
//!
//! Logging: never a `BrowserEvent` with `?ev`, never a URL beyond
//! `WebUrl::redacted()` (events carry URLs and titles).

mod api;
mod context_menu;
mod dialogs;
mod downloads;
mod environment;
mod events;
mod guards;
#[cfg(test)]
mod guards_tests;
mod host;
mod profile;
pub mod test_seams;
mod view;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use super::viewer::ViewerEvent;
use crate::browser::event::BrowserEvent;
use crate::state::ids::TerminalId;
use events::Ctx;
use host::BrowserHost;

pub(in crate::platform::windows) use api::{remove, reset};

/// The body text when the WebView2 Runtime is too old for the browser
/// (spec §5.10). A missing Runtime uses the viewer's own text.
pub const UPDATE_RUNTIME: &str = noriba_gallery::widgets::BrowserHeader::UPDATE_RUNTIME_TEXT;
/// The body text when a WebView could not be created for another reason.
pub const CREATE_FAILED: &str = "Browser unavailable (could not create WebView2)";

/// Every interface the browser needs (see `view::REQUIRED`).
pub const REQUIRED_INTERFACES: &[&str] = view::REQUIRED;

pub struct BrowserHostConfig {
    pub data_dir: PathBuf,
    pub composition: noriba_render::d2d::Composition,
}

/// Which process of a WebView died (`ProcessFailed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProcessKind {
    /// A page's renderer exited or hangs.
    Render,
    /// The browser process exited: every controller is unusable.
    Browser,
}

/// Work queued by WebView2 callbacks for the host (never touches App).
pub(super) enum Internal {
    EnvironmentCreated(
        Result<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment, String>,
    ),
    ControllerCreated(
        TerminalId,
        Result<
            webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CompositionController,
            String,
        >,
    ),
    /// A test evaluation finished with this JSON result.
    ScriptResult {
        id: u64,
        json: String,
    },
    /// The page chose a new cursor (`CursorChanged`).
    Cursor(TerminalId, windows::Win32::UI::WindowsAndMessaging::HCURSOR),
    /// The WebView gained (`GotFocus`) or lost (`LostFocus`) focus.
    PageFocus(TerminalId, bool),
    ProcessFailed(TerminalId, ProcessKind),
    /// A profile clear finished.
    ClearCompleted(profile::ClearVia, Result<(), String>),
}

/// What the App is told, in order.
pub(super) enum Out {
    Event {
        tid: TerminalId,
        generation: u64,
        ev: BrowserEvent,
    },
    /// A noriba chord (or a modifier release) taken from the page: the router
    /// handles it exactly like the viewer's.
    Key(ViewerEvent),
}

thread_local! {
    static HOSTS: RefCell<HashMap<isize, BrowserHost>> = RefCell::new(HashMap::new());
    static INTERNAL: RefCell<VecDeque<(isize, Internal)>> = const { RefCell::new(VecDeque::new()) };
    static OUTBOX: RefCell<VecDeque<(isize, Out)>> = const { RefCell::new(VecDeque::new()) };
    /// Windows whose declaration or commands changed while their host was
    /// taken out (a COM call pumped messages): the running flush goes round
    /// once more.
    static DIRTY: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
    /// Windows whose `WM_NORIBA_BROWSER` arrived while a handler was running;
    /// posted again once the outermost one returned (`flush_all`).
    static DEFERRED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    /// Windows that declared after the App saw every focus report; taken by
    /// the next `flush` before it handles any callback (`focus_settled`).
    static SETTLED: RefCell<HashSet<isize>> = RefCell::new(HashSet::new());
}

/// The terminal id the throwaway controller (made only to clear the profile
/// when no page is open) is created under; no real terminal has it.
pub(super) const THROWAWAY_TID: TerminalId =
    TerminalId::from_uuid(uuid::Uuid::from_u128(0x0074_6872_6f77_6177_6179));

/// Tell the App (through the window's slot, on its next frame) why a confirmed
/// "Clear browser data" did not happen.
pub(super) fn report_clear_failure(hwnd: HWND, reason: String) {
    let reason: String = reason.chars().take(160).collect();
    api::of(hwnd).fail_clear(reason);
    super::Window::from_hwnd(hwnd).invalidate();
}

fn key(hwnd: HWND) -> isize {
    hwnd.0 as isize
}

fn host_present(hwnd: HWND) -> bool {
    HOSTS.with(|h| h.borrow().contains_key(&key(hwnd)))
}

fn internal_pending(hwnd: HWND) -> bool {
    INTERNAL.with(|q| q.borrow().iter().any(|(k, _)| *k == key(hwnd)))
}

/// Take the host out, run `f`, put it back: no borrow is held while `f`
/// calls into COM (a completion callback may run synchronously).
fn with_host<R>(hwnd: HWND, f: impl FnOnce(&mut BrowserHost) -> R) -> Option<R> {
    let mut host = HOSTS.with(|h| h.borrow_mut().remove(&key(hwnd)))?;
    let r = f(&mut host);
    HOSTS.with(|h| h.borrow_mut().insert(key(hwnd), host));
    Some(r)
}

pub(super) fn configure(hwnd: HWND, cfg: BrowserHostConfig) {
    HOSTS.with(|h| {
        h.borrow_mut()
            .insert(key(hwnd), BrowserHost::new(hwnd, cfg))
    });
}

/// The App changed what the host should show (a declaration or a command,
/// already stored in the window's slot): apply it now when no handler is
/// running (tests, after `flush_all`), else after the outermost one.
pub(super) fn flush_outside_handler(hwnd: HWND) {
    DIRTY.with(|d| d.borrow_mut().insert(key(hwnd)));
    if super::wnd_proc::dispatch_depth() == 0 && !test_seams::flushes_held(hwnd) {
        flush(hwnd);
    }
}

/// The App declared a new surface: when it has seen every focus report, the
/// declaration answers them (a `focus: false` may then hand focus back).
pub(super) fn note_declaration(hwnd: HWND) {
    if !focus_report_pending(hwnd) {
        SETTLED.with(|s| s.borrow_mut().insert(key(hwnd)));
    }
}

fn take_settled(hwnd: HWND) -> bool {
    SETTLED.with(|s| s.borrow_mut().remove(&key(hwnd)))
}

pub(super) fn queue_internal(hwnd: HWND, item: Internal) {
    INTERNAL.with(|q| q.borrow_mut().push_back((key(hwnd), item)));
    post(hwnd);
}

pub(super) fn send_event(hwnd: HWND, tid: TerminalId, generation: u64, ev: BrowserEvent) {
    OUTBOX.with(|q| {
        q.borrow_mut().push_back((
            key(hwnd),
            Out::Event {
                tid,
                generation,
                ev,
            },
        ))
    });
    post(hwnd);
}

pub(super) fn send_key(hwnd: HWND, ev: ViewerEvent) {
    OUTBOX.with(|q| q.borrow_mut().push_back((key(hwnd), Out::Key(ev))));
    post(hwnd);
}

/// A focus report for the App has not been delivered yet.
fn focus_report_pending(hwnd: HWND) -> bool {
    OUTBOX.with(|q| {
        q.borrow().iter().any(|(k, o)| {
            *k == key(hwnd)
                && matches!(
                    o,
                    Out::Event {
                        ev: BrowserEvent::Focus(_),
                        ..
                    }
                )
        })
    })
}

fn post(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(
            Some(hwnd),
            super::timer::WM_NORIBA_BROWSER,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

fn take_internal(hwnd: HWND) -> Option<Internal> {
    INTERNAL.with(|q| {
        let mut q = q.borrow_mut();
        let i = q.iter().position(|(k, _)| *k == key(hwnd))?;
        q.remove(i).map(|(_, item)| item)
    })
}

/// Apply queued callback results, the latest declaration and the queued
/// commands.
pub(super) fn flush(hwnd: HWND) {
    // Each pass may queue more (a synchronous completion, a declaration
    // made while a COM call pumped messages); bounded so a misbehaving
    // callback cannot spin forever.
    for _ in 0..16 {
        // Taken out by an outer `flush` whose COM call is pumping messages:
        // leave everything queued, that flush goes round again when it
        // returns (`DIRTY`).
        if !host_present(hwnd) {
            return;
        }
        DIRTY.with(|d| d.borrow_mut().remove(&key(hwnd)));
        let item = take_internal(hwnd);
        let settled = take_settled(hwnd);
        with_host(hwnd, |h| {
            // Before the callback: a `GotFocus` handled below is newer than
            // the declaration and unsettles it again.
            if settled {
                h.focus_settled = true;
            }
            if let Some(item) = item {
                h.on_internal(item);
            }
            h.apply();
        });
        if !internal_pending(hwnd) && !DIRTY.with(|d| d.borrow().contains(&key(hwnd))) {
            break;
        }
    }
}

pub(super) fn flush_all() {
    let keys: Vec<isize> = HOSTS.with(|h| h.borrow().keys().copied().collect());
    for k in keys {
        flush(HWND(k as *mut core::ffi::c_void));
    }
    for k in DEFERRED.with(|d| std::mem::take(&mut *d.borrow_mut())) {
        post(HWND(k as *mut core::ffi::c_void));
    }
}

/// `WM_NORIBA_BROWSER`: flush, then hand App-facing results to the handler.
/// While a handler is running nothing is done here: the host must not be
/// driven inside an `App` borrow, nor the handler entered again.
/// `flush_all`, run once the outermost handler returned, posts it again.
pub(super) fn on_browser_message(hwnd: HWND) {
    if super::wnd_proc::dispatch_depth() > 0 {
        DEFERRED.with(|d| {
            let mut d = d.borrow_mut();
            if !d.contains(&key(hwnd)) {
                d.push(key(hwnd));
            }
        });
        return;
    }
    flush(hwnd);
    loop {
        let out = OUTBOX.with(|q| {
            let mut q = q.borrow_mut();
            let i = q.iter().position(|(k, _)| *k == key(hwnd))?;
            q.remove(i).map(|(_, o)| o)
        });
        let Some(out) = out else { break };
        let op = match out {
            Out::Event {
                tid,
                generation,
                ev,
            } => super::wnd_proc::DispatchOp::Browser(tid, generation, ev),
            Out::Key(ev) => super::wnd_proc::DispatchOp::Viewer(ev),
        };
        super::wnd_proc::call_handler(op);
    }
}

/// A page is on screen to take forwarded pointer input (the router's
/// `InputHost::browser_page_shown`).
pub(crate) fn is_shown(hwnd: HWND) -> bool {
    with_host(hwnd, |h| h.page_shown()).unwrap_or(false)
}

/// Hand one pointer event the router decided is the page's to the WebView.
pub(crate) fn send_mouse(hwnd: HWND, ev: crate::viewer::mouse::ViewerMouse) {
    with_host(hwnd, |h| h.send_mouse(&ev));
}

/// The cursor the shown page last asked for (`None` before it asked).
pub(crate) fn page_cursor(hwnd: HWND) -> Option<windows::Win32::UI::WindowsAndMessaging::HCURSOR> {
    with_host(hwnd, |h| h.page_cursor()).flatten()
}

/// Minimize / restore: a minimized window hides the WebViews (they stop
/// rendering); applied at once.
pub(super) fn set_minimized(hwnd: HWND, minimized: bool) {
    if with_host(hwnd, |h| h.minimized = minimized).is_none() {
        return;
    }
    flush_outside_handler(hwnd);
}

/// Close and release this window's WebViews (window destroyed).
pub(super) fn shutdown(hwnd: HWND) {
    test_seams::clear_window(hwnd);
    downloads::clear_window(hwnd);
    let host = HOSTS.with(|h| h.borrow_mut().remove(&key(hwnd)));
    // Dropping the host drops its views; each one closes its WebView.
    drop(host);
    DIRTY.with(|d| d.borrow_mut().remove(&key(hwnd)));
    DEFERRED.with(|d| d.borrow_mut().retain(|k| *k != key(hwnd)));
    let queued: Vec<Internal> = INTERNAL.with(|q| {
        let mut q = q.borrow_mut();
        let (mine, rest): (VecDeque<_>, VecDeque<_>) =
            q.drain(..).partition(|(k, _)| *k == key(hwnd));
        *q = rest;
        mine.into_iter().map(|(_, item)| item).collect()
    });
    close_queued(queued);
    OUTBOX.with(|q| q.borrow_mut().retain(|(k, _)| *k != key(hwnd)));
}

/// Before `main` returns (spike 2): close and release every browser WebView
/// of this thread (`window::shutdown_webviews` then balances
/// `CoInitializeEx`). A WebView still being created is first let finish (for
/// at most `SETTLE_LIMIT`), so its controller can be closed instead of
/// outliving `main`.
pub fn shutdown_all() {
    settle_creations(SETTLE_LIMIT);
    // Pending dialogs and downloads are answered with their automatic answer
    // before a view closes (`BrowserView::close`).
    let hosts: Vec<BrowserHost> = HOSTS.with(|h| h.borrow_mut().drain().map(|(_, v)| v).collect());
    drop(hosts);
    let queued: Vec<Internal> =
        INTERNAL.with(|q| q.borrow_mut().drain(..).map(|(_, item)| item).collect());
    close_queued(queued);
    OUTBOX.with(|q| q.borrow_mut().clear());
    DIRTY.with(|d| d.borrow_mut().clear());
    DEFERRED.with(|d| d.borrow_mut().clear());
}

/// How long `shutdown_all` waits for a WebView that is still being created.
const SETTLE_LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

/// A controller that arrived after its host stopped wanting it (still
/// queued at shutdown) is closed, not just released.
fn close_queued(items: Vec<Internal>) {
    for item in items {
        if let Internal::ControllerCreated(_, Ok(cc)) = item {
            super::webview_common::close_unattached(&cc, "browser");
        }
    }
}

fn any_creating() -> bool {
    HOSTS.with(|h| h.borrow().values().any(BrowserHost::is_creating))
}

/// Pump this thread's messages until no host is creating or `limit` passed
/// (see `webview_common::settle`); the handler is suspended throughout.
fn settle_creations(limit: std::time::Duration) {
    if any_creating() {
        super::wnd_proc::with_handler_suspended(|| {
            super::webview_common::settle::settle_until(
                limit,
                any_creating,
                || HOSTS.with(|h| h.borrow().keys().copied().collect()),
                |k| flush(HWND(k as *mut core::ffi::c_void)),
            );
        });
    }
}
