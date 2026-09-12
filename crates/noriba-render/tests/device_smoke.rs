#![cfg(target_os = "windows")]

use noriba_render::{GraphicsDevice, TextEngine};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_SIZE_U, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    ID2D1RenderTarget,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::core::Interface;

#[test]
fn graphics_device_initializes_without_error() {
    let dev = GraphicsDevice::new().expect("GraphicsDevice::new should succeed on Windows");
    // Just prove we hold references to the two factories.
    let _ = dev.d2d_context();
    let _ = dev.dwrite_factory();
}

#[test]
fn draw_cluster_family_emoji_does_not_panic() {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new should succeed on Windows");
    // 16.0 DIPs at a 1.0 pixel-snapping basis; this test only cares that
    // shaping a multi-scalar cluster does not panic.
    let text_engine = TextEngine::new(&device, "Segoe UI", 16.0, 1.0)
        .expect("TextEngine::new should succeed on Windows");

    // A standalone target bitmap (no HWND / swap chain required) so
    // DrawText has somewhere to render into. Mirrors the placeholder
    // bitmap technique in `swapchain::RenderSurface::resize`.
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        colorContext: std::mem::ManuallyDrop::new(None),
    };
    let ctx = device.d2d_context();
    let bitmap = unsafe {
        ctx.CreateBitmap(
            D2D_SIZE_U {
                width: 64,
                height: 64,
            },
            None,
            0,
            &props,
        )
        .expect("CreateBitmap should succeed")
    };
    unsafe { ctx.SetTarget(&bitmap) };

    let render_target: ID2D1RenderTarget = ctx
        .cast()
        .expect("cast to ID2D1RenderTarget should succeed");
    let brush = unsafe {
        render_target
            .CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
                None,
            )
            .expect("CreateSolidColorBrush should succeed")
    };

    unsafe {
        ctx.BeginDraw();
        text_engine.draw_cluster(ctx, "👨\u{200D}👩\u{200D}👧", 0.0, 0.0, &brush, 2);
        text_engine.draw_cluster(ctx, "❤\u{FE0F}", 0.0, 20.0, &brush, 2);
        text_engine.draw_cluster(ctx, "🇯🇵", 0.0, 40.0, &brush, 2);
        ctx.EndDraw(None, None)
            .expect("EndDraw should not report an HRESULT error");
    }
}
