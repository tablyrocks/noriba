//! v0.4.19 native modal windows (Windows, spec §3).
//!
//! Every modal on `AppState::modal_stack` is shown in its own owned Win32
//! window instead of being drawn over the main window, so a future child
//! HWND (WebView2) can never cover a dialog (Airspace). `App` stays the
//! single owner of modal *state*; this module only owns the native
//! *surfaces* and keeps them in step with what `App` asks for:
//!
//! - `App` declares the stack it wants through `Window::set_modal_surfaces`
//!   (one `ModalSurfaceSpec` per modal, identified by an id that `App`
//!   assigns on push). Nothing native happens at that call while a message
//!   is being dispatched: the windows are created / destroyed by
//!   `flush_all`, which `wnd_proc::call_handler` runs once the outermost
//!   handler call has returned. Window creation and destruction send
//!   messages synchronously (`WM_ACTIVATE`, `WM_SETFOCUS`, IME notifications
//!   ...), and running them while `&mut App` is live would hand the
//!   re-entered `wnd_proc` a second `&mut` to the same handler.
//! - Input is not interpreted here. Keyboard, character, IME and mouse
//!   messages are passed to the main `wnd_proc`, which dispatches them
//!   through the same `call_handler` -> `Runner` -> `InputRouter` path as
//!   the main window (modal focus trap, `CharDecoder`, IMM32 composition,
//!   mouse capture). Coordinates stay modal-client-relative; `App` knows a
//!   native modal is up and hit-tests against the modal's own hit map.
//! - A window that cannot be created (or whose render target cannot be
//!   built) switches the whole stack to inline presentation for as long as
//!   it is non-empty: every native window is torn down, the owner is
//!   re-enabled, and `App` draws the modal over the main window as on
//!   macOS.
//!
//! The owner is disabled while its modal lives (`ModalDisableGuard`) and
//! re-enabled *before* the modal is destroyed, so Windows hands activation
//! back to the owner rather than to another application.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::size_of;
use std::rc::Rc;
use std::sync::Once;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    ValidateRect,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, GetActiveWindow, SetActiveWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GW_OWNER,
    GWLP_USERDATA, GetWindow, GetWindowLongPtrW, GetWindowRect, HWND_TOP, IDC_ARROW, IsWindow,
    IsWindowVisible, LoadCursorW, RegisterClassW, SW_SHOW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_ACTIVATE, WM_CHAR, WM_CLOSE, WM_DPICHANGED, WM_ERASEBKGND, WM_IME_COMPOSITION,
    WM_IME_ENDCOMPOSITION, WM_IME_REQUEST, WM_IME_STARTCOMPOSITION, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SIZE, WM_SYSCHAR, WM_SYSCOMMAND, WM_SYSKEYDOWN, WNDCLASSW, WS_CAPTION,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_OVERLAPPED, WS_SYSMENU,
};
use windows::core::{BOOL, PCWSTR, w};

use noriba_render::d2d::{D2dBackend, DWriteFontLoader};
use noriba_render::{Canvas, RenderBackend, RenderFrame};

use crate::modal_surface::{LiveSurface, SurfaceStep, next_surface_step};

use super::wnd_proc::{DispatchOp, call_handler, dispatch_depth};
use super::{Window, WindowError};

pub use crate::modal_surface::ModalSurfaceSpec;

/// The modal window's frame: a captioned, non-resizable window with a
/// system menu (✕), like the main window's title bar.
const MODAL_STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0);

/// RAII guard that disables a window and re-enables it on drop, so an owner
/// is never left disabled when modal creation fails half way.
#[derive(Debug)]
pub struct ModalDisableGuard {
    target: HWND,
}

impl ModalDisableGuard {
    /// Disable `target` and return a guard that re-enables it on drop.
    pub fn new(target: HWND) -> Self {
        unsafe {
            let _ = EnableWindow(target, false);
        }
        Self { target }
    }
}

impl Drop for ModalDisableGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = EnableWindow(self.target, true);
        }
    }
}

/// The steps that tear a modal window down, in the order `close_sequence`
/// runs them. Split out so the order is unit-tested.
trait CloseOps {
    fn enable_owner(&mut self);
    fn destroy(&mut self);
    fn activate_owner(&mut self);
}

/// Re-enable the owner *before* destroying the modal: when the active
/// window is destroyed, Windows activates its owner only if the owner is
/// enabled, and otherwise picks another application's window. The owner is
/// re-activated explicitly only when the modal itself was active, so a
/// modal closed while the user is in another app never steals the
/// foreground.
fn close_sequence(was_active: bool, ops: &mut impl CloseOps) {
    ops.enable_owner();
    ops.destroy();
    if was_active {
        ops.activate_owner();
    }
}

/// Top-left position for a window of `outer` size centred on `owner`, then
/// moved (not resized) to fit inside `work`, the work area of the owner's
/// monitor. A window larger than `work` is pinned to its top-left so the
/// caption stays reachable.
fn centered_position(owner: RECT, outer: (i32, i32), work: RECT) -> (i32, i32) {
    let (w, h) = outer;
    let x = owner.left + (owner.right - owner.left - w) / 2;
    let y = owner.top + (owner.bottom - owner.top - h) / 2;
    let x = x.min(work.right - w).max(work.left);
    let y = y.min(work.bottom - h).max(work.top);
    (x, y)
}

/// A live native modal window: its HWND, the Direct2D target it presents
/// through, and the guard keeping its owner disabled.
struct ModalWindow {
    hwnd: HWND,
    id: u64,
    owner: HWND,
    size_dip: (f32, f32),
    scale: f32,
    target: Option<D2dBackend>,
    guard: Option<ModalDisableGuard>,
}

impl std::fmt::Debug for ModalWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModalWindow")
            .field("hwnd", &self.hwnd)
            .field("id", &self.id)
            .field("size_dip", &self.size_dip)
            .field("scale", &self.scale)
            .finish()
    }
}

/// `GWLP_USERDATA` of a modal window holds its stack index + 1, so 0 means
/// "not ready" (the creation messages, or a window being torn down).
fn index_slot(index: usize) -> isize {
    index as isize + 1
}

fn register_class() -> Result<(), WindowError> {
    static REGISTER: Once = Once::new();
    let hinstance =
        unsafe { GetModuleHandleW(None) }.map_err(|e| WindowError::Class(e.to_string()))?;
    REGISTER.call_once(|| unsafe {
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(modal_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: w!("noriba_modal"),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        // A failure surfaces as CreateWindowExW's error.
        let _ = RegisterClassW(&wc);
    });
    Ok(())
}

/// Window title: the product name, as on the main window.
fn modal_title() -> Vec<u16> {
    format!("noriba v{}", env!("CARGO_PKG_VERSION"))
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

/// Copy the owner's immersive dark mode attribute so the modal's DWM frame
/// matches the main window's.
fn copy_dark_mode(owner: HWND, hwnd: HWND) {
    let mut dark = BOOL(0);
    let read = unsafe {
        DwmGetWindowAttribute(
            owner,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &mut dark as *mut _ as *mut c_void,
            size_of::<BOOL>() as u32,
        )
    };
    if read.is_ok() && dark.as_bool() {
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as *const c_void,
                size_of::<BOOL>() as u32,
            );
        }
    }
}

fn dpi_scale_of(hwnd: HWND) -> f32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
}

/// Outer window size for a client area of `size_dip` at `scale`.
fn outer_size(size_dip: (f32, f32), scale: f32, ex_style: WINDOW_EX_STYLE) -> (i32, i32) {
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: (size_dip.0 * scale).round() as i32,
        bottom: (size_dip.1 * scale).round() as i32,
    };
    let dpi = (scale * 96.0).round() as u32;
    unsafe {
        let _ = AdjustWindowRectExForDpi(&mut rect, MODAL_STYLE, false, ex_style, dpi);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

fn work_area_of(hwnd: HWND) -> Option<RECT> {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then_some(info.rcWork)
}

impl ModalWindow {
    /// Create the modal window for `spec` at stack position `index`,
    /// owned by `owner` (the main window, or the modal below it).
    fn create(
        main: HWND,
        owner: HWND,
        index: usize,
        spec: &ModalSurfaceSpec,
        fonts: Option<Rc<DWriteFontLoader>>,
    ) -> Result<Self, WindowError> {
        if test_seams::take_creation_failure() {
            return Err(WindowError::Create("forced by a test".into()));
        }
        register_class()?;
        let hinstance =
            unsafe { GetModuleHandleW(None) }.map_err(|e| WindowError::Class(e.to_string()))?;
        // Test windows (`Window::create_test*`) get a no-activate tool window
        // that is never shown activated, so a test can never take the
        // foreground or add a taskbar button (v0.4.17 rule).
        let test_mode = super::is_test_window(main);
        let ex_style = if test_mode {
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW
        } else {
            WINDOW_EX_STYLE::default()
        };
        let size_dip = (spec.width_dip, spec.height_dip);
        let scale = dpi_scale_of(owner);
        let (outer_w, outer_h) = outer_size(size_dip, scale, ex_style);
        let mut owner_rect = RECT::default();
        unsafe {
            let _ = GetWindowRect(owner, &mut owner_rect);
        }
        let work = work_area_of(owner).unwrap_or(owner_rect);
        let (x, y) = centered_position(owner_rect, (outer_w, outer_h), work);

        let guard = ModalDisableGuard::new(owner);
        let title = modal_title();
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                w!("noriba_modal"),
                PCWSTR(title.as_ptr()),
                MODAL_STYLE,
                x,
                y,
                outer_w,
                outer_h,
                Some(owner),
                None,
                Some(hinstance.into()),
                None,
            )
        }
        .map_err(|e| WindowError::Create(e.to_string()))?;

        // The centre may sit on a monitor with another DPI than the owner's.
        let scale = {
            let actual = dpi_scale_of(hwnd);
            if (actual - scale).abs() > f32::EPSILON {
                let (w, h) = outer_size(size_dip, actual, ex_style);
                unsafe {
                    let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
                }
            }
            actual
        };
        copy_dark_mode(owner, hwnd);

        let (px_w, px_h) = (
            ((size_dip.0 * scale).round() as u32).max(1),
            ((size_dip.1 * scale).round() as u32).max(1),
        );
        let target = match fonts {
            Some(fonts) => D2dBackend::new_with_fonts(hwnd, px_w, px_h, scale, fonts),
            None => D2dBackend::new(hwnd, px_w, px_h, scale),
        };
        let target = match target {
            Ok(target) => target,
            Err(err) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                return Err(WindowError::Create(format!("modal render target: {err}")));
            }
        };

        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, index_slot(index));
            if !test_mode {
                // SW_SHOW activates the modal when noriba is in the
                // foreground; Windows' foreground lock keeps it from
                // stealing focus from another application otherwise.
                let _ = ShowWindow(hwnd, SW_SHOW);
            } else if IsWindowVisible(main).as_bool() {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }

        Ok(Self {
            hwnd,
            id: spec.id,
            owner,
            size_dip,
            scale,
            target: Some(target),
            guard: Some(guard),
        })
    }
}

struct Win32Close<'a> {
    window: &'a mut ModalWindow,
    alive: bool,
}

impl CloseOps for Win32Close<'_> {
    fn enable_owner(&mut self) {
        drop(self.window.guard.take());
    }
    fn destroy(&mut self) {
        if self.alive {
            unsafe {
                // Messages sent during destruction are no longer forwarded.
                let _ = SetWindowLongPtrW(self.window.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.window.hwnd);
            }
        }
    }
    fn activate_owner(&mut self) {
        unsafe {
            if IsWindow(Some(self.window.owner)).as_bool() {
                let _ = SetActiveWindow(self.window.owner);
            }
        }
    }
}

impl Drop for ModalWindow {
    fn drop(&mut self) {
        // Release the swap chain before its window goes away.
        self.target = None;
        // Destroying the owner destroys its owned windows first, so the
        // HWND may already be gone (app exit).
        let alive = unsafe { IsWindow(Some(self.hwnd)).as_bool() };
        let was_active = alive && unsafe { GetActiveWindow() } == self.hwnd;
        close_sequence(
            was_active,
            &mut Win32Close {
                window: self,
                alive,
            },
        );
    }
}

/// The native surfaces of one main window.
struct Host {
    main: HWND,
    desired: Vec<ModalSurfaceSpec>,
    live: Vec<ModalWindow>,
    /// Set when a window could not be created; cleared once `desired`
    /// empties. While set, no native window exists and `App` draws inline.
    fallback: bool,
    fonts: Option<Rc<DWriteFontLoader>>,
}

thread_local! {
    static HOSTS: RefCell<Vec<Host>> = const { RefCell::new(Vec::new()) };
    static FLUSHING: Cell<bool> = const { Cell::new(false) };
}

/// One unit of work `flush_all` performs outside any `HOSTS` borrow.
enum Step {
    Destroy(Box<ModalWindow>),
    /// Bring a live window to a new client size (`size_dip` is recorded
    /// already, so `draw` and the next reconcile see it).
    Resize {
        main: HWND,
        hwnd: HWND,
        size_dip: (f32, f32),
        scale: f32,
    },
    Create {
        main: HWND,
        index: usize,
        spec: ModalSurfaceSpec,
        owner: HWND,
        fonts: Option<Rc<DWriteFontLoader>>,
    },
}

fn next_step(hosts: &mut Vec<Host>) -> Option<Step> {
    for host in hosts.iter_mut() {
        let live: Vec<LiveSurface> = host
            .live
            .iter()
            .map(|w| (w.id, w.size_dip.0, w.size_dip.1))
            .collect();
        match next_surface_step(&live, &host.desired, host.fallback) {
            Some(SurfaceStep::DestroyTop) => {
                return host.live.pop().map(|w| Step::Destroy(Box::new(w)));
            }
            Some(SurfaceStep::Resize { index, spec }) => {
                let window = &mut host.live[index];
                window.size_dip = (spec.width_dip, spec.height_dip);
                return Some(Step::Resize {
                    main: host.main,
                    hwnd: window.hwnd,
                    size_dip: window.size_dip,
                    scale: window.scale,
                });
            }
            Some(SurfaceStep::Create { index, spec }) => {
                return Some(Step::Create {
                    main: host.main,
                    index,
                    spec,
                    owner: host.live.last().map_or(host.main, |w| w.hwnd),
                    fonts: host.fonts.clone(),
                });
            }
            None => {}
        }
    }
    hosts.retain(|h| !h.desired.is_empty() || !h.live.is_empty());
    None
}

/// Resize the modal window `hwnd` to a client area of `size_dip`, keeping
/// its centre (moved only as far as needed to stay in the work area). Runs
/// outside any `HOSTS` borrow: the `WM_SIZE` it sends resizes the render
/// target and the invalidation repaints the new size. Never activates.
fn resize_window(main: HWND, hwnd: HWND, size_dip: (f32, f32), scale: f32) {
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return;
    }
    let ex_style = if super::is_test_window(main) {
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW
    } else {
        WINDOW_EX_STYLE::default()
    };
    let (w, h) = outer_size(size_dip, scale, ex_style);
    let mut current = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd, &mut current);
    }
    let work = work_area_of(hwnd).unwrap_or(current);
    let (x, y) = centered_position(current, (w, h), work);
    unsafe {
        let _ = SetWindowPos(hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

/// Bring every main window's native modal windows in line with what `App`
/// last asked for. Runs with no handler borrow alive (see the module docs);
/// re-entrant calls from messages it causes are no-ops, the outer loop
/// picks up whatever they changed. `notify` tells the handler afterwards
/// (`on_modal_surfaces_changed`) and is false when the caller itself is
/// the handler.
pub(super) fn flush_all(notify: bool) {
    if FLUSHING.replace(true) {
        return;
    }
    let mut changed = false;
    while let Some(step) = HOSTS.with_borrow_mut(next_step) {
        changed = true;
        match step {
            Step::Destroy(window) => drop(window),
            Step::Resize {
                main,
                hwnd,
                size_dip,
                scale,
            } => resize_window(main, hwnd, size_dip, scale),
            Step::Create {
                main,
                index,
                spec,
                owner,
                fonts,
            } => {
                let result = ModalWindow::create(main, owner, index, &spec, fonts);
                // A window whose host vanished meanwhile is dropped (and
                // destroyed) after the borrow, like any other teardown.
                let orphan = HOSTS.with_borrow_mut(|hosts| {
                    let Some(host) = hosts.iter_mut().find(|h| h.main == main) else {
                        return result.ok();
                    };
                    match result {
                        Ok(window) => host.live.push(window),
                        Err(err) => {
                            tracing::error!(
                                %err,
                                "native modal window failed; drawing modals inline"
                            );
                            host.fallback = true;
                        }
                    }
                    None
                });
                drop(orphan);
            }
        }
    }
    FLUSHING.set(false);
    if changed && notify {
        call_handler(DispatchOp::ModalSurfacesChanged);
    }
}

/// `Window::set_modal_surfaces`: record the stack `App` wants for `main`.
/// Applied at once when no message is being dispatched (tests, boot), and
/// otherwise when the outermost dispatch returns.
pub(super) fn set_surfaces(
    main: HWND,
    specs: Vec<ModalSurfaceSpec>,
    fonts: Option<Rc<DWriteFontLoader>>,
) {
    HOSTS.with_borrow_mut(|hosts| {
        let index = match hosts.iter().position(|h| h.main == main) {
            Some(i) => i,
            None => {
                hosts.push(Host {
                    main,
                    desired: Vec::new(),
                    live: Vec::new(),
                    fallback: false,
                    fonts: None,
                });
                hosts.len() - 1
            }
        };
        let host = &mut hosts[index];
        if specs.is_empty() {
            host.fallback = false;
        }
        host.desired = specs;
        if fonts.is_some() {
            host.fonts = fonts;
        }
    });
    if dispatch_depth() == 0 {
        flush_all(false);
    }
}

fn with_host<R>(main: HWND, f: impl FnOnce(&Host) -> R) -> Option<R> {
    HOSTS.with(|hosts| {
        let hosts = hosts.try_borrow().ok()?;
        hosts.iter().find(|h| h.main == main).map(f)
    })
}

/// Whether `App`'s top modal is presented in a native window: one was asked
/// for and creation has not failed. True from the request on, even before
/// the deferred flush has created the window.
pub(super) fn is_native(main: HWND) -> bool {
    with_host(main, |h| !h.desired.is_empty() && !h.fallback).unwrap_or(false)
}

pub(super) fn surface_count(main: HWND) -> usize {
    with_host(main, |h| h.live.len()).unwrap_or(0)
}

pub(super) fn surface_hwnd(main: HWND, index: usize) -> Option<HWND> {
    with_host(main, |h| h.live.get(index).map(|w| w.hwnd)).flatten()
}

/// The client size (DIPs) the live window at `index` was created or last
/// resized with.
pub(super) fn surface_size_dip(main: HWND, index: usize) -> Option<(f32, f32)> {
    with_host(main, |h| h.live.get(index).map(|w| w.size_dip)).flatten()
}

pub(super) fn top_hwnd(main: HWND) -> Option<HWND> {
    with_host(main, |h| h.live.last().map(|w| w.hwnd)).flatten()
}

/// DPI scale of the top native modal window.
pub(super) fn top_scale(main: HWND) -> Option<f32> {
    with_host(main, |h| h.live.last().map(|w| w.scale)).flatten()
}

pub(super) fn invalidate_all(main: HWND) {
    let hwnds: Vec<HWND> =
        with_host(main, |h| h.live.iter().map(|w| w.hwnd).collect()).unwrap_or_default();
    for hwnd in hwnds {
        unsafe {
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

/// Draw one frame into the native window at `index`. `f` gets the canvas
/// and the client size in DIPs. `Ok(false)` when there is no such window.
pub(super) fn draw(
    main: HWND,
    index: usize,
    f: impl FnOnce(&mut dyn Canvas, (f32, f32)),
) -> Result<bool, noriba_render::RenderError> {
    HOSTS.with(|hosts| {
        let Ok(mut hosts) = hosts.try_borrow_mut() else {
            return Ok(false);
        };
        let Some(window) = hosts
            .iter_mut()
            .find(|h| h.main == main)
            .and_then(|h| h.live.get_mut(index))
        else {
            return Ok(false);
        };
        let size_dip = window.size_dip;
        let scale = window.scale;
        let Some(target) = window.target.as_mut() else {
            return Ok(false);
        };
        // The render error is kept as it is (like the macOS sheet's), so a lost
        // device (#397) can be told from a real failure.
        let mut frame = target.begin_frame(scale)?;
        f(frame.canvas(), size_dip);
        frame.end_frame()?;
        Ok(true)
    })
}

/// The end of `hwnd`'s owner chain. `GetAncestor(GA_ROOTOWNER)` cannot be
/// used: it walks `GetParent`, which reports the owner only for `WS_POPUP`
/// windows, and the modal window is `WS_OVERLAPPED` (its frame matches the
/// main window's).
fn root_owner(hwnd: HWND) -> HWND {
    let mut current = hwnd;
    while let Ok(owner) = unsafe { GetWindow(current, GW_OWNER) } {
        if owner.0.is_null() {
            break;
        }
        current = owner;
    }
    current
}

/// Whether `other` is `main` itself or one of its (transitively) owned
/// windows, i.e. focus moving to it keeps noriba in the foreground.
pub(super) fn is_own_window(main: HWND, other: HWND) -> bool {
    !other.0.is_null() && root_owner(other) == main
}

/// The modal window's client area changed size (DPI change).
fn resize_target(hwnd: HWND, width: u32, height: u32) {
    HOSTS.with(|hosts| {
        let Ok(mut hosts) = hosts.try_borrow_mut() else {
            return;
        };
        if let Some(target) = hosts
            .iter_mut()
            .flat_map(|h| h.live.iter_mut())
            .find(|w| w.hwnd == hwnd)
            .and_then(|w| w.target.as_mut())
            && let Err(err) = target.resize(width.max(1), height.max(1))
        {
            tracing::warn!(%err, "modal render target resize failed");
        }
    });
}

/// The modal window moved onto a monitor with another DPI.
fn set_scale(hwnd: HWND, scale: f32) {
    HOSTS.with(|hosts| {
        let Ok(mut hosts) = hosts.try_borrow_mut() else {
            return;
        };
        if let Some(window) = hosts
            .iter_mut()
            .flat_map(|h| h.live.iter_mut())
            .find(|w| w.hwnd == hwnd)
        {
            window.scale = scale;
            if let Some(target) = window.target.as_mut()
                && let Err(err) = target.set_dpi(scale)
            {
                tracing::warn!(%err, "modal render target DPI update failed");
            }
        }
    });
}

/// Test-only seams. Nothing in the product sets them.
pub(super) mod test_seams {
    use std::cell::Cell;

    thread_local! {
        static FAIL_NEXT: Cell<bool> = const { Cell::new(false) };
    }

    /// Make the next modal window creation on this thread fail.
    pub fn fail_next_creation() {
        FAIL_NEXT.set(true);
    }

    pub(super) fn take_creation_failure() -> bool {
        FAIL_NEXT.replace(false)
    }

    /// #397: make the next `begin_frame` of `main`'s native modal window at
    /// `index` see a lost device (its own `D2dBackend` rebuilds it).
    pub fn simulate_device_loss(main: windows::Win32::Foundation::HWND, index: usize) {
        super::HOSTS.with_borrow_mut(|hosts| {
            if let Some(target) = hosts
                .iter_mut()
                .find(|h| h.main == main)
                .and_then(|h| h.live.get_mut(index))
                .and_then(|w| w.target.as_mut())
            {
                target.test_simulate_device_loss();
            }
        });
    }
}

impl Window {
    /// Test-only (#397): make the native modal window at `index` see a lost
    /// device on its next frame.
    #[doc(hidden)]
    pub fn test_simulate_modal_device_loss(&self, index: usize) {
        test_seams::simulate_device_loss(self.hwnd(), index);
    }

    /// Test-only (#397): how many times the device of the native modal window
    /// at `index` was rebuilt.
    #[doc(hidden)]
    pub fn test_modal_device_generation(&self, index: usize) -> Option<u64> {
        with_host(self.hwnd(), |h| {
            h.live
                .get(index)?
                .target
                .as_ref()
                .map(|t| t.device_generation())
        })
        .flatten()
    }

    /// Test-only (#397): how many frames the native modal window at `index`
    /// presented.
    #[doc(hidden)]
    pub fn test_modal_present_count(&self, index: usize) -> Option<u64> {
        with_host(self.hwnd(), |h| {
            h.live
                .get(index)?
                .target
                .as_ref()
                .map(|t| t.present_count())
        })
        .flatten()
    }
}

unsafe extern "system" fn modal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe {
        let slot = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if slot <= 0 {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let index = (slot - 1) as usize;
        match msg {
            WM_PAINT => {
                call_handler(DispatchOp::ModalPaint(index));
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }
            // Direct2D paints every pixel; skip GDI's erase so a resize
            // never flashes the class background.
            WM_ERASEBKGND => LRESULT(1),
            WM_CLOSE => {
                // ✕, Alt+F4 and the system menu's Close all arrive here.
                call_handler(DispatchOp::ModalClose(index));
                LRESULT(0)
            }
            WM_ACTIVATE => {
                let active = super::wm_activate_lowparam_is_active((wparam.0 as u32) & 0xFFFF);
                let other = HWND(lparam.0 as *mut c_void);
                let main = root_owner(hwnd);
                // Focus moving between noriba's own windows is not a focus
                // change for the app (the main window's arm skips the same
                // case from its side).
                if active {
                    call_handler(DispatchOp::Activate(true));
                } else if !is_own_window(main, other) {
                    call_handler(DispatchOp::Activate(false));
                }
                if super::is_test_window(main) {
                    // A test window is never activated or focused (v0.4.17).
                    return LRESULT(0);
                }
                // DefWindowProc gives the modal the keyboard focus.
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_SIZE => {
                let w = (lparam.0 as u32) & 0xffff;
                let h = ((lparam.0 as u32) >> 16) & 0xffff;
                resize_target(hwnd, w, h);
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
                set_scale(hwnd, dpi as f32 / 96.0);
                call_handler(DispatchOp::ModalSurfacesChanged);
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            // Input goes through the main window's translation layer, so
            // the router, the modal focus trap, surrogate decoding, IMM32
            // composition and mouse capture behave exactly as they do for
            // the main window. `hwnd` stays the modal: IME context, capture
            // and screen <-> client conversions all apply to it.
            WM_KEYDOWN
            | WM_KEYUP
            | WM_SYSKEYDOWN
            | WM_SYSCHAR
            | WM_CHAR
            | WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_RBUTTONDOWN
            | WM_RBUTTONUP
            | WM_MOUSEMOVE
            | WM_MOUSEWHEEL
            | WM_IME_STARTCOMPOSITION
            | WM_IME_COMPOSITION
            | WM_IME_ENDCOMPOSITION
            | WM_IME_REQUEST
            | WM_SYSCOMMAND => super::wnd_proc::wnd_proc(hwnd, msg, wparam, lparam),
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Recorder(Vec<&'static str>);

    impl CloseOps for Recorder {
        fn enable_owner(&mut self) {
            self.0.push("enable");
        }
        fn destroy(&mut self) {
            self.0.push("destroy");
        }
        fn activate_owner(&mut self) {
            self.0.push("activate");
        }
    }

    #[test]
    fn closing_an_active_modal_enables_the_owner_before_destroying_it() {
        let mut ops = Recorder::default();
        close_sequence(true, &mut ops);
        assert_eq!(ops.0, ["enable", "destroy", "activate"]);
    }

    #[test]
    fn closing_an_inactive_modal_never_activates_the_owner() {
        let mut ops = Recorder::default();
        close_sequence(false, &mut ops);
        assert_eq!(ops.0, ["enable", "destroy"]);
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn a_modal_is_centred_on_its_owner() {
        let work = rect(0, 0, 1920, 1040);
        let owner = rect(100, 100, 1100, 900);
        assert_eq!(centered_position(owner, (400, 300), work), (400, 350));
    }

    #[test]
    fn a_modal_over_an_owner_partly_off_screen_stays_inside_the_work_area() {
        let work = rect(0, 0, 1920, 1040);
        let owner = rect(-700, 800, 300, 1600);
        assert_eq!(centered_position(owner, (400, 300), work), (0, 740));
    }

    #[test]
    fn a_modal_larger_than_the_work_area_keeps_its_caption_visible() {
        let work = rect(0, 0, 800, 600);
        let owner = rect(0, 0, 800, 600);
        assert_eq!(centered_position(owner, (1000, 700), work), (0, 0));
    }

    #[test]
    fn the_index_slot_is_never_zero() {
        assert_eq!(index_slot(0), 1);
        assert_eq!(index_slot(3), 4);
    }
}
