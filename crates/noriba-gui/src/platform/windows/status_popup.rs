//! #144: the tray popup window on Windows (spec §4.3, §5.1, §8-3).
//!
//! An unowned `WS_POPUP` tool window (an owned one would stay on the main window's virtual
//! desktop), drawn like the v0.4.19 native modals: its own Direct2D target sharing App's fonts,
//! painted by `App::render_status_popup` through `DispatchOp::StatusPopupPaint`. App asks for it
//! with `Window::show_status_popup` / `hide_status_popup`; the window is created, resized and
//! destroyed by `flush`, which runs after the outermost handler call (creation and destruction
//! send messages synchronously). Being unowned, it is never one of noriba's own windows for focus
//! reporting (`modal::is_own_window`): opening it never makes App think noriba has focus.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::Once;
use std::time::{Duration, Instant};

use noriba_gallery::widgets::status_popup::POPUP_WIDTH_DIP;
use noriba_render::d2d::{D2dBackend, DWriteFontLoader};
use noriba_render::{Canvas, RenderBackend, RenderFrame};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    ValidateRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA, GetCursorPos,
    GetWindowLongPtrW, HWND_TOP, IDC_ARROW, IsWindow, LoadCursorW, RegisterClassW, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WINDOW_EX_STYLE, WM_ACTIVATE, WM_CLOSE, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SIZE, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

use super::wnd_proc::{DispatchOp, call_handler, dispatch_depth};
use super::{Window, WindowError};
use crate::status_item::{PopupKey, StatusItemInput};

/// The gap between the popup and the taskbar edge, in physical pixels.
const GAP_PX: i32 = 8;
/// The popup is at most this share of the work area's height; then it scrolls.
const MAX_HEIGHT_SHARE: f32 = 0.7;
/// DIPs one wheel notch (`WHEEL_DELTA`) scrolls: one two-line row.
const WHEEL_STEP_DIP: f32 = 48.0;
/// An icon click this soon after the popup lost activation is the click that deactivated it
/// (pressing on the taskbar deactivates, the release then selects the icon): it only closes.
const DISMISS_ECHO: Duration = Duration::from_millis(500);
/// The height of a popup created for a test before App opened it.
const TEST_DEFAULT_HEIGHT_DIP: f32 = 300.0;
/// `WM_MOUSELEAVE` (winuser.h); windows-rs puts it in `UI::Controls`.
const WM_MOUSELEAVE: u32 = 0x02A3;

/// A screen rectangle in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RectPx {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for RectPx {
    fn from(r: RECT) -> Self {
        Self {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

/// Top-left of a popup of `size` next to the tray icon `anchor`, inside `work`: an icon below the
/// work area (bottom taskbar) gets it above the taskbar's edge, one above the work area below it,
/// one left of it to its right, one right of it to its left, each `GAP_PX` from that edge and
/// centred on the icon along it. An anchor inside the work area (the cursor fallback, the
/// overflow flyout) gets it above, else below, `GAP_PX` from the anchor. Then moved (not
/// resized) to stay `GAP_PX` inside `work`, or pinned `GAP_PX` from its top-left when it does not fit.
pub fn popup_origin(anchor: RectPx, work: RectPx, size: (i32, i32)) -> (i32, i32) {
    let (w, h) = size;
    let centre_x = (anchor.left + anchor.right) / 2 - w / 2;
    let centre_y = (anchor.top + anchor.bottom) / 2 - h / 2;
    let above = anchor.top - GAP_PX - h;
    let (x, y) = if anchor.top >= work.bottom {
        (centre_x, work.bottom - GAP_PX - h)
    } else if anchor.bottom <= work.top {
        (centre_x, work.top + GAP_PX)
    } else if anchor.right <= work.left {
        (work.left + GAP_PX, centre_y)
    } else if anchor.left >= work.right {
        (work.right - GAP_PX - w, centre_y)
    } else if above >= work.top + GAP_PX {
        (centre_x, above)
    } else {
        (centre_x, anchor.bottom + GAP_PX)
    };
    let x = x.min(work.right - GAP_PX - w).max(work.left + GAP_PX);
    let y = y.min(work.bottom - GAP_PX - h).max(work.top + GAP_PX);
    (x, y)
}

/// The popup's height in DIPs: its content, capped at 70% of the work area.
fn capped_height(content_dip: f32, work: RectPx, scale: f32) -> f32 {
    let work_dip = (work.bottom - work.top) as f32 / scale;
    content_dip.min(work_dip * MAX_HEIGHT_SHARE).max(1.0)
}

fn px(dip: f32, scale: f32) -> i32 {
    ((dip * scale).round() as i32).max(1)
}

/// A live popup window.
struct Popup {
    hwnd: HWND,
    /// The content height App asked for.
    content_dip: f32,
    size_dip: (f32, f32),
    scale: f32,
    anchor: RectPx,
    target: Option<D2dBackend>,
    /// `TME_LEAVE` is armed.
    leave_armed: bool,
    /// Made by `Window::test_create_status_popup_hidden`: never shown, never activated.
    test: bool,
}

impl Drop for Popup {
    fn drop(&mut self) {
        // Release the swap chain before its window goes away.
        self.target = None;
        unsafe {
            if IsWindow(Some(self.hwnd)).as_bool() {
                // Messages sent during destruction (its deactivation) are no longer handled.
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

/// The popup of one main window.
#[derive(Default)]
struct Host {
    main: isize,
    fonts: Option<Rc<DWriteFontLoader>>,
    /// The content height App wants shown; `None` when closed.
    desired: Option<f32>,
    popup: Option<Popup>,
}

thread_local! {
    static HOSTS: RefCell<Vec<Host>> = const { RefCell::new(Vec::new()) };
    static FLUSHING: Cell<bool> = const { Cell::new(false) };
    /// When the popup last closed because it lost activation.
    static DISMISSED_AT: Cell<Option<Instant>> = const { Cell::new(None) };
}

fn with_host<R>(main: HWND, f: impl FnOnce(&mut Host) -> R) -> R {
    HOSTS.with_borrow_mut(|hosts| {
        let index = match hosts.iter().position(|h| h.main == main.0 as isize) {
            Some(i) => i,
            None => {
                hosts.push(Host {
                    main: main.0 as isize,
                    ..Host::default()
                });
                hosts.len() - 1
            }
        };
        f(&mut hosts[index])
    })
}

/// The popup window `hwnd`, when it is one of ours and no flush holds the hosts.
fn with_popup<R>(hwnd: HWND, f: impl FnOnce(&mut Popup) -> R) -> Option<R> {
    HOSTS.with(|hosts| {
        let mut hosts = hosts.try_borrow_mut().ok()?;
        hosts
            .iter_mut()
            .filter_map(|h| h.popup.as_mut())
            .find(|p| p.hwnd == hwnd)
            .map(f)
    })
}

/// `Window::set_status_popup_fonts`.
pub(super) fn set_fonts(main: HWND, fonts: Rc<DWriteFontLoader>) {
    with_host(main, |h| h.fonts = Some(fonts));
}

/// `Window::show_status_popup` / `hide_status_popup` of a real window: applied by `flush`.
pub(super) fn request(main: HWND, content_dip: Option<f32>) {
    with_host(main, |h| h.desired = content_dip);
    if dispatch_depth() == 0 {
        flush();
    }
}

/// Whether `main` has a live popup window to draw into.
pub(super) fn is_live(main: HWND) -> bool {
    HOSTS.with(|hosts| {
        hosts.try_borrow().is_ok_and(|hosts| {
            hosts
                .iter()
                .any(|h| h.main == main.0 as isize && h.popup.is_some())
        })
    })
}

/// Draw one frame into `main`'s popup; `f` gets the canvas and the size in DIPs.
pub(super) fn draw(main: HWND, f: impl FnOnce(&mut dyn Canvas, (f32, f32))) -> bool {
    HOSTS.with(|hosts| {
        let Ok(mut hosts) = hosts.try_borrow_mut() else {
            return false;
        };
        let Some(popup) = hosts
            .iter_mut()
            .find(|h| h.main == main.0 as isize)
            .and_then(|h| h.popup.as_mut())
        else {
            return false;
        };
        let (size_dip, scale) = (popup.size_dip, popup.scale);
        let Some(target) = popup.target.as_mut() else {
            return false;
        };
        let mut frame = match target.begin_frame(scale) {
            Ok(frame) => frame,
            Err(err) => {
                tracing::warn!(%err, "status popup begin_frame failed");
                return false;
            }
        };
        f(frame.canvas(), size_dip);
        if let Err(err) = frame.end_frame() {
            tracing::warn!(%err, "status popup end_frame failed");
            return false;
        }
        true
    })
}

/// One unit of work `flush` performs outside any `HOSTS` borrow.
enum Step {
    Create {
        main: HWND,
        content_dip: f32,
        fonts: Option<Rc<DWriteFontLoader>>,
    },
    Resize(HWND),
    Destroy(Box<Popup>),
}

fn next_step(hosts: &mut [Host]) -> Option<Step> {
    for host in hosts.iter_mut() {
        let live = host.popup.as_ref().map(|p| (p.test, p.content_dip, p.hwnd));
        match (host.desired, live) {
            // A test popup lives until its test ends: App's open / close are only recorded.
            (_, Some((true, _, _))) => {}
            (None, Some(_)) => return host.popup.take().map(|p| Step::Destroy(Box::new(p))),
            (Some(content_dip), None) => {
                return Some(Step::Create {
                    main: HWND(host.main as *mut c_void),
                    content_dip,
                    fonts: host.fonts.clone(),
                });
            }
            (Some(content_dip), Some((_, shown, hwnd))) if shown != content_dip => {
                if let Some(p) = host.popup.as_mut() {
                    p.content_dip = content_dip;
                }
                return Some(Step::Resize(hwnd));
            }
            _ => {}
        }
    }
    None
}

/// Bring every popup in line with what App last asked for; runs with no handler borrow alive.
/// A popup that cannot be created is reported to App as dismissed.
pub(super) fn flush() {
    if FLUSHING.replace(true) {
        return;
    }
    let mut failed = false;
    while let Some(step) = HOSTS.with_borrow_mut(|hosts| next_step(hosts)) {
        match step {
            Step::Destroy(popup) => drop(popup),
            Step::Resize(hwnd) => resize(hwnd),
            Step::Create {
                main,
                content_dip,
                fonts,
            } => match create(content_dip, fonts, false) {
                Ok(popup) => {
                    let hwnd = popup.hwnd;
                    // Dropped (destroyed) after the borrow when App closed it meanwhile.
                    let stale = with_host(main, |h| match h.desired {
                        Some(_) => {
                            h.popup = Some(popup);
                            None
                        }
                        None => Some(popup),
                    });
                    match stale {
                        Some(popup) => drop(popup),
                        None => unsafe {
                            // The tray click granted this process the foreground, so the popup
                            // takes the keyboard (spec §5.1).
                            let _ = ShowWindow(hwnd, SW_SHOW);
                            if !SetForegroundWindow(hwnd).as_bool() {
                                tracing::warn!("status popup: SetForegroundWindow was refused");
                            }
                        },
                    }
                }
                Err(err) => {
                    tracing::error!(%err, "status popup window failed");
                    with_host(main, |h| h.desired = None);
                    failed = true;
                }
            },
        }
    }
    FLUSHING.set(false);
    if failed {
        call_handler(DispatchOp::StatusItem(StatusItemInput::Dismissed));
    }
}

/// After the event loop: destroy every popup of this thread.
pub(super) fn shutdown() {
    let hosts = HOSTS.with_borrow_mut(std::mem::take);
    drop(hosts);
}

fn register_class() -> Result<(), WindowError> {
    static REGISTER: Once = Once::new();
    let hinstance =
        unsafe { GetModuleHandleW(None) }.map_err(|e| WindowError::Class(e.to_string()))?;
    REGISTER.call_once(|| unsafe {
        let wc = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(popup_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: w!("noriba_status_popup"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        // A failure surfaces as CreateWindowExW's error.
        let _ = RegisterClassW(&wc);
    });
    Ok(())
}

fn dpi_scale_of(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}

fn work_area_of(hwnd: HWND) -> Option<RectPx> {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then(|| info.rcWork.into())
}

/// The tray icon's rect, or the cursor position when the shell cannot tell.
fn anchor_rect() -> RectPx {
    if let Some(rect) = super::status_item::icon_rect() {
        return rect.into();
    }
    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    RectPx {
        left: pt.x,
        top: pt.y,
        right: pt.x + 1,
        bottom: pt.y + 1,
    }
}

/// The popup's size in DIPs and its outer rect (x, y, w, h) on the work area of `hwnd`.
fn placement(hwnd: HWND, anchor: RectPx, content_dip: f32, scale: f32) -> ((f32, f32), [i32; 4]) {
    let work = work_area_of(hwnd).unwrap_or(RectPx {
        left: anchor.left - 1000,
        top: anchor.top - 1000,
        right: anchor.right + 1000,
        bottom: anchor.bottom + 1000,
    });
    let size_dip = (POPUP_WIDTH_DIP, capped_height(content_dip, work, scale));
    let size = (px(size_dip.0, scale), px(size_dip.1, scale));
    let (x, y) = popup_origin(anchor, work, size);
    (size_dip, [x, y, size.0, size.1])
}

/// Create the popup window, hidden, sized and placed for `content_dip` next to the tray icon.
/// `test` makes a never-activated window for `Window::test_create_status_popup_hidden`.
fn create(
    content_dip: f32,
    fonts: Option<Rc<DWriteFontLoader>>,
    test: bool,
) -> Result<Popup, WindowError> {
    register_class()?;
    let hinstance =
        unsafe { GetModuleHandleW(None) }.map_err(|e| WindowError::Class(e.to_string()))?;
    let mut ex_style = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    if test {
        ex_style |= WS_EX_NOACTIVATE;
    }
    let anchor = anchor_rect();
    // Created at the anchor so the window's DPI is that of the icon's monitor.
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(ex_style.0),
            w!("noriba_status_popup"),
            w!("noriba"),
            WS_POPUP,
            anchor.left,
            anchor.top,
            1,
            1,
            None,
            None,
            Some(hinstance.into()),
            None,
        )
    }
    .map_err(|e| WindowError::Create(e.to_string()))?;
    let scale = dpi_scale_of(hwnd);
    let (size_dip, [x, y, w, h]) = placement(hwnd, anchor, content_dip, scale);
    unsafe {
        let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    let (w, h) = (w as u32, h as u32);
    let target = match fonts {
        Some(fonts) => D2dBackend::new_with_fonts(hwnd, w, h, scale, fonts),
        None => D2dBackend::new(hwnd, w, h, scale),
    };
    let target = match target {
        Ok(target) => target,
        Err(err) => {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return Err(WindowError::Create(format!("status popup target: {err}")));
        }
    };
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 1);
    }
    Ok(Popup {
        hwnd,
        content_dip,
        size_dip,
        scale,
        anchor,
        target: Some(target),
        leave_armed: false,
        test,
    })
}

/// App's content height changed while open: resize and re-place the popup by its icon.
fn resize(hwnd: HWND) {
    let Some((anchor, content_dip, scale)) =
        with_popup(hwnd, |p| (p.anchor, p.content_dip, p.scale))
    else {
        return;
    };
    let (size_dip, [x, y, w, h]) = placement(hwnd, anchor, content_dip, scale);
    let changed = with_popup(hwnd, |p| {
        std::mem::replace(&mut p.size_dip, size_dip) != size_dip
    });
    if changed == Some(true) {
        unsafe {
            // `WM_SIZE` resizes the target.
            let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

/// Whether an icon click is the echo of the deactivation that just closed the popup; consumes
/// the record either way.
pub(super) fn is_dismiss_echo(input: StatusItemInput) -> bool {
    input == StatusItemInput::IconClicked
        && DISMISSED_AT
            .take()
            .is_some_and(|at| is_echo(at, Instant::now()))
}

fn is_echo(dismissed_at: Instant, now: Instant) -> bool {
    now.saturating_duration_since(dismissed_at) < DISMISS_ECHO
}

fn key_of(vk: u16) -> Option<PopupKey> {
    match vk {
        v if v == VK_UP.0 => Some(PopupKey::Up),
        v if v == VK_DOWN.0 => Some(PopupKey::Down),
        v if v == VK_RETURN.0 => Some(PopupKey::Enter),
        v if v == VK_ESCAPE.0 => Some(PopupKey::Esc),
        _ => None,
    }
}

/// The client point of `lparam` in DIPs.
fn dip_xy(lparam: LPARAM, scale: f32) -> (f32, f32) {
    let (x, y) = super::input::client_xy(lparam);
    (x as f32 / scale, y as f32 / scale)
}

fn send(input: StatusItemInput) {
    call_handler(DispatchOp::StatusItem(input));
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        if GetWindowLongPtrW(hwnd, GWLP_USERDATA) == 0 {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let scale = with_popup(hwnd, |p| p.scale).unwrap_or(1.0);
        match msg {
            WM_PAINT => {
                call_handler(DispatchOp::StatusPopupPaint);
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }
            // Direct2D paints every pixel.
            WM_ERASEBKGND => LRESULT(1),
            // Alt+F4: App closes it (DefWindowProc would destroy it behind App's back).
            WM_CLOSE => {
                send(StatusItemInput::Dismissed);
                LRESULT(0)
            }
            WM_ACTIVATE => {
                // Not a focus change of noriba either way (spec §8-3): losing activation closes.
                if !super::wm_activate_lowparam_is_active((wparam.0 as u32) & 0xFFFF) {
                    DISMISSED_AT.set(Some(Instant::now()));
                    send(StatusItemInput::Dismissed);
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_MOUSEMOVE => {
                // A test popup records the arm without asking Windows (like `leave_tracking`).
                let arm = with_popup(hwnd, |p| {
                    !std::mem::replace(&mut p.leave_armed, true) && !p.test
                });
                if arm == Some(true) {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    let _ = TrackMouseEvent(&mut tme);
                }
                let (x, y) = dip_xy(lparam, scale);
                send(StatusItemInput::Hover { x, y });
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                with_popup(hwnd, |p| p.leave_armed = false);
                send(StatusItemInput::Leave);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = dip_xy(lparam, scale);
                send(StatusItemInput::Click { x, y });
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as u16) as i16 as f32;
                // Positive `dy` reveals the rows further down; a forward notch is positive.
                let dy = -delta / 120.0 * WHEEL_STEP_DIP;
                if dy != 0.0 {
                    send(StatusItemInput::Wheel { dy });
                }
                LRESULT(0)
            }
            WM_KEYDOWN => {
                if let Some(key) = key_of(wparam.0 as u16) {
                    send(StatusItemInput::Key(key));
                }
                LRESULT(0)
            }
            WM_SIZE => {
                let w = (lparam.0 as u32) & 0xffff;
                let h = ((lparam.0 as u32) >> 16) & 0xffff;
                with_popup(hwnd, |p| {
                    if let Some(target) = p.target.as_mut()
                        && let Err(err) = target.resize(w.max(1), h.max(1))
                    {
                        tracing::warn!(%err, "status popup target resize failed");
                    }
                });
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let dpi = (wparam.0 & 0xffff) as u32;
                let rect_ptr = lparam.0 as *const RECT;
                if !rect_ptr.is_null() {
                    let r = *rect_ptr;
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOP),
                        r.left,
                        r.top,
                        r.right - r.left,
                        r.bottom - r.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                let scale = dpi as f32 / 96.0;
                with_popup(hwnd, |p| {
                    p.scale = scale;
                    if let Some(target) = p.target.as_mut()
                        && let Err(err) = target.set_dpi(scale)
                    {
                        tracing::warn!(%err, "status popup target DPI update failed");
                    }
                });
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

/// Test-only seams. Nothing in the product sets them.
pub(super) mod test_seams {
    /// #397: make the next `begin_frame` of `main`'s real popup window see a
    /// lost device.
    pub fn simulate_device_loss(main: windows::Win32::Foundation::HWND) {
        super::HOSTS.with_borrow_mut(|hosts| {
            if let Some(target) = hosts
                .iter_mut()
                .find(|h| h.main == main.0 as isize)
                .and_then(|h| h.popup.as_mut())
                .and_then(|p| p.target.as_mut())
            {
                target.test_simulate_device_loss();
            }
        });
    }
}

impl Window {
    /// Share App's DirectWrite fonts with the popup's render target, so text shapes like the
    /// main window's (called once from App on Windows).
    pub fn set_status_popup_fonts(&self, fonts: Rc<DWriteFontLoader>) {
        set_fonts(self.hwnd(), fonts);
    }

    /// Test-only: create the real popup window of this window, hidden and never activated, sized
    /// for the content App last asked for; returns its `HWND`.
    #[doc(hidden)]
    pub fn test_create_status_popup_hidden(&self) -> Option<isize> {
        let main = self.hwnd();
        let (content_dip, fonts) = with_host(main, |h| (h.desired, h.fonts.clone()));
        let popup = create(content_dip.unwrap_or(TEST_DEFAULT_HEIGHT_DIP), fonts, true).ok()?;
        let hwnd = popup.hwnd.0 as isize;
        let old = with_host(main, |h| h.popup.replace(popup));
        drop(old);
        Some(hwnd)
    }

    /// Test-only (#397): make the real popup window see a lost device on its next frame (its own
    /// `D2dBackend` rebuilds it).
    #[doc(hidden)]
    pub fn test_simulate_status_popup_device_loss(&self) {
        test_seams::simulate_device_loss(self.hwnd());
    }

    /// Test-only (#397): how many times the real popup window's device was rebuilt.
    #[doc(hidden)]
    pub fn test_status_popup_device_generation(&self) -> Option<u64> {
        HOSTS.with_borrow(|hosts| {
            hosts
                .iter()
                .find(|h| h.main == self.hwnd().0 as isize)?
                .popup
                .as_ref()?
                .target
                .as_ref()
                .map(|t| t.device_generation())
        })
    }

    /// Test-only: how many frames the real popup window presented.
    #[doc(hidden)]
    pub fn test_status_popup_present_count(&self) -> Option<u64> {
        HOSTS.with_borrow(|hosts| {
            hosts
                .iter()
                .find(|h| h.main == self.hwnd().0 as isize)?
                .popup
                .as_ref()?
                .target
                .as_ref()
                .map(|t| t.present_count())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RectPx {
        RectPx {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn popup_origin_sits_above_a_bottom_taskbar_and_clamps() {
        let work = rect(0, 0, 1920, 1040);
        // Centred on the icon, 8 px above the taskbar's top edge.
        let icon = rect(1700, 1050, 1724, 1074);
        assert_eq!(popup_origin(icon, work, (360, 400)), (1532, 632));
        // An icon near the screen's right edge keeps the popup 8 px inside the work area.
        let icon = rect(1896, 1050, 1920, 1074);
        assert_eq!(popup_origin(icon, work, (360, 400)), (1552, 632));
        // A popup taller than the work area is pinned near its top.
        assert_eq!(popup_origin(icon, work, (360, 1200)), (1552, 8));
    }

    #[test]
    fn popup_origin_sits_below_a_top_taskbar() {
        let work = rect(0, 48, 1920, 1080);
        let icon = rect(1700, 12, 1724, 36);
        assert_eq!(popup_origin(icon, work, (360, 400)), (1532, 56));
    }

    #[test]
    fn popup_origin_sits_right_of_a_left_taskbar() {
        let work = rect(40, 0, 1920, 1080);
        let icon = rect(8, 500, 32, 524);
        assert_eq!(popup_origin(icon, work, (360, 400)), (48, 312));
        // Near the bottom the popup is moved up into the work area.
        let icon = rect(8, 1050, 32, 1074);
        assert_eq!(popup_origin(icon, work, (360, 400)), (48, 672));
    }

    #[test]
    fn popup_origin_sits_left_of_a_right_taskbar() {
        let work = rect(0, 0, 1872, 1080);
        let icon = rect(1884, 300, 1908, 324);
        assert_eq!(popup_origin(icon, work, (360, 400)), (1504, 112));
        // Near the top the popup is moved down into the work area.
        let icon = rect(1884, 10, 1908, 34);
        assert_eq!(popup_origin(icon, work, (360, 400)), (1504, 8));
    }

    #[test]
    fn popup_origin_inside_the_work_area_prefers_above_then_below() {
        // The cursor fallback (or the overflow flyout) lies inside the work area.
        let work = rect(0, 0, 1920, 1040);
        let point = rect(1000, 900, 1001, 901);
        assert_eq!(popup_origin(point, work, (360, 400)), (820, 492));
        let point = rect(1000, 100, 1001, 101);
        assert_eq!(popup_origin(point, work, (360, 400)), (820, 109));
    }

    #[test]
    fn the_height_is_capped_at_seventy_percent_of_the_work_area() {
        let work = rect(0, 0, 1920, 1000);
        assert_eq!(capped_height(400.0, work, 1.0), 400.0);
        assert_eq!(capped_height(900.0, work, 1.0), 700.0);
        // At 200% the same work area is 500 DIP tall.
        assert_eq!(capped_height(900.0, work, 2.0), 350.0);
    }

    #[test]
    fn only_a_click_right_after_a_dismissal_is_its_echo() {
        let at = Instant::now();
        assert!(is_echo(at, at + Duration::from_millis(150)));
        assert!(!is_echo(at, at + Duration::from_millis(800)));
    }

    #[test]
    fn popup_keys_map_to_navigation() {
        assert_eq!(key_of(VK_UP.0), Some(PopupKey::Up));
        assert_eq!(key_of(VK_DOWN.0), Some(PopupKey::Down));
        assert_eq!(key_of(VK_RETURN.0), Some(PopupKey::Enter));
        assert_eq!(key_of(VK_ESCAPE.0), Some(PopupKey::Esc));
        assert_eq!(key_of(0x41), None);
    }
}
