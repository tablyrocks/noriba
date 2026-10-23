//! Records (does not enforce) whether terminal glyphs are ClearType
//! (chroma at edges) or grayscale, outside vs. inside a
//! LAYER_OPTIONS1_NONE layer (spec §2 / §7.2). The AA mode depends on the
//! machine: the backend forces CLEARTYPE + RGB + NATURAL_SYMMETRIC but
//! inherits the system ClearType level, and a level of 0 (ClearType tuner)
//! yields grayscale even outside any layer. The printed line is copied
//! into the task report / manual QA doc; the assertions only guarantee
//! that both regions actually contain drawn glyphs.
#![cfg(target_os = "windows")]

mod common;

use common::{offscreen, render};
use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::{Bounds, ClipShape, GridPainter, RenderBackend};
use noriba_terminal::{Row, Terminal};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory,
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
    // SAFETY: plain DirectWrite COM calls on a freshly created shared
    // factory, which reports the same system-default rendering params the
    // backend's own factory does.
    let cleartype_level = unsafe {
        let factory: IDWriteFactory =
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DWriteCreateFactory");
        factory
            .CreateRenderingParams()
            .expect("rendering params")
            .GetClearTypeLevel()
    };
    let mut backend = offscreen(320, 120, 1.0);
    let mut painter = GridPainter::new(
        &*backend.font_loader(),
        &FontConfig::default(),
        &ThemeConfig::default(),
        1.0,
    )
    .expect("painter");
    let mut term = Terminal::new(20, 1);
    term.feed(b"MMMMmmmmWWWW");
    let rows: Vec<&Row> = vec![term.visible_row(0).expect("row")];
    let clear = painter.background();
    let buf = render(&mut backend, 1.0, clear, |canvas| {
        painter.paint(canvas, (4.0, 4.0), &rows, 20, 1, None, true, &[], None, &[]);
        // Axis clip 0..320 x 60..120 plus a LAYER_OPTIONS1_NONE layer whose
        // mask is the 10-DIP rounded rect extended up by its radius (top
        // 50) — the same pair the raw-D2D version of this probe pushed.
        canvas.push_clip(ClipShape::BottomRounded {
            bounds: Bounds::new(0.0, 60.0, 320.0, 120.0),
            radius: 10.0,
        });
        painter.paint(
            canvas,
            (4.0, 64.0),
            &rows,
            20,
            1,
            None,
            true,
            &[],
            None,
            &[],
        );
        canvas.pop_clip();
    });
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
