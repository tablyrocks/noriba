//! Win32 message-loop entry point and the `wnd_proc` dispatcher. Moved out
//! of `platform/windows/mod.rs` verbatim during the v0.4.5 platform split —
//! see that module for `Window` / `WindowHandler`.

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::thread;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, InvalidateRect, ScreenToClient, ValidateRect};
use windows::Win32::UI::Input::Ime::{
    CFS_POINT, COMPOSITIONFORM, GCS_COMPSTR, GCS_RESULTSTR, IMECHARPOSITION, IMR_DOCUMENTFEED,
    IMR_QUERYCHARPOSITION, ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow,
    RECONVERTSTRING,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::Shell::{DragFinish, DragQueryFileW, DragQueryPoint, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetMessageW, GetWindowLongPtrW, HMENU,
    HWND_TOP, IsIconic, KillTimer, MSG, PBT_APMPOWERSTATUSCHANGE, PostQuitMessage, SC_KEYMENU,
    SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, TranslateMessage, WM_ACTIVATE,
    WM_CHAR, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_DPICHANGED, WM_DROPFILES, WM_IME_COMPOSITION,
    WM_IME_ENDCOMPOSITION, WM_IME_REQUEST, WM_IME_STARTCOMPOSITION, WM_INITMENUPOPUP, WM_KEYDOWN,
    WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_MOVE, WM_NCDESTROY,
    WM_PAINT, WM_POWERBROADCAST, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_SIZE,
    WM_SYSCHAR, WM_SYSCOMMAND, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
};

use crate::dispatch::WidgetHitReport;

use super::WindowHandler;
use super::input::{
    MOD_ALT, MouseButton, buttons_from_mk, client_xy, modifiers, mods_from_mk,
    should_release_capture,
};
use super::timer::{
    WAKE_WPARAM_DEFERRED_WAKE, WAKE_WPARAM_EXPLICIT, WM_NORIBA_ANIM_TICK, WM_NORIBA_BLINK,
    WM_NORIBA_DEADLINE, WM_NORIBA_OS_NOTIFY, WM_NORIBA_SYNC_TIMER_ID, WM_NORIBA_TRAY,
    WM_NORIBA_VIEWER, WM_NORIBA_WAKE, anim_tick_thread_body,
};

/// `WM_MOUSELEAVE` (winuser.h); windows-rs puts it in `UI::Controls`, a
/// feature noriba does not otherwise need.
const WM_MOUSELEAVE: u32 = 0x02A3;

thread_local! {
    static CURRENT_HANDLER: RefCell<Option<AtomicPtr<()>>> = const { RefCell::new(None) };
}

/// Point `call_handler` (this thread) and `GWLP_USERDATA` at `ptr`.
pub(super) fn register_handler<H: WindowHandler>(hwnd: HWND, ptr: *mut H) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
    }
    CURRENT_HANDLER.with(|c| {
        *c.borrow_mut() = Some(AtomicPtr::new(ptr as *mut ()));
    });
    // Store a fat pointer-based dispatcher via a per-H shim.
    set_dispatcher::<H>();
}

/// Undo `register_handler` (test harness teardown).
pub(super) fn unregister_handler(hwnd: HWND) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    }
    CURRENT_HANDLER.with(|c| *c.borrow_mut() = None);
    DISPATCHER.with(|d| *d.borrow_mut() = None);
}

/// Whether this thread already has a registered handler.
pub(super) fn handler_installed() -> bool {
    CURRENT_HANDLER.with(|c| c.borrow().is_some())
}

pub fn run_event_loop<H: WindowHandler>(hwnd: HWND, handler: &mut H) -> i32 {
    unsafe {
        let ptr: *mut H = handler;
        register_handler::<H>(hwnd, ptr);
        // Blink-tick thread: sleeps on BLINK_TICK_WAKE until App decides to
        // wake it (via refresh_blink_tick_awake). Boot default is awake so
        // the first frame retains v0.4.6 behavior until App::new decides.
        let hwnd_isize_for_blink = hwnd.0 as isize;
        thread::spawn(move || {
            super::timer::blink_tick_thread_body(hwnd_isize_for_blink);
        });
        // Anim tick thread: mirrors the blink thread but wakes on demand
        // via `set_anim_tick_awake(true)`. Sleeps on a condvar otherwise
        // so it costs nothing while (as in Phase 0) no animation is
        // active.
        let hwnd_isize_for_anim = hwnd.0 as isize;
        thread::spawn(move || {
            anim_tick_thread_body(hwnd_isize_for_anim);
        });
        // v0.5.10: the deadline thread (`deadline.rs`), parked until a
        // `Window::request_frame_at`.
        super::deadline::start();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        msg.wParam.0 as i32
    }
}

// The dispatcher pattern: we cannot go through a `dyn WindowHandler` fat
// pointer easily from within `wnd_proc` because we only stored a thin `*mut ()`
// via SetWindowLongPtrW. We monomorphise a small function per H that recasts
// the raw pointer back to `*mut H` and calls the concrete method.
type DispatchFn = fn(*mut (), DispatchOp) -> Option<(i32, i32, i32, i32)>;

#[derive(Clone)]
#[allow(dead_code)]
pub(super) enum DispatchOp {
    Paint,
    /// `(vk, mods, repeat)`: `repeat` is lParam bits 0-15.
    KeyDown(u32, u32, u16),
    /// `(unit, repeat)`.
    Char(u16, u16),
    Resize(u32, u32),
    CloseRequest,
    ImeQueryPos,
    BlinkTick,
    AnimTick,
    /// v0.5.10: `WM_NORIBA_DEADLINE`.
    Deadline,
    Wheel {
        delta_raw: i32,
        x: i32,
        y: i32,
        mods: u32,
    },
    MouseDown(MouseButton, i32, i32, u32),
    MouseMove {
        x: i32,
        y: i32,
        buttons: u32,
        mods: u32,
    },
    MouseUp(MouseButton, i32, i32),
    MouseLeave,
    DropFiles {
        paths: Vec<PathBuf>,
        x: i32,
        y: i32,
    },
    /// See `WindowHandler::on_widget_click` — not yet constructed
    /// anywhere; `Runner::on_mouse_down` drives the hit-test →
    /// dispatch chain directly instead (P3 Task 7).
    #[allow(dead_code)]
    WidgetClick(WidgetHitReport),
    DpiChanged(f32, (i32, i32, i32, i32)),
    SettingsWheelChanged,
    ImeStart,
    // TODO(P3): remove — superseded by `WidgetImeComposition`, kept per
    // plan-mandated deferred cleanup (no production call site constructs
    // this anymore, but the legacy `WindowHandler::on_ime_composition`
    // path stays declared until P3 removes it).
    #[allow(dead_code)]
    ImeComposition {
        text: String,
        attrs: Vec<u8>,
        cursor_wchar: usize,
    },
    /// IME composition update. Unlike the legacy `ImeComposition`
    /// variant, focus resolution is the handler's job: the wnd_proc has
    /// no notion of which widget is focused, so `widget_id` is
    /// deliberately NOT carried on the wire — the handler reads
    /// `AppState::focused_widget` itself (spec §3.5) and routes the
    /// update to the terminal or a modal's `TextField` accordingly.
    WidgetImeComposition {
        text: String,
        attrs: Vec<u8>,
        /// Raw `GCS_COMPCLAUSE` offsets; empty when the IME reports none.
        /// Validated by `App` (`CompositionState::with_clauses`).
        clauses: Vec<u32>,
        cursor_wchar: usize,
    },
    ImeResult {
        text: String,
    },
    ImeEnd,
    ImeQueryCharPos {
        char_pos: u32,
    },
    ImeDocumentFeed,
    Move(i32, i32),
    SysKeyDown {
        vk: u32,
        mods: u32,
        repeat: u16,
    },
    SysChar(u16),
    KeyUp {
        vk: u32,
    },
    // v0.4.7: focus / minimize / restore / power-source events.
    Activate(bool),
    Minimize,
    Restore,
    PowerChange,
    // v0.4.19: native modal windows (`modal.rs`).
    /// `WM_PAINT` on the modal window at this stack index.
    ModalPaint(usize),
    /// `WM_CLOSE` on the modal window at this stack index.
    ModalClose(usize),
    /// Native modal windows were created / destroyed, or one changed DPI.
    ModalSurfacesChanged,
    // v0.4.24: the menu bar (`menu.rs`).
    /// `WM_COMMAND` from a menu item.
    MenuCommand(isize),
    /// `WM_INITMENUPOPUP` asks whether one item is enabled; answered as
    /// `Some(..)` for enabled, `None` for greyed.
    MenuItemEnabled(isize),
    /// v0.5.0: an App-facing result of the viewer WebView2.
    Viewer(super::viewer::ViewerEvent),
    /// v0.5.2: a toast of this terminal was clicked.
    OsNotificationClicked(crate::state::ids::TerminalId),
    /// #144: the tray icon or its popup reported an input.
    StatusItem(crate::status_item::StatusItemInput),
    /// #144: `WM_PAINT` on the tray popup window.
    StatusPopupPaint,
    /// #158: `WM_SETTINGCHANGE` for `"ImmersiveColorSet"` (light / dark mode changed).
    OsAppearanceChanged,
}

thread_local! {
    static DISPATCHER: RefCell<Option<DispatchFn>> = const { RefCell::new(None) };
}

// Holds the result of `WindowHandler::on_ime_document_feed` between the
// dispatcher call and the `WM_IME_REQUEST` handler reading it back.
// `DispatchFn` can only return the fixed `(i32, i32, i32, i32)` tuple
// shape the other IME ops use, so the `String` travels via this
// thread_local instead — safe because both the write (dispatcher arm)
// and the read (wnd_proc) happen synchronously on the UI thread within
// the same `call_handler` call.
thread_local! {
    static IME_LAST_DOC_FEED: RefCell<Option<String>> = const { RefCell::new(None) };
}

fn set_dispatcher<H: WindowHandler>() {
    fn dispatch<H: WindowHandler>(ptr: *mut (), op: DispatchOp) -> Option<(i32, i32, i32, i32)> {
        // SAFETY: `ptr` came from `register_handler` (run_event_loop's `&mut H`,
        // or a test harness's boxed handler) and stays valid until it is
        // unregistered.
        let h = unsafe { &mut *(ptr as *mut H) };
        match op {
            DispatchOp::Paint => {
                h.on_paint();
                None
            }
            DispatchOp::KeyDown(vk, mods, repeat) => {
                h.on_key_down(vk, mods, repeat);
                None
            }
            DispatchOp::Char(ch, repeat) => {
                h.on_char(ch, repeat);
                None
            }
            DispatchOp::Resize(w, ht) => {
                h.on_resize(w, ht);
                None
            }
            DispatchOp::CloseRequest => {
                h.on_close_request();
                None
            }
            DispatchOp::ImeQueryPos => h.on_ime_query_pos().map(|(x, y)| (x, y, 0, 0)),
            DispatchOp::BlinkTick => {
                h.on_blink_tick();
                None
            }
            DispatchOp::AnimTick => {
                h.on_anim_tick();
                None
            }
            DispatchOp::Deadline => {
                h.on_deadline();
                None
            }
            DispatchOp::Wheel {
                delta_raw,
                x,
                y,
                mods,
            } => {
                h.on_wheel(delta_raw, x, y, mods);
                None
            }
            DispatchOp::MouseDown(button, x, y, mods) => {
                h.on_mouse_down(button, x, y, mods);
                None
            }
            DispatchOp::MouseMove {
                x,
                y,
                buttons,
                mods,
            } => {
                h.on_mouse_move(x, y, buttons, mods);
                None
            }
            DispatchOp::MouseUp(button, x, y) => {
                h.on_mouse_up(button, x, y);
                None
            }
            DispatchOp::MouseLeave => {
                h.on_mouse_leave();
                None
            }
            DispatchOp::DropFiles { paths, x, y } => {
                h.on_drop_files(paths, x, y);
                None
            }
            DispatchOp::WidgetClick(hit) => {
                h.on_widget_click(hit);
                None
            }
            DispatchOp::DpiChanged(scale, rect) => {
                h.on_dpi_changed(scale, rect);
                None
            }
            DispatchOp::SettingsWheelChanged => {
                h.on_settings_wheel_changed();
                None
            }
            DispatchOp::ImeStart => {
                h.on_ime_start();
                None
            }
            DispatchOp::ImeComposition {
                text,
                attrs,
                cursor_wchar,
            } => {
                h.on_ime_composition(text, attrs, cursor_wchar);
                None
            }
            DispatchOp::WidgetImeComposition {
                text,
                attrs,
                clauses,
                cursor_wchar,
            } => {
                h.on_widget_ime_composition(text, attrs, clauses, cursor_wchar);
                None
            }
            DispatchOp::ImeResult { text } => {
                h.on_ime_result(text);
                None
            }
            DispatchOp::ImeEnd => {
                h.on_ime_end();
                None
            }
            DispatchOp::ImeQueryCharPos { char_pos } => h.on_ime_query_char_pos(char_pos),
            DispatchOp::ImeDocumentFeed => {
                let ctx = h.on_ime_document_feed();
                IME_LAST_DOC_FEED.with(|slot| *slot.borrow_mut() = ctx);
                None
            }
            DispatchOp::Move(x, y) => {
                h.on_window_move(x, y);
                None
            }
            DispatchOp::SysKeyDown { vk, mods, repeat } => {
                h.on_sys_key_down(vk, mods, repeat);
                None
            }
            DispatchOp::SysChar(ch) => {
                h.on_sys_char(ch);
                None
            }
            DispatchOp::KeyUp { vk } => {
                h.on_key_up(vk);
                None
            }
            DispatchOp::Activate(active) => {
                h.on_activate(active);
                None
            }
            DispatchOp::Minimize => {
                h.on_minimize();
                None
            }
            DispatchOp::Restore => {
                h.on_restore();
                None
            }
            DispatchOp::PowerChange => {
                h.on_power_change();
                None
            }
            DispatchOp::ModalPaint(index) => {
                h.on_modal_paint(index);
                None
            }
            DispatchOp::ModalClose(index) => {
                h.on_modal_close_request(index);
                None
            }
            DispatchOp::ModalSurfacesChanged => {
                h.on_modal_surfaces_changed();
                None
            }
            DispatchOp::MenuCommand(tag) => {
                h.on_menu_command(tag);
                None
            }
            DispatchOp::MenuItemEnabled(tag) => h.on_menu_item_enabled(tag).then_some((1, 0, 0, 0)),
            DispatchOp::Viewer(ev) => {
                h.on_viewer_event(ev);
                None
            }
            DispatchOp::OsNotificationClicked(tid) => {
                h.on_os_notification_clicked(tid);
                None
            }
            DispatchOp::StatusItem(input) => {
                h.on_status_item_input(input);
                None
            }
            DispatchOp::StatusPopupPaint => {
                h.on_status_popup_paint();
                None
            }
            DispatchOp::OsAppearanceChanged => {
                h.on_os_appearance_changed();
                None
            }
        }
    }
    DISPATCHER.with(|d| {
        *d.borrow_mut() = Some(dispatch::<H> as DispatchFn);
    });
}

thread_local! {
    /// How many `call_handler` calls are on this thread's stack.
    static DISPATCH_DEPTH: Cell<usize> = const { Cell::new(0) };
}

/// Nesting depth of `call_handler` on this thread: 0 means no handler
/// borrow is alive.
pub(super) fn dispatch_depth() -> usize {
    DISPATCH_DEPTH.get()
}

/// Counts one `call_handler` on the stack; the decrement survives a panic.
struct DepthGuard;

impl DepthGuard {
    fn enter() -> Self {
        DISPATCH_DEPTH.set(DISPATCH_DEPTH.get() + 1);
        Self
    }
}

impl Drop for DepthGuard {
    fn drop(&mut self) {
        DISPATCH_DEPTH.set(DISPATCH_DEPTH.get() - 1);
    }
}

thread_local! {
    /// The handler is not called (see `with_handler_suspended`).
    static HANDLER_SUSPENDED: Cell<bool> = const { Cell::new(false) };
}

/// Run `f` with the handler unreachable: every `call_handler` (from any
/// window procedure of this thread, e.g. a message another thread or
/// process sends while `f` pumps) returns `None` without calling it. For
/// the exit path, where the App must not run again (`viewer::shutdown_all`).
pub(super) fn with_handler_suspended<R>(f: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            HANDLER_SUSPENDED.set(self.0);
        }
    }
    let _restore = Restore(HANDLER_SUSPENDED.replace(true));
    f()
}

pub(super) fn call_handler(op: DispatchOp) -> Option<(i32, i32, i32, i32)> {
    if HANDLER_SUSPENDED.get() {
        return None;
    }
    let depth = DepthGuard::enter();
    let result = CURRENT_HANDLER.with(|slot| {
        if let Some(ap) = slot.borrow().as_ref() {
            let raw = ap.load(Ordering::Acquire);
            if !raw.is_null() {
                return DISPATCHER.with(|d| match *d.borrow() {
                    Some(f) => f(raw, op),
                    _ => None,
                });
            }
        }
        None
    });
    drop(depth);
    // v0.4.19: apply the native modal windows the handler asked for, now
    // that its `&mut` is gone (see `modal.rs`).
    if DISPATCH_DEPTH.get() == 0 {
        super::appearance::flush();
        super::modal::flush_all(true);
        super::viewer::flush_all();
        // v0.5.2: WinRT toast calls can pump messages and re-enter App, so
        // they run here, outside any `&mut App`.
        super::os_notify::flush();
        // #144: `Shell_NotifyIconW` waits on Explorer, so it runs outside the borrow too.
        super::status_item::flush();
    }
    result
}

/// Ask the handler for the current caret position and pin the IME
/// composition window there. Safe to call from any IME message; a no-op
/// when the handler declines to supply a position or the IME context is
/// unavailable.
unsafe fn set_ime_composition_pos(hwnd: HWND) {
    unsafe {
        let Some((x, y, _, _)) = call_handler(DispatchOp::ImeQueryPos) else {
            return;
        };
        let himc = ImmGetContext(hwnd);
        if himc.is_invalid() {
            return;
        }
        let form = COMPOSITIONFORM {
            dwStyle: CFS_POINT,
            ptCurrentPos: POINT { x, y },
            rcArea: RECT::default(),
        };
        let _ = ImmSetCompositionWindow(himc, &form);
        let _ = ImmReleaseContext(hwnd, himc);
    }
}

/// The repeat count of `WM_KEYDOWN` / `WM_SYSKEYDOWN` / `WM_CHAR` (lParam
/// bits 0-15): auto-repeats Windows coalesced while the queue was busy.
fn repeat_count(lparam: LPARAM) -> u16 {
    (lparam.0 & 0xFFFF) as u16
}

/// `VK_CONTROL` / `VK_LCONTROL` / `VK_RCONTROL`.
pub(super) fn is_ctrl_vk(vk: u32) -> bool {
    matches!(vk, 0x11 | 0xA2 | 0xA3)
}

pub(super) unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let _ = GetWindowLongPtrW(hwnd, GWLP_USERDATA); // kept for symmetry / future use
        match msg {
            WM_PAINT => {
                call_handler(DispatchOp::Paint);
                // Validate the update region so Windows stops dispatching WM_PAINT.
                // Direct2D / SwapChain Present does not clear the GDI update region;
                // without ValidateRect, the message loop spins continuously at 100% core load.
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }
            WM_KEYDOWN => {
                call_handler(DispatchOp::KeyDown(
                    wparam.0 as u32,
                    modifiers(),
                    repeat_count(lparam),
                ));
                LRESULT(0)
            }
            WM_CHAR => {
                call_handler(DispatchOp::Char(wparam.0 as u16, repeat_count(lparam)));
                LRESULT(0)
            }
            WM_SIZE => {
                use windows::Win32::UI::WindowsAndMessaging::{
                    SIZE_MAXIMIZED, SIZE_MINIMIZED, SIZE_RESTORED,
                };
                let size_kind = wparam.0 as u32;
                match size_kind {
                    x if x == SIZE_MINIMIZED => {
                        super::viewer::set_minimized(hwnd, true);
                        call_handler(DispatchOp::Minimize);
                        // Existing behavior: App::resize early-returns on 0x0 so no need to skip the Resize dispatch.
                    }
                    x if x == SIZE_RESTORED || x == SIZE_MAXIMIZED => {
                        super::viewer::set_minimized(hwnd, false);
                        call_handler(DispatchOp::Restore);
                    }
                    _ => {}
                }
                let w = (lparam.0 as u32) & 0xffff;
                let h = ((lparam.0 as u32) >> 16) & 0xffff;
                call_handler(DispatchOp::Resize(w, h));
                LRESULT(0)
            }
            WM_ACTIVATE => {
                // wparam LOWORD is WA_INACTIVE(0) / WA_ACTIVE(1) / WA_CLICKACTIVE(2).
                // WA_CLICKACTIVE MUST map to focused=true (spec Review Focus #1).
                let low = (wparam.0 as u32) & 0xFFFF;
                let active = super::wm_activate_lowparam_is_active(low);
                // v0.4.19: losing activation to noriba's own modal window
                // keeps the app focused; the modal reports when focus
                // really leaves (`modal.rs`).
                let other = HWND(lparam.0 as *mut core::ffi::c_void);
                if !active && super::modal::is_own_window(hwnd, other) {
                    return LRESULT(0);
                }
                call_handler(DispatchOp::Activate(active));
                LRESULT(0)
            }
            WM_POWERBROADCAST => {
                if wparam.0 as u32 == PBT_APMPOWERSTATUSCHANGE {
                    call_handler(DispatchOp::PowerChange);
                }
                LRESULT(1) // MS docs: return TRUE for handled power broadcasts
            }
            WM_MOVE => {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                call_handler(DispatchOp::Move(x, y));
                LRESULT(0)
            }
            m if m == WM_NORIBA_WAKE => {
                // #148: `request_frame_after_render` posts an explicit request,
                // `request_wake_frame` a wake marked here; the `WakeFn` (which
                // marks its wake itself) and `wake_reader` post 0.
                match wparam.0 {
                    WAKE_WPARAM_EXPLICIT => super::frame_flags::of(hwnd).note_explicit(),
                    WAKE_WPARAM_DEFERRED_WAKE => super::frame_flags::of(hwnd).note_wake(),
                    _ => {}
                }
                // Fresh PTY output landed on a background thread. Normally we
                // just mark the client area dirty and let Windows dispatch a
                // WM_PAINT; App::render's Phase A then pumps the pending
                // bytes and drives the OSC 133 / bell / crash notification
                // pipelines.
                //
                // An iconic window's client area is 0×0, so
                // `InvalidateRect(hwnd, NULL, FALSE)` adds an empty rect to
                // the update region and WM_PAINT never fires (v0.4.7 QA-6).
                // That silently strands the notification pipeline: taskbar
                // flashes for long-command completions and dead-session
                // reaping don't happen until the user restores the window.
                // Dispatch a paint op directly in that case — Gate 1 inside
                // App::render still skips Phase B, so no GPU work happens.
                if IsIconic(hwnd).as_bool() {
                    call_handler(DispatchOp::Paint);
                } else {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            m if m == WM_NORIBA_VIEWER => {
                super::viewer::on_viewer_message(hwnd);
                LRESULT(0)
            }
            m if m == WM_NORIBA_OS_NOTIFY => {
                for id in super::os_notify::take_clicked() {
                    match uuid::Uuid::parse_str(&id) {
                        Ok(u) => {
                            call_handler(DispatchOp::OsNotificationClicked(
                                crate::state::ids::TerminalId::from_uuid(u),
                            ));
                        }
                        Err(_) => tracing::debug!(%id, "OS notification click with a bad id"),
                    }
                }
                LRESULT(0)
            }
            m if m == WM_NORIBA_BLINK => {
                // Cursor blink tick, posted from the blink thread. Hand off to
                // the handler so it can flip its blink phase and invalidate the
                // client area; steady-cursor handlers are free to ignore it
                // (`on_blink_tick` defaults to a no-op).
                call_handler(DispatchOp::BlinkTick);
                LRESULT(0)
            }
            m if m == WM_NORIBA_ANIM_TICK => {
                // Same pattern as WM_NORIBA_BLINK — the background tick
                // thread posted this because an animation is active.
                // Bounce to the handler; it will invalidate to schedule
                // the next paint.
                call_handler(DispatchOp::AnimTick);
                LRESULT(0)
            }
            m if m == WM_NORIBA_DEADLINE => {
                call_handler(DispatchOp::Deadline);
                LRESULT(0)
            }
            m if m == WM_NORIBA_TRAY => {
                if let Some(input) = super::status_item::tray_input(lparam) {
                    call_handler(DispatchOp::StatusItem(input));
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                // Deliver the raw signed 16-bit wheel delta unchanged — the
                // accumulator on the App side (via `wheel::accumulate_wheel`)
                // decides when the sum crosses a WHEEL_DELTA threshold. This
                // is what lets Precision Touchpad's small-and-frequent deltas
                // (typically 15-60 units) contribute to scrolling instead of
                // being truncated to zero by a `raw / WHEEL_DELTA` pre-division.
                let delta_raw = ((wparam.0 >> 16) as u16) as i16 as i32;
                // The low word carries the MK_ flags including MK_SHIFT / MK_CONTROL.
                let mk = wparam.0 as u32 & 0xFFFF;
                let mods = mods_from_mk(mk);
                // WM_MOUSEWHEEL delivers *screen* coordinates in lparam; convert
                // to client so the caller can reuse pixel_to_cell_math directly.
                let mut pt = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                let _ = ScreenToClient(hwnd, &mut pt);
                if delta_raw != 0 {
                    call_handler(DispatchOp::Wheel {
                        delta_raw,
                        x: pt.x,
                        y: pt.y,
                        mods,
                    });
                }
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = client_xy(lparam);
                // Capture the mouse for the drag so WM_MOUSEMOVE keeps firing
                // even after the cursor exits the window (a selection that
                // extends past the client edge must not silently freeze).
                let _ = SetCapture(hwnd);
                call_handler(DispatchOp::MouseDown(MouseButton::Left, x, y, modifiers()));
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = client_xy(lparam);
                let mk = wparam.0 as u32;
                let buttons = buttons_from_mk(mk);
                let mods = mods_from_mk(mk);
                super::leave_tracking::on_move(hwnd);
                call_handler(DispatchOp::MouseMove {
                    x,
                    y,
                    buttons,
                    mods,
                });
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = client_xy(lparam);
                if should_release_capture(wparam.0 as u32) {
                    let _ = ReleaseCapture();
                    super::leave_tracking::on_capture_released(hwnd);
                }
                call_handler(DispatchOp::MouseUp(MouseButton::Left, x, y));
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                // Armed by `leave_tracking` on main-window moves (#3) and by
                // `viewer::input::send` over the page (v0.5.0). The leave
                // `SetCapture` causes during a drag is not a real one.
                if super::leave_tracking::on_leave(hwnd) {
                    call_handler(DispatchOp::MouseLeave);
                }
                LRESULT(0)
            }
            WM_RBUTTONDOWN => {
                let (x, y) = client_xy(lparam);
                // v0.4.15: the right button shares the drag capture with the
                // left one (right-drag motion to mouse apps).
                let _ = SetCapture(hwnd);
                call_handler(DispatchOp::MouseDown(MouseButton::Right, x, y, modifiers()));
                LRESULT(0)
            }
            WM_RBUTTONUP => {
                let (x, y) = client_xy(lparam);
                if should_release_capture(wparam.0 as u32) {
                    let _ = ReleaseCapture();
                    super::leave_tracking::on_capture_released(hwnd);
                }
                call_handler(DispatchOp::MouseUp(MouseButton::Right, x, y));
                LRESULT(0)
            }
            WM_DROPFILES => {
                let hdrop = HDROP(wparam.0 as *mut _);
                // 1st query: 0xFFFFFFFF (== u32::MAX) -> total file count.
                let count = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
                let mut paths: Vec<PathBuf> = Vec::with_capacity(count as usize);
                for i in 0..count {
                    // 2nd query with None buffer -> required wchar count
                    // (NUL char excluded). +1 for the terminator.
                    let needed = DragQueryFileW(hdrop, i, None);
                    let mut buf = vec![0u16; needed as usize + 1];
                    let copied = DragQueryFileW(hdrop, i, Some(&mut buf));
                    if copied > 0 {
                        buf.truncate(copied as usize);
                        paths.push(PathBuf::from(OsString::from_wide(&buf)));
                    }
                }
                let mut pt = POINT::default();
                let _ = DragQueryPoint(hdrop, &mut pt); // client-area coords
                DragFinish(hdrop); // MUST come before call_handler for leak safety
                if !paths.is_empty() {
                    call_handler(DispatchOp::DropFiles {
                        paths,
                        x: pt.x,
                        y: pt.y,
                    });
                }
                LRESULT(0)
            }
            WM_TIMER => {
                if wparam.0 == WM_NORIBA_SYNC_TIMER_ID {
                    // Timer expired — kill it so it doesn't repeat, then request
                    // a repaint. If the terminal is still in sync, App::render
                    // will skip again and re-arm.
                    let _ = KillTimer(Some(hwnd), WM_NORIBA_SYNC_TIMER_ID);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            WM_DPICHANGED => {
                // The window has crossed onto a monitor with a different DPI
                // (or the current one's DPI was changed in Settings). WPARAM's
                // LOWORD carries the new X-axis DPI and HIWORD the Y-axis DPI;
                // Windows guarantees the two match for a single monitor.
                // LPARAM points at a RECT the OS wants the window to snap to
                // — apply it via SetWindowPos so the physical size on the new
                // monitor matches the old one, then hand the scale + rect to
                // the handler so it can rebuild any DPI-dependent state
                // (glyph metrics, cached device-independent-pixel sizes, ...).
                let dpi_x = (wparam.0 & 0xffff) as u32;
                let rect_ptr = lparam.0 as *const RECT;
                let (rect, scale) = if rect_ptr.is_null() {
                    (RECT::default(), 1.0)
                } else {
                    let r = *rect_ptr;
                    (r, dpi_x as f32 / 96.0)
                };
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOP),
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
                call_handler(DispatchOp::DpiChanged(
                    scale,
                    (rect.left, rect.top, rect.right, rect.bottom),
                ));
                LRESULT(0)
            }
            WM_SETTINGCHANGE => {
                // wParam carries the SPI_* action id; SPI_SETWHEELSCROLLLINES
                // (0x0069) fires when the user changes "Roll the mouse wheel
                // to scroll" in Settings. Other actions (theme, keyboard
                // layout, ...) reach this handler too — filter narrowly so we
                // do not re-read the setting on every unrelated broadcast.
                const SPI_SETWHEELSCROLLLINES: u32 = 0x0069;
                if wparam.0 as u32 == SPI_SETWHEELSCROLLLINES {
                    call_handler(DispatchOp::SettingsWheelChanged);
                }
                // #158: lParam names "ImmersiveColorSet" when the light / dark mode changes.
                // SAFETY: WM_SETTINGCHANGE's lParam is null or a NUL-terminated wide string.
                if super::taskbar_theme::names_immersive_color_set(lparam) {
                    call_handler(DispatchOp::OsAppearanceChanged);
                    // Redrawn here, not through App: a suspended handler drops the dispatch.
                    super::status_item::recolor();
                }
                LRESULT(0)
            }
            WM_IME_STARTCOMPOSITION => {
                // Suppress the default composition window so we can render
                // the preedit ourselves in-place at the terminal cursor.
                // The IME's internal state and candidate list still work —
                // proven by the spike Mode 2 test (spike doc §Q3/Q4).
                call_handler(DispatchOp::ImeStart);
                set_ime_composition_pos(hwnd);
                LRESULT(0)
            }
            WM_IME_COMPOSITION => {
                let flags = lparam.0 as u32;
                // Commit path: GCS_RESULTSTR arrives when the user confirms
                // (Enter or by clicking a candidate). Forward the string to
                // the shell and let the handler clear its state.
                if flags & GCS_RESULTSTR.0 != 0
                    && let Some(buf) = super::ime_reader::with_reader(|r| {
                        r.composition_string(hwnd, super::ime_reader::ImeStringKind::Result)
                    })
                {
                    let text = String::from_utf16_lossy(&buf);
                    call_handler(DispatchOp::ImeResult { text });
                }
                // Preview path: GCS_COMPSTR arrives on every keystroke while
                // the composition is active. Fetch the string + attrs +
                // cursor and hand them to the handler; renderer overlays on
                // top of the grid at the cursor cell.
                if flags & GCS_COMPSTR.0 != 0 {
                    let (text, attrs, clauses, cursor_wchar) =
                        super::ime_reader::with_reader(|r| {
                            (
                                r.composition_string(
                                    hwnd,
                                    super::ime_reader::ImeStringKind::Composition,
                                )
                                .map(|buf| String::from_utf16_lossy(&buf))
                                .unwrap_or_default(),
                                r.composition_attrs(hwnd),
                                r.composition_clauses(hwnd),
                                r.cursor_wchar(hwnd),
                            )
                        });
                    // Focus resolution happens on the handler side (see
                    // `WindowHandler::on_widget_ime_composition`) via
                    // `AppState::focused_widget` — the wnd_proc itself has
                    // no notion of which widget is focused.
                    call_handler(DispatchOp::WidgetImeComposition {
                        text,
                        attrs,
                        clauses,
                        cursor_wchar,
                    });
                }
                // Re-anchor the (now-hidden) composition window so any
                // IME-drawn UI (candidate list, ATOK suggestion popup) still
                // knows where the caret is.
                set_ime_composition_pos(hwnd);
                LRESULT(0)
            }
            WM_IME_ENDCOMPOSITION => {
                call_handler(DispatchOp::ImeEnd);
                LRESULT(0)
            }
            WM_IME_REQUEST => {
                let imr = wparam.0 as u32;
                // IMR_QUERYCHARPOSITION: the IME uses this to place its
                // candidate list under the preedit character the user is
                // composing. Returning the cursor + cell metrics keeps ATOK /
                // MS-IME / Google 日本語 popups anchored at the right column
                // instead of the OS default (0,0 in client area, which slid
                // the popup off to the top-left corner).
                if imr == IMR_QUERYCHARPOSITION && lparam.0 != 0 {
                    let icp = lparam.0 as *mut IMECHARPOSITION;
                    let char_pos = (*icp).dwCharPos;
                    if let Some((x, y, _cell_w, cell_h)) =
                        call_handler(DispatchOp::ImeQueryCharPos { char_pos })
                    {
                        // IMECHARPOSITION.pt is screen coordinates (per
                        // Chromium/Firefox/Windows Terminal IME handling), not
                        // client coordinates — without this conversion the
                        // candidate list popup lands near the top-left of the
                        // display instead of under the preedit character.
                        let mut pt = POINT { x, y };
                        let _ = ClientToScreen(hwnd, &mut pt);
                        (*icp).pt = pt;
                        (*icp).cLineHeight = cell_h as u32;
                        return LRESULT(1);
                    }
                }
                // ATOK's 推測変換 (predictive conversion) asks for the current
                // line's surrounding text via IMR_DOCUMENTFEED so it can offer
                // predictions before the user has typed anything. The IME
                // queries twice: first with lparam == 0 to learn the required
                // buffer size, then with a real RECONVERTSTRING buffer to fill.
                if imr == IMR_DOCUMENTFEED {
                    call_handler(DispatchOp::ImeDocumentFeed);
                    let ctx = IME_LAST_DOC_FEED.with(|slot| slot.borrow_mut().take());
                    let Some(text) = ctx else {
                        return DefWindowProcW(hwnd, msg, wparam, lparam);
                    };
                    // UTF-16 encode. RECONVERTSTRING is followed by the string
                    // data at offset dwStrOffset (from the struct start).
                    let utf16: Vec<u16> = text.encode_utf16().collect();
                    let struct_size = std::mem::size_of::<RECONVERTSTRING>() as u32;
                    let str_bytes = (utf16.len() * 2) as u32;
                    let total = struct_size + str_bytes;
                    if lparam.0 == 0 {
                        // Size query — return required byte count.
                        return LRESULT(total as isize);
                    }
                    let rc = lparam.0 as *mut RECONVERTSTRING;
                    (*rc).dwSize = total;
                    (*rc).dwVersion = 0;
                    (*rc).dwStrLen = utf16.len() as u32;
                    (*rc).dwStrOffset = struct_size;
                    (*rc).dwCompStrLen = 0;
                    (*rc).dwCompStrOffset = struct_size;
                    (*rc).dwTargetStrLen = 0;
                    (*rc).dwTargetStrOffset = struct_size;
                    // Copy the UTF-16 string bytes right after the struct.
                    let dst = (rc as *mut u8).add(struct_size as usize) as *mut u16;
                    std::ptr::copy_nonoverlapping(utf16.as_ptr(), dst, utf16.len());
                    return LRESULT(total as isize);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_CLOSE => {
                // The handler decides whether to quit (zero live terminals)
                // or push an `ExitApp` confirmation modal — no unilateral
                // `PostQuitMessage` here (Task 21).
                call_handler(DispatchOp::CloseRequest);
                LRESULT(0)
            }
            WM_NCDESTROY => {
                super::viewer::shutdown(hwnd);
                super::viewer_slots::remove(hwnd);
                super::frame_flags::remove(hwnd);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_SYSKEYDOWN => {
                // Alt+X delivers here (Windows steers WM_KEYDOWN to WM_SYSKEYDOWN
                // whenever Alt is down). Route to `on_sys_key_down` so shortcut.rs
                // can pick up Alt-modified keys; return 0 to prevent DefWindowProc
                // from re-triggering the menu-focus dance and stealing keys.
                let vk = wparam.0 as u32;
                // MOD_ALT bit: WM_SYSKEYDOWN's context code (bit 29 of lparam) is
                // always 1 while Alt is held, so treat that as authoritative.
                let alt_held = (lparam.0 as u32 >> 29) & 1 != 0;
                // Alt+numpad character entry (Alt+0233) with NumLock off:
                // the digits arrive as navigation keys without the
                // extended-key bit (lParam bit 24). They must not reach the
                // shell as Alt+arrow sequences; the composed character comes
                // as WM_CHAR once Alt is released.
                let extended = (lparam.0 as u32 >> 24) & 1 != 0;
                if alt_held && !extended && matches!(vk, 0x0C | 0x21..=0x28 | 0x2D | 0x2E) {
                    return LRESULT(0);
                }
                let mods = modifiers() | if alt_held { MOD_ALT } else { 0 };
                call_handler(DispatchOp::SysKeyDown {
                    vk,
                    mods,
                    repeat: repeat_count(lparam),
                });
                // Alt+F4 must still terminate the app — let DefWindowProc handle VK_F4
                // (it emits WM_CLOSE, which our existing wnd_proc arm consumes).
                if vk == 0x73
                /* VK_F4 */
                {
                    return DefWindowProcW(hwnd, msg, wparam, lparam);
                }
                LRESULT(0)
            }
            WM_SYSCHAR => {
                // The character of an Alt+key. Consumed so DefWindowProc
                // does not turn it into a menu mnemonic (SC_KEYMENU).
                call_handler(DispatchOp::SysChar(wparam.0 as u16));
                LRESULT(0)
            }
            WM_SYSKEYUP if is_ctrl_vk(wparam.0 as u32) => {
                // #3: a Ctrl release with Alt (or AltGr) held is still a
                // modifier change; the default handling (menu) is kept.
                call_handler(DispatchOp::KeyUp {
                    vk: wparam.0 as u32,
                });
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_KEYUP => {
                let vk = wparam.0 as u32;
                call_handler(DispatchOp::KeyUp { vk });
                // Return 0 to consume. DefWindowProc's WM_KEYUP handling is only for
                // menu accelerators, which noriba doesn't use.
                LRESULT(0)
            }
            WM_COMMAND if (wparam.0 >> 16) & 0xFFFF == 0 && lparam.0 == 0 => {
                // v0.4.24: a menu bar click (HIWORD 0, no control). Accelerator
                // (HIWORD 1) and control notifications are not noriba's.
                call_handler(DispatchOp::MenuCommand((wparam.0 & 0xFFFF) as isize));
                LRESULT(0)
            }
            WM_INITMENUPOPUP if (lparam.0 >> 16) & 0xFFFF == 0 => {
                // v0.4.24: grey what App says cannot run. HIWORD(lparam) = 1 is
                // the system menu, which DefWindowProc keeps managing.
                let popup = HMENU(wparam.0 as *mut _);
                super::menu::refresh_popup(popup, |tag| {
                    call_handler(DispatchOp::MenuItemEnabled(tag)).is_some()
                });
                LRESULT(0)
            }
            WM_SYSCOMMAND => {
                // Swallow SC_KEYMENU: a bare Alt press+release, Alt+Space and
                // F10 must never open the menu bar or the system menu (the
                // keyboard belongs to the shell, v0.4.22 / v0.4.24 spec §3.3).
                // A mouse click on the menu bar arrives as SC_MOUSEMENU and
                // falls through to DefWindowProc, which opens the menu.
                if (wparam.0 & 0xFFF0) == SC_KEYMENU as usize {
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            // v0.4.21: a second noriba asked this (primary) instance to
            // come forward.
            // `RegisterWindowMessageW` returns 0 on failure; never match WM_NULL.
            m if m != 0 && m == super::single_instance::activate_message() => {
                super::single_instance::bring_to_front(hwnd);
                LRESULT(0)
            }
            // #144: Explorer restarted; the notification-area icon must be added again.
            m if m != 0 && m == super::status_item::taskbar_created_message() => {
                super::status_item::recreate();
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
