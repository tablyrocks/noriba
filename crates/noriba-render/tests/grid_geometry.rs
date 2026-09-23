//! Where cells land, in physical pixels, for a given DPI / origin /
//! transform.
//!
//! Deliberately draws NO glyphs. Background, selection and cursor fills
//! are all `FillRectangle`, which is rasterisation-independent and
//! therefore identical on every machine — unlike text, whose ClearType
//! gamma comes from the user's system settings. Geometry is also
//! exactly what P2.5 changes, so this is the part worth pinning.
//!
//! Expected positions are derived from `painter.cell_size()` rather than
//! hardcoded, so a different installed font changes the cell size
//! without breaking the test.

#![cfg(target_os = "windows")]

mod common;

use common::{OffscreenTarget, pixel_at};
use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::{GraphicsDevice, GridPainter};
use noriba_terminal::{Cell, Color, Row};

const W: u32 = 320;
const H: u32 = 240;

/// A row whose every cell carries an explicit, distinguishable bg colour.
fn coloured_row(cols: u16, rgb: (u8, u8, u8)) -> Row {
    let mut row = Row::blank(cols);
    for cell in row.cells.iter_mut() {
        *cell = Cell {
            ch: ' ',
            text: None,
            fg: Color::Default,
            bg: Color::Rgb(rgb.0, rgb.1, rgb.2),
            attrs: Default::default(),
        };
    }
    row
}

fn painter(device: &GraphicsDevice) -> GridPainter {
    // The trailing 1.0 is the dpi_scale argument — the pixel-snapping
    // basis these tests want. It does not scale the font.
    GridPainter::new(device, &FontConfig::default(), &ThemeConfig::default(), 1.0)
        .expect("GridPainter::new")
}

/// Guard against a readback that silently hands back a uniform buffer
/// (all zeros, or the clear colour everywhere because nothing was
/// copied). A geometry assertion on such a buffer would pass or fail for
/// reasons that have nothing to do with geometry, so prove the CPU copy
/// carries real content before trusting any single pixel.
fn assert_readback_has_content(buf: &[u8]) {
    assert_eq!(buf.len(), (W * H * 4) as usize, "readback size");
    let first = pixel_at(buf, W, 0, 0);
    let distinct = (0..H)
        .step_by(7)
        .flat_map(|y| (0..W).step_by(11).map(move |x| (x, y)))
        .any(|(x, y)| pixel_at(buf, W, x, y) != first);
    assert!(
        distinct,
        "readback is uniformly {first:?} — the CPU copy is not working"
    );
}

#[test]
fn cell_zero_lands_at_the_origin_at_dpi_one() {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new");
    let mut p = painter(&device);
    let (cw, ch) = p.cell_size();
    let target = OffscreenTarget::new(&device, W, H, 1.0);

    let r0 = coloured_row(4, (255, 0, 0));
    let rows: Vec<&Row> = vec![&r0];

    target.draw(&device, |ctx| {
        unsafe { ctx.Clear(Some(&p.background())) };
        p.paint(ctx, (0.0, 0.0), &rows, 4, 1, None, true, &[], None)
            .expect("paint");
    });
    let buf = target.read_back();
    assert_readback_has_content(&buf);

    // Centre of cell (0, 0).
    let (x, y) = ((cw * 0.5) as u32, (ch * 0.5) as u32);
    assert_eq!(pixel_at(&buf, W, x, y), (255, 0, 0), "cell (0,0) centre");
}

#[test]
fn origin_offsets_every_cell_by_the_same_amount() {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new");
    let mut p = painter(&device);
    let (cw, ch) = p.cell_size();
    let target = OffscreenTarget::new(&device, W, H, 1.0);

    let r0 = coloured_row(4, (0, 255, 0));
    let rows: Vec<&Row> = vec![&r0];

    target.draw(&device, |ctx| {
        unsafe { ctx.Clear(Some(&p.background())) };
        p.paint(ctx, (37.0, 19.0), &rows, 4, 1, None, true, &[], None)
            .expect("paint");
    });
    let buf = target.read_back();
    assert_readback_has_content(&buf);

    let (x, y) = ((37.0 + cw * 0.5) as u32, (19.0 + ch * 0.5) as u32);
    assert_eq!(pixel_at(&buf, W, x, y), (0, 255, 0), "offset cell centre");

    // Just left of the origin must still be the clear colour.
    assert_ne!(pixel_at(&buf, W, 10, 10), (0, 255, 0), "outside the grid");
}

#[test]
fn a_scale_transform_shrinks_the_cell_pitch() {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new");
    let mut p = painter(&device);
    let (cw, ch) = p.cell_size();
    let target = OffscreenTarget::new(&device, W, H, 1.0);

    // Two cells, different colours, so the pitch is observable.
    let mut r0 = coloured_row(2, (0, 0, 255));
    r0.cells[1].bg = Color::Rgb(255, 255, 0);
    let rows: Vec<&Row> = vec![&r0];

    target.draw(&device, |ctx| {
        unsafe {
            ctx.Clear(Some(&p.background()));
            ctx.SetTransform(&scale(0.45));
        }
        p.paint(ctx, (0.0, 0.0), &rows, 2, 1, None, true, &[], None)
            .expect("paint");
        unsafe { ctx.SetTransform(&scale(1.0)) };
    });
    let buf = target.read_back();
    assert_readback_has_content(&buf);

    // Cell 1 now starts at 0.45 * cw instead of cw.
    let x = ((cw * 0.45) + (cw * 0.45 * 0.5)) as u32;
    let y = (ch * 0.45 * 0.5) as u32;
    assert_eq!(pixel_at(&buf, W, x, y), (255, 255, 0), "scaled cell 1");
}

/// Tightens the band the centre-sampling tests above leave open: they
/// tolerate roughly half a cell of drift, which is enough to catch a
/// wrong origin or a missing transform but not a sub-cell shift.
///
/// The boundary is found by scanning for the colour transition rather
/// than asserting a colour at a computed edge. Cell widths are
/// fractional and D2D antialiases a `FillRectangle` edge by default, so
/// the pixels straddling the boundary are blends — an edge-exact
/// assertion would be environment-fragile, which is the opposite of
/// what this file is for. A 2px band absorbs the blend while still
/// catching any drift bigger than that.
#[test]
fn the_cell_boundary_lands_within_two_pixels_of_the_cell_width() {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new");
    let mut p = painter(&device);
    let (cw, ch) = p.cell_size();
    let target = OffscreenTarget::new(&device, W, H, 1.0);

    // Two adjacent cells in different colours, so the x at which the
    // second colour first appears IS the cell boundary.
    let mut r0 = coloured_row(2, (255, 0, 0));
    r0.cells[1].bg = Color::Rgb(255, 255, 0);
    let rows: Vec<&Row> = vec![&r0];

    target.draw(&device, |ctx| {
        unsafe { ctx.Clear(Some(&p.background())) };
        p.paint(ctx, (0.0, 0.0), &rows, 2, 1, None, true, &[], None)
            .expect("paint");
    });
    let buf = target.read_back();
    assert_readback_has_content(&buf);

    let y = (ch * 0.5) as u32;
    let first_yellow = (0..W)
        .find(|&x| pixel_at(&buf, W, x, y) == (255, 255, 0))
        .expect("cell 1 should appear somewhere along the scanline");

    assert!(
        (first_yellow as f32 - cw).abs() <= 2.0,
        "cell 1 starts at x={first_yellow}, expected within 2px of cw={cw}"
    );
}

/// The point of the DIP model: `cell_size()` is a DIP quantity that does
/// not move with DPI, and the target bitmap's DPI is what turns it into
/// physical pixels. So the same cell index lands further out, in
/// physical pixels, as the DPI rises — with no change to the painter.
#[test]
fn a_higher_dpi_puts_the_same_cell_further_out_in_physical_pixels() {
    let device = GraphicsDevice::new().expect("GraphicsDevice::new");
    let mut p = painter(&device);
    let (cw, ch) = p.cell_size();

    for dpi in [1.0_f32, 1.5, 2.0] {
        let target = OffscreenTarget::new(&device, W, H, dpi);
        let mut r0 = coloured_row(2, (0, 0, 255));
        r0.cells[1].bg = Color::Rgb(255, 255, 0);
        let rows: Vec<&Row> = vec![&r0];

        target.draw(&device, |ctx| {
            unsafe { ctx.Clear(Some(&p.background())) };
            p.paint(ctx, (0.0, 0.0), &rows, 2, 1, None, true, &[], None)
                .expect("paint");
        });
        let buf = target.read_back();
        assert_readback_has_content(&buf);

        // Cell 1's centre in PHYSICAL pixels is (cw * 1.5) * dpi.
        let x = ((cw * 1.5) * dpi) as u32;
        let y = ((ch * 0.5) * dpi) as u32;
        assert_eq!(
            pixel_at(&buf, W, x, y),
            (255, 255, 0),
            "cell 1 centre at dpi {dpi}"
        );
    }
}

fn scale(f: f32) -> windows_numerics::Matrix3x2 {
    windows_numerics::Matrix3x2 {
        M11: f,
        M12: 0.0,
        M21: 0.0,
        M22: f,
        M31: 0.0,
        M32: 0.0,
    }
}
