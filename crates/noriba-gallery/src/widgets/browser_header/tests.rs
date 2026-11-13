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

#[test]
fn a_notice_gets_its_own_slot_and_never_takes_the_url_field() {
    let m = FixedAdvance::new(7.0);
    let plain = BrowserHeader::new(Rect::new(0.0, 0.0, 640.0, 100.0), spoof());
    let h = plain.clone().with_status(
        Some("Saved report.pdf".into()),
        Some("Show in folder".into()),
    );
    let slot = h.notice_rect(&m).expect("a 640 DIP header has room");
    let url = h.url_rect(&m);
    assert!(url.right() <= slot.x, "{url:?} {slot:?}");
    assert!(slot.right() <= h.close_button().rect.x);
    let action = h.notice_action_rect(&m).expect("action fits");
    assert!(action.x >= slot.x && action.right() <= slot.right() + 0.01);
    // The field keeps the whole domain (lock + "example.net" at 7 DIP).
    let needed = BrowserHeader::URL_PAD_X * 2.0 + BrowserHeader::LOCK_PX + 6.0 + 77.0;
    for width in (300..=700).step_by(10) {
        let h = BrowserHeader::new(Rect::new(0.0, 0.0, width as f32, 100.0), spoof())
            .with_pane_switch(Some(PaneFace::Web))
            .with_status(Some("Saved report.pdf".into()), None);
        assert!(h.url_rect(&m).width >= needed, "{width}");
        if let Some(slot) = h.notice_rect(&m) {
            assert!(h.url_rect(&m).right() <= slot.x, "{width}");
        }
    }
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
