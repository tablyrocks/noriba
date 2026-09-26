//! Win32 window + WM_PAINT loop for the gallery viewer.
//!
//! Structurally mirrors `noriba-gui/src/window.rs` at a smaller scale:
//! a wnd_proc, a `Runner`-like struct that owns the GraphicsDevice and
//! RenderSurface, and a `run_event_loop`. Simplified because gallery
//! has no PTY, no blink timer, no IME, no clipboard.

use anyhow::{Context, Result};
use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::d2d::D2dBackend;
use noriba_render::{Color, GridPainter, RenderBackend, RenderFrame};
use noriba_terminal::Terminal;
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ValidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetClientRect,
    GetMessageW, GetWindowLongPtrW, IDC_ARROW, LoadCursorW, MSG, PostQuitMessage, RegisterClassExW,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, WHEEL_DELTA, WM_DESTROY, WM_DPICHANGED, WM_MOUSEWHEEL, WM_PAINT, WM_SIZE,
    WNDCLASSEXW, WS_EX_APPWINDOW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, PCWSTR};

use crate::fonts::LegacyFontLoader;
use crate::primitives::ElevationShadow;
use crate::tokens::{Elevation, Palette};
use crate::ui_fonts::UiFonts;

pub struct Viewer {
    hwnd: HWND,
    /// Owns the Direct2D device, swap chain and brush cache. Legacy
    /// gallery primitives/widgets are reached via `backend.legacy_device()`
    /// until they migrate onto `Canvas` (Task 10+).
    backend: D2dBackend,
    fonts: UiFonts,
    palette: Palette,
    /// Pre-baked once in `Viewer::new` — `ElevationShadow::new_baked`
    /// swaps the shared device context's render target and must not be
    /// called between `begin_draw`/`end_draw` (see its doc comment), so
    /// `render()` must never bake on the fly.
    elevation_shadows: [ElevationShadow; 3],
    /// The real terminal renderer, borrowed by widget #9. Built once
    /// because it owns brushes and a text engine.
    grid_painter: GridPainter,
    /// Canned terminal state the scaled-renderer showcase draws. Fixed
    /// content, so every run poses the same visual question.
    sample: Terminal,
    /// Scroll offset in **DIPs**, matching `canvas_height_dip`.
    scroll_y_dip: f32,
    /// Total laid-out canvas height in **DIPs**, not pixels: it is the sum
    /// of the `calculate_total_height()` functions, which add up DIP layout
    /// tokens. Anything compared against it must be in DIPs too.
    canvas_height_dip: f32,
    /// Physical client pixels — the unit `WM_SIZE` and `GetClientRect`
    /// report, and the unit `RenderSurface::resize` consumes, which is why
    /// it is stored this way rather than in DIPs. **Every DIP consumer must
    /// go through `client_size_dip()`**; handing this value straight to
    /// layout code silently mis-scales it on any non-96-DPI monitor.
    client_size: (u32, u32),
    /// DPI scale relative to 96. Kept so `on_dpi_changed` can hand the
    /// new value to the surface; the widgets themselves work in DIPs and
    /// never see it.
    dpi_scale: f32,
}

impl Viewer {
    pub fn new(hwnd: HWND, width: u32, height: u32, dpi_scale: f32) -> Result<Self> {
        let dpi_scale = dpi_scale.max(0.1);
        let backend = D2dBackend::new(hwnd, width, height, dpi_scale).context("D2dBackend::new")?;
        let fonts = UiFonts::new(backend.font_loader())
            .context("UiFonts::new")?
            .with_legacy(
                LegacyFontLoader::new(backend.legacy_device().dwrite_factory())
                    .context("LegacyFontLoader::new")?,
            );
        let elevation_shadows = [
            ElevationShadow::new_baked(backend.legacy_device(), Elevation::Level1, 20.0)
                .context("bake Level1 shadow")?,
            ElevationShadow::new_baked(backend.legacy_device(), Elevation::Level2, 20.0)
                .context("bake Level2 shadow")?,
            ElevationShadow::new_baked(backend.legacy_device(), Elevation::TerminalGlow, 20.0)
                .context("bake TerminalGlow shadow")?,
        ];
        // Built last: `GridPainter::new` pins the shared context's text
        // rendering params (ClearType / NATURAL_SYMMETRIC), and baking the
        // elevation shadows swaps that same context's render target. Doing
        // the painter afterwards keeps those two out of each other's way.
        let grid_painter = GridPainter::new(
            backend.legacy_device(),
            &FontConfig::default(),
            &ThemeConfig::default(),
            dpi_scale,
        )
        .context("GridPainter::new")?;
        Ok(Self {
            hwnd,
            backend,
            fonts,
            palette: Palette::mint_and_sky_studio_light(),
            elevation_shadows,
            grid_painter,
            sample: crate::sample_terminal::build(60, 18),
            scroll_y_dip: 0.0,
            canvas_height_dip: crate::viewer::sections::calculate_total_height()
                + crate::viewer::widget_sections::calculate_total_height()
                + crate::viewer::modal_sections::calculate_total_height(),
            client_size: (width, height),
            dpi_scale,
        })
    }

    /// The client area in DIPs — the single conversion point between the
    /// physical `client_size` and the DIP coordinate space every layout
    /// function works in. Use this, never `client_size`, when the value
    /// meets a layout coordinate.
    fn client_size_dip(&self) -> (f32, f32) {
        let (w, h) = self.client_size;
        (w as f32 / self.dpi_scale, h as f32 / self.dpi_scale)
    }

    pub fn render(&mut self) -> Result<()> {
        let (cw, _) = self.client_size_dip();
        // top_y is negated scroll so scrolling down moves content up.
        let top_y = -self.scroll_y_dip;

        let mut frame = self
            .backend
            .begin_frame(self.dpi_scale)
            .context("begin_frame")?;
        let canvas = frame.canvas();
        let [r, g, b, a] = self.palette.canvas_bg.to_rgba_f32(1.0);
        canvas.clear(Color { r, g, b, a });
        crate::viewer::sections::draw_primitives_page(
            canvas,
            &self.fonts,
            &self.palette,
            &self.elevation_shadows,
            cw,
            top_y,
        );
        crate::viewer::widget_sections::draw_widgets_page(
            canvas,
            &self.fonts,
            &self.palette,
            &self.elevation_shadows,
            &mut self.grid_painter,
            &self.sample,
            cw,
            top_y + crate::viewer::sections::calculate_total_height(),
        );
        crate::viewer::modal_sections::draw_modals_page(
            canvas,
            &self.fonts,
            &self.palette,
            &self.elevation_shadows,
            cw,
            top_y
                + crate::viewer::sections::calculate_total_height()
                + crate::viewer::widget_sections::calculate_total_height(),
        );
        frame.end_frame().context("end_frame")
    }

    /// Pull the scroll offset back into the range the current viewport
    /// allows. Both sides of that range can move, so this has to run after
    /// any of them changes: the offset itself (`on_wheel`), the viewport in
    /// pixels (`on_resize`) and the viewport in DIPs (`on_dpi_changed`).
    /// The DPI path is the non-obvious one — crossing 150% -> 100% grows
    /// the viewport in DIPs and so shrinks `max_scroll`, which without this
    /// would leave the canvas parked past its own bottom, showing empty
    /// space until the next wheel notch happened to nudge it back.
    fn clamp_scroll(&mut self) {
        let (_, h) = self.client_size_dip();
        let max_scroll = (self.canvas_height_dip - h).max(0.0);
        self.scroll_y_dip = self.scroll_y_dip.clamp(0.0, max_scroll);
    }

    pub fn on_wheel(&mut self, delta: i32) {
        let step = (delta as f32) / (WHEEL_DELTA as f32) * -60.0;
        self.scroll_y_dip += step;
        self.clamp_scroll();
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn on_resize(&mut self, w: u32, h: u32) -> Result<()> {
        self.client_size = (w, h);
        // Before the `?` below: a failed surface resize must not leave the
        // scroll offset stale for the viewport we already recorded.
        self.clamp_scroll();
        self.backend.resize(w, h).context("backend resize")?;
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
        Ok(())
    }

    /// The window has landed on a monitor with a different DPI. Only the
    /// surface needs telling — it pushes the new DPI onto the Direct2D
    /// context, which is what rescales every subsequent draw. The baked
    /// elevation shadows are deliberately not re-baked: they are baked at
    /// 96 and stretched at draw time, so they follow the context's DPI on
    /// their own.
    ///
    /// The `GridPainter` is the one exception. It does not scale anything
    /// by DPI either, but it holds the DPI as the basis for snapping glyph
    /// rects onto physical pixels; left stale after a monitor change, only
    /// widget #9's text goes soft while the rest of the canvas looks right
    /// — a symptom nobody would trace back to here.
    pub fn on_dpi_changed(&mut self, scale: f32) -> Result<()> {
        self.dpi_scale = scale.max(0.1);
        self.grid_painter.set_dpi(self.dpi_scale);
        // The viewport's size in DIPs just changed even though its size in
        // pixels did not, so the scroll range moved with it.
        self.clamp_scroll();
        self.backend
            .set_dpi(self.dpi_scale)
            .context("backend set_dpi")?;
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

        // Ask the OS what DPI this window was born on, so the first frame
        // is already the right physical size on a 150% laptop panel
        // rather than correcting itself only after a monitor drag.
        let dpi = GetDpiForWindow(hwnd);
        let dpi_scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };

        let viewer = Box::new(Viewer::new(hwnd, cw, ch, dpi_scale)?);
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
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Viewer;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let viewer = &mut *ptr;

        match msg {
            WM_PAINT => {
                let _ = viewer.render();
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }
            WM_SIZE => {
                let w = (lparam.0 as u32) & 0xFFFF;
                let h = ((lparam.0 as u32) >> 16) & 0xFFFF;
                let _ = viewer.on_resize(w.max(1), h.max(1));
                LRESULT(0)
            }
            WM_DPICHANGED => {
                // wparam's low word is the new X DPI (Windows guarantees
                // the Y DPI in the high word matches it for one monitor).
                // lparam points at the rect the OS suggests for the
                // window; adopt it so the window lands on the new monitor
                // at the same physical size, then tell the viewer about
                // the new scale. A null rect means there is nothing to
                // adopt — still forward the scale.
                let dpi_x = (wparam.0 & 0xffff) as u32;
                let scale = if dpi_x == 0 { 1.0 } else { dpi_x as f32 / 96.0 };
                let rect_ptr = lparam.0 as *const RECT;
                if !rect_ptr.is_null() {
                    let rect = *rect_ptr;
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                let _ = viewer.on_dpi_changed(scale);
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
