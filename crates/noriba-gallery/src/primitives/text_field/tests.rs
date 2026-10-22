//! Text field unit tests (moved from inline `mod tests` in text_field/mod.rs).
use super::*;

fn tf(text: &str) -> TextField {
    let mut t = TextField::new(Rect::new(0.0, 0.0, 200.0, 32.0), text);
    t.focused = true;
    t
}

#[test]
fn insert_ascii_advances_cursor() {
    let mut t = tf("");
    t.insert_char('a');
    t.insert_char('b');
    assert_eq!(t.text, "ab");
    assert_eq!(t.cursor_pos, 2);
}

#[test]
fn insert_multibyte_utf8_advances_by_byte_len() {
    let mut t = tf("");
    t.insert_char('あ');
    assert_eq!(t.text, "あ");
    assert_eq!(t.cursor_pos, 3);
}

#[test]
fn backspace_at_start_is_noop() {
    let mut t = tf("abc");
    t.cursor_pos = 0;
    t.delete_backward();
    assert_eq!(t.text, "abc");
    assert_eq!(t.cursor_pos, 0);
}

#[test]
fn backspace_deletes_prev_char_boundary() {
    let mut t = tf("aあb");
    t.cursor_pos = 4;
    t.delete_backward();
    assert_eq!(t.text, "ab");
    assert_eq!(t.cursor_pos, 1);
}

#[test]
fn cursor_home_end() {
    let mut t = tf("hello");
    t.move_cursor(CursorDir::Home, KeyMods::default());
    assert_eq!(t.cursor_pos, 0);
    t.move_cursor(CursorDir::End, KeyMods::default());
    assert_eq!(t.cursor_pos, 5);
}

#[test]
fn cursor_left_right_respects_utf8_boundary() {
    let mut t = tf("aあb");
    t.cursor_pos = 0;
    t.move_cursor(CursorDir::Right, KeyMods::default());
    assert_eq!(t.cursor_pos, 1);
    t.move_cursor(CursorDir::Right, KeyMods::default());
    assert_eq!(t.cursor_pos, 4);
    t.move_cursor(CursorDir::Left, KeyMods::default());
    assert_eq!(t.cursor_pos, 1);
}

#[test]
fn shift_arrow_grows_selection() {
    let mut t = tf("hello");
    t.cursor_pos = 0;
    t.move_cursor(
        CursorDir::Right,
        KeyMods {
            shift: true,
            ..Default::default()
        },
    );
    t.move_cursor(
        CursorDir::Right,
        KeyMods {
            shift: true,
            ..Default::default()
        },
    );
    assert_eq!(t.cursor_pos, 2);
    assert_eq!(t.selection, Some(0..2));
}

#[test]
fn typing_over_selection_replaces_it() {
    let mut t = tf("hello");
    t.selection = Some(1..4);
    t.cursor_pos = 4;
    t.insert_char('X');
    assert_eq!(t.text, "hXo");
    assert_eq!(t.cursor_pos, 2);
    assert!(t.selection.is_none());
}

#[test]
fn ctrl_a_selects_all() {
    let mut t = tf("hello");
    t.select_all();
    assert_eq!(t.selection, Some(0..5));
}

#[test]
fn cut_returns_selection_and_deletes() {
    let mut t = tf("hello");
    t.selection = Some(1..4);
    t.cursor_pos = 4;
    let out = t.cut();
    assert_eq!(out.as_deref(), Some("ell"));
    assert_eq!(t.text, "ho");
    assert_eq!(t.cursor_pos, 1);
}

#[test]
fn copy_returns_selection_without_deleting() {
    let mut t = tf("hello");
    t.selection = Some(1..4);
    let out = t.copy();
    assert_eq!(out.as_deref(), Some("ell"));
    assert_eq!(t.text, "hello");
}

#[test]
fn paste_strips_newlines_and_control_chars() {
    let mut t = tf("");
    t.paste("a\nb\tc\0d");
    assert_eq!(t.text, "a bcd");
}

#[test]
fn max_len_clamps_insert() {
    let mut t = tf("");
    t.max_len = Some(3);
    for c in ['a', 'b', 'c', 'd'] {
        t.insert_char(c);
    }
    assert_eq!(t.text, "abc");
}

#[test]
fn max_len_clamps_paste() {
    let mut t = tf("");
    t.max_len = Some(3);
    t.paste("abcdef");
    assert_eq!(t.text.chars().count(), 3);
}

#[test]
fn on_composition_update_stores_ime_without_touching_text() {
    let mut t = tf("hello");
    t.on_composition_update(&CompositionSnapshot {
        text: "あ".into(),
        attrs: vec![],
        cursor_wchar: 1,
    });
    assert_eq!(t.text, "hello");
    assert!(t.ime.is_some());
}

#[test]
fn on_composition_commit_appends_to_text() {
    let mut t = tf("");
    t.ime = Some(CompositionSnapshot {
        text: "あ".into(),
        attrs: vec![],
        cursor_wchar: 1,
    });
    t.on_composition_commit("あ");
    assert_eq!(t.text, "あ");
    assert!(t.ime.is_none());
}

#[test]
fn on_composition_commit_empty_preserves_selection() {
    let mut t = tf("hello");
    t.selection = Some(1..4);
    t.on_composition_commit("");
    assert_eq!(t.text, "hello");
    assert_eq!(t.selection, Some(1..4));
    assert!(t.ime.is_none());
}

#[test]
fn on_composition_cancel_discards_ime() {
    let mut t = tf("hi");
    t.ime = Some(CompositionSnapshot {
        text: "あ".into(),
        attrs: vec![],
        cursor_wchar: 1,
    });
    t.on_composition_cancel();
    assert_eq!(t.text, "hi");
    assert!(t.ime.is_none());
}

struct FixedFont;
impl CaretMetrics for FixedFont {
    fn char_advance_dip(&self, _ch: char) -> f32 {
        8.0
    }
    fn line_height_dip(&self) -> f32 {
        16.0
    }
}

#[test]
fn draw_focused_paints_the_caret_at_the_caret_metrics_x_inside_the_content_clip() {
    use noriba_render::{DrawCmd, FakeFontLoader, Paint, RecordingCanvas};
    use std::rc::Rc;

    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
    let palette = Palette::for_theme(noriba_config::AppTheme::default());
    let t = tf("ab");
    let mut canvas = RecordingCanvas::new(1.0);
    t.draw(&mut canvas, &fonts, &palette, &FixedFont);

    // 12 (padding) + 2 chars * 8 = 28; text_y = (32 - 16) / 2 = 8.
    let caret_x = t.caret_x_dip(&FixedFont);
    assert_eq!(caret_x, 28.0);
    let n = canvas.cmds.len();
    assert!(n >= 2, "{:?}", canvas.cmds);
    assert_eq!(
        canvas.cmds[n - 2],
        DrawCmd::FillRoundedRect {
            bounds: Bounds {
                left: caret_x,
                top: 8.0,
                right: caret_x + 1.0,
                bottom: 24.0,
            },
            radius: 8.0,
            paint: Paint::Solid(palette.on_surface.with_alpha(1.0)),
        }
    );
    assert_eq!(canvas.cmds[n - 1], DrawCmd::PopClip);
    assert!(
        matches!(
            canvas.cmds[2],
            DrawCmd::PushClip(ClipShape::Rect {
                antialiased: true,
                ..
            })
        ),
        "{:?}",
        canvas.cmds
    );
}

#[test]
fn draw_with_the_caret_hidden_keeps_the_text_and_border_but_paints_no_caret() {
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;

    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
    let palette = Palette::for_theme(noriba_config::AppTheme::default());
    let shown = tf("ab");
    let mut hidden = tf("ab");
    hidden.caret_visible = false;
    let mut with = RecordingCanvas::new(1.0);
    shown.draw(&mut with, &fonts, &palette, &FixedFont);
    let mut without = RecordingCanvas::new(1.0);
    hidden.draw(&mut without, &fonts, &palette, &FixedFont);

    // Exactly the caret's fill is missing; the border (first command) stays.
    assert_eq!(without.cmds.len() + 1, with.cmds.len());
    assert_eq!(without.cmds[0], with.cmds[0]);
    let n = without.cmds.len();
    assert_eq!(without.cmds[n - 1], DrawCmd::PopClip);
    assert_eq!(without.cmds[..n - 1], with.cmds[..n - 1]);
}

#[test]
fn body_md_caret_metrics_measures_through_ui_fonts_at_body_md() {
    use crate::text_layout::TextMeasure;
    use noriba_render::FakeFontLoader;
    use std::rc::Rc;

    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
    let m = BodyMdCaretMetrics(&fonts);
    for ch in ['a', 'W', 'あ'] {
        let mut buf = [0u8; 4];
        assert_eq!(
            m.char_advance_dip(ch).to_bits(),
            fonts
                .measure(TextStyle::BodyMd, ch.encode_utf8(&mut buf))
                .to_bits()
        );
    }
    assert_eq!(m.line_height_dip(), TextStyle::BodyMd.line_height_px());
}

#[test]
fn cursor_pixel_rect_at_empty() {
    let t = tf("");
    let r = t.cursor_pixel_rect(&FixedFont);
    assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP)).abs() < 0.01);
}

#[test]
fn cursor_pixel_rect_after_multibyte() {
    let mut t = tf("aあ");
    t.cursor_pos = 4;
    let r = t.cursor_pixel_rect(&FixedFont);
    assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP + 16.0)).abs() < 0.01);
}

#[test]
fn selection_rect_dip_none_without_selection() {
    let t = tf("hello");
    assert!(t.selection_rect_dip(&FixedFont).is_none());
}

#[test]
fn selection_rect_dip_spans_selected_range() {
    let mut t = tf("hello");
    t.selection = Some(1..4);
    let r = t.selection_rect_dip(&FixedFont).unwrap();
    assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP + 8.0)).abs() < 0.01);
    assert!((r.width - 24.0).abs() < 0.01);
}

#[test]
fn scroll_stays_at_zero_when_text_fits() {
    // 200-wide field, 24dip padding both sides → 176dip visible; a
    // 5-char string at 8dip/char (40dip) fits comfortably.
    let mut t = tf("hello");
    t.cursor_pos = t.text.len();
    let r = t.cursor_pixel_rect(&FixedFont);
    assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP + 40.0)).abs() < 0.01);
}

#[test]
fn caret_pins_to_right_edge_once_text_overflows() {
    // 30 chars * 8dip = 240dip, wider than the 176dip visible area —
    // once `ensure_caret_visible` runs, the field scrolls so the
    // caret at the end stays visible (Manual QA finding B8). The
    // caret is pinned CARET_TAIL_DIP (4dip) inside the right edge
    // so a 1-dip bar isn't erased by the PushAxisAlignedClip boundary.
    let text: String = "x".repeat(30);
    let mut t = tf(&text);
    t.cursor_pos = t.text.len();
    t.ensure_caret_visible(&FixedFont);
    let r = t.cursor_pixel_rect(&FixedFont);
    let content_right = t.rect.x + t.rect.width - TextField::INNER_PADDING_DIP;
    assert!((r.x - (content_right - 4.0)).abs() < 0.01);
}

#[test]
fn caret_scrolls_back_into_view_on_home() {
    let text: String = "x".repeat(30);
    let mut t = tf(&text);
    t.cursor_pos = t.text.len();
    t.ensure_caret_visible(&FixedFont);
    t.move_cursor(CursorDir::Home, KeyMods::default());
    t.ensure_caret_visible(&FixedFont);
    let r = t.cursor_pixel_rect(&FixedFont);
    assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP)).abs() < 0.01);
}

#[test]
fn stateful_scroll_left_arrow_moves_caret_without_shifting_text() {
    // Standard single-line input behaviour (洋一郎さん Manual QA follow-up):
    // once the caret is at the right edge with text overflowing,
    // pressing Left should move the caret leftward inside the visible
    // window WITHOUT shifting the visible text — until the caret
    // reaches the visible left edge, only then does scroll advance.
    let text: String = "x".repeat(30);
    let mut t = tf(&text);
    t.cursor_pos = t.text.len();
    t.ensure_caret_visible(&FixedFont);
    let scroll_at_end = t.scroll_offset_dip;
    assert!(scroll_at_end > 0.0);
    // Move Left once — scroll must NOT change; only caret_x moves.
    t.move_cursor(CursorDir::Left, KeyMods::default());
    t.ensure_caret_visible(&FixedFont);
    assert!(
        (t.scroll_offset_dip - scroll_at_end).abs() < 0.01,
        "scroll advanced instead of caret moving: {} → {}",
        scroll_at_end,
        t.scroll_offset_dip
    );
}

#[test]
fn selection_rect_dip_handles_reversed_range() {
    let mut t = tf("hello");
    // Built from variables rather than a `4..1` literal so clippy's
    // reversed_empty_ranges lint (which only fires on literal
    // bounds) doesn't flag a range this type legitimately produces
    // at runtime — e.g. dragging a selection anchor leftward.
    let (anchor, cursor) = (4, 1);
    t.selection = Some(anchor..cursor);
    let r = t.selection_rect_dip(&FixedFont).unwrap();
    assert!((r.x - (t.rect.x + TextField::INNER_PADDING_DIP + 8.0)).abs() < 0.01);
    assert!((r.width - 24.0).abs() < 0.01);
}

#[test]
fn alt_defaults_to_false() {
    let mods = KeyMods::default();
    assert!(!mods.alt, "KeyMods::default() must not have Alt set");
    assert!(!mods.ctrl);
    assert!(!mods.shift);
    assert!(!mods.cmd, "KeyMods::default() must not have Cmd set");
}

#[test]
fn alt_is_independent_of_ctrl_and_shift() {
    let mods = KeyMods {
        shift: false,
        ctrl: false,
        alt: true,
        cmd: false,
    };
    assert!(mods.alt);
    assert!(!mods.ctrl);
    assert!(!mods.shift);
}

/// Bullets are narrower than letters here so a masked measurement that
/// still used the raw text would be caught.
struct MaskFont;
impl CaretMetrics for MaskFont {
    fn char_advance_dip(&self, ch: char) -> f32 {
        if ch == TextField::MASK_CHAR {
            6.0
        } else {
            10.0
        }
    }
    fn line_height_dip(&self) -> f32 {
        16.0
    }
}

#[test]
fn a_masked_field_draws_and_measures_bullets_but_keeps_the_raw_text() {
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;

    let mut t = tf("abc");
    t.masked = true;
    assert_eq!(t.display_text(), "•••");
    // 12 (padding) + 3 bullets * 6.
    assert_eq!(t.caret_x_dip(&MaskFont), 30.0);
    t.selection = Some(0..2);
    let sel = t.selection_rect_dip(&MaskFont).expect("selection");
    assert_eq!((sel.x, sel.width), (12.0, 12.0));

    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
    let palette = Palette::for_theme(noriba_config::AppTheme::default());
    let mut canvas = RecordingCanvas::new(1.0);
    t.cursor_pos = 1;
    t.draw(&mut canvas, &fonts, &palette, &MaskFont);
    let runs: Vec<&str> = canvas
        .cmds
        .iter()
        .filter_map(|c| match c {
            DrawCmd::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(runs, ["•", "••"], "only bullets reach the canvas");

    t.selection = None;
    t.cursor_pos = t.text.len();
    t.insert_char('d');
    assert_eq!(t.text, "abcd", "the raw text is what the field stores");
    assert_eq!(t.display_text(), "••••");
    assert!(!tf("abc").masked, "fields are plain unless asked");
    assert_eq!(tf("abc").display_text(), "abc");
}

#[test]
fn a_masked_field_never_copies_or_cuts_its_text() {
    let mut t = tf("s3cret");
    t.masked = true;
    t.select_all();
    assert_eq!(t.copy(), None);
    assert_eq!(t.cut(), None);
    assert_eq!(t.text, "s3cret", "a refused cut deletes nothing");
    assert_eq!(t.selection, Some(0..6));
    t.paste("x");
    assert_eq!(t.text, "x", "paste into a masked field still works");
}
