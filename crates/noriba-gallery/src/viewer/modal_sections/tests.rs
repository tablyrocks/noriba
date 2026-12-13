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
    );
}
