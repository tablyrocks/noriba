//! #158 guard: no status, badge, label or popup draw path emits a color emoji.
//!
//! Every surface is drawn for every state into a `RecordingCanvas`; no recorded text run may
//! contain a char of the emoji ranges. Marks are monochrome icon-font glyphs (private use area).

use std::rc::Rc;

use noriba_config::AppTheme;
use noriba_gallery::primitives::Rect;
use noriba_gallery::tokens::{Palette, TextStyle};
use noriba_gallery::ui_fonts::UiFonts;
use noriba_gallery::widgets::status_label::{LabelPart, draw_status_label};
use noriba_gallery::widgets::status_motion::{DotMotion, MotionPhase, RowMotion};
use noriba_gallery::widgets::status_popup::{
    PopupInteraction, PopupMark, StatusPopup, StatusPopupRow, StatusPopupSection,
};
use noriba_gallery::widgets::{
    BadgeKind, DotSurface, MainTerminalContainer, PreviewCard, ProjectRail, RailTile, StatusDot,
    StatusLabel, StatusTone, TerminalBadges, TerminalListItem, WaitKind,
};
use noriba_gallery::widgets::{BrowserHeader, HeaderSecurity, HeaderUrl, PaneFace};
use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};

const WAITS: [WaitKind; 5] = [
    WaitKind::Permission,
    WaitKind::Question,
    WaitKind::Auth,
    WaitKind::Done,
    WaitKind::Error,
];

const DOTS: [StatusDot; 7] = [
    StatusDot::Waiting,
    StatusDot::Done,
    StatusDot::Error,
    StatusDot::Failed,
    StatusDot::Running,
    StatusDot::AgentIdle,
    StatusDot::Process,
];

const MARKS: [BadgeKind; 11] = [
    BadgeKind::MsgAutoEnter,
    BadgeKind::MsgManual,
    BadgeKind::MsgHeld,
    BadgeKind::Dead,
    BadgeKind::Bell,
    BadgeKind::ViewerOpened,
    BadgeKind::RemoteStale,
    BadgeKind::RemoteMac,
    BadgeKind::RemoteWindows,
    BadgeKind::RemoteLinux,
    BadgeKind::RemoteOther,
];

fn is_emoji(c: char) -> bool {
    matches!(c,
        '\u{1F000}'..='\u{1FAFF}'
            | '\u{2600}'..='\u{27BF}'
            | '\u{2B00}'..='\u{2BFF}'
            | '\u{FE0F}'
            // Watch / hourglass and the media-control emoji (not the whole U+2300 block:
            // the command and keyboard symbols appear in non-status labels).
            | '\u{231A}'..='\u{231B}'
            | '\u{23E9}'..='\u{23FA}')
}

fn has_emoji_run(c: &RecordingCanvas) -> Option<String> {
    c.cmds.iter().find_map(|d| match d {
        DrawCmd::Text { text, .. } if text.chars().any(is_emoji) => Some(text.clone()),
        _ => None,
    })
}

fn assert_no_emoji(what: &str, c: &RecordingCanvas) {
    if let Some(t) = has_emoji_run(c) {
        panic!("{what}: emoji in text run {t:?}");
    }
}

fn fonts() -> UiFonts {
    UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts")
}

/// Every `TerminalBadges` shape the sidebar row and the card header draw.
fn all_badges() -> Vec<TerminalBadges> {
    let mut v: Vec<TerminalBadges> = WAITS
        .iter()
        .map(|&k| TerminalBadges {
            attention: Some(k),
            ..Default::default()
        })
        .collect();
    v.push(TerminalBadges {
        failed: true,
        ..Default::default()
    });
    v.push(TerminalBadges {
        running: true,
        ..Default::default()
    });
    v.push(TerminalBadges {
        process: true,
        ..Default::default()
    });
    for &m in &MARKS {
        let mut b = TerminalBadges {
            bell: true,
            dead: true,
            viewer_unseen: true,
            stale: true,
            ..Default::default()
        };
        match m {
            BadgeKind::MsgAutoEnter | BadgeKind::MsgManual | BadgeKind::MsgHeld => {
                b.messaging_badge = Some(m)
            }
            _ => b.remote = Some(m),
        }
        v.push(b);
    }
    v
}

fn palettes() -> [Palette; 2] {
    [
        Palette::for_theme(AppTheme::parse("sky-light").expect("theme")),
        Palette::for_theme(AppTheme::parse("sky-dark").expect("theme")),
    ]
}

#[test]
fn rows_draw_no_emoji_for_every_state() {
    let fonts = fonts();
    for palette in palettes() {
        for badges in all_badges() {
            for motion in [None, Some(MotionPhase(0.2))] {
                let mut c = RecordingCanvas::new(1.0);
                TerminalListItem::new(Rect::new(0.0, 0.0, 400.0, 34.0), "codex")
                    .with_badges(badges)
                    .with_motion(motion.map(|p| RowMotion {
                        bounce: Some(p),
                        spin: None,
                    }))
                    .draw(&mut c, &fonts, &palette);
                assert_no_emoji("row", &c);
            }
        }
    }
}

#[test]
fn cards_draw_no_emoji_for_every_state() {
    let fonts = fonts();
    for palette in palettes() {
        for badges in all_badges() {
            let mut c = RecordingCanvas::new(1.0);
            PreviewCard::new(Rect::new(0.0, 0.0, 240.0, PreviewCard::HEIGHT_PX), "codex")
                .with_badges(badges)
                .with_motion(DotMotion {
                    bounce: Some(MotionPhase(0.2)),
                    spin: Some(MotionPhase(0.2)),
                })
                .draw_above_body(&mut c, &fonts, &palette);
            assert_no_emoji("card", &c);
        }
    }
}

#[test]
fn rail_draws_no_emoji_for_every_state() {
    let fonts = fonts();
    for palette in palettes() {
        let tiles = vec![
            RailTile {
                name: "noriba".into(),
                active: true,
                waiting: 3,
                errors: 1,
                done: 2,
                running: true,
                agent_idle: false,
                process: true,
                appeal: true,
                attention: true,
            },
            RailTile {
                name: "blog".into(),
                active: false,
                waiting: 0,
                errors: 0,
                done: 0,
                running: false,
                agent_idle: false,
                process: true,
                appeal: false,
                attention: false,
            },
        ];
        let mut c = RecordingCanvas::new(1.0);
        ProjectRail::new(Rect::new(0.0, 0.0, 48.0, 400.0))
            .with_tiles(tiles)
            .draw(&mut c, &fonts, &palette);
        assert_no_emoji("rail", &c);
    }
}

#[test]
fn header_labels_draw_no_emoji_for_every_state() {
    let fonts = fonts();
    for palette in palettes() {
        for on in [DotSurface::Panel, DotSurface::TerminalHeader] {
            for &dot in &DOTS {
                for tone in [
                    StatusTone::Running,
                    StatusTone::Success,
                    StatusTone::Failed,
                    StatusTone::Waiting,
                ] {
                    let mut parts = vec![LabelPart::Dot(dot)];
                    parts.extend(MARKS.iter().map(|&m| LabelPart::Mark(m)));
                    parts.push(LabelPart::Text("Action Required - 12s".into()));
                    let mut c = RecordingCanvas::new(1.0);
                    draw_status_label(
                        &mut c,
                        &fonts,
                        &palette,
                        Rect::new(0.0, 0.0, 600.0, 20.0),
                        &StatusLabel::new(parts, tone),
                        TextStyle::LabelSm,
                        on,
                        None,
                    );
                    assert_no_emoji("label", &c);
                }
            }
        }
        // And the same labels inside the main terminal header.
        for &dot in &DOTS {
            let mut c = RecordingCanvas::new(1.0);
            MainTerminalContainer::new(Rect::new(0.0, 0.0, 400.0, 90.0), "claude")
                .with_status_label(Some(StatusLabel::with_dot(
                    dot,
                    "Turn complete - 5s",
                    StatusTone::Success,
                )))
                .draw_above_body(&mut c, &fonts, &palette);
            assert_no_emoji("main header", &c);
        }
        let mut c = RecordingCanvas::new(1.0);
        MainTerminalContainer::new(Rect::new(0.0, 0.0, 400.0, 90.0), "claude")
            .with_held(Some(3))
            .draw_above_body(&mut c, &fonts, &palette);
        assert_no_emoji("held header", &c);
    }
}

#[test]
fn popup_draws_no_emoji_for_every_mark() {
    let fonts = fonts();
    let row = |mark| StatusPopupRow {
        mark,
        title: "noriba / claude".into(),
        host: Some("penkichi".into()),
        detail: Some("Allow Bash: cargo test ?".into()),
        age: Some("3m".into()),
    };
    let rows: Vec<StatusPopupRow> = DOTS
        .iter()
        .map(|&d| row(PopupMark::Dot(d)))
        .chain(MARKS.iter().map(|&m| row(PopupMark::Badge(m))))
        .collect();
    let popup = StatusPopup {
        sections: vec![StatusPopupSection {
            header: "Everything".into(),
            rows,
        }],
    };
    for palette in palettes() {
        let mut c = RecordingCanvas::new(1.0);
        popup.draw(
            &mut c,
            &fonts,
            &palette,
            (360.0, popup.content_height()),
            &PopupInteraction::default(),
        );
        assert_no_emoji("popup", &c);
    }
}

/// Draw a plain status label so the guard has a text run to inspect.
fn draw_probe(c: &mut RecordingCanvas, fonts: &UiFonts, text: &str) {
    draw_status_label(
        c,
        fonts,
        &Palette::cool_dark(),
        Rect::new(0.0, 0.0, 360.0, 20.0),
        &StatusLabel::plain(text, StatusTone::Waiting),
        TextStyle::LabelSm,
        DotSurface::Panel,
        None,
    );
}

#[test]
fn the_guard_catches_an_emoji() {
    let fonts = fonts();
    let mut c = RecordingCanvas::new(1.0);
    draw_probe(&mut c, &fonts, "done \u{2705}");
    assert!(
        has_emoji_run(&c).is_some(),
        "the guard must flag the check mark emoji"
    );
    // The hourglass and media-control emoji of the old status stack (U+231A-U+231B,
    // U+23E9-U+23FA) are caught too, while the command and keyboard symbols are not.
    for emoji in ['\u{23F3}', '\u{231B}', '\u{23F8}', '\u{23F9}'] {
        let mut c = RecordingCanvas::new(1.0);
        draw_probe(&mut c, &fonts, &format!("waiting {emoji}"));
        assert!(has_emoji_run(&c).is_some(), "the guard must flag {emoji:?}");
    }
    for symbol in ['\u{2318}', '\u{2328}'] {
        assert!(
            !is_emoji(symbol),
            "{symbol:?} is a label symbol, not an emoji"
        );
    }
}

/// #169: the browser header's lock, notices and pane switch are monochrome glyphs and plain text.
#[test]
fn browser_header_draws_no_emoji_for_every_state() {
    let fonts = fonts();
    let url = HeaderUrl {
        scheme: "https://".into(),
        subdomain: "www.".into(),
        registrable: "example.com".into(),
        port: String::new(),
        rest: "/a".into(),
    };
    for palette in palettes() {
        for security in [
            HeaderSecurity::Secure,
            HeaderSecurity::NotSecure,
            HeaderSecurity::Other,
        ] {
            for face in [None, Some(PaneFace::File), Some(PaneFace::Web)] {
                for notice in [None, Some(("Saved report.pdf", Some("Show in folder")))] {
                    let mut c = RecordingCanvas::new(1.0);
                    BrowserHeader::new(Rect::new(0.0, 0.0, 640.0, 96.0), url.clone())
                        .with_security(security)
                        .with_pane_switch(face)
                        .with_loading(notice.is_none())
                        .with_status(
                            notice.map(|(t, _)| t.to_string()),
                            notice.and_then(|(_, a)| a.map(str::to_string)),
                        )
                        .draw_card(&mut c, &fonts, &palette);
                    assert_no_emoji("browser header", &c);
                }
            }
        }
    }
}

/// Round 1 (I1): a notice must never replace the URL; the registrable domain stays drawn.
#[test]
fn a_notice_leaves_the_registrable_domain_drawn() {
    let fonts = fonts();
    let url = HeaderUrl {
        scheme: "https://".into(),
        subdomain: "accounts.google.com.verify-session.".into(),
        registrable: "example.net".into(),
        port: String::new(),
        rest: "/a".into(),
    };
    let palette = &palettes()[0];
    for notice in [
        "Saved report.pdf",
        "Blocked a link to another app",
        "Copied",
    ] {
        let mut c = RecordingCanvas::new(1.0);
        BrowserHeader::new(Rect::new(0.0, 0.0, 640.0, 96.0), url.clone())
            .with_status(Some(notice.into()), None)
            .draw_card(&mut c, &fonts, palette);
        let texts: Vec<&String> = c
            .cmds
            .iter()
            .filter_map(|d| match d {
                DrawCmd::Text { text, .. } => Some(text),
                _ => None,
            })
            .collect();
        assert!(
            texts.iter().any(|t| t.contains("example.net")),
            "{notice}: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains(notice)),
            "{notice}: {texts:?}"
        );
    }
}

/// Round 2 (I1): under `NotSecure` the label must give way before the registrable domain is cut.
#[test]
fn not_secure_never_clips_the_registrable_domain() {
    use noriba_gallery::text_layout::TextMeasure;
    let fonts = fonts();
    let strong = "intranet-dashboard-staging.com:8080";
    let url = HeaderUrl {
        scheme: "http://".into(),
        subdomain: String::new(),
        registrable: "intranet-dashboard-staging.com".into(),
        port: ":8080".into(),
        rest: "/a/long/path".into(),
    };
    let palette = &palettes()[0];
    let need = fonts.measure(BrowserHeader::URL_STYLE, strong);
    for width in (470..=900).step_by(10) {
        for notice in [None, Some("Copied")] {
            for face in [None, Some(PaneFace::Web)] {
                let mut c = RecordingCanvas::new(1.0);
                BrowserHeader::new(Rect::new(0.0, 0.0, width as f32, 96.0), url.clone())
                    .with_security(HeaderSecurity::NotSecure)
                    .with_pane_switch(face)
                    .with_status(notice.map(str::to_string), None)
                    .draw_card(&mut c, &fonts, palette);
                let run = c.cmds.iter().find_map(|d| match d {
                    DrawCmd::Text { text, bounds, .. } if text == strong => Some(*bounds),
                    _ => None,
                });
                let Some(b) = run else {
                    panic!("{width} {notice:?} {face:?}: the domain run is missing");
                };
                assert!(
                    b.right - b.left + 0.5 >= need,
                    "{width} {notice:?} {face:?}: clipped to {} of {need}",
                    b.right - b.left
                );
            }
        }
    }
}

/// Round 3: `Copied` is a brief highlight of the URL field, not text.
#[test]
fn a_highlighted_url_field_draws_differently_without_adding_text() {
    let fonts = fonts();
    let url = HeaderUrl {
        scheme: "https://".into(),
        subdomain: String::new(),
        registrable: "example.com".into(),
        port: String::new(),
        rest: "/a".into(),
    };
    let palette = &palettes()[0];
    let draw = |on: bool| {
        let mut c = RecordingCanvas::new(1.0);
        BrowserHeader::new(Rect::new(0.0, 0.0, 600.0, 96.0), url.clone())
            .with_url_highlight(on)
            .draw_card(&mut c, &fonts, palette);
        c
    };
    let (off, on) = (draw(false), draw(true));
    assert_ne!(format!("{:?}", off.cmds), format!("{:?}", on.cmds));
    let texts = |c: &RecordingCanvas| {
        c.cmds
            .iter()
            .filter(|d| matches!(d, DrawCmd::Text { .. }))
            .count()
    };
    assert_eq!(texts(&off), texts(&on));
}
