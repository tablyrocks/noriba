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
            // #375: the Network tab, port Listening and port In use.
            + (22.0 + 600.0 + 32.0) * 2.0
    );
}

#[test]
fn section_list_contains_settings_network() {
    use super::terminal_settings_network::NETWORK_SECTION_LABELS;
    assert_eq!(NETWORK_SECTION_LABELS.len(), 2);
    assert!(
        NETWORK_SECTION_LABELS
            .iter()
            .all(|l| l.starts_with("Settings — Network"))
    );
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
