//! Shared painter contracts, including the transform used by preview cards.
use noriba_config::{FontConfig, ThemeConfig};
use noriba_render::{Affine, Canvas, DrawCmd, FakeFontLoader, GridPainter, RecordingCanvas};
use noriba_terminal::{CursorStyle, Terminal};

#[test]
fn enclosed_glyph_keeps_preview_cell_bounds_and_restores_transform() {
    let fonts = FakeFontLoader::new();
    let font = FontConfig {
        family: "Fake Mono".into(),
        size: 10.0,
    };
    let mut painter = GridPainter::new(&fonts, &font, &ThemeConfig::default(), 1.0).unwrap();
    let mut term = Terminal::new(8, 1);
    term.feed("A①B".as_bytes());
    let row = term.visible_row(0).unwrap();
    let preview = Affine::scale_translate(0.5, 100.0, 40.0);
    let mut canvas = RecordingCanvas::new(1.0);
    canvas.set_transform(preview);
    painter.paint(
        &mut canvas,
        (20.0, 10.0),
        &[row],
        8,
        1,
        None,
        true,
        &[],
        None,
        &[],
    );
    assert_eq!(canvas.transform(), preview);
    let mut active = Affine::IDENTITY;
    let mut enclosed_seen = false;
    let mut next_seen = false;
    for cmd in &canvas.cmds {
        match cmd {
            DrawCmd::SetTransform(t) => active = *t,
            DrawCmd::Text {
                text,
                bounds,
                wrap,
                clip,
                ..
            } if text == "①" => {
                // 6-DIP cells: col 1 is x=26..32; preview maps it to x=113..116.
                let left = bounds.left * active.m11 + active.dx;
                let right = bounds.right * active.m11 + active.dx;
                assert_eq!((left, right), (113.0, 116.0));
                assert_eq!(active.m22, 0.5, "vertical scale must remain unchanged");
                assert!(!wrap);
                assert!(*clip);
                enclosed_seen = true;
            }
            DrawCmd::Text { text, .. } if text == "B" => {
                assert_eq!(
                    active, preview,
                    "next glyph must use the original preview transform"
                );
                next_seen = true;
            }
            _ => {}
        }
    }
    assert!(enclosed_seen && next_seen);
}

#[test]
fn cursor_on_enclosed_glyph_restamps_with_the_same_cell_bounds() {
    let fonts = FakeFontLoader::new();
    let font = FontConfig {
        family: "Fake Mono".into(),
        size: 10.0,
    };
    let mut painter = GridPainter::new(&fonts, &font, &ThemeConfig::default(), 1.0).unwrap();
    let mut term = Terminal::new(8, 1);
    term.feed("①".as_bytes());
    let row = term.visible_row(0).unwrap();
    let mut canvas = RecordingCanvas::new(1.0);
    painter.paint(
        &mut canvas,
        (20.0, 10.0),
        &[row],
        8,
        1,
        Some((0, 0, CursorStyle::Block)),
        true,
        &[],
        None,
        &[],
    );
    let mut active = Affine::IDENTITY;
    let mut draws = Vec::new();
    for cmd in &canvas.cmds {
        match cmd {
            DrawCmd::SetTransform(t) => active = *t,
            DrawCmd::Text {
                text, bounds, clip, ..
            } if text == "①" => {
                assert!(*clip);
                draws.push((
                    bounds.left * active.m11 + active.dx,
                    bounds.right * active.m11 + active.dx,
                ));
            }
            _ => {}
        }
    }
    assert_eq!(draws, vec![(20.0, 26.0), (20.0, 26.0)]);
    assert_eq!(canvas.transform(), Affine::IDENTITY);
}
