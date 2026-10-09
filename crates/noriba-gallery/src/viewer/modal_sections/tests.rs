use super::*;

#[test]
fn calculate_total_height_includes_terminal_settings() {
    let total = calculate_total_height();
    assert_eq!(total, 2044.0);
}
