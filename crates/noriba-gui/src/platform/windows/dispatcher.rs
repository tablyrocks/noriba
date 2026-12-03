//! Monomorphized handler dispatcher trampoline and depth guard.
//! Moved out of `wnd_proc.rs` under the ~1,000-line guideline (#77, #108).

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicPtr, Ordering};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GWLP_USERDATA, SetWindowLongPtrW};

use crate::dispatch::WidgetHitReport;

use super::WindowHandler;
use super::input::MouseButton;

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
    /// #230: `WM_MOUSEHWHEEL`, client coordinates.
    HWheel {
        delta_raw: i32,
        x: i32,
        y: i32,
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
    /// A UTF-16 unit and the message's repeat count.
    SysChar(u16, u16),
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
    /// #169: an App-facing result of a browser WebView2 (`tid`, the page's
    /// generation, what happened).
    Browser(
        crate::state::ids::TerminalId,
        u64,
        crate::browser::event::BrowserEvent,
    ),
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
    pub(super) static IME_LAST_DOC_FEED: RefCell<Option<String>> = const { RefCell::new(None) };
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
            DispatchOp::HWheel { delta_raw, x, y } => {
                h.on_hwheel(delta_raw, x, y);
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
            DispatchOp::SysChar(ch, repeat) => {
                h.on_sys_char(ch, repeat);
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
            DispatchOp::Browser(tid, generation, ev) => {
                h.on_browser_event(tid, generation, ev);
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
        super::browser::flush_all();
        // v0.5.2: WinRT toast calls can pump messages and re-enter App, so
        // they run here, outside any `&mut App`.
        super::os_notify::flush();
        // #144: `Shell_NotifyIconW` waits on Explorer, so it runs outside the borrow too.
        super::status_item::flush();
    }
    result
}
