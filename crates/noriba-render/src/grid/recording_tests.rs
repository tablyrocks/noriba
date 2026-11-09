//! `RecordingCanvas` + `FakeFontLoader` tests: pin the op stream the
//! painter emits, on every target (spec §6.2).

use super::*;
use crate::{DrawCmd, FakeFontLoader, RecordingCanvas};

/// FakeFontLoader size 10 → cell (6.0, 12.5).
fn painter(fonts: &FakeFontLoader, dpi: f32) -> GridPainter {
    let font = FontConfig {
        family: "Fake Mono".into(),
        size: 10.0,
    };
    GridPainter::new(fonts, &font, &ThemeConfig::default(), dpi).expect("GridPainter::new")
}

fn theme_rgb(c: noriba_config::RgbColor) -> Color {
    Color::from_rgb8(c.0, c.1, c.2)
}

#[test]
fn grid_paint_emits_push_and_pop_clip_matching_grid_bounds() {
    let fonts = FakeFontLoader::new();
    let mut p = painter(&fonts, 1.0);
    let row = Row::blank(10);
    let mut c = RecordingCanvas::new(1.0);
    p.paint(
        &mut c,
        (4.0, 8.0),
        &[&row],
        10,
        1,
        None,
        true,
        &[],
        None,
        &[],
    );
    assert_eq!(
        c.cmds.first(),
        Some(&DrawCmd::PushClip(ClipShape::Rect {
            bounds: Bounds::new(4.0, 8.0, 4.0 + 10.0 * 6.0, 8.0 + 12.5),
            antialiased: true,
        }))
    );
    assert_eq!(c.cmds.last(), Some(&DrawCmd::PopClip));
}

#[test]
fn a_new_painter_reports_fake_metrics_and_theme_background() {
    let fonts = FakeFontLoader::new();
    let p = painter(&fonts, 1.0);
    assert_eq!(p.cell_size(), (6.0, 12.5));
    assert_eq!(p.background(), theme_rgb(ThemeConfig::default().default_bg));
}

#[test]
fn a_bg_span_coalesces_into_one_fill_rect_per_same_colour_run() {
    let fonts = FakeFontLoader::new();
    let mut p = painter(&fonts, 1.0);
    let mut row = Row::blank(6);
    row.cells[1].bg = TermColor::Rgb(10, 20, 30);
    row.cells[2].bg = TermColor::Rgb(10, 20, 30);
    row.cells[3].bg = TermColor::Rgb(10, 20, 30);
    row.cells[4].bg = TermColor::Indexed(2);
    let mut c = RecordingCanvas::new(1.0);
    p.paint(
        &mut c,
        (1.0, 2.0),
        &[&row],
        6,
        1,
        None,
        true,
        &[],
        None,
        &[],
    );
    let fills: Vec<_> = c
        .cmds
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::FillRect { bounds, color } => Some((*bounds, *color)),
            _ => None,
        })
        .collect();
    let palette = build_256_palette(&ThemeConfig::default().palette);
    let (r2, g2, b2) = palette[2];
    assert_eq!(
        fills,
        vec![
            // Whole-grid default background first.
            (
                Bounds::new(1.0, 2.0, 1.0 + 6.0 * 6.0, 2.0 + 12.5),
                theme_rgb(ThemeConfig::default().default_bg)
            ),
            // Cols 1..4 as a single run in the exact RGB colour.
            (
                Bounds::new(1.0 + 6.0, 2.0, 1.0 + 4.0 * 6.0, 2.0 + 12.5),
                Color::from_rgb8(10, 20, 30)
            ),
            // Col 4 in palette[2].
            (
                Bounds::new(1.0 + 4.0 * 6.0, 2.0, 1.0 + 5.0 * 6.0, 2.0 + 12.5),
                Color::from_rgb8(r2, g2, b2)
            ),
        ]
    );
    // Blank row: no glyphs.
    assert!(!c.cmds.iter().any(|cmd| matches!(cmd, DrawCmd::Text { .. })));
}

#[test]
fn b_focused_block_cursor_fills_then_restamps_the_glyph_in_default_bg() {
    let fonts = FakeFontLoader::new();
    let mut p = painter(&fonts, 1.0);
    let mut row = Row::blank(4);
    row.cells[2].ch = 'x';
    let mut c = RecordingCanvas::new(1.0);
    p.paint(
        &mut c,
        (0.0, 0.0),
        &[&row],
        4,
        1,
        Some((2, 0, CursorStyle::Block)),
        true,
        &[],
        None,
        &[],
    );
    let theme = ThemeConfig::default();
    let n = c.cmds.len();
    assert!(n >= 3);
    assert_eq!(c.cmds[n - 1], DrawCmd::PopClip);
    assert_eq!(
        c.cmds[n - 3],
        DrawCmd::FillRect {
            bounds: Bounds::new(12.0, 0.0, 18.0, 12.5),
            color: theme_rgb(theme.default_fg),
        }
    );
    match &c.cmds[n - 2] {
        DrawCmd::Text {
            text,
            color,
            bounds,
            ..
        } => {
            assert_eq!(text, "x");
            assert_eq!(*color, theme_rgb(theme.default_bg));
            assert_eq!(*bounds, Bounds::new(12.0, 0.0, 18.0, 12.5));
        }
        other => panic!("expected the re-stamped glyph, got {other:?}"),
    }
}

#[test]
fn c_unfocused_block_cursor_strokes_the_hollow_inset_rect() {
    let fonts = FakeFontLoader::new();
    let mut p = painter(&fonts, 1.5);
    let row = Row::blank(4);
    let mut c = RecordingCanvas::new(1.5);
    p.paint(
        &mut c,
        (0.0, 0.0),
        &[&row],
        4,
        1,
        Some((1, 0, CursorStyle::Block)),
        false,
        &[],
        None,
        &[],
    );
    let strokes: Vec<_> = c
        .cmds
        .iter()
        .filter(|cmd| matches!(cmd, DrawCmd::StrokeRect { .. }))
        .collect();
    assert_eq!(
        strokes,
        vec![&DrawCmd::StrokeRect {
            bounds: hollow_cursor_inset_rect(Bounds::new(6.0, 0.0, 12.0, 12.5), 1.5),
            color: theme_rgb(ThemeConfig::default().default_fg),
            width: 1.5,
        }]
    );
    // No reverse-video fill for the unfocused cursor: only the grid bg.
    let fills = c
        .cmds
        .iter()
        .filter(|cmd| matches!(cmd, DrawCmd::FillRect { .. }))
        .count();
    assert_eq!(fills, 1);
}

#[test]
fn d_glyph_text_runs_no_wrap_do_not_clip_and_enable_colour_glyphs() {
    let fonts = FakeFontLoader::new();
    // 1.5 so the snapped origin differs from the raw one.
    let mut p = painter(&fonts, 1.5);
    let mut row = Row::blank(4);
    row.cells[1].ch = 'a';
    row.cells[2].text = Some("👍🏽".into());
    row.cells[2].ch = '👍';
    let mut c = RecordingCanvas::new(1.5);
    p.paint(
        &mut c,
        (0.3, 0.7),
        &[&row],
        4,
        1,
        None,
        true,
        &[],
        None,
        &[],
    );
    let texts: Vec<_> = c
        .cmds
        .iter()
        .filter(|cmd| matches!(cmd, DrawCmd::Text { .. }))
        .collect();
    assert_eq!(texts.len(), 2);
    for t in &texts {
        let DrawCmd::Text {
            wrap,
            clip,
            color_glyphs,
            h_align,
            v_align,
            ..
        } = t
        else {
            unreachable!()
        };
        assert!(!*wrap);
        assert!(!*clip);
        assert!(*color_glyphs);
        assert_eq!(*h_align, HAlign::Leading);
        assert_eq!(*v_align, VAlign::Top);
    }
    let DrawCmd::Text { text, bounds, .. } = texts[0] else {
        unreachable!()
    };
    assert_eq!(text, "a");
    let left = snap_to_pixel(0.3 + 6.0, 1.5);
    let top = snap_to_pixel(0.7, 1.5);
    assert_eq!(*bounds, Bounds::new(left, top, left + 6.0, top + 12.5));
    let DrawCmd::Text { text, bounds, .. } = texts[1] else {
        unreachable!()
    };
    assert_eq!(text, "👍🏽");
    let left = snap_to_pixel(0.3 + 2.0 * 6.0, 1.5);
    let span = cluster_cell_width("👍🏽").max(1) as f32;
    assert_eq!(bounds.right, left + 6.0 * span);
}

#[test]
fn e_ime_hint_style_draws_the_glyph_at_half_alpha_without_underline_then_the_caret() {
    let fonts = FakeFontLoader::new();
    let mut p = painter(&fonts, 1.0);
    let row = Row::blank(6);
    let mut c = RecordingCanvas::new(1.0);
    // "私" with attr 3 (Hint).
    p.paint(
        &mut c,
        (0.0, 0.0),
        &[&row],
        6,
        1,
        None,
        true,
        &[],
        Some(CompositionView {
            text: "私",
            attrs: &[3],
            clauses: &[],
            cursor_wchar: 0,
            col: 1,
            row: 0,
        }),
        &[],
    );
    let fg = ThemeConfig::default().default_fg;
    let hint = Color {
        r: fg.0 as f32 / 255.0,
        g: fg.1 as f32 / 255.0,
        b: fg.2 as f32 / 255.0,
        a: 0.5,
    };
    let n = c.cmds.len();
    assert_eq!(c.cmds[n - 1], DrawCmd::PopClip);
    // Overlay = bg fill + glyph (no underline for Hint), then the caret
    // (typing: no target clause) — 2 px centred on x = 6.
    assert_eq!(
        c.cmds[n - 4],
        DrawCmd::FillRect {
            bounds: Bounds::new(6.0, 0.0, 18.0, 12.5),
            color: theme_rgb(ThemeConfig::default().default_bg),
        }
    );
    match &c.cmds[n - 3] {
        DrawCmd::Text { text, color, .. } => {
            assert_eq!(text, "私");
            assert_eq!(*color, hint);
            assert_eq!(color.a, 0.5);
        }
        other => panic!("expected the hint glyph, got {other:?}"),
    }
    assert_eq!(
        c.cmds[n - 2],
        DrawCmd::FillRect {
            bounds: Bounds::new(5.0, 0.0, 7.0, 12.5),
            color: theme_rgb(ThemeConfig::default().default_fg),
        }
    );
}

fn scheme_painter(fonts: &FakeFontLoader, id: &str) -> GridPainter {
    let font = FontConfig {
        family: "Fake Mono".into(),
        size: 10.0,
    };
    let theme = noriba_config::find_color_scheme(id)
        .expect("scheme")
        .to_theme_config();
    GridPainter::new(fonts, &font, &theme, 1.0).expect("GridPainter::new")
}

/// `a b r z` with `r` in ANSI red, cols 0..=2 selected.
fn selected_row_glyph_colours(p: &mut GridPainter) -> Vec<(String, Color)> {
    let mut row = Row::blank(4);
    for (i, ch) in ['a', 'b', 'r', 'z'].into_iter().enumerate() {
        row.cells[i].ch = ch;
    }
    row.cells[2].fg = TermColor::Indexed(1);
    let mut c = RecordingCanvas::new(1.0);
    p.paint(
        &mut c,
        (0.0, 0.0),
        &[&row],
        4,
        1,
        None,
        true,
        &[(0, 0, 2)],
        None,
        &[],
    );
    c.cmds
        .iter()
        .filter_map(|cmd| match cmd {
            DrawCmd::Text { text, color, .. } => Some((text.clone(), *color)),
            _ => None,
        })
        .collect()
}

#[test]
fn unreadable_selected_text_is_swapped_on_campbells_white_selection() {
    let fonts = FakeFontLoader::new();
    let mut p = scheme_painter(&fonts, "campbell");
    let black = Color::from_rgb8(0, 0, 0);
    let grey = Color::from_rgb8(204, 204, 204);
    assert_eq!(
        selected_row_glyph_colours(&mut p),
        vec![
            ("a".into(), black),
            ("b".into(), black),
            // Campbell red (197, 15, 31) reads at about 6.1 : 1 on white.
            ("r".into(), Color::from_rgb8(197, 15, 31)),
            // Not selected.
            ("z".into(), grey),
        ]
    );
}

#[test]
fn selected_text_keeps_a_readable_colour() {
    let fonts = FakeFontLoader::new();
    let mut p = scheme_painter(&fonts, "noriba-dark");
    let fg = Color::from_rgb8(220, 220, 220);
    let colours = selected_row_glyph_colours(&mut p);
    assert_eq!(colours[0].1, fg);
    assert_eq!(colours[1].1, fg);
    assert_eq!(colours[3].1, fg);
}

#[test]
fn a_scheme_change_recomputes_the_selection_fallback() {
    let fonts = FakeFontLoader::new();
    let mut p = scheme_painter(&fonts, "noriba-dark");
    let font = FontConfig {
        family: "Fake Mono".into(),
        size: 10.0,
    };
    let campbell = noriba_config::find_color_scheme("campbell")
        .expect("campbell")
        .to_theme_config();
    p.update_appearance(&fonts, &font, &campbell)
        .expect("update_appearance");
    assert_eq!(
        selected_row_glyph_colours(&mut p)[0].1,
        Color::from_rgb8(0, 0, 0)
    );
}
