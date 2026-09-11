//! Win32 window + WM_PAINT loop for the gallery viewer.
//!
//! Structurally mirrors `noriba-gui/src/window.rs` at a smaller scale:
//! a wnd_proc, a `Runner`-like struct that owns the GraphicsDevice and
//! RenderSurface, and a `run_event_loop`. Simplified because gallery
//! has no PTY, no blink timer, no IME, no clipboard.

use anyhow::{Context, Result};
use noriba_render::{GraphicsDevice, RenderSurface};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetClientRect,
    GetMessageW, GetWindowLongPtrW, IDC_ARROW, LoadCursorW, MSG, PostQuitMessage, RegisterClassExW,
    SW_SHOW, SetWindowLongPtrW, ShowWindow, TranslateMessage, WHEEL_DELTA, WM_DESTROY,
    WM_MOUSEWHEEL, WM_NCCREATE, WM_PAINT, WM_SIZE, WNDCLASSEXW, WS_EX_APPWINDOW,
    WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, PCWSTR};

use crate::fonts::FontLoader;
use crate::primitives::ElevationShadow;
use crate::tokens::{Elevation, Palette};

pub struct Viewer {
    hwnd: HWND,
    device: GraphicsDevice,
    surface: RenderSurface,
    fonts: FontLoader,
    palette: Palette,
    /// Pre-baked once in `Viewer::new` — `ElevationShadow::new_baked`
    /// swaps the shared device context's render target and must not be
    /// called between `begin_draw`/`end_draw` (see its doc comment), so
    /// `render()` must never bake on the fly.
    elevation_shadows: [ElevationShadow; 3],
    scroll_y_px: f32,
    canvas_height_px: f32,
    client_size: (u32, u32),
}

impl Viewer {
    pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self> {
        let device = GraphicsDevice::new().context("GraphicsDevice::new")?;
        let surface =
            RenderSurface::new(&device, hwnd, width, height).context("RenderSurface::new")?;
        let fonts = FontLoader::new(device.dwrite_factory()).context("FontLoader::new")?;
        let elevation_shadows = [
            ElevationShadow::new_baked(&device, Elevation::Level1, 20.0)
                .context("bake Level1 shadow")?,
            ElevationShadow::new_baked(&device, Elevation::Level2, 20.0)
                .context("bake Level2 shadow")?,
            ElevationShadow::new_baked(&device, Elevation::TerminalGlow, 20.0)
                .context("bake TerminalGlow shadow")?,
        ];
        Ok(Self {
            hwnd,
            device,
            surface,
            fonts,
            palette: Palette::mint_and_sky_studio_light(),
            elevation_shadows,
            scroll_y_px: 0.0,
            canvas_height_px: crate::viewer::sections::calculate_total_height(),
            client_size: (width, height),
        })
    }

    pub fn render(&mut self) -> Result<()> {
        self.surface.begin_draw(&self.device);
        unsafe {
            let ctx = self.device.d2d_context();
            let [r, g, b, a] = self.palette.canvas_bg.to_rgba_f32(1.0);
            ctx.Clear(Some(&D2D1_COLOR_F { r, g, b, a }));

            let (cw, _) = self.client_size;
            // top_y is negated scroll so scrolling down moves content up.
            let top_y = -self.scroll_y_px;
            let _ = crate::viewer::sections::draw_primitives_page(
                ctx,
                &self.fonts,
                &self.palette,
                &self.elevation_shadows,
                cw as f32,
                top_y,
            );
        }
        self.surface
            .end_draw(&self.device)
            .context("surface end_draw")?;
        self.surface.present().context("surface present")?;
        Ok(())
    }

    pub fn on_wheel(&mut self, delta: i32) {
        let step = (delta as f32) / (WHEEL_DELTA as f32) * -60.0;
        self.scroll_y_px += step;
        let (_, h) = self.client_size;
        let max_scroll = (self.canvas_height_px - h as f32).max(0.0);
        self.scroll_y_px = self.scroll_y_px.clamp(0.0, max_scroll);
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn on_resize(&mut self, w: u32, h: u32) -> Result<()> {
        self.client_size = (w, h);
        self.surface
            .resize(&self.device, w, h)
            .context("surface resize")?;
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
        Ok(())
    }
}

pub fn run() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let hinstance: HINSTANCE = GetModuleHandleW(None).context("GetModuleHandleW")?.into();
        let class_name = HSTRING::from("NoribaGalleryWindow");

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance,
            hCursor: LoadCursorW(None, IDC_ARROW).context("LoadCursorW")?,
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);

        let (init_w, init_h) = (1280i32, 900i32);
        let title = HSTRING::from("noriba-gallery");
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            init_w,
            init_h,
            None,
            None,
            Some(hinstance),
            None,
        )
        .context("CreateWindowExW")?;

        // Query the actual client area (may differ from init_w/init_h
        // due to non-client chrome, DPI) and hand it to Viewer::new.
        let mut client = Default::default();
        let _ = GetClientRect(hwnd, &mut client);
        let cw = (client.right - client.left).max(1) as u32;
        let ch = (client.bottom - client.top).max(1) as u32;

        let viewer = Box::new(Viewer::new(hwnd, cw, ch)?);
        let leaked = Box::into_raw(viewer);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, leaked as isize);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        // Reclaim the Box so its Drop runs.
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Viewer;
        if !ptr.is_null() {
            let _ = Box::from_raw(ptr);
        }
        Ok(())
    }
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            // Attach the Viewer* provided via CreateWindowExW's lpParam
            // path. Our Task 11 scaffold does NOT pass lpParam (the
            // Viewer is attached in `run` after CreateWindowExW returns),
            // but we still forward the default so DefWindowProcW can
            // return true. Kept as a placeholder for a future refactor
            // that constructs Viewer inside NCCREATE like noriba-gui.
            let _ = wparam;
            let _ = lparam;
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Viewer;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let viewer = &mut *ptr;

        match msg {
            WM_PAINT => {
                let _ = viewer.render();
                // ValidateRect isn't necessary; ID2D1HwndRenderTarget
                // handles the swap. See noriba-gui pattern for parity.
                LRESULT(0)
            }
            WM_SIZE => {
                let w = (lparam.0 as u32) & 0xFFFF;
                let h = ((lparam.0 as u32) >> 16) & 0xFFFF;
                let _ = viewer.on_resize(w.max(1), h.max(1));
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) as i16) as i32;
                viewer.on_wheel(delta);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
