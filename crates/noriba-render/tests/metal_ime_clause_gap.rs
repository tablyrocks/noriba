//! v0.5.0-mac.4 F1 (spec §6-2): on a real Metal device, a clause boundary
//! opens a gap in the next clause's underline and the target clause is
//! filled with the scheme's blue, not underlined. Run with
//! `NORIBA_REQUIRE_METAL=1` on a Mac so a missing device fails instead of
//! skipping.
#![cfg(target_os = "macos")]

use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::GridPainter;
use noriba_render::grid::{CompositionView, composition_target_colors};
use noriba_render::metal::test_support::Offscreen;
use noriba_terminal::Row;

const SCALE: f32 = 2.0;

fn close(actual: (u8, u8, u8), expected: (u8, u8, u8)) -> bool {
    let d = |a: u8, b: u8| (a as i16 - b as i16).abs() <= 8;
    d(actual.0, expected.0) && d(actual.1, expected.1) && d(actual.2, expected.2)
}

#[test]
fn clause_boundary_gaps_the_underline_and_the_target_is_filled_blue() {
    let Some(off) = Offscreen::new("clause_boundary_gaps_the_underline", 256, 64) else {
        return;
    };
    let theme = ThemeConfig::default();
    let font = FontConfig {
        family: "Menlo".into(),
        size: 16.0,
    };
    let mut painter =
        GridPainter::new(off.font_loader.as_ref(), &font, &theme, SCALE).expect("GridPainter::new");
    let (cw, ch) = painter.cell_size();
    let row = Row::blank(10);
    // Clause 1 "ab" = target (attr 1), clause 2 "cd" = converted (attr 2).
    // No descenders, so glyph ink never reaches the underline rows.
    let view = CompositionView {
        text: "abcd",
        attrs: &[1, 1, 2, 2],
        clauses: &[0, 2, 4],
        cursor_wchar: 2,
        col: 0,
        row: 0,
    };
    let buf = off.render(SCALE, |canvas| {
        painter.paint(
            canvas,
            (0.0, 0.0),
            &[&row],
            10,
            1,
            None,
            true,
            &[],
            Some(view),
            &[],
        );
    });

    // Same thickness expression as the painter; sample the middle row of
    // the underline band.
    let thickness = (ch * 0.08).clamp(1.0, 2.0);
    let y = ((ch - thickness / 2.0) * SCALE) as usize;
    // Gap edges exactly as `underline_x_range` rounds them (physical px).
    let boundary = 2.0 * cw;
    let prev_right = ((boundary - 0.5) * SCALE).round() as usize;
    let next_left = ((boundary + 0.5) * SCALE).round() as usize;
    assert!(next_left > prev_right, "a gap of at least one pixel");

    let fg = theme.default_fg;
    let fg = (fg.0, fg.1, fg.2);
    let (fill, _) = composition_target_colors(&theme);
    let to8 = |v: f32| (v * 255.0).round() as u8;
    let fill = (to8(fill.r), to8(fill.g), to8(fill.b));
    let bg = theme.default_bg;
    let bg = (bg.0, bg.1, bg.2);

    // The target clause is not underlined (its fill shows) …
    assert!(
        close(off.rgb(&buf, prev_right - 2, y), fill),
        "target clause has no underline"
    );
    // … while the next clause is underlined …
    assert!(
        close(off.rgb(&buf, next_left + 1, y), fg),
        "next clause underline"
    );
    // … and the gap before it is not (the backgrounds show through).
    for x in prev_right..next_left {
        let px = off.rgb(&buf, x, y);
        assert!(
            !close(px, fg),
            "gap pixel x={x} must not be underlined, got {px:?}"
        );
    }
    // Target clause keeps its fill (top-left, away from ink);
    // the converted clause does not.
    assert!(close(off.rgb(&buf, 2, 2), fill), "target fill");
    let second_clause_x = (boundary * SCALE) as usize + 3;
    assert!(
        close(off.rgb(&buf, second_clause_x, 2), bg),
        "non-target has no highlight"
    );
}
