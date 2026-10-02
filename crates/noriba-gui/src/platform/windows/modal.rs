use std::ffi::c_void;
use std::mem::size_of;
use std::sync::Once;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{ScreenToClient, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWLP_USERDATA,
    GetWindowLongPtrW, GetWindowRect, IDC_ARROW, LoadCursorW, RegisterClassW, SW_SHOW,
    SetForegroundWindow, SetWindowLongPtrW, ShowWindow, WM_CHAR, WM_CLOSE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT,
    WM_SYSKEYDOWN, WNDCLASSW, WS_CAPTION, WS_EX_DLGMODALFRAME, WS_OVERLAPPED, WS_SYSMENU,
};
use windows::core::{BOOL, PCWSTR, w};

use crate::platform::windows::WindowError;
use crate::platform::windows::input::{MOD_ALT, client_xy, modifiers};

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

struct ModalUserData {
    handler: Option<*mut dyn ModalHandler>,
}

impl std::fmt::Debug for ModalUserData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModalUserData")
            .field("has_handler", &self.handler.is_some())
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

/// Win32 owned popup modal window with DWM dark mode, centered on its parent window.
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

    /// Set or update the active modal handler.
    pub fn set_handler(&mut self, handler: *mut dyn ModalHandler) {
        self._user_data.handler = Some(handler);
    }

    /// Create an owned modal popup window centered over `parent`.
    pub fn create(
        parent: HWND,
        title: &str,
        client_w_dip: f32,
        client_h_dip: f32,
        dpi_scale: f32,
    ) -> Result<Self, WindowError> {
        Self::create_internal(parent, title, client_w_dip, client_h_dip, dpi_scale, None)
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
        Self::create_internal(
            parent,
            title,
            client_w_dip,
            client_h_dip,
            dpi_scale,
            Some(handler),
        )
    }

    fn create_internal(
        parent: HWND,
        title: &str,
        client_w_dip: f32,
        client_h_dip: f32,
        dpi_scale: f32,
        handler: Option<*mut dyn ModalHandler>,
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
        let ex_style = WS_EX_DLGMODALFRAME;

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

        let mut user_data = Box::new(ModalUserData { handler });
        unsafe {
            SetWindowLongPtrW(
                hwnd,
                GWLP_USERDATA,
                &mut *user_data as *mut ModalUserData as isize,
            );
        }

        let dark = BOOL(1);
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as *const c_void,
                size_of::<BOOL>() as u32,
            );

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
}

impl Drop for ModalWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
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
            WM_NCDESTROY => unsafe {
                let _ = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            },
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}
