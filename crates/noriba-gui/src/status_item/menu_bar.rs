//! #144: the pure parts of the macOS menu bar item and its popup panel (spec §4.2, §5.2): the
//! title of each tray state, where the panel goes, and how keys and the wheel map to popup
//! input. OS-neutral, so the tests run on every host; `platform/macos/status_item.rs` and
//! `status_popup.rs` make the AppKit calls.

use std::time::{Duration, Instant};

use noriba_gallery::tokens::Rgb;

use super::PopupKey;
use super::icon::IconColors;
use super::summary::{TrayState, count_label};
use crate::cocoa_geometry::CocoaFrame;

/// The menu bar image's size in points (the app icon, not a template).
pub const ICON_SIZE_PT: f64 = 18.0;
/// The gap between the panel and the menu bar item, and the panel's margin inside the screen.
pub const PANEL_GAP_PT: f64 = 4.0;
/// The panel is at most this share of the screen's visible height; then it scrolls.
pub const MAX_HEIGHT_SHARE: f64 = 0.7;
/// DIPs one line of a non-precise wheel (a mouse notch) scrolls: one two-line row.
pub const WHEEL_LINE_DIP: f32 = 48.0;
/// An item click this soon after the panel lost key is the click that took the key away: it
/// only closes the panel (the same echo the Windows tray filters).
pub const DISMISS_ECHO: Duration = Duration::from_millis(500);

/// The menu bar title of `state` and its colour from the menu bar's appearance (`dark`): none
/// when calm, `"●"` in the state's colour, `"● {count}"` while something waits (#158).
pub fn menu_bar_title(state: TrayState, dark: bool) -> Option<(String, Rgb)> {
    let colour = IconColors::for_os_appearance(dark).of(state)?;
    let text = match state {
        TrayState::Waiting(n) => format!("● {}", count_label(n)),
        _ => "●".to_string(),
    };
    Some((text, colour))
}

/// The panel's height in points: its content, capped at 70% of the visible frame.
pub fn panel_height(content_dip: f64, visible: CocoaFrame) -> f64 {
    content_dip.min(visible.height * MAX_HEIGHT_SHARE).max(1.0)
}

/// Bottom-left origin (Cocoa screen coordinates) of a panel of `size` under the menu bar item
/// `anchor`: left-aligned with the item, `PANEL_GAP_PT` below it, then moved (not resized) to
/// stay inside `visible` (the screen's `visibleFrame`) with the same margin at the sides and
/// bottom; a panel that cannot fit is pinned under the top of `visible`.
pub fn panel_origin(anchor: CocoaFrame, visible: CocoaFrame, size: (f64, f64)) -> (f64, f64) {
    let (w, h) = size;
    let right = visible.x + visible.width;
    let top = visible.y + visible.height;
    let x = anchor
        .x
        .min(right - PANEL_GAP_PT - w)
        .max(visible.x + PANEL_GAP_PT);
    let y = (anchor.y - PANEL_GAP_PT - h)
        .max(visible.y + PANEL_GAP_PT)
        .min(top - h);
    (x, y)
}

/// The popup key of an `NSEvent.keyCode` (ANSI virtual key codes): arrows, Return, keypad
/// Enter and Escape.
pub fn popup_key_for_key_code(key_code: u16) -> Option<PopupKey> {
    match key_code {
        126 => Some(PopupKey::Up),
        125 => Some(PopupKey::Down),
        36 | 76 => Some(PopupKey::Enter),
        53 => Some(PopupKey::Esc),
        _ => None,
    }
}

/// The popup's `Wheel { dy }` of an `NSEvent` scroll: precise deltas are points, others lines.
/// AppKit's delta is positive when the content should move down (revealing rows above), the
/// opposite of `dy`.
pub fn wheel_dy(delta_y: f64, precise: bool) -> f32 {
    let dy = -delta_y as f32;
    if precise { dy } else { dy * WHEEL_LINE_DIP }
}

/// Whether an item click at `now` is the echo of the dismissal at `dismissed_at`.
pub fn is_dismiss_echo(dismissed_at: Instant, now: Instant) -> bool {
    now.saturating_duration_since(dismissed_at) < DISMISS_ECHO
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1440×900 screen whose menu bar is 24 pt tall (visible frame below it, no Dock).
    const VISIBLE: CocoaFrame = CocoaFrame::new(0.0, 0.0, 1440.0, 876.0);

    #[test]
    fn menu_bar_title_counts_waiting_only() {
        assert_eq!(
            menu_bar_title(TrayState::Waiting(3), true).unwrap().0,
            "● 3"
        );
        assert_eq!(
            menu_bar_title(TrayState::Done, true).unwrap(),
            ("●".into(), IconColors::for_os_appearance(true).done)
        );
        assert_eq!(menu_bar_title(TrayState::Calm, false), None);
    }

    #[test]
    fn titles_follow_the_tray_state_in_the_os_appearance_colours() {
        for dark in [false, true] {
            let c = IconColors::for_os_appearance(dark);
            let dot = |colour| Some(("●".to_string(), colour));
            assert_eq!(menu_bar_title(TrayState::Running, dark), dot(c.running));
            assert_eq!(menu_bar_title(TrayState::Done, dark), dot(c.done));
            assert_eq!(menu_bar_title(TrayState::Error, dark), dot(c.error));
            assert_eq!(
                menu_bar_title(TrayState::Waiting(2), dark),
                Some(("● 2".to_string(), c.waiting))
            );
            assert_eq!(
                menu_bar_title(TrayState::Waiting(12), dark),
                Some(("● 9+".to_string(), c.waiting))
            );
        }
    }

    #[test]
    fn the_panel_sits_under_the_item_left_aligned() {
        let item = CocoaFrame::new(1000.0, 876.0, 40.0, 24.0);
        assert_eq!(panel_origin(item, VISIBLE, (360.0, 300.0)), (1000.0, 572.0));
    }

    #[test]
    fn the_panel_is_moved_inside_the_right_edge() {
        let item = CocoaFrame::new(1300.0, 876.0, 40.0, 24.0);
        assert_eq!(panel_origin(item, VISIBLE, (360.0, 300.0)), (1076.0, 572.0));
    }

    #[test]
    fn the_panel_is_moved_inside_the_left_edge_of_another_screen() {
        // A screen left of the primary one; the anchor lies left of its visible frame.
        let visible = CocoaFrame::new(-1920.0, 0.0, 1920.0, 1050.0);
        let item = CocoaFrame::new(-2000.0, 1050.0, 40.0, 30.0);
        assert_eq!(
            panel_origin(item, visible, (360.0, 300.0)),
            (-1916.0, 746.0)
        );
    }

    #[test]
    fn a_tall_panel_stays_under_the_top_and_above_the_bottom_margin() {
        let item = CocoaFrame::new(1000.0, 876.0, 40.0, 24.0);
        // Taller than the room below the item: pushed up to the bottom margin.
        assert_eq!(panel_origin(item, VISIBLE, (360.0, 870.0)), (1000.0, 4.0));
        // Taller than the whole visible frame: pinned under its top.
        assert_eq!(panel_origin(item, VISIBLE, (360.0, 900.0)), (1000.0, -24.0));
    }

    #[test]
    fn a_cursor_anchor_gets_the_panel_below_it() {
        // No item (the cursor fallback): a 1×1 rect inside the visible frame.
        let cursor = CocoaFrame::new(700.0, 500.0, 1.0, 1.0);
        assert_eq!(
            panel_origin(cursor, VISIBLE, (360.0, 300.0)),
            (700.0, 196.0)
        );
    }

    #[test]
    fn the_height_is_capped_at_seventy_percent_of_the_visible_frame() {
        let visible = CocoaFrame::new(0.0, 0.0, 1440.0, 1000.0);
        assert_eq!(panel_height(400.0, visible), 400.0);
        assert_eq!(panel_height(900.0, visible), 700.0);
        assert_eq!(panel_height(0.0, visible), 1.0);
    }

    #[test]
    fn popup_keys_map_from_key_codes() {
        assert_eq!(popup_key_for_key_code(126), Some(PopupKey::Up));
        assert_eq!(popup_key_for_key_code(125), Some(PopupKey::Down));
        assert_eq!(popup_key_for_key_code(36), Some(PopupKey::Enter));
        assert_eq!(popup_key_for_key_code(76), Some(PopupKey::Enter));
        assert_eq!(popup_key_for_key_code(53), Some(PopupKey::Esc));
        // "a", Tab, Space.
        for code in [0, 48, 49] {
            assert_eq!(popup_key_for_key_code(code), None, "key code {code}");
        }
    }

    #[test]
    fn wheel_deltas_reveal_rows_below_when_scrolling_down() {
        // Scrolling down (content up) is a negative AppKit delta.
        assert_eq!(wheel_dy(-1.0, false), WHEEL_LINE_DIP);
        assert_eq!(wheel_dy(2.0, false), -2.0 * WHEEL_LINE_DIP);
        assert_eq!(wheel_dy(-12.5, true), 12.5);
    }

    #[test]
    fn only_a_click_right_after_a_dismissal_is_its_echo() {
        let at = Instant::now();
        assert!(is_dismiss_echo(at, at + Duration::from_millis(150)));
        assert!(!is_dismiss_echo(at, at + Duration::from_millis(800)));
    }
}
