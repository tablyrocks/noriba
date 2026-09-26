//! Records (does not enforce) whether terminal glyphs are ClearType
//! (chroma at edges) or grayscale, outside vs. inside a
//! LAYER_OPTIONS1_NONE layer (spec §2 / §7.2). The AA mode depends on the
//! machine: `GridPainter` forces CLEARTYPE + RGB + NATURAL_SYMMETRIC but
//! inherits the system ClearType level, and a level of 0 (ClearType tuner)
//! yields grayscale even outside any layer. The printed line is copied
//! into the task report / manual QA doc; the assertions only guarantee
//! that both regions actually contain drawn glyphs.
#![cfg(target_os = "windows")]

mod common;

use common::OffscreenTarget;
use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::{GraphicsDevice, GridPainter};
use noriba_terminal::{Row, Terminal};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_ROUNDED_RECT,
};

fn drawn_pixels(buf: &[u8], width: u32, y0: u32, y1: u32, bg: (u8, u8, u8)) -> usize {
    (y0..y1)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .filter(|&(x, y)| common::pixel_at(buf, width, x, y) != bg)
        .count()
}

fn chroma_pixels(buf: &[u8], width: u32, y0: u32, y1: u32) -> usize {
    (y0..y1)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let (r, g, b) = common::pixel_at(buf, width, x, y);
            r != g || g != b
        })
        .count()
}

#[test]
fn aa_mode_probe() {
    let device = GraphicsDevice::new().expect("device");
    // SAFETY: plain DirectWrite COM calls on the device's own factory.
    let cleartype_level = unsafe {
        device
            .dwrite_factory()
            .CreateRenderingParams()
            .expect("rendering params")
            .GetClearTypeLevel()
    };
    let mut painter = GridPainter::new(
        &device,
        &FontConfig::default(),
        &ThemeConfig::default(),
        1.0,
    )
    .expect("painter");
    let mut term = Terminal::new(20, 1);
    term.feed(b"MMMMmmmmWWWW");
    let rows: Vec<&Row> = vec![term.visible_row(0).expect("row")];
    let target = OffscreenTarget::new(&device, 320, 120, 1.0);
    target.draw(&device, |ctx| unsafe {
        // SAFETY: inside draw's BeginDraw/EndDraw.
        ctx.Clear(Some(&painter.background()));
        painter
            .paint(ctx, (4.0, 4.0), &rows, 20, 1, None, true, &[], None)
            .expect("outside");
        let axis = D2D_RECT_F {
            left: 0.0,
            top: 60.0,
            right: 320.0,
            bottom: 120.0,
        };
        let factory = ctx.GetFactory().expect("factory");
        let geo = factory
            .CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: 0.0,
                    top: 50.0,
                    right: 320.0,
                    bottom: 120.0,
                },
                radiusX: 10.0,
                radiusY: 10.0,
            })
            .expect("geo");
        let params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: axis,
            geometricMask: std::mem::ManuallyDrop::new(Some(geo.into())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: windows_numerics::Matrix3x2 {
                M11: 1.0,
                M12: 0.0,
                M21: 0.0,
                M22: 1.0,
                M31: 0.0,
                M32: 0.0,
            },
            opacity: 1.0,
            opacityBrush: std::mem::ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        ctx.PushAxisAlignedClip(&axis, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
        ctx.PushLayer(&params, None);
        painter
            .paint(ctx, (4.0, 64.0), &rows, 20, 1, None, true, &[], None)
            .expect("inside");
        ctx.PopLayer();
        ctx.PopAxisAlignedClip();
    });
    let buf = target.read_back();
    let outside = chroma_pixels(&buf, 320, 0, 50);
    let inside = chroma_pixels(&buf, 320, 60, 120);
    println!(
        "AA probe: outside_layer_chroma={outside} inside_layer_chroma={inside} \
         cleartype_level={cleartype_level}"
    );
    let c = painter.background();
    let to_u8 = |v: f32| (v * 255.0).round() as u8;
    let bg = (to_u8(c.r), to_u8(c.g), to_u8(c.b));
    assert!(
        drawn_pixels(&buf, 320, 0, 50, bg) > 0,
        "no glyphs drawn outside the layer"
    );
    assert!(
        drawn_pixels(&buf, 320, 60, 120, bg) > 0,
        "no glyphs drawn inside the layer"
    );
}
