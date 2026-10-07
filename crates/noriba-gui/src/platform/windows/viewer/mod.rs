//! v0.5.0 plan 2: the viewer WebView2 (visual hosting) behind
//! `Window::set_viewer_surface`. One `ViewerHost` per window, on the UI
//! thread. WebView2 objects are created, moved and closed only outside any
//! `App` borrow: after the outermost `call_handler` (`flush_all`) and in
//! the `WM_NORIBA_VIEWER` arm. Callbacks only queue (`Internal`) and post
//! `WM_NORIBA_VIEWER`; App-facing results go out as `ViewerEvent`s.

mod host;
mod input;
mod resources;
pub mod test_seams;
mod webview;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::viewer::surface::ViewerSurfaceSpec;
use host::ViewerHost;

/// Texts the body shows when the WebView cannot be used (spec 7.4).
pub const RUNTIME_MISSING: &str = "WebView2 Runtime が必要です";
pub const CREATE_FAILED: &str = "ビューアを表示できません (WebView2 を作れませんでした)";
pub const CRASHED: &str = "表示できませんでした";

pub use test_seams::ViewerFailure;

pub struct ViewerHostConfig {
    pub data_dir: PathBuf,
    pub composition: noriba_render::d2d::Composition,
}

/// What the platform tells the App / router (through `DispatchOp::Viewer`).
#[derive(Debug, Clone, PartialEq)]
pub enum ViewerEvent {
    /// The WebView exists (the App creates the toast overlay).
    Created,
    /// The WebView cannot be shown; the text is drawn in the body.
    Unavailable(String),
    /// A message the page posted (raw JSON string, decoded by the App).
    PageMessage(String),
    /// The page gained (`true`) or lost real keyboard focus.
    Focus(bool),
    /// A noriba chord taken from the page (`AcceleratorKeyPressed`): the
    /// router's `MOD_*` bits, and whether it was a system key.
    KeyDown { vk: u32, mods: u32, sys: bool },
    /// A modifier (Shift / Ctrl / Alt) released while the page had focus.
    KeyUp { vk: u32 },
}

/// Work queued by WebView2 callbacks for the host (never touches App).
pub(super) enum Internal {
    EnvironmentCreated(
        Result<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment, String>,
    ),
    ControllerCreated(
        Result<
            webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2CompositionController,
            String,
        >,
    ),
    /// The page posted a string (`chrome.webview.postMessage`).
    WebMessage(String),
    /// A test evaluation finished with this JSON result.
    ScriptResult { id: u64, json: String },
    /// The page chose a new cursor (`CursorChanged`).
    Cursor(windows::Win32::UI::WindowsAndMessaging::HCURSOR),
    /// The WebView gained (`GotFocus`) or lost (`LostFocus`) focus.
    PageFocus(bool),
    /// The browser or the page's render process exited (`ProcessFailed`).
    ProcessFailed,
    /// The browser process exited: the controller is unusable, no reload.
    BrowserFailed,
}

/// Results that may cross threads (asset reads on worker threads).
pub(super) enum ThreadItem {
    AssetLoaded {
        id: u64,
        result: Result<crate::viewer::resource::Served, u16>,
    },
}

/// Worker-thread results per window, drained by `flush` on the UI thread.
static FROM_THREADS: std::sync::Mutex<Vec<(isize, ThreadItem)>> = std::sync::Mutex::new(Vec::new());

thread_local! {
    static HOSTS: RefCell<HashMap<isize, ViewerHost>> = RefCell::new(HashMap::new());
    static INTERNAL: RefCell<VecDeque<(isize, Internal)>> = const { RefCell::new(VecDeque::new()) };
    static OUTBOX: RefCell<VecDeque<(isize, ViewerEvent)>> = const { RefCell::new(VecDeque::new()) };
    /// `CoInitializeEx` succeeded on this thread (balanced in `shutdown_all`).
    static COM_INITIALIZED: Cell<bool> = const { Cell::new(false) };
}

fn key(hwnd: HWND) -> isize {
    hwnd.0 as isize
}

/// Take the host out, run `f`, put it back: no borrow is held while `f`
/// calls into COM (a completion callback may run synchronously).
fn with_host<R>(hwnd: HWND, f: impl FnOnce(&mut ViewerHost) -> R) -> Option<R> {
    let mut host = HOSTS.with(|h| h.borrow_mut().remove(&key(hwnd)))?;
    let r = f(&mut host);
    HOSTS.with(|h| h.borrow_mut().insert(key(hwnd), host));
    Some(r)
}

pub(super) fn configure(hwnd: HWND, cfg: ViewerHostConfig) {
    HOSTS.with(|h| h.borrow_mut().insert(key(hwnd), ViewerHost::new(hwnd, cfg)));
}

/// The App's declaration for this frame; applied now when no handler is
/// running (tests, `flush_all` already ran), else after the outermost one.
pub(super) fn declare(hwnd: HWND, spec: Option<ViewerSurfaceSpec>) {
    resources::set_doc_dir(hwnd, spec.as_ref().and_then(|s| s.doc_dir.clone()));
    // No focus event is waiting for the App: this declaration answers
    // every `GotFocus` the host has seen.
    let focus_seen = OUTBOX.with(|q| {
        !q.borrow()
            .iter()
            .any(|(k, e)| *k == key(hwnd) && matches!(e, ViewerEvent::Focus(_)))
    });
    with_host(hwnd, |h| {
        h.declared = spec;
        if focus_seen {
            h.focus_settled = true;
        }
    });
    if super::wnd_proc::dispatch_depth() == 0 {
        flush(hwnd);
    }
}

pub(super) fn queue_internal(hwnd: HWND, item: Internal) {
    INTERNAL.with(|q| q.borrow_mut().push_back((key(hwnd), item)));
    post(hwnd);
}

pub(super) fn send_event(hwnd: HWND, ev: ViewerEvent) {
    OUTBOX.with(|q| q.borrow_mut().push_back((key(hwnd), ev)));
    post(hwnd);
}

/// From a worker thread: the thread-local queues are not reachable, so
/// park the result in a process-wide list and wake the window.
pub(super) fn queue_from_thread(hwnd_raw: isize, item: ThreadItem) {
    FROM_THREADS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((hwnd_raw, item));
    post(HWND(hwnd_raw as *mut core::ffi::c_void));
}

fn take_from_threads(hwnd: HWND) -> Vec<ThreadItem> {
    let mut all = FROM_THREADS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (mine, rest): (Vec<_>, Vec<_>) = all.drain(..).partition(|(k, _)| *k == key(hwnd));
    *all = rest;
    mine.into_iter().map(|(_, item)| item).collect()
}

fn post(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(
            Some(hwnd),
            super::timer::WM_NORIBA_VIEWER,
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

/// Apply queued callback results and the latest declaration.
pub(super) fn flush(hwnd: HWND) {
    for item in take_from_threads(hwnd) {
        match item {
            ThreadItem::AssetLoaded { id, result } => resources::complete(id, result),
        }
    }
    // Each pass may queue more (a synchronous completion); bounded so a
    // misbehaving callback cannot spin forever.
    for _ in 0..16 {
        let item = take_internal(hwnd);
        let had_item = item.is_some();
        with_host(hwnd, |h| {
            if let Some(item) = item {
                h.on_internal(item);
            }
            h.apply();
        });
        if !had_item {
            break;
        }
    }
}

pub(super) fn flush_all() {
    let keys: Vec<isize> = HOSTS.with(|h| h.borrow().keys().copied().collect());
    for k in keys {
        flush(HWND(k as *mut core::ffi::c_void));
    }
}

/// `WM_NORIBA_VIEWER`: flush, then hand App-facing events to the handler.
pub(super) fn on_viewer_message(hwnd: HWND) {
    flush(hwnd);
    loop {
        let ev = OUTBOX.with(|q| {
            let mut q = q.borrow_mut();
            let i = q.iter().position(|(k, _)| *k == key(hwnd))?;
            q.remove(i).map(|(_, e)| e)
        });
        let Some(ev) = ev else { break };
        super::wnd_proc::call_handler(super::wnd_proc::DispatchOp::Viewer(ev));
    }
}

/// A page is on screen to take forwarded pointer input (the router's
/// `InputHost::viewer_page_shown`).
pub(crate) fn is_shown(hwnd: HWND) -> bool {
    with_host(hwnd, |h| h.page_shown()).unwrap_or(false)
}

/// Hand one pointer event the router decided is the page's to the WebView.
pub(crate) fn send_mouse(hwnd: HWND, ev: crate::viewer::mouse::ViewerMouse) {
    with_host(hwnd, |h| h.send_mouse(&ev));
}

/// The cursor the page last asked for (`None` before it asked).
pub(crate) fn page_cursor(hwnd: HWND) -> Option<windows::Win32::UI::WindowsAndMessaging::HCURSOR> {
    with_host(hwnd, |h| h.cursor).flatten()
}

/// Close and release this window's WebView (window destroyed).
pub(super) fn shutdown(hwnd: HWND) {
    let host = HOSTS.with(|h| h.borrow_mut().remove(&key(hwnd)));
    drop(host); // `ViewerHost::drop` closes the WebView
    resources::set_doc_dir(hwnd, None);
    drop(take_from_threads(hwnd));
    INTERNAL.with(|q| q.borrow_mut().retain(|(k, _)| *k != key(hwnd)));
    OUTBOX.with(|q| q.borrow_mut().retain(|(k, _)| *k != key(hwnd)));
}

/// Before `main` returns (spike 2): close and release every WebView of
/// this thread, then balance `CoInitializeEx`.
pub fn shutdown_all() {
    let hosts: Vec<ViewerHost> = HOSTS.with(|h| h.borrow_mut().drain().map(|(_, v)| v).collect());
    drop(hosts);
    resources::clear_doc_dirs();
    INTERNAL.with(|q| q.borrow_mut().clear());
    OUTBOX.with(|q| q.borrow_mut().clear());
    if COM_INITIALIZED.with(|c| c.replace(false)) {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
}

/// `CoInitializeEx(COINIT_APARTMENTTHREADED)` once on this thread.
pub(super) fn ensure_com() -> Result<(), String> {
    if COM_INITIALIZED.with(Cell::get) {
        return Ok(());
    }
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|e| format!("CoInitializeEx: {e}"))?;
    COM_INITIALIZED.with(|c| c.set(true));
    Ok(())
}

/// Minimize / restore: a minimized window hides the WebView (it stops
/// rendering); applied at once.
pub(super) fn set_minimized(hwnd: HWND, minimized: bool) {
    with_host(hwnd, |h| h.minimized = minimized);
    // Like `declare`: inside a handler the flush waits for `flush_all`.
    if super::wnd_proc::dispatch_depth() == 0 {
        flush(hwnd);
    }
}

/// The page reported it is ready: resend everything on the next apply.
pub(super) fn page_reset(hwnd: HWND) {
    with_host(hwnd, |h| h.sync.reset());
}
