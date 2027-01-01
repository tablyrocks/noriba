use super::*;

fn labels(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("row {i}")).collect()
}

fn pane(n: usize, height: f32) -> SidebarListPane {
    placed_pane(Rect::new(49.0, 300.0, 239.0, height), "LIST · 3", labels(n))
}

fn placed_pane(rect: Rect, heading: &str, labels: Vec<String>) -> SidebarListPane {
    SidebarListPane::unplaced(heading, labels).placed(rect)
}

fn row_rect(p: &SidebarListPane, index: usize) -> Option<Rect> {
    p.row_rects().nth(index).map(|(_, r, _)| r)
}

fn insert_rect(p: &SidebarListPane, index: usize) -> Option<Rect> {
    p.row_rects().nth(index).map(|(_, _, i)| i)
}

#[test]
fn wrap_label_keeps_one_to_three_lines_unchanged() {
    assert_eq!(wrap_label("", 10), vec![""]);
    assert_eq!(wrap_label("hello", 10), vec!["hello"]);
    assert_eq!(
        wrap_label("abcdefghij1234567890xyz", 10),
        vec!["abcdefghij", "1234567890", "xyz"]
    );
    // Exactly 3 lines: no ellipsis.
    let exact = "a".repeat(30);
    let wrapped = wrap_label(&exact, 10);
    assert_eq!(wrapped.len(), 3);
    assert_eq!(wrapped.concat(), exact);
    assert!(!wrapped.concat().contains('…'));
}

#[test]
fn wrap_label_elides_four_or_more_lines_in_the_middle() {
    // 3 lines + 1 char -> elided.
    let over = "0123456789abcdefghijABCDEFGHIJX";
    let wrapped = wrap_label(over, 10);
    assert_eq!(wrapped.len(), 3);
    assert_eq!(wrapped[0], "0123456789");
    assert_eq!(wrapped[2], "BCDEFGHIJX");
    assert!(wrapped[1].contains('…'));
    assert!(wrapped[1].starts_with("abcde"));
    assert!(wrapped[1].ends_with('A'));
    for line in &wrapped {
        assert!(
            line.chars()
                .map(|c| char_cell_width(c) as usize)
                .sum::<usize>()
                <= 10
        );
    }
}

#[test]
fn wrap_label_handles_wide_chars_and_tiny_max_cells() {
    // Japanese wide chars (2 cells each).
    let jp = "あいうえおかきくけこ"; // 20 cells
    let wrapped = wrap_label(jp, 5); // 2 chars (4 cells) per line -> 5 lines -> elided to 3
    assert_eq!(wrapped.len(), 3);
    assert_eq!(wrapped[0], "あい");
    assert_eq!(wrapped[2], "けこ");
    assert!(wrapped[1].contains('…'));
    for line in &wrapped {
        assert!(
            line.chars()
                .map(|c| char_cell_width(c) as usize)
                .sum::<usize>()
                <= 5
        );
    }

    // Mixed ASCII + wide char straddling line end.
    let mixed = "aあbいc"; // 1+2+1+2+1 = 7 cells
    let w2 = wrap_label(mixed, 2);
    for line in &w2 {
        assert!(
            line.chars()
                .map(|c| char_cell_width(c) as usize)
                .sum::<usize>()
                <= 2
        );
    }

    // max_cells 0 or 1 treated as 2.
    assert_eq!(wrap_label("あいう", 0), wrap_label("あいう", 2));
    assert_eq!(wrap_label("あいう", 1), wrap_label("あいう", 2));
}

#[test]
fn the_height_follows_the_rows_up_to_half_the_panel() {
    let at = |n: usize| placed_pane(Rect::new(0.0, 0.0, 239.0, 0.0), "L", labels(n));
    let expected_3 = SidebarListPane::DIVIDER_PX
        + SidebarListPane::PAD_PX
        + SidebarListPane::HEADING_PX
        + 3.0 * SidebarListPane::row_height(1)
        + 2.0 * SidebarListPane::ROW_GAP_PX
        + SidebarListPane::PAD_PX;
    let l3 = at(3);
    assert_eq!(l3.height_for_wrapped(600.0), expected_3);
    let l50 = at(50);
    assert_eq!(l50.height_for_wrapped(600.0), 300.0);
    assert_eq!(l50.height_for_wrapped(601.0), 300.0);
    assert_eq!(l3.height_for_wrapped(-4.0), 0.0);
    assert_eq!(l3.height_for_wrapped(f32::NAN), 0.0);
}

#[test]
fn the_heading_the_close_button_and_the_rows_have_fixed_places() {
    let h1 = SidebarListPane::row_height(1);
    let p = pane(3, 133.0);
    assert_eq!(p.divider_rect(), Rect::new(49.0, 300.0, 239.0, 1.0));
    assert_eq!(p.heading_rect(), Rect::new(57.0, 309.0, 223.0, 28.0));
    assert_eq!(
        p.close_rect(),
        Rect::new(57.0 + 223.0 - 28.0, 309.0, 28.0, 28.0)
    );
    assert_eq!(p.rows_view(), Rect::new(49.0, 337.0, 239.0, 96.0));
    assert_eq!(row_rect(&p, 0), Some(Rect::new(57.0, 337.0, 223.0, h1)));
    assert_eq!(
        row_rect(&p, 1).unwrap().y,
        337.0 + h1 + SidebarListPane::ROW_GAP_PX
    );
    assert_eq!(
        insert_rect(&p, 2),
        Some(Rect::new(
            252.0,
            337.0 + 2.0 * (h1 + SidebarListPane::ROW_GAP_PX),
            28.0,
            28.0
        ))
    );
    assert_eq!(row_rect(&p, 3), None);
    assert_eq!(p.max_scroll(), 0.0);
}

#[test]
fn variable_height_rows_stack_and_placed_rewraps() {
    let cells_wide = SidebarListPane::cells_for_width(300.0);
    let one = "a".repeat(cells_wide.min(5));
    let two = "b".repeat(cells_wide + 2);
    let three = "c".repeat(cells_wide * 2 + 2);
    let wide = placed_pane(
        Rect::new(0.0, 0.0, 300.0, 300.0),
        "LIST · 3",
        vec![one, two, three],
    );
    assert_eq!(wide.rows[0].lines.len(), 1);
    assert_eq!(wide.rows[1].lines.len(), 2);
    assert_eq!(wide.rows[2].lines.len(), 3);

    let r0 = row_rect(&wide, 0).unwrap();
    let r1 = row_rect(&wide, 1).unwrap();
    let r2 = row_rect(&wide, 2).unwrap();
    assert_eq!(r0.height, SidebarListPane::row_height(1));
    assert_eq!(r1.height, SidebarListPane::row_height(2));
    assert_eq!(r2.height, SidebarListPane::row_height(3));
    assert_eq!(r1.y, r0.bottom() + SidebarListPane::ROW_GAP_PX);
    assert_eq!(r2.y, r1.bottom() + SidebarListPane::ROW_GAP_PX);

    let narrow = wide.clone().placed(Rect::new(0.0, 0.0, 140.0, 300.0));
    assert!(narrow.rows[1].lines.len() > wide.rows[1].lines.len());
    assert_eq!(narrow.rows[1].lines.len(), 3);
    let nr1 = row_rect(&narrow, 1).unwrap();
    let nr2 = row_rect(&narrow, 2).unwrap();
    assert_eq!(nr1.height, SidebarListPane::row_height(3));
    assert_eq!(nr2.y, nr1.bottom() + SidebarListPane::ROW_GAP_PX);
}

#[test]
fn a_capped_pane_scrolls_its_rows_and_clamps() {
    let p = pane(50, 300.0);
    let view = p.rows_view().height;
    assert_eq!(
        p.max_scroll(),
        50.0 * SidebarListPane::row_height(1) + 49.0 * 2.0 + 8.0 - view
    );
    assert_eq!(p.clone().with_scroll_y(1e9).scroll_y, p.max_scroll());
    assert_eq!(p.clone().with_scroll_y(f32::NAN).scroll_y, 0.0);
    assert_eq!(p.clone().with_scroll_y(-3.0).scroll_y, 0.0);
    let scrolled = p.with_scroll_y(60.0);
    assert_eq!(row_rect(&scrolled, 2).unwrap().y, scrolled.rows_view().y);
    assert_eq!(scrolled.heading_rect().y, 309.0);
}

#[test]
fn hit_test_tells_the_button_from_the_row_and_misses_what_is_scrolled_out() {
    let p = pane(50, 300.0).with_scroll_y(60.0);
    let centre = |r: Rect| (r.x + r.width / 2.0, r.y + r.height / 2.0);
    assert_eq!(
        p.hit_test(centre(insert_rect(&p, 3).unwrap())),
        Some(SidebarListHit::Insert(3))
    );
    let row = row_rect(&p, 3).unwrap();
    assert_eq!(
        p.hit_test((row.x + 10.0, row.y + 14.0)),
        Some(SidebarListHit::Row(3))
    );
    assert_eq!(
        p.hit_test(centre(p.close_rect())),
        Some(SidebarListHit::Close)
    );
    let hidden = row_rect(&p, 0).unwrap();
    assert!(hidden.bottom() <= p.rows_view().y);
    assert_eq!(p.hit_test((hidden.x + 10.0, hidden.y + 14.0)), None);
    let h = p.heading_rect();
    assert_eq!(p.hit_test((h.x + 10.0, h.y + 14.0)), None);
    assert_eq!(p.hit_test((row.x + 10.0, row.bottom() + 1.0)), None);
    assert_eq!(p.hit_test((10.0, 10.0)), None);
}

#[test]
fn hit_test_handles_short_and_narrow_panes() {
    // Shorter than heading: visible top of close button hits, below rect.bottom() misses,
    // and zero-height rows_view misses all rows.
    let short = pane(3, 20.0);
    assert_eq!(short.hit_test((260.0, 315.0)), Some(SidebarListHit::Close));
    assert_eq!(short.hit_test((60.0, 325.0)), None);
    assert_eq!(short.hit_test((260.0, 325.0)), None);

    // Narrow (16 < width < 44): buttons clamp inside heading/row, left padding misses,
    // and inside the clamped button hits.
    let mid = placed_pane(Rect::new(0.0, 0.0, 30.0, 200.0), "L", labels(1));
    assert_eq!(mid.close_rect().x, mid.heading_rect().x);
    assert_eq!(mid.close_rect().width, 14.0);
    assert_eq!(mid.hit_test((2.0, 15.0)), None);
    assert_eq!(mid.hit_test((12.0, 15.0)), Some(SidebarListHit::Close));
    assert_eq!(mid.hit_test((12.0, 45.0)), Some(SidebarListHit::Insert(0)));

    // Very narrow (<= 16): no hit in left padding or on zero-width rows.
    let narrow = placed_pane(Rect::new(0.0, 0.0, 10.0, 200.0), "L", labels(1));
    assert_eq!(narrow.close_rect().width, 0.0);
    assert_eq!(insert_rect(&narrow, 0).unwrap().width, 0.0);
    assert_eq!(narrow.hit_test((2.0, 15.0)), None);
    assert_eq!(narrow.hit_test((2.0, 45.0)), None);
}

#[test]
fn draw_emits_nothing_for_zero_size_and_clips_to_pane_rect() {
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).unwrap();
    let palette = Palette::cool_dark();

    for bad_rect in [
        Rect::new(0.0, 0.0, 200.0, 0.0),
        Rect::new(0.0, 0.0, 0.0, 200.0),
        Rect::new(0.0, 0.0, -10.0, 200.0),
        Rect::new(0.0, 0.0, f32::NAN, 200.0),
    ] {
        let mut bad = RecordingCanvas::new(1.0);
        placed_pane(bad_rect, "L", labels(2)).draw(&mut bad, &fonts, &palette);
        assert!(bad.cmds.is_empty(), "expected no cmds for {bad_rect:?}");
    }

    for p in [pane(2, 20.0), pane(2, 133.0)] {
        let mut rec = RecordingCanvas::new(1.0);
        p.draw(&mut rec, &fonts, &palette);
        assert!(
            matches!(
                rec.cmds.first(),
                Some(DrawCmd::PushClip(ClipShape::Rect { bounds, .. }))
                    if *bounds == Bounds::from(p.rect)
            ),
            "first cmd must clip to pane rect"
        );
        assert!(matches!(rec.cmds.last(), Some(DrawCmd::PopClip)));
        let pushes = rec
            .cmds
            .iter()
            .filter(|c| matches!(c, DrawCmd::PushClip(_)))
            .count();
        let pops = rec
            .cmds
            .iter()
            .filter(|c| matches!(c, DrawCmd::PopClip))
            .count();
        assert_eq!(pushes, pops);
    }
}

#[test]
fn row_rects_stack_without_overlap_and_200_row_hit_test() {
    let mixed: Vec<String> = (0..200)
        .map(|i| match i % 3 {
            0 => format!("short {i}"),
            1 => format!("medium row {i} — {}", "x".repeat(25)),
            _ => format!("long row {i} — {}", "y".repeat(70)),
        })
        .collect();
    let base = placed_pane(Rect::new(49.0, 300.0, 239.0, 300.0), "LIST · 200", mixed);

    for pane in [
        base.clone().with_scroll_y(base.max_scroll() / 2.0),
        base.with_scroll_y(1e9),
    ] {
        let collected: Vec<_> = pane.row_rects().collect();
        assert_eq!(collected.len(), 200);
        let mut prev_bottom: Option<f32> = None;
        for (i, r, ins) in collected {
            // Each row starts one gap below the previous one: no overlap.
            if let Some(bottom) = prev_bottom {
                assert_eq!(r.y, bottom + SidebarListPane::ROW_GAP_PX, "row {i}");
            }
            prev_bottom = Some(r.bottom());
            // The insert button sits inside its row, on the first line.
            assert_eq!(ins.y, r.y, "row {i}");
            assert!(ins.x >= r.x && ins.right() <= r.right(), "row {i}");
            assert!(ins.bottom() <= r.bottom(), "row {i}");
            if r.y >= pane.rows_view().y && r.bottom() <= pane.rows_view().bottom() {
                assert_eq!(
                    pane.hit_test((r.x + 10.0, r.y + 10.0)),
                    Some(SidebarListHit::Row(i))
                );
                assert_eq!(
                    pane.hit_test((ins.x + ins.width / 2.0, ins.y + ins.height / 2.0)),
                    Some(SidebarListHit::Insert(i))
                );
            }
        }
    }
}

#[test]
fn with_openable_sets_flags_and_a_missing_flag_is_openable() {
    let p = SidebarListPane::unplaced("L", labels(3)).with_openable(&[true, false]);
    let flags: Vec<bool> = p.rows.iter().map(|r| r.openable).collect();
    assert_eq!(flags, vec![true, false, true]);
    // Extra flags are ignored.
    let p = SidebarListPane::unplaced("L", labels(1)).with_openable(&[false, false, false]);
    assert_eq!(p.rows.len(), 1);
    assert!(!p.rows[0].openable);
    // Default: every row opens something.
    assert!(
        SidebarListPane::unplaced("L", labels(2))
            .rows
            .iter()
            .all(|r| r.openable)
    );
}

#[test]
fn openable_flags_do_not_change_geometry() {
    let mixed = vec![
        "short".to_string(),
        "x".repeat(60),
        "y".repeat(120),
        "Mode  LastWriteTime  Length Name".to_string(),
    ];
    let rect = Rect::new(49.0, 300.0, 239.0, 300.0);
    let plain = placed_pane(rect, "L", mixed.clone());
    let flagged = SidebarListPane::unplaced("L", mixed)
        .with_openable(&[true, false, false, false])
        .placed(rect);
    let lines = |p: &SidebarListPane| -> Vec<Vec<String>> {
        p.rows.iter().map(|r| r.lines.clone()).collect()
    };
    assert_eq!(lines(&plain), lines(&flagged));
    assert_eq!(
        plain.row_rects().collect::<Vec<_>>(),
        flagged.row_rects().collect::<Vec<_>>()
    );
    assert_eq!(plain.max_scroll(), flagged.max_scroll());
}

#[test]
fn a_row_without_a_target_draws_its_label_in_the_dimmer_token() {
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).unwrap();
    let palette = Palette::cool_dark();
    let p = SidebarListPane::unplaced("L", vec!["open me".into(), "plain".into()])
        .with_openable(&[true, false])
        .placed(Rect::new(0.0, 0.0, 288.0, 300.0));
    let mut rec = RecordingCanvas::new(1.0);
    p.draw(&mut rec, &fonts, &palette);
    let colour_of = |label: &str| {
        rec.cmds.iter().find_map(|c| match c {
            DrawCmd::Text { text, color, .. } if text == label => Some(*color),
            _ => None,
        })
    };
    assert_eq!(colour_of("open me"), Some(palette.on_surface.into()));
    assert_eq!(colour_of("plain"), Some(palette.on_surface_variant.into()));
    assert_ne!(palette.on_surface, palette.on_surface_variant);
}

#[test]
fn unplaced_with_scroll_y_defers_clamp_until_with_list() {
    let long_label = "very/long/path/that/wraps/across/multiple/lines/in/the/sidebar/list/pane/example_file_name.rs";
    let labels = vec![long_label.to_string(); 20];
    let card_rect = Rect::new(0.0, 0.0, 288.0, 600.0);

    let unwrapped = SidebarListPane::unplaced("LIST", labels.clone()).with_scroll_y(1e9);
    assert_eq!(unwrapped.scroll_y, 1e9);

    let placed = crate::widgets::Sidebar::new(card_rect, false)
        .with_list(SidebarListPane::unplaced("LIST", labels.clone()).with_scroll_y(1e9))
        .list
        .expect("placed from unplaced");
    assert!(placed.max_scroll() > 0.0);
    assert_eq!(placed.scroll_y, placed.max_scroll());

    let by_hand = SidebarListPane::unplaced("LIST", labels.clone())
        .with_scroll_y(1e9)
        .placed(placed.rect);
    assert_eq!(by_hand.rows, placed.rows);
    assert_eq!(by_hand.scroll_y, placed.scroll_y);

    let nan_pane = crate::widgets::Sidebar::new(card_rect, false)
        .with_list(SidebarListPane::unplaced("LIST", labels.clone()).with_scroll_y(f32::NAN))
        .list
        .expect("nan pane");
    assert_eq!(nan_pane.scroll_y, 0.0);

    let neg_pane = crate::widgets::Sidebar::new(card_rect, false)
        .with_list(SidebarListPane::unplaced("LIST", labels).with_scroll_y(-5.0))
        .list
        .expect("neg pane");
    assert_eq!(neg_pane.scroll_y, 0.0);
}

#[test]
fn cells_for_width_is_unchanged() {
    assert_eq!(SidebarListPane::cells_for_width(300.0), 32);
}

fn display_only_pane(rect: Rect, labels: Vec<String>) -> SidebarListPane {
    SidebarListPane::unplaced("PROGRESS · 2", labels)
        .with_display_only(true)
        .placed(rect)
}

#[test]
fn display_only_has_no_insert_hit_and_a_zero_width_button() {
    let p = display_only_pane(Rect::new(49.0, 300.0, 239.0, 300.0), labels(3));
    assert!(p.display_only);
    for (i, row, button) in p.row_rects() {
        assert_eq!(button.width, 0.0, "row {i}");
        let at = (row.right() - 4.0, row.y + row.height / 2.0);
        assert_eq!(p.hit_test(at), Some(SidebarListHit::Row(i)), "row {i}");
    }
}

#[test]
fn display_only_wraps_wider() {
    let long = "w".repeat(60);
    let normal = placed_pane(Rect::new(0.0, 0.0, 300.0, 300.0), "L", vec![long.clone()]);
    let display = display_only_pane(Rect::new(0.0, 0.0, 300.0, 300.0), vec![long]);
    assert!(display.rows[0].lines.len() <= normal.rows[0].lines.len());
    assert!(
        SidebarListPane::cells_for_width_without_button(300.0)
            > SidebarListPane::cells_for_width(300.0)
    );
}

#[test]
fn display_only_keeps_the_row_height_minimum() {
    let normal = placed_pane(Rect::new(0.0, 0.0, 300.0, 300.0), "L", labels(1));
    let display = display_only_pane(Rect::new(0.0, 0.0, 300.0, 300.0), labels(1));
    let height = |p: &SidebarListPane| p.row_rects().next().unwrap().1.height;
    assert_eq!(height(&display), height(&normal));
    assert_eq!(height(&display), SidebarListPane::row_height(1));
}

#[test]
fn display_only_draws_unopenable_rows_in_on_surface() {
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).unwrap();
    let palette = Palette::cool_dark();
    let p = SidebarListPane::unplaced("L", vec!["open me".into(), "plain".into()])
        .with_openable(&[true, false])
        .with_display_only(true)
        .placed(Rect::new(0.0, 0.0, 288.0, 300.0));
    let mut rec = RecordingCanvas::new(1.0);
    p.draw(&mut rec, &fonts, &palette);
    let colour_of = |label: &str| {
        rec.cmds.iter().find_map(|c| match c {
            DrawCmd::Text { text, color, .. } if text == label => Some(*color),
            _ => None,
        })
    };
    assert_eq!(colour_of("open me"), Some(palette.on_surface.into()));
    assert_eq!(colour_of("plain"), Some(palette.on_surface.into()));
    let terminal_glyph = IconName::Terminal.codepoint().to_string();
    assert_eq!(colour_of(&terminal_glyph), None, "no insert button drawn");
}

#[test]
fn display_only_wraps_a_label_between_the_two_cell_counts_on_one_line() {
    let rect = Rect::new(0.0, 0.0, 300.0, 300.0);
    let between = "w".repeat(SidebarListPane::cells_for_width(300.0) + 2);
    let normal = placed_pane(rect, "L", vec![between.clone()]);
    let display = display_only_pane(rect, vec![between]);
    assert_eq!(normal.rows[0].lines.len(), 2);
    assert_eq!(display.rows[0].lines.len(), 1);
}

#[test]
fn a_pane_that_is_not_closable_has_no_close_button() {
    let rect = Rect::new(49.0, 300.0, 239.0, 300.0);
    let closable = placed_pane(rect, "LIST · 3", labels(3));
    let c = closable.close_rect();
    let centre = (c.x + c.width / 2.0, c.y + c.height / 2.0);
    assert_eq!(closable.hit_test(centre), Some(SidebarListHit::Close));

    let p = SidebarListPane::unplaced("LIST · 3", labels(3))
        .with_closable(false)
        .placed(rect);
    let close = p.close_rect();
    assert_eq!(close.width, 0.0);
    assert_eq!(close.x, p.heading_rect().right());
    assert!(!contains(close, (close.x, close.y)));
    assert_ne!(p.hit_test(centre), Some(SidebarListHit::Close));
}

#[test]
fn a_closable_pane_is_unchanged() {
    let p = pane(3, 133.0);
    assert!(p.closable);
    assert_eq!(
        p.close_rect(),
        Rect::new(
            p.heading_rect().right() - SidebarListPane::BUTTON_PX,
            p.heading_rect().y,
            SidebarListPane::BUTTON_PX,
            SidebarListPane::BUTTON_PX
        )
    );
}

#[test]
fn display_only_and_not_closable_has_no_button_hit_at_all() {
    let p = SidebarListPane::unplaced("PROGRESS · 20", labels(20))
        .with_display_only(true)
        .with_closable(false)
        .placed(Rect::new(49.0, 300.0, 239.0, 300.0));
    let mut y = p.rect.y;
    while y < p.rect.bottom() {
        let mut x = p.rect.x;
        while x < p.rect.right() {
            let hit = p.hit_test((x, y));
            assert!(
                matches!(hit, None | Some(SidebarListHit::Row(_))),
                "({x}, {y}): {hit:?}"
            );
            x += 4.0;
        }
        y += 4.0;
    }
}

#[test]
fn the_heading_text_takes_the_width_of_a_missing_close_button() {
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;
    let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).unwrap();
    let palette = Palette::cool_dark();
    let heading_width = |closable: bool| {
        let p = SidebarListPane::unplaced("HEADING", labels(1))
            .with_closable(closable)
            .placed(Rect::new(0.0, 0.0, 239.0, 300.0));
        let mut rec = RecordingCanvas::new(1.0);
        p.draw(&mut rec, &fonts, &palette);
        rec.cmds
            .iter()
            .find_map(|c| match c {
                DrawCmd::Text { text, bounds, .. } if text == "HEADING" => {
                    Some(bounds.right - bounds.left)
                }
                _ => None,
            })
            .expect("heading drawn")
    };
    assert_eq!(heading_width(true), 223.0 - SidebarListPane::BUTTON_PX);
    assert_eq!(heading_width(false), 223.0);
}
