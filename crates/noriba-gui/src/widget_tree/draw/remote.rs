//! #87: the screen of a remote terminal, painted read-only into the main
//! area or a preview card. The rows are the peer's last full screen; the
//! cursor is always a hollow block (the read-only mark), whatever style the
//! peer reports.

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::ScaledTerminalRenderer;
use noriba_render::{Bounds, Canvas, ClipShape};
use noriba_terminal::{CursorStyle, Row};

use super::GridDrawContext;
use crate::state::remote::RemoteTerminal;

/// The scale that fits a `cols` x `lines` grid of `cell` DIP cells into
/// `area`: never above 1 (a remote screen is not enlarged) and never so large
/// that either side overflows.
pub fn remote_scale(area: Rect, cols: u16, lines: u16, cell: (f32, f32)) -> f32 {
    let native_w = cols as f32 * cell.0;
    let native_h = lines as f32 * cell.1;
    if native_w <= 0.0 || native_h <= 0.0 {
        return 1.0;
    }
    (area.width / native_w)
        .min(area.height / native_h)
        .clamp(0.01, 1.0)
}

/// Paint `remote`'s screen into `area` (top-left aligned, clipped to it).
/// Returns `true`: a remote terminal always has something to show, even an
/// empty grid before its first frame.
pub(super) fn paint_remote_grid(
    canvas: &mut dyn Canvas,
    grid: &mut GridDrawContext<'_>,
    remote: &RemoteTerminal,
    area: Rect,
) -> bool {
    let rows: Vec<&Row> = remote.rows.iter().collect();
    // The painter indexes `lines` rows of `cols` cells: a terminal that has
    // not sent a screen yet (or a peer that sent fewer / narrower rows than it
    // declared) paints only what it has. The scale still follows the declared size.
    let narrowest = rows.iter().map(|r| r.len()).min().unwrap_or(0);
    let cols = remote.cols.min(narrowest);
    let lines = remote.lines.min(rows.len().min(u16::MAX as usize) as u16);
    let cursor = (remote.cursor.visible && remote.cursor.col < cols && remote.cursor.row < lines)
        .then_some((remote.cursor.col, remote.cursor.row, CursorStyle::Block));
    let scale = remote_scale(area, remote.cols, remote.lines, grid.painter.cell_size());
    if scale >= 1.0 {
        canvas.push_clip(ClipShape::Rect {
            bounds: Bounds::from(area),
            antialiased: true,
        });
        grid.painter.paint(
            canvas,
            (area.x, area.y),
            &rows,
            cols,
            lines,
            cursor,
            false,
            &[],
            None,
            &[],
        );
        canvas.pop_clip();
    } else {
        ScaledTerminalRenderer::new(area, scale).draw_with_cursor(
            canvas,
            grid.painter,
            &rows,
            cols,
            lines,
            cursor,
            false,
        );
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: (f32, f32) = (10.0, 20.0);

    #[test]
    fn remote_scale_never_exceeds_one_and_fits_the_larger_grid() {
        let big = Rect::new(0.0, 0.0, 2000.0, 1000.0);
        assert_eq!(remote_scale(big, 80, 24, CELL), 1.0);

        let small = Rect::new(0.0, 0.0, 800.0, 400.0);
        let s = remote_scale(small, 200, 50, CELL);
        assert!(s < 1.0);
        assert!(200.0 * CELL.0 * s <= small.width + 0.01);
        assert!(50.0 * CELL.1 * s <= small.height + 0.01);
        // The tighter axis (height: 1000 native vs 400) decides.
        assert!((50.0 * CELL.1 * s - small.height).abs() < 0.01);
    }
}
