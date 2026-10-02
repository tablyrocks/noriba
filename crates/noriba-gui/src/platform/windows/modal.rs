use std::ffi::c_void;
use std::mem::size_of;
use std::rc::Rc;
use std::sync::Once;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::ID2D1Factory;
use windows::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA,
    GetWindowLongPtrW, GetWindowRect, IDC_ARROW, LoadCursorW, RegisterClassW, SW_SHOW,
    SetForegroundWindow, SetWindowLongPtrW, ShowWindow, WINDOW_EX_STYLE, WM_CHAR, WM_CLOSE,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT,
    WM_SYSKEYDOWN, WNDCLASSW, WS_CAPTION, WS_OVERLAPPED, WS_SYSMENU,
};
use windows::core::{BOOL, PCWSTR, w};

use crate::platform::windows::WindowError;
use crate::platform::windows::input::{MOD_ALT, client_xy, modifiers};

use noriba_render::d2d::{D2dBackend, DWriteFontLoader};
use noriba_render::{Canvas, RenderBackend, RenderFrame};

/// Dedicated Direct2D render target for the native modal window (spec §5.1).
pub struct ModalRenderTarget {
    backend: D2dBackend,
    width: u32,
    height: u32,
    dpi_scale: f32,
}

impl std::fmt::Debug for ModalRenderTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModalRenderTarget")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("dpi_scale", &self.dpi_scale)
            .finish()
    }
}

impl ModalRenderTarget {
    /// Create a dedicated Direct2D render target on `hwnd` with physical pixel size `width` x `height`.
    pub fn create(hwnd: HWND, width: u32, height: u32) -> Result<Self, WindowError> {
        Self::create_with_scale(hwnd, width, height, 1.0)
    }

    /// Create a dedicated Direct2D render target on `hwnd` using a shared `ID2D1Factory` (backward compatibility).
    pub fn create_with_factory(
        _factory: &ID2D1Factory,
        hwnd: HWND,
        width: u32,
        height: u32,
    ) -> Result<Self, WindowError> {
        Self::create(hwnd, width, height)
    }

    /// Create a dedicated Direct2D render target on `hwnd` with physical pixel size `width` x `height` and DPI scale.
    pub fn create_with_scale(
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi_scale: f32,
    ) -> Result<Self, WindowError> {
        Self::create_with_scale_and_fonts(hwnd, width, height, dpi_scale, None)
    }

    /// Create a dedicated Direct2D render target on `hwnd` with physical pixel size `width` x `height`, DPI scale, and optional shared font loader.
    pub fn create_with_scale_and_fonts(
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi_scale: f32,
        fonts: Option<Rc<DWriteFontLoader>>,
    ) -> Result<Self, WindowError> {
        let backend = if let Some(fonts) = fonts {
            D2dBackend::new_with_fonts(hwnd, width.max(1), height.max(1), dpi_scale.max(0.1), fonts)
                .map_err(|e| WindowError::Create(format!("D2dBackend::new_with_fonts: {e}")))?
        } else {
            D2dBackend::new(hwnd, width.max(1), height.max(1), dpi_scale.max(0.1))
                .map_err(|e| WindowError::Create(format!("D2dBackend::new: {e}")))?
        };

        Ok(Self {
            backend,
            width,
            height,
            dpi_scale,
        })
    }

    /// Physical dimensions (width, height) of this render target.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Resize render target to `width` and `height` in physical pixels.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), WindowError> {
        self.width = width;
        self.height = height;
        self.backend
            .resize(width.max(1), height.max(1))
            .map_err(|e| WindowError::Create(format!("D2dBackend::resize: {e}")))
    }

    /// Adopt a new DPI scale.
    pub fn set_dpi(&mut self, scale: f32) -> Result<(), WindowError> {
        self.dpi_scale = scale.max(0.1);
        self.backend
            .set_dpi(self.dpi_scale)
            .map_err(|e| WindowError::Create(format!("D2dBackend::set_dpi: {e}")))
    }

    /// Initiate drawing on this render target (no-op for swap chain compatibility).
    pub fn begin_draw(&self) {}

    /// End drawing and commit contents (no-op for swap chain compatibility).
    pub fn end_draw(&self) -> Result<(), WindowError> {
        Ok(())
    }

    /// Execute drawing closure providing a real `Canvas` backed by Direct2D swap chain.
    pub fn draw<F: FnOnce(&mut dyn Canvas)>(&mut self, f: F) -> Result<(), WindowError> {
        let mut frame = self
            .backend
            .begin_frame(self.dpi_scale)
            .map_err(|e| WindowError::Create(format!("begin_frame: {e}")))?;
        f(frame.canvas());
        frame
            .end_frame()
            .map_err(|e| WindowError::Create(format!("end_frame: {e}")))
    }
}

/// Handler trait for events routed to a modal window.
pub trait ModalHandler {
    fn on_paint(&mut self) {}
    fn on_close_request(&mut self) {}
    fn on_key_down(&mut self, _vk: u32, _mods: u32) {}
    fn on_char(&mut self, _ch: u16) {}
    fn on_mouse_down(&mut self, _x: i32, _y: i32) {}
    fn on_mouse_move(&mut self, _x: i32, _y: i32) {}
    fn on_mouse_up(&mut self, _x: i32, _y: i32) {}
    fn on_wheel(&mut self, _delta: i32, _x: i32, _y: i32) {}
}

/// Direct render callback invoked on `WM_PAINT`.
pub type ModalPaintCallback = Box<dyn FnMut(&HWND)>;

struct ModalUserData {
    handler: Option<*mut dyn ModalHandler>,
    render_target: Option<ModalRenderTarget>,
    paint_callback: Option<ModalPaintCallback>,
}

impl std::fmt::Debug for ModalUserData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModalUserData")
            .field("has_handler", &self.handler.is_some())
            .field("has_render_target", &self.render_target.is_some())
            .field("has_paint_callback", &self.paint_callback.is_some())
            .finish()
    }
}

/// RAII guard that disables a target window on creation and restores its
/// enabled state when dropped. Ensures parent windows are never left disabled
/// if modal creation fails or early returns.
#[derive(Debug)]
pub struct ModalDisableGuard {
    target: HWND,
}

impl ModalDisableGuard {
    /// Disable `target` and return a guard that will re-enable it on drop.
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

/// Win32 owned popup modal window matching its parent frame appearance, centered on its parent window.
#[derive(Debug)]
pub struct ModalWindow {
    hwnd: HWND,
    _guard: ModalDisableGuard,
    _user_data: Box<ModalUserData>,
}

impl ModalWindow {
    /// Return the raw window handle.
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// Return a reference to the modal's Direct2D render target, if initialized.
    pub fn render_target(&self) -> Option<&ModalRenderTarget> {
        self._user_data.render_target.as_ref()
    }

    /// Return a mutable reference to the modal's Direct2D render target, if initialized.
    pub fn render_target_mut(&mut self) -> Option<&mut ModalRenderTarget> {
        self._user_data.render_target.as_mut()
    }

    /// Set or replace the Direct2D render target.
    pub fn set_render_target(&mut self, rt: ModalRenderTarget) {
        self._user_data.render_target = Some(rt);
    }

    /// Set or update the active modal handler.
    pub fn set_handler(&mut self, handler: *mut dyn ModalHandler) {
        self._user_data.handler = Some(handler);
    }

    /// Expose a direct render callback so the application's renderer can paint to `modal_hwnd` during `WM_PAINT`.
    pub fn set_paint_callback<F: FnMut(&HWND) + 'static>(&mut self, cb: F) {
        self._user_data.paint_callback = Some(Box::new(cb));
    }

    /// Create an owned modal popup window centered over `parent`.
    pub fn create(
        parent: HWND,
        title: &str,
        client_w_dip: f32,
        client_h_dip: f32,
        dpi_scale: f32,
    ) -> Result<Self, WindowError> {
        Self::create_internal(
            parent,
            title,
            client_w_dip,
            client_h_dip,
            dpi_scale,
            None,
            None,
        )
    }

    /// Create an owned modal popup window centered over `parent` with a dedicated Direct2D render target from `factory`.
    pub fn create_with_factory(
        parent: HWND,
        title: &str,
        client_w_dip: f32,
        client_h_dip: f32,
        dpi_scale: f32,
        factory: &ID2D1Factory,
    ) -> Result<Self, WindowError> {
        let mut window = Self::create(parent, title, client_w_dip, client_h_dip, dpi_scale)?;
        let target_w = (client_w_dip * dpi_scale).round() as u32;
        let target_h = (client_h_dip * dpi_scale).round() as u32;
        if target_w > 0 && target_h > 0 {
            let rt =
                ModalRenderTarget::create_with_factory(factory, window.hwnd, target_w, target_h)?;
            window.set_render_target(rt);
        }
        Ok(window)
    }

    /// Create an owned modal popup window centered over `parent` with an attached handler.
    pub fn create_with_handler(
        parent: HWND,
        title: &str,
        client_w_dip: f32,
        client_h_dip: f32,
        dpi_scale: f32,
        handler: *mut dyn ModalHandler,
    ) -> Result<Self, WindowError> {
        Self::create_with_handler_and_fonts(
            parent,
            title,
            client_w_dip,
            client_h_dip,
            dpi_scale,
            handler,
            None,
        )
    }

    /// Create an owned modal popup window centered over `parent` with an attached handler and shared font loader.
    pub fn create_with_handler_and_fonts(
        parent: HWND,
        title: &str,
        client_w_dip: f32,
        client_h_dip: f32,
        dpi_scale: f32,
        handler: *mut dyn ModalHandler,
        fonts: Option<Rc<DWriteFontLoader>>,
    ) -> Result<Self, WindowError> {
        Self::create_internal(
            parent,
            title,
            client_w_dip,
            client_h_dip,
            dpi_scale,
            Some(handler),
            fonts,
        )
    }

    fn create_internal(
        parent: HWND,
        title: &str,
        client_w_dip: f32,
        client_h_dip: f32,
        dpi_scale: f32,
        handler: Option<*mut dyn ModalHandler>,
        fonts: Option<Rc<DWriteFontLoader>>,
    ) -> Result<Self, WindowError> {
        static REGISTER: Once = Once::new();

        let hinstance =
            unsafe { GetModuleHandleW(None) }.map_err(|e| WindowError::Class(e.to_string()))?;
        let class_name = w!("noriba_modal");

        REGISTER.call_once(|| unsafe {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(modal_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: class_name,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
        });

        let dpi = (96.0 * dpi_scale).round() as u32;
        let target_w = (client_w_dip * dpi_scale).round() as i32;
        let target_h = (client_h_dip * dpi_scale).round() as i32;

        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;
        let ex_style = WINDOW_EX_STYLE::default();

        let mut rect = RECT {
            left: 0,
            top: 0,
            right: target_w,
            bottom: target_h,
        };
        unsafe {
            let _ = AdjustWindowRectExForDpi(&mut rect, style, false, ex_style, dpi);
        }

        let outer_w = rect.right - rect.left;
        let outer_h = rect.bottom - rect.top;

        let mut parent_rect = RECT::default();
        unsafe {
            let _ = GetWindowRect(parent, &mut parent_rect);
        }
        let parent_w = parent_rect.right - parent_rect.left;
        let parent_h = parent_rect.bottom - parent_rect.top;

        let x = parent_rect.left + ((parent_w - outer_w) / 2).max(0);
        let y = parent_rect.top + ((parent_h - outer_h) / 2).max(0);

        let wide_title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();

        // Lock the parent window before creating the modal.
        let guard = ModalDisableGuard::new(parent);

        let hwnd_parent = if parent.0.is_null() {
            None
        } else {
            Some(parent)
        };

        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name,
                PCWSTR(wide_title.as_ptr()),
                style,
                x,
                y,
                outer_w,
                outer_h,
                hwnd_parent,
                None,
                Some(hinstance.into()),
                None,
            )
        }
        .map_err(|e| WindowError::Create(e.to_string()))?;

        let render_target = if target_w > 0 && target_h > 0 {
            ModalRenderTarget::create_with_scale_and_fonts(
                hwnd,
                target_w as u32,
                target_h as u32,
                dpi_scale,
                fonts,
            )
            .ok()
        } else {
            None
        };

        let mut user_data = Box::new(ModalUserData {
            handler,
            render_target,
            paint_callback: None,
        });
        unsafe {
            SetWindowLongPtrW(
                hwnd,
                GWLP_USERDATA,
                &mut *user_data as *mut ModalUserData as isize,
            );
        }

        // Inherit DWM immersive dark mode attribute from parent window to match the frame appearance.
        if !parent.0.is_null() {
            let mut dark = BOOL(0);
            if unsafe {
                DwmGetWindowAttribute(
                    parent,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    &mut dark as *mut _ as *mut c_void,
                    size_of::<BOOL>() as u32,
                )
            }
            .is_ok()
                && dark.as_bool()
            {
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

        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
        }

        Ok(Self {
            hwnd,
            _guard: guard,
            _user_data: user_data,
        })
    }

    /// Invalidate the modal window client area to request a repaint.
    pub fn invalidate(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
}

impl Drop for ModalWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
            let _ = EnableWindow(self._guard.target, true);
            let _ = SetFocus(Some(self._guard.target));
        }
    }
}

unsafe extern "system" fn modal_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let user_data_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ModalUserData };
    let handler = if !user_data_ptr.is_null() {
        unsafe { (*user_data_ptr).handler.and_then(|ptr| ptr.as_mut()) }
    } else {
        None
    };

    if let Some(handler) = handler {
        match msg {
            WM_PAINT => {
                if let Some(cb) =
                    unsafe { user_data_ptr.as_mut() }.and_then(|u| u.paint_callback.as_mut())
                {
                    cb(&hwnd);
                }
                handler.on_paint();
                unsafe {
                    let _ = ValidateRect(Some(hwnd), None);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                handler.on_close_request();
                LRESULT(0)
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let vk = wparam.0 as u32;
                let alt_held = (lparam.0 as u32 >> 29) & 1 != 0;
                let mods = modifiers() | if alt_held { MOD_ALT } else { 0 };
                handler.on_key_down(vk, mods);
                if msg == WM_SYSKEYDOWN && vk == 0x73
                /* VK_F4 */
                {
                    return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
                }
                LRESULT(0)
            }
            WM_CHAR => {
                handler.on_char(wparam.0 as u16);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let (x, y) = client_xy(lparam);
                handler.on_mouse_down(x, y);
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let (x, y) = client_xy(lparam);
                handler.on_mouse_move(x, y);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let (x, y) = client_xy(lparam);
                handler.on_mouse_up(x, y);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta_raw = ((wparam.0 >> 16) as u16) as i16 as i32;
                let mut pt = POINT {
                    x: (lparam.0 & 0xFFFF) as i16 as i32,
                    y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
                };
                unsafe {
                    let _ = ScreenToClient(hwnd, &mut pt);
                }
                handler.on_wheel(delta_raw, pt.x, pt.y);
                LRESULT(0)
            }
            WM_NCDESTROY => unsafe {
                let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            },
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    } else {
        match msg {
            WM_PAINT => {
                if let Some(cb) =
                    unsafe { user_data_ptr.as_mut() }.and_then(|u| u.paint_callback.as_mut())
                {
                    cb(&hwnd);
                }
                unsafe {
                    let _ = ValidateRect(Some(hwnd), None);
                }
                LRESULT(0)
            }
            WM_NCDESTROY => unsafe {
                let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            },
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}
