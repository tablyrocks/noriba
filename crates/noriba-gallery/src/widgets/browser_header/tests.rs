use super::*;
use crate::text_layout::FixedAdvance;

fn spoof() -> HeaderUrl {
    HeaderUrl {
        scheme: "https://".into(),
        subdomain: "accounts.google.com.verify-session.".into(),
        registrable: "example.net".into(),
        port: String::new(),
        rest: "/verify/abcdef/ghijkl".into(),
    }
}

#[test]
fn the_registrable_domain_is_never_elided() {
    let m = |s: &str| s.chars().count() as f32 * 7.0;
    let u = spoof();
    for width in [60.0, 120.0, 200.0, 400.0] {
        let f = fit_header_url(&u, width, &m);
        assert_eq!(f.strong, "example.net", "width {width}");
    }
    let f = fit_header_url(&u, 260.0, &m);
    assert!(
        f.dim_head.starts_with('…') && f.dim_head.ends_with("session."),
        "{f:?}"
    );
    assert!(
        f.dim_tail.starts_with("/verify/") && f.dim_tail.ends_with('…'),
        "{f:?}"
    );
}

#[test]
fn the_port_is_never_elided_with_the_domain() {
    let m = |s: &str| s.chars().count() as f32 * 7.0;
    let u = HeaderUrl {
        scheme: "http://".into(),
        subdomain: String::new(),
        registrable: "localhost".into(),
        port: ":3000".into(),
        rest: "/a/long/path/that/does/not/fit".into(),
    };
    let f = fit_header_url(&u, 150.0, &m);
    assert_eq!(f.strong, "localhost:3000");
}

#[test]
fn a_url_that_fits_is_shown_whole() {
    let m = |s: &str| s.chars().count() as f32 * 7.0;
    let u = spoof();
    let f = fit_header_url(&u, 2000.0, &m);
    assert_eq!(f.dim_head, "https://accounts.google.com.verify-session.");
    assert_eq!(f.dim_tail, "/verify/abcdef/ghijkl");
}

#[test]
fn the_fitted_pieces_never_exceed_the_width_unless_the_domain_alone_does() {
    let m = |s: &str| s.chars().count() as f32 * 7.0;
    let u = spoof();
    for width in [90.0, 140.0, 200.0, 260.0, 333.0] {
        let f = fit_header_url(&u, width, &m);
        let total = m(&f.dim_head) + m(&f.strong) + m(&f.dim_tail);
        assert!(
            total <= width.max(m("example.net")) + 0.01,
            "{width}: {f:?}"
        );
    }
}

#[test]
fn the_pane_switch_shows_only_when_both_panes_exist_and_every_control_fits_at_narrow_widths() {
    let m = FixedAdvance::new(7.0);
    let none =
        BrowserHeader::new(Rect::new(0.0, 0.0, 320.0, 100.0), spoof()).with_pane_switch(None);
    assert!(none.pane_segments(&m).is_none());
    for width in [320.0, 480.0] {
        let h = BrowserHeader::new(Rect::new(0.0, 0.0, width, 100.0), spoof())
            .with_pane_switch(Some(PaneFace::Web));
        let seg = h.pane_segments(&m).expect("both panes exist");
        let url = h.url_rect(&m);
        let (back, fwd, rel, close) = (
            h.back_button().rect,
            h.forward_button().rect,
            h.reload_button().rect,
            h.close_button().rect,
        );
        assert!(back.right() <= fwd.x && fwd.right() <= rel.x, "{width}");
        assert!(rel.right() <= url.x, "{width}");
        assert!(url.width > 0.0, "the URL keeps some room at {width}");
        assert!(url.right() <= seg[0].x || seg[0].width == 0.0, "{width}");
        assert!(close.right() <= h.rect().right(), "{width}");
        if width >= 480.0 {
            assert!(seg[0].width > 0.0 && seg[1].width > 0.0);
            assert!(seg[1].right() <= close.x);
        }
    }
}

#[test]
fn the_pane_switch_and_open_button_drop_before_the_domain_is_cut() {
    let m = FixedAdvance::new(7.0);
    // Lock slot, the field's two paddings and "example.net" at 7 DIP a glyph.
    let needed = BrowserHeader::URL_PAD_X * 2.0 + BrowserHeader::LOCK_PX + 6.0 + 77.0;
    for width in (300..=700).step_by(10) {
        let h = BrowserHeader::new(Rect::new(0.0, 0.0, width as f32, 100.0), spoof())
            .with_pane_switch(Some(PaneFace::Web));
        let url = h.url_rect(&m);
        let pane = h.pane_segments(&m).expect("both panes exist")[0].width;
        let open = h.open_external_button(&m).rect.width;
        if pane > 0.0 || open > 0.0 {
            assert!(url.width >= needed, "{width}: {} < {needed}", url.width);
        }
    }
    // The open button goes first: some width keeps the switch without it.
    let kept = (300..=700).step_by(10).any(|w| {
        let h = BrowserHeader::new(Rect::new(0.0, 0.0, w as f32, 100.0), spoof())
            .with_pane_switch(Some(PaneFace::Web));
        h.pane_segments(&m).unwrap()[0].width > 0.0 && h.open_external_button(&m).rect.width == 0.0
    });
    assert!(kept);
}

fn noticed(width: f32) -> BrowserHeader {
    BrowserHeader::new(Rect::new(0.0, 0.0, width, 160.0), spoof())
        .with_pane_switch(Some(PaneFace::Web))
        .with_status(
            Some("Saved report.pdf".into()),
            Some("Show in folder".into()),
        )
}

#[test]
fn the_header_layout_never_changes_because_of_a_notice() {
    let m = FixedAdvance::new(7.0);
    for width in (300..=700).step_by(20) {
        let with = noticed(width as f32);
        let without = BrowserHeader::new(Rect::new(0.0, 0.0, width as f32, 160.0), spoof())
            .with_pane_switch(Some(PaneFace::Web));
        assert_eq!(with.url_rect(&m), without.url_rect(&m), "{width}");
        assert_eq!(with.pane_segments(&m), without.pane_segments(&m), "{width}");
        assert_eq!(
            with.open_external_button(&m).rect,
            without.open_external_button(&m).rect,
            "{width}"
        );
        assert_eq!(with.close_button().rect, without.close_button().rect);
        assert_eq!(with.reload_button().rect, without.reload_button().rect);
        assert_eq!(with.header_rect(), without.header_rect());
    }
}

#[test]
fn a_notice_is_a_strip_under_the_header_that_pushes_the_body_down() {
    let plain = BrowserHeader::new(Rect::new(0.0, 0.0, 580.0, 160.0), spoof());
    assert!(plain.notice_strip_rect().is_none());
    let h = noticed(580.0);
    let strip = h.notice_strip_rect().expect("a notice shows a strip");
    assert_eq!(strip.x, 0.0);
    assert_eq!(strip.width, 580.0);
    assert_eq!(strip.y, BrowserHeader::HEADER_HEIGHT_PX);
    assert_eq!(strip.height, BrowserHeader::NOTICE_STRIP_HEIGHT_PX);
    let (b0, b1) = (plain.body_rect(), h.body_rect());
    assert_eq!(b1.y, b0.y + strip.height);
    assert_eq!(b1.height, b0.height - strip.height);
    assert_eq!((b1.x, b1.width), (b0.x, b0.width));
}

#[test]
fn the_strip_has_an_action_and_a_close_that_fit_without_overlap() {
    let m = FixedAdvance::new(7.0);
    for width in [320.0, 400.0, 580.0] {
        let h = noticed(width);
        let strip = h.notice_strip_rect().unwrap();
        let close = h.notice_close_rect().expect("close");
        let action = h.notice_action_rect(&m).expect("action");
        let text = h.notice_text_rect(&m).expect("text");
        for r in [close, action, text] {
            assert!(
                r.x >= strip.x && r.right() <= strip.right(),
                "{width}: {r:?}"
            );
            assert!(
                r.y >= strip.y && r.bottom() <= strip.bottom(),
                "{width}: {r:?}"
            );
        }
        assert!(action.right() <= close.x, "{width}");
        assert!(text.right() <= action.x, "{width}");
    }
    // Without an action the text runs up to the close button.
    let h = BrowserHeader::new(Rect::new(0.0, 0.0, 580.0, 160.0), spoof())
        .with_status(Some("Blocked a link to another app".into()), None);
    assert!(h.notice_action_rect(&m).is_none());
    assert!(h.notice_text_rect(&m).unwrap().right() <= h.notice_close_rect().unwrap().x);
}

#[test]
fn a_crashed_page_offers_a_reload_button_in_the_body() {
    let m = FixedAdvance::new(7.0);
    let none = BrowserHeader::new(Rect::new(0.0, 0.0, 580.0, 120.0), spoof());
    assert!(none.body_action_rect(&m).is_none());
    let h = none
        .with_body_text(Some("Page crashed".into()))
        .with_body_action(Some("Reload".into()));
    let b = h.body_action_rect(&m).expect("body button");
    let body = h.body_rect();
    assert!(b.x >= body.x && b.right() <= body.right());
    assert!(
        b.y >= body.y && b.bottom() <= body.bottom(),
        "{b:?} {body:?}"
    );
    assert!(b.width > 0.0);
}

#[test]
fn open_targets_for_noriba_browser_have_their_own_texts() {
    use crate::target_wrap::{OpenTarget, open_intro, open_title};
    assert_eq!(
        open_title(OpenTarget::NoribaBrowser),
        "Open this link in noriba?"
    );
    assert_ne!(
        open_intro(OpenTarget::NoribaBrowser, false),
        open_intro(OpenTarget::Url, false)
    );
}

#[test]
fn targets_gives_every_hit_rect_from_one_plan() {
    let m = FixedAdvance { per_grapheme: 7.0 };
    let h = BrowserHeader::new(Rect::new(0.0, 0.0, 700.0, 400.0), spoof())
        .with_pane_switch(Some(PaneFace::Web))
        .with_status(Some("Saved a.zip".into()), Some("Show in folder".into()))
        .with_body_text(Some("Page crashed".into()))
        .with_body_action(Some("Reload".into()));
    let t = h.targets(&m);
    assert_eq!(t.back, h.back_button().rect);
    assert_eq!(t.forward, h.forward_button().rect);
    assert_eq!(t.reload, h.reload_button().rect);
    assert_eq!(t.close, h.close_button().rect);
    assert_eq!(t.open, h.open_external_button(&m).rect);
    assert_eq!(t.url, h.url_rect(&m));
    assert_eq!(t.pane, h.pane_segments(&m));
    assert_eq!(t.notice_close, h.notice_close_rect());
    assert_eq!(t.notice_action, h.notice_action_rect(&m));
    assert_eq!(t.body_action, h.body_action_rect(&m));
}

#[test]
fn targets_has_no_notice_or_body_rects_without_them() {
    let m = FixedAdvance { per_grapheme: 7.0 };
    let h = BrowserHeader::new(Rect::new(0.0, 0.0, 700.0, 400.0), spoof());
    let t = h.targets(&m);
    assert!(t.pane.is_none() && t.notice_close.is_none());
    assert!(t.notice_action.is_none() && t.body_action.is_none());
}
