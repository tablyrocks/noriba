use super::*;

#[test]
fn calculate_total_height_includes_terminal_settings() {
    let total = calculate_total_height();
    // 2084 was the page before the OpenExternal rows (2044 plus the 40 DIP the NameEntry row grew by
    // for the passcode field and its Generate button, #357): one 200 DIP row and
    // one that fits the long URL (intro + 6 target lines), each with its
    // label and gap.
    let long = crate::target_wrap::confirm_height(7);
    assert!(long > 200.0);
    assert_eq!(
        total,
        2084.0
            + (22.0 + 200.0 + 32.0)
            + (22.0 + long + 32.0)
            + (22.0 + 600.0 + 32.0) * 2.0
            // #169: host-line link confirmations (plain + punycode, spoofing + alert),
            // download + confirm, prompt + clear, leave.
            + (22.0 + crate::target_wrap::browser_confirm_height(1) + 32.0)
            + (22.0 + spoof_height() + 32.0)
            + (22.0 + 200.0 + 32.0) * 2.0
            + (22.0 + 260.0 + 32.0)
            // #375: the Network tab, port Listening, port In use and 12 names scrolled.
            + (22.0 + 600.0 + 32.0) * 3.0
    );
}

/// Hands out sequential shadow ids so the page can draw without a backend.
struct FakeShadows(u32);

impl noriba_render::ShadowFactory for FakeShadows {
    fn create_shadow(
        &mut self,
        _spec: &noriba_render::ShadowSpec,
    ) -> Result<noriba_render::ShadowId, noriba_render::RenderError> {
        self.0 += 1;
        Ok(noriba_render::ShadowId(self.0))
    }
}

/// Every string the modals page draws, through fake fonts and a recording canvas.
fn drawn_page_texts() -> Vec<String> {
    use crate::tokens::Elevation;
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    let palette = Palette::for_theme(noriba_config::AppTheme::default());
    let fonts = UiFonts::new(std::rc::Rc::new(FakeFontLoader::new())).expect("ui fonts");
    let mut factory = FakeShadows(0);
    let shadows: Vec<ElevationShadow> = [
        Elevation::Level1,
        Elevation::Level2,
        Elevation::TerminalGlow,
    ]
    .into_iter()
    .map(|l| ElevationShadow::new_baked(&mut factory, l, 20.0, &palette).expect("bake"))
    .collect();
    let mut canvas = RecordingCanvas::new(1.0);
    draw_modals_page(&mut canvas, &fonts, &palette, &shadows, 1280.0, 0.0);
    canvas
        .cmds
        .into_iter()
        .filter_map(|c| match c {
            DrawCmd::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn section_list_contains_settings_network() {
    use super::terminal_settings_network::NETWORK_SECTION_LABELS;
    let texts = drawn_page_texts();
    let drawn = |t: &str| texts.iter().any(|x| x == t);
    assert_eq!(NETWORK_SECTION_LABELS.len(), 3);
    for label in NETWORK_SECTION_LABELS {
        assert!(label.starts_with("Settings — Network"), "{label}");
        assert!(drawn(label), "section label not drawn: {label}");
    }
    for expected in [
        // The seven states of spec 5.5.
        "◌ Looking up…",
        "✕ Name not found",
        "This PC",
        "✕ Not through a tunnel",
        "○ No answer",
        "◐ Found, not connected",
        "● Connected (2 projects)",
        // The note under "Found, not connected", the unsaved row, the field error and the port.
        "route leaves the tunnel",
        "Not saved",
        "Not a host name or IPv4 address",
        "Listening",
        "In use by another program",
        // The scrolled preview (spec 5.6, v4): rows only it shows.
        "● Connected (1 project)",
        "nas.tail1a2b.ts.net",
    ] {
        assert!(drawn(expected), "not drawn on the modals page: {expected}");
    }
}

#[test]
fn five_tab_labels_fit_the_minimum_modal_width_without_overlap() {
    use super::settings_tabs::{SETTINGS_TABS, settings_tab_rects};
    assert_eq!(SETTINGS_TABS.len(), 5);
    assert_eq!(SETTINGS_TABS[4], "Network");
    // The real modal's minimum width (noriba-gui `(540.0, 600.0)`).
    let modal = Rect::new(0.0, 0.0, 540.0, 600.0);
    let x0 = modal.x + ModalFrame::BODY_PADDING_DIP;
    let body_right = modal.right() - ModalFrame::BODY_PADDING_DIP;
    let rects = settings_tab_rects(x0, 44.0);
    for (i, r) in rects.iter().enumerate() {
        assert!(
            r.x >= x0 && r.right() <= body_right,
            "tab {i} leaves the body"
        );
        if let Some(next) = rects.get(i + 1) {
            assert!(r.right() <= next.x, "tab {i} overlaps tab {}", i + 1);
        }
    }
}

#[test]
fn the_scrolled_network_preview_shows_eight_of_twelve_rows() {
    // The two plain previews list the same 8 names. The third holds 12 and shows rows 2..10 (scrolled 2 of at
    // most 4), so the rows above and below its window are drawn by no preview but the first two, or not at all.
    let texts = drawn_page_texts();
    let count = |name: &str| texts.iter().filter(|t| *t == name).count();
    assert_eq!(
        count("new-pc.tail1a2b.ts.net"),
        2,
        "row 0 is above the window"
    );
    assert_eq!(
        count("draft-pc.tail1a2b.ts.net"),
        2,
        "the unsaved row is below it"
    );
    assert_eq!(count("old-pc.tail1a2b.ts.net"), 0, "row 10 is below it");
    assert_eq!(count("work-pc.tail1a2b.ts.net"), 3, "row 4 is inside it");
    assert_eq!(
        count("nas.tail1a2b.ts.net"),
        1,
        "row 9 is its last visible row"
    );
}
