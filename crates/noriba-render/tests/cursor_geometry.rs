#![cfg(target_os = "windows")]

mod common;

use common::{OffscreenTarget, pixel_at};
use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::{GraphicsDevice, GridPainter};
use noriba_terminal::{Cell, Color, CursorStyle, Row};

const W: u32 = 320;
const H: u32 = 240;

#[test]
fn block_cursor_on_wide_char_spans_two_cells() {
    let Ok(device) = GraphicsDevice::new() else {
        return;
    };
    let Ok(mut painter) = GridPainter::new(
        &device,
        &FontConfig::default(),
        &ThemeConfig::default(),
        1.0,
    ) else {
        return;
    };
    let (cw, ch) = painter.cell_size();

    // Prepare a row with a wide character at col 0 (cells 0 and 1)
    let mut row = Row::blank(10);
    row.cells[0] = Cell {
        ch: 'あ',
        text: None,
        fg: Color::Rgb(0, 0, 0),
        bg: Color::Rgb(255, 0, 0), // Red background
        attrs: Default::default(),
    };
    row.cells[1] = Cell {
        ch: ' ',
        text: None,
        fg: Color::Rgb(0, 0, 0),
        bg: Color::Rgb(255, 0, 0), // Continuation cell also red
        attrs: Default::default(),
    };

    let rows = [&row];
    let target = OffscreenTarget::new(&device, W, H, 1.0);

    target.draw(&device, |ctx| {
        unsafe {
            ctx.Clear(Some(
                &windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            ));
        }
        let cursor = Some((0u16, 0u16, CursorStyle::Block));
        painter
            .paint(ctx, (0.0, 0.0), &rows, 10, 1, cursor, true, &[], None)
            .expect("paint");
    });

    let readback = target.read_back();

    // The cursor background fill in default theme is default_fg (typically dark/light text color).
    // Cell 0 midpoint: x = cw * 0.5, y = ch * 0.5
    // Cell 1 midpoint: x = cw * 1.5, y = ch * 0.5
    let p_cell1 = pixel_at(&readback, W, (cw * 1.5) as u32, (ch * 0.5) as u32);

    // Cell 1 must NOT be the original red background (255, 0, 0)
    // It must be covered by the cursor fill rectangle.
    assert_ne!(
        p_cell1,
        (255, 0, 0),
        "Cell 1 should be covered by the cursor block, not plain red bg"
    );
}

#[test]
fn block_cursor_on_continuation_cell_spans_two_cells() {
    let Ok(device) = GraphicsDevice::new() else {
        return;
    };
    let Ok(mut painter) = GridPainter::new(
        &device,
        &FontConfig::default(),
        &ThemeConfig::default(),
        1.0,
    ) else {
        return;
    };
    let (cw, ch) = painter.cell_size();

    // Wide character at col 0, cursor at continuation cell (col 1)
    let mut row = Row::blank(10);
    row.cells[0] = Cell {
        ch: 'あ',
        text: None,
        fg: Color::Rgb(0, 0, 0),
        bg: Color::Rgb(255, 0, 0),
        attrs: Default::default(),
    };
    row.cells[1] = Cell {
        ch: ' ',
        text: None,
        fg: Color::Rgb(0, 0, 0),
        bg: Color::Rgb(255, 0, 0),
        attrs: Default::default(),
    };

    let rows = [&row];
    let target = OffscreenTarget::new(&device, W, H, 1.0);

    target.draw(&device, |ctx| {
        unsafe {
            ctx.Clear(Some(
                &windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            ));
        }
        // Cursor placed on continuation cell 1
        let cursor = Some((1u16, 0u16, CursorStyle::Block));
        painter
            .paint(ctx, (0.0, 0.0), &rows, 10, 1, cursor, true, &[], None)
            .expect("paint");
    });

    let readback = target.read_back();

    let p_cell1 = pixel_at(&readback, W, (cw * 1.5) as u32, (ch * 0.5) as u32);
    assert_ne!(
        p_cell1,
        (255, 0, 0),
        "Cell 1 should be covered when cursor is on continuation cell"
    );
}

#[test]
fn underscore_cursor_on_wide_char_spans_two_cells() {
    let Ok(device) = GraphicsDevice::new() else {
        return;
    };
    let Ok(mut painter) = GridPainter::new(
        &device,
        &FontConfig::default(),
        &ThemeConfig::default(),
        1.0,
    ) else {
        return;
    };
    let (cw, ch) = painter.cell_size();

    let mut row = Row::blank(10);
    row.cells[0] = Cell {
        ch: 'あ',
        text: None,
        fg: Color::Rgb(0, 0, 0),
        bg: Color::Rgb(255, 0, 0),
        attrs: Default::default(),
    };
    row.cells[1] = Cell {
        ch: ' ',
        text: None,
        fg: Color::Rgb(0, 0, 0),
        bg: Color::Rgb(255, 0, 0),
        attrs: Default::default(),
    };

    let rows = [&row];
    let target = OffscreenTarget::new(&device, W, H, 1.0);

    target.draw(&device, |ctx| {
        unsafe {
            ctx.Clear(Some(
                &windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            ));
        }
        let cursor = Some((0u16, 0u16, CursorStyle::Underscore));
        painter
            .paint(ctx, (0.0, 0.0), &rows, 10, 1, cursor, true, &[], None)
            .expect("paint");
    });

    let readback = target.read_back();

    // At the bottom of Cell 1, the underscore cursor should cover the red background
    let bottom_y = (ch - 1.0) as u32;
    let p_cell1_bottom = pixel_at(&readback, W, (cw * 1.5) as u32, bottom_y);
    assert_ne!(
        p_cell1_bottom,
        (255, 0, 0),
        "Cell 1 bottom should be covered by underscore cursor"
    );
}

#[test]
fn block_cursor_on_narrow_char_does_not_span_second_cell() {
    let Ok(device) = GraphicsDevice::new() else {
        return;
    };
    let Ok(mut painter) = GridPainter::new(
        &device,
        &FontConfig::default(),
        &ThemeConfig::default(),
        1.0,
    ) else {
        return;
    };
    let (cw, ch) = painter.cell_size();

    // Narrow character at col 0
    let mut row = Row::blank(10);
    row.cells[0] = Cell {
        ch: 'a',
        text: None,
        fg: Color::Rgb(0, 0, 0),
        bg: Color::Rgb(255, 0, 0),
        attrs: Default::default(),
    };
    row.cells[1] = Cell {
        ch: 'b',
        text: None,
        fg: Color::Rgb(0, 0, 0),
        bg: Color::Rgb(255, 0, 0),
        attrs: Default::default(),
    };

    let rows = [&row];
    let target = OffscreenTarget::new(&device, W, H, 1.0);

    target.draw(&device, |ctx| {
        unsafe {
            ctx.Clear(Some(
                &windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            ));
        }
        let cursor = Some((0u16, 0u16, CursorStyle::Block));
        painter
            .paint(ctx, (0.0, 0.0), &rows, 10, 1, cursor, true, &[], None)
            .expect("paint");
    });

    let readback = target.read_back();

    // Cell 1 should retain its red background since 'a' is single-cell
    let p_cell1 = pixel_at(&readback, W, (cw * 1.5) as u32, (ch * 0.5) as u32);
    assert_eq!(
        p_cell1,
        (255, 0, 0),
        "Cell 1 should remain red because cursor on cell 0 is single-cell"
    );
}
