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
pub const RUNTIME_MISSING: &str = "WebView2 Runtime is required";
pub const CREATE_FAILED: &str = "Viewer unavailable (could not create WebView2)";
pub const CRASHED: &str = "Could not display";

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
    /// What the App and the window said since the host last looked, kept
    /// outside the host: `declare` / `set_minimized` can run while the host
    /// is taken out (a COM call made from `with_host` pumps messages).
    static INBOX: RefCell<HashMap<isize, Inbox>> = RefCell::new(HashMap::new());
    /// Windows whose `WM_NORIBA_VIEWER` arrived while a handler was running;
    /// posted again once the outermost one returned (`flush_all`).
    static DEFERRED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
    /// Windows with a host (`configure` .. `shutdown`), whether or not it is
    /// taken out right now.
    static CONFIGURED: RefCell<std::collections::HashSet<isize>> =
        RefCell::new(std::collections::HashSet::new());
}

/// Pending input for a host, applied at the start of its next `flush`.
#[derive(Default)]
struct Inbox {
    /// The latest declaration (`Some(None)`: no viewer).
    declared: Option<Option<ViewerSurfaceSpec>>,
    /// The latest minimize state.
    minimized: Option<bool>,
    /// A declaration was made after the App saw every focus event.
    focus_settled: bool,
}

impl Inbox {
    fn is_empty(&self) -> bool {
        self.declared.is_none() && self.minimized.is_none() && !self.focus_settled
    }
}

fn inbox_pending(hwnd: HWND) -> bool {
    INBOX.with(|m| m.borrow().get(&key(hwnd)).is_some_and(|i| !i.is_empty()))
}

/// Move the window's pending input into its host.
fn take_inbox(hwnd: HWND, host: &mut ViewerHost) {
    let Some(inbox) = INBOX.with(|m| m.borrow_mut().remove(&key(hwnd))) else {
        return;
    };
    if let Some(spec) = inbox.declared {
        host.declared = spec;
    }
    if let Some(minimized) = inbox.minimized {
        host.minimized = minimized;
    }
    if inbox.focus_settled {
        host.focus_settled = true;
    }
}

fn host_present(hwnd: HWND) -> bool {
    HOSTS.with(|h| h.borrow().contains_key(&key(hwnd)))
}

fn internal_pending(hwnd: HWND) -> bool {
    INTERNAL.with(|q| q.borrow().iter().any(|(k, _)| *k == key(hwnd)))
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
    CONFIGURED.with(|c| c.borrow_mut().insert(key(hwnd)));
}

/// The App's declaration for this frame; applied now when no handler is
/// running (tests, `flush_all` already ran), else after the outermost one.
pub(super) fn declare(hwnd: HWND, spec: Option<ViewerSurfaceSpec>) {
    resources::set_doc_dir(hwnd, spec.as_ref().and_then(|s| s.doc_dir.clone()));
    resources::set_pdf(hwnd, spec.as_ref().and_then(|s| s.pdf.clone()));
    // No focus event is waiting for the App: this declaration answers
    // every `GotFocus` the host has seen.
    let focus_seen = OUTBOX.with(|q| {
        !q.borrow()
            .iter()
            .any(|(k, e)| *k == key(hwnd) && matches!(e, ViewerEvent::Focus(_)))
    });
    if !CONFIGURED.with(|c| c.borrow().contains(&key(hwnd))) {
        return; // no viewer WebView for this window
    }
    INBOX.with(|m| {
        let mut m = m.borrow_mut();
        let inbox = m.entry(key(hwnd)).or_default();
        inbox.declared = Some(spec);
        inbox.focus_settled |= focus_seen;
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
    // Each pass may queue more (a synchronous completion, a declaration
    // made while a COM call pumped messages); bounded so a misbehaving
    // callback cannot spin forever.
    for _ in 0..16 {
        // Taken out by an outer `flush` whose COM call is pumping messages:
        // leave everything queued, that flush picks it up when it returns.
        if !host_present(hwnd) {
            return;
        }
        // A test holding the controller's result leaves it (and what
        // follows it) queued; the declaration is still applied.
        let held = test_seams::controller_held_next(hwnd);
        let item = if held { None } else { take_internal(hwnd) };
        with_host(hwnd, |h| {
            take_inbox(hwnd, h);
            if let Some(item) = item {
                h.on_internal(item);
            }
            h.apply();
        });
        if held || (!internal_pending(hwnd) && !inbox_pending(hwnd)) {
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

/// `WM_NORIBA_VIEWER`: flush, then hand App-facing events to the handler.
/// While a handler is running (a COM or shell call it made pumps messages)
/// nothing is done here: the host must not be driven inside an `App` borrow,
/// nor the handler entered again. `flush_all`, run once the outermost
/// handler returned, posts the message again.
pub(super) fn on_viewer_message(hwnd: HWND) {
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
    test_seams::clear_hold(hwnd);
    let host = HOSTS.with(|h| h.borrow_mut().remove(&key(hwnd)));
    drop(host); // `ViewerHost::drop` closes the WebView
    CONFIGURED.with(|c| c.borrow_mut().remove(&key(hwnd)));
    INBOX.with(|m| m.borrow_mut().remove(&key(hwnd)));
    DEFERRED.with(|d| d.borrow_mut().retain(|k| *k != key(hwnd)));
    resources::set_doc_dir(hwnd, None);
    resources::set_pdf(hwnd, None);
    drop(take_from_threads(hwnd));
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

/// Before `main` returns (spike 2): close and release every WebView of
/// this thread, then balance `CoInitializeEx`. A WebView still being
/// created is first let finish (for at most `SETTLE_LIMIT`), so its
/// controller can be closed instead of outliving `main`.
pub fn shutdown_all() {
    // A held controller is settled like any other queued one.
    test_seams::clear_holds();
    settle_creations(SETTLE_LIMIT);
    let hosts: Vec<ViewerHost> = HOSTS.with(|h| h.borrow_mut().drain().map(|(_, v)| v).collect());
    drop(hosts);
    let queued: Vec<Internal> =
        INTERNAL.with(|q| q.borrow_mut().drain(..).map(|(_, item)| item).collect());
    close_queued(queued);
    resources::clear_doc_dirs();
    resources::clear_pdf();
    OUTBOX.with(|q| q.borrow_mut().clear());
    INBOX.with(|m| m.borrow_mut().clear());
    CONFIGURED.with(|c| c.borrow_mut().clear());
    DEFERRED.with(|d| d.borrow_mut().clear());
    if COM_INITIALIZED.with(|c| c.replace(false)) {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
}

/// How long `shutdown_all` waits for a WebView that is still being created.
const SETTLE_LIMIT: std::time::Duration = std::time::Duration::from_secs(2);

/// A controller that arrived after its host stopped wanting it (still
/// queued at shutdown) is closed, not just released.
fn close_queued(items: Vec<Internal>) {
    for item in items {
        if let Internal::ControllerCreated(Ok(cc)) = item {
            webview::close_unattached(&cc);
        }
    }
}

fn any_creating() -> bool {
    HOSTS.with(|h| {
        h.borrow()
            .values()
            .any(|host| matches!(host.phase, host::Phase::Creating))
    })
}

/// Pump this thread's messages until no host is creating or `limit`
/// passed, applying the creation's callbacks as they arrive. Runs after the
/// event loop returned, and the App must not run again: posted messages for
/// noriba's own windows are dropped, WebView2's are dispatched, and the
/// handler is suspended throughout, so a message sent to a noriba window
/// (from another thread or process while this pumps, or by a window
/// procedure dispatched here) reaches its window procedure but never the
/// App.
fn settle_creations(limit: std::time::Duration) {
    if any_creating() {
        super::wnd_proc::with_handler_suspended(|| settle_creations_now(limit));
    }
}

fn settle_creations_now(limit: std::time::Duration) {
    use windows::Win32::Graphics::Gdi::ValidateRect;
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
        TranslateMessage, WM_PAINT,
    };
    let deadline = std::time::Instant::now() + limit;
    while any_creating() && std::time::Instant::now() < deadline {
        let hosts: Vec<isize> = HOSTS.with(|h| h.borrow().keys().copied().collect());
        let own = |w: HWND| {
            hosts
                .iter()
                .any(|k| super::modal::is_own_window(HWND(*k as *mut core::ffi::c_void), w))
        };
        // Bounded: a message source that never runs dry cannot hold the exit.
        for _ in 0..256 {
            let mut msg = MSG::default();
            if !unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                break;
            }
            if own(msg.hwnd) {
                if msg.message == WM_PAINT {
                    // Otherwise it is generated again at once.
                    let _ = unsafe { ValidateRect(Some(msg.hwnd), None) };
                }
                continue;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        for k in &hosts {
            flush(HWND(*k as *mut core::ffi::c_void));
        }
        unsafe {
            MsgWaitForMultipleObjects(None, false, 10, QS_ALLINPUT);
        }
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
    if !CONFIGURED.with(|c| c.borrow().contains(&key(hwnd))) {
        return;
    }
    INBOX.with(|m| m.borrow_mut().entry(key(hwnd)).or_default().minimized = Some(minimized));
    // Like `declare`: inside a handler the flush waits for `flush_all`.
    if super::wnd_proc::dispatch_depth() == 0 {
        flush(hwnd);
    }
}

/// The page reported it is ready: resend everything on the next apply.
pub(super) fn page_reset(hwnd: HWND) {
    with_host(hwnd, |h| h.sync.reset());
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_PAINT};

    use super::ViewerEvent;
    use crate::window::test_synth::install_handler_for_test;
    use crate::window::{Window, WindowHandler};

    /// Sends `WM_NORIBA_VIEWER` from inside its paint, as a COM or shell call
    /// made while the App is borrowed can pump one.
    struct Reentrant {
        hwnd: HWND,
        painting: bool,
        nested: usize,
        events: Vec<ViewerEvent>,
    }

    impl WindowHandler for Reentrant {
        fn on_paint(&mut self) {
            self.painting = true;
            unsafe {
                SendMessageW(
                    self.hwnd,
                    super::super::timer::WM_NORIBA_VIEWER,
                    Some(WPARAM(0)),
                    Some(LPARAM(0)),
                );
            }
            self.painting = false;
        }
        fn on_key_down(&mut self, _vk: u32, _mods: u32, _repeat: u16) {}
        fn on_char(&mut self, _ch: u16, _repeat: u16) {}
        fn on_resize(&mut self, _w: u32, _h: u32) {}
        fn on_close_request(&mut self) {}
        fn on_viewer_event(&mut self, ev: ViewerEvent) {
            if self.painting {
                self.nested += 1;
            }
            self.events.push(ev);
        }
    }

    /// While the exit path settles a creation, a message sent to a noriba
    /// window still reaches its window procedure but never the handler (the
    /// App must not run again after the event loop returned).
    #[test]
    fn a_suspended_handler_is_never_called() {
        let window = Window::create_test_with_real_proc().unwrap();
        let mut h = install_handler_for_test(
            window,
            Reentrant {
                hwnd: HWND::default(),
                painting: false,
                nested: 0,
                events: Vec::new(),
            },
        );
        super::send_event(window.hwnd(), ViewerEvent::Focus(true));
        super::super::wnd_proc::with_handler_suspended(|| {
            h.send(WM_PAINT, 0, 0);
            h.pump_all();
        });
        assert!(
            h.handler().events.is_empty(),
            "the handler ran while suspended"
        );
        // Suspension ends with the closure.
        super::send_event(window.hwnd(), ViewerEvent::Focus(false));
        h.pump_all();
        assert_eq!(h.handler().events, vec![ViewerEvent::Focus(false)]);
    }

    /// A `WM_NORIBA_VIEWER` dispatched while a handler runs neither enters
    /// the handler again nor is lost: it is posted again once the outermost
    /// handler returned and delivered then.
    #[test]
    fn a_viewer_message_inside_a_handler_waits_for_the_outermost_one() {
        let window = Window::create_test_with_real_proc().unwrap();
        let mut h = install_handler_for_test(
            window,
            Reentrant {
                hwnd: window.hwnd(),
                painting: false,
                nested: 0,
                events: Vec::new(),
            },
        );
        // Queued as a WebView2 callback would (it also posts a message,
        // which is not pumped before the paint).
        super::send_event(window.hwnd(), ViewerEvent::Focus(true));
        h.send(WM_PAINT, 0, 0);
        assert_eq!(h.handler().nested, 0, "the handler was entered again");
        assert!(h.handler().events.is_empty());
        assert!(
            super::DEFERRED.with(|d| d.borrow().is_empty()),
            "the deferred message was not posted again"
        );
        h.pump_all();
        assert_eq!(h.handler().events, vec![ViewerEvent::Focus(true)]);
        assert_eq!(h.handler().nested, 0);
    }
}
