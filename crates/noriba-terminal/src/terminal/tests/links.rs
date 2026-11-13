//! #3: `find_links` and `Terminal::link_at`.
use super::super::links::find_links;
use super::super::*;

fn path(text: &str, line: Option<u32>) -> LinkTarget {
    LinkTarget::Path {
        text: text.to_string(),
        line,
    }
}

fn targets(s: &str) -> Vec<LinkTarget> {
    find_links(s).into_iter().map(|(_, t)| t).collect()
}

fn feed_term(cols: u16, rows: u16, s: &str) -> Terminal {
    let mut t = Terminal::new(cols, rows);
    t.feed(s.as_bytes());
    t
}

#[test]
fn finds_claude_code_tool_paths() {
    assert_eq!(
        targets("● Update(crates/noriba-gui/src/app/mod.rs)"),
        vec![path("crates/noriba-gui/src/app/mod.rs", None)]
    );
    assert_eq!(targets("Write(docs/x.md)"), vec![path("docs/x.md", None)]);
}

#[test]
fn finds_a_path_with_a_line_number() {
    assert_eq!(
        targets("see crates/foo.rs:42."),
        vec![path("crates/foo.rs", Some(42))]
    );
    assert_eq!(targets("a.rs:42:7"), vec![path("a.rs", Some(42))]);
    assert_eq!(targets("a.rs:12-20"), vec![path("a.rs", Some(12))]);
}

#[test]
fn drive_letters_are_not_line_numbers() {
    assert_eq!(targets("C:\\w\\a.md"), vec![path("C:\\w\\a.md", None)]);
    assert_eq!(targets("C:\\w\\a.md:3"), vec![path("C:\\w\\a.md", Some(3))]);
    assert_eq!(targets("C:/w/a.md"), vec![path("C:/w/a.md", None)]);
}

#[test]
fn finds_urls_and_trims_punctuation() {
    assert_eq!(
        targets("(see https://a.example/x)."),
        vec![LinkTarget::Url("https://a.example/x".into())]
    );
    assert_eq!(
        targets("https://en.wikipedia.org/wiki/Rust_(language)"),
        vec![LinkTarget::Url(
            "https://en.wikipedia.org/wiki/Rust_(language)".into()
        )]
    );
}

#[test]
fn plain_words_are_not_links() {
    for s in ["hello world", "v1.2", "3.14", "12:30:45"] {
        assert!(targets(s).is_empty(), "{s}");
    }
}

#[test]
fn a_link_split_by_a_soft_wrap_is_one_link() {
    let t = feed_term(10, 4, "xx https://a.example/long/path");
    let hit = t.link_at(1, 0).expect("link on the second row");
    assert_eq!(
        hit.target,
        LinkTarget::Url("https://a.example/long/path".into())
    );
    assert_eq!(hit.spans.len(), 3);
    assert_eq!(hit.spans[0], (0, 3, 9));
    assert_eq!(hit.spans[1], (1, 0, 9));
    assert_eq!(t.link_at(0, 5), Some(hit));
}

#[test]
fn a_hard_newline_ends_a_link() {
    let t = feed_term(20, 4, "docs/a\r\nb.md");
    let a = t.link_at(0, 0).unwrap();
    assert_eq!(a.target, path("docs/a", None));
    assert_eq!(a.spans, vec![(0, 0, 5)]);
    let b = t.link_at(1, 0).unwrap();
    assert_eq!(b.target, path("b.md", None));
    assert_eq!(b.spans, vec![(1, 0, 3)]);
}

#[test]
fn osc8_cells_win_over_text_detection() {
    let t = feed_term(
        30,
        3,
        "go \x1b]8;;https://x.example\x1b\\docs/a.md\x1b]8;;\x1b\\ now",
    );
    // The label alone would be detected as a path; the OSC 8 URL must win.
    let hit = t.link_at(0, 5).unwrap();
    assert_eq!(hit.target, LinkTarget::Url("https://x.example".into()));
    assert_eq!(hit.spans, vec![(0, 3, 11)]);
    assert_eq!(t.link_at(0, 0), None);
}

#[test]
fn osc8_file_uri_becomes_a_decoded_path() {
    let t = feed_term(
        30,
        3,
        "\x1b]8;;file:///C:/w/a%20b.md\x1b\\doc\x1b]8;;\x1b\\",
    );
    assert_eq!(t.link_at(0, 1).unwrap().target, path("C:/w/a b.md", None));
    let t = feed_term(30, 3, "\x1b]8;;file:///home/u/a.md\x1b\\doc\x1b]8;;\x1b\\");
    assert_eq!(t.link_at(0, 1).unwrap().target, path("/home/u/a.md", None));
}

#[test]
fn wide_glyphs_map_back_to_columns() {
    let t = feed_term(30, 3, "日本 docs/a.md");
    let hit = t.link_at(0, 5).unwrap();
    assert_eq!(hit.target, path("docs/a.md", None));
    assert_eq!(hit.spans[0].1, 5);
    assert_eq!(t.link_at(0, 2), None);
}

#[test]
fn link_at_on_blank_returns_none() {
    let t = feed_term(20, 3, "hi docs/a.md");
    assert_eq!(t.link_at(0, 2), None);
    assert_eq!(t.link_at(2, 0), None);
    assert_eq!(t.link_at(0, 19), None);
    assert_eq!(t.link_at(9, 0), None);
}

#[test]
fn cjk_punctuation_ends_a_link() {
    for s in ["docs/a.md。", "「docs/a.md」", "（docs/a.md）"] {
        assert_eq!(targets(s), vec![path("docs/a.md", None)], "{s}");
    }
}

#[test]
fn japanese_text_after_an_extension_is_cut() {
    assert_eq!(
        targets("src/main.rsを修正"),
        vec![path("src/main.rs", None)]
    );
    assert_eq!(
        targets("src/main.rs:42を見て"),
        vec![path("src/main.rs", Some(42))]
    );
}

#[test]
fn japanese_file_names_stay_whole() {
    assert_eq!(
        targets("docs/設計.md を開く"),
        vec![path("docs/設計.md", None)]
    );
}

#[test]
fn spans_omit_rows_scrolled_out_of_view() {
    // 25 chars on 10 columns = 3 rows; two more lines push row 0 into scrollback.
    let t = feed_term(10, 3, "xx https://a.example/long\r\n\r\nzz");
    assert!(t.viewport_top() > 0);
    let hit = t.link_at(0, 0).expect("link on the first visible row");
    assert_eq!(hit.target, LinkTarget::Url("https://a.example/long".into()));
    // Only the rows still in the viewport are reported.
    assert!(!hit.spans.is_empty() && hit.spans.len() < 3);
    assert!(hit.spans.iter().all(|s| s.0 < 3));
}

#[test]
fn hiragana_ends_a_url_but_kanji_and_katakana_stay() {
    assert_eq!(
        targets("https://x.example/aを見て"),
        vec![LinkTarget::Url("https://x.example/a".into())]
    );
    assert_eq!(
        targets("https://ja.wikipedia.org/wiki/東京"),
        vec![LinkTarget::Url("https://ja.wikipedia.org/wiki/東京".into())]
    );
    assert_eq!(
        targets("https://x.example/カタカナ。"),
        vec![LinkTarget::Url("https://x.example/カタカナ".into())]
    );
}

#[test]
fn osc8_file_uri_accepts_only_an_empty_host_or_localhost() {
    for uri in [
        "file:///home/u/a.md",
        "file://localhost/home/u/a.md",
        "FILE://LocalHost/home/u/a.md",
    ] {
        let t = feed_term(40, 3, &format!("\x1b]8;;{uri}\x1b\\doc\x1b]8;;\x1b\\"));
        assert_eq!(
            t.link_at(0, 1).map(|h| h.target),
            Some(path("/home/u/a.md", None)),
            "{uri}"
        );
    }
    for uri in ["file://evil.example/share/a.md", "file://host/C:/a.md"] {
        let t = feed_term(40, 3, &format!("\x1b]8;;{uri}\x1b\\doc\x1b]8;;\x1b\\"));
        assert_eq!(t.link_at(0, 1), None, "{uri}");
    }
}

#[test]
fn an_osc8_hit_carries_its_visible_text_and_a_scanned_url_does_not() {
    let t = feed_term(
        60,
        3,
        "\x1b]8;;http://127.0.0.1:9/x\x1b\\docs\x1b]8;;\x1b\\ and https://a.example/",
    );
    let osc = t.link_at(0, 1).expect("OSC 8 link");
    assert_eq!(osc.target, LinkTarget::Url("http://127.0.0.1:9/x".into()));
    assert_eq!(osc.shown.as_deref(), Some("docs"));
    let scanned = t.link_at(0, 12).expect("scanned URL");
    assert_eq!(scanned.target, LinkTarget::Url("https://a.example/".into()));
    assert_eq!(scanned.shown, None);
}

#[test]
fn an_osc8_visible_text_keeps_wide_glyphs_whole_and_joins_wrapped_rows() {
    // 3 wide glyphs fill the 6 columns, "ab" wraps; continuation cells add no text.
    let t = feed_term(
        6,
        3,
        "\x1b]8;;https://a.example/\x1b\\日本語ab\x1b]8;;\x1b\\",
    );
    let hit = t.link_at(0, 0).expect("OSC 8 link");
    assert_eq!(hit.shown.as_deref(), Some("日本語ab"));
}

#[test]
fn an_osc8_visible_text_keeps_clusters_whole_and_a_click_on_a_wide_half_finds_the_run() {
    // A combining-mark cluster (narrow) and a ZWJ emoji cluster (wide).
    let text = "cafe\u{301}!\u{1F468}\u{200D}\u{1F469}x";
    let t = feed_term(
        30,
        3,
        &format!("\x1b]8;;https://a.example/\x1b\\{text}\x1b]8;;\x1b\\"),
    );
    let hit = t.link_at(0, 0).expect("OSC 8 link");
    assert_eq!(hit.shown.as_deref(), Some(text));
    // The right half (continuation cell) of a wide glyph gives the whole run.
    let t = feed_term(10, 3, "\x1b]8;;https://a.example/\x1b\\日本\x1b]8;;\x1b\\");
    assert_eq!(
        t.link_at(0, 1).and_then(|h| h.shown).as_deref(),
        Some("日本")
    );
    assert_eq!(
        t.link_at(0, 3).and_then(|h| h.shown).as_deref(),
        Some("日本")
    );
}
