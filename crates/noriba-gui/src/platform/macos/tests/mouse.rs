//! Mouse / hover / wheel adapter (spec §4.1).

use super::{outgoing, seeded_host, test_host};
use crate::platform::macos::event_loop::PendingInput;
use crate::platform::macos::geometry::view_point_to_px;
use crate::platform::macos::input::{
    MB_LEFT, MB_MIDDLE, MB_RIGHT, pressed_buttons_to_mask, wheel_delta_to_raw,
};
use crate::window::MouseButton;

/// Feed `deltas` through the converter and return the summed raw delta.
fn raw_sum(deltas: &[f64], precise: bool, cell_h: f32, lines: u32, carry: &mut f64) -> i32 {
    deltas
        .iter()
        .map(|d| wheel_delta_to_raw(*d, precise, cell_h, lines, carry))
        .sum()
}

#[test]
fn wheel_line_deltas_map_to_wheel_delta_units() {
    let mut carry = 0.0;
    assert_eq!(wheel_delta_to_raw(1.0, false, 16.0, 3, &mut carry), 120);
    assert_eq!(wheel_delta_to_raw(-1.0, false, 16.0, 3, &mut carry), -120);
    assert_eq!(wheel_delta_to_raw(2.5, false, 16.0, 3, &mut carry), 300);
    assert_eq!(wheel_delta_to_raw(0.1, false, 16.0, 3, &mut carry), 12);
    assert_eq!(carry, 0.0, "line deltas never leave a precise remainder");
}

#[test]
fn wheel_precise_deltas_reach_one_notch_per_scroll_lines_cells() {
    // cell 16 DIP × 3 lines = 48 DIP of trackpad travel per 120 units.
    let mut carry = 0.0;
    assert_eq!(wheel_delta_to_raw(48.0, true, 16.0, 3, &mut carry), 120);
    assert_eq!(raw_sum(&[12.0; 4], true, 16.0, 3, &mut carry), 120);
    // 1 DIP = 2.5 units: the fractional half must carry, not truncate.
    assert_eq!(raw_sum(&[1.0; 48], true, 16.0, 3, &mut carry), 120);
    assert_eq!(raw_sum(&[1.0; 96], true, 20.0, 1, &mut carry), 576);
}

#[test]
fn wheel_precise_sign_is_preserved_and_reversal_drops_carry() {
    let mut carry = 0.0;
    assert_eq!(raw_sum(&[-1.0; 48], true, 16.0, 3, &mut carry), -120);
    // Leave +0.5 in the carry, then reverse: the stale half is dropped
    // (mirrors `wheel::accumulate_wheel`'s reversal reset).
    assert_eq!(wheel_delta_to_raw(1.0, true, 16.0, 3, &mut carry), 2);
    assert!(carry > 0.0);
    assert_eq!(wheel_delta_to_raw(-1.0, true, 16.0, 3, &mut carry), -2);
    assert!(carry < 0.0);
}

#[test]
fn wheel_precise_guards_degenerate_metrics() {
    let mut carry = 0.0;
    let raw = wheel_delta_to_raw(10.0, true, 0.0, 0, &mut carry);
    assert!(carry.is_finite());
    assert_eq!(raw, 1200, "zero cell height / lines clamp to 1");
    assert_eq!(wheel_delta_to_raw(f64::NAN, true, 16.0, 3, &mut carry), 0);
    assert!(carry.is_finite());
}

#[test]
fn pressed_buttons_map_to_mb_bits() {
    assert_eq!(pressed_buttons_to_mask(0), 0);
    assert_eq!(pressed_buttons_to_mask(1 << 0), MB_LEFT);
    assert_eq!(pressed_buttons_to_mask(1 << 1), MB_RIGHT);
    assert_eq!(pressed_buttons_to_mask(1 << 2), MB_MIDDLE);
    assert_eq!(
        pressed_buttons_to_mask(0b111 | 1 << 3),
        MB_LEFT | MB_RIGHT | MB_MIDDLE
    );
}

#[test]
fn view_point_scales_to_physical_px_without_y_flip() {
    assert_eq!(view_point_to_px(10.25, 20.75, 2.0), (20, 41));
    assert_eq!(view_point_to_px(10.25, 20.75, 1.0), (10, 20));
    assert_eq!(view_point_to_px(0.0, 0.0, 2.0), (0, 0));
}

#[test]
fn mac_host_mouse_down_counts_double_clicks() {
    let Some(mut host) = test_host() else { return };

    host.apply(PendingInput::MouseDown {
        button: MouseButton::Left,
        x: 100,
        y: 100,
        mods: 0,
    });
    host.apply(PendingInput::MouseUp {
        button: MouseButton::Left,
        x: 100,
        y: 100,
    });
    assert_eq!(host.router.test_click_count(), 1);
    host.apply(PendingInput::MouseDown {
        button: MouseButton::Left,
        x: 102,
        y: 101,
        mods: 0,
    });
    host.apply(PendingInput::MouseUp {
        button: MouseButton::Left,
        x: 102,
        y: 101,
    });
    assert_eq!(host.router.test_click_count(), 2);
}

#[test]
fn mac_host_wheel_carries_the_precise_remainder() {
    let Some(mut host) = test_host() else { return };
    let wheel = |delta_y| PendingInput::Wheel {
        delta_y,
        precise: true,
        x: 10,
        y: 10,
        mods: 0,
    };

    host.apply(wheel(0.01));
    assert!(host.wheel_carry > 0.0, "sub-unit delta must be carried");
    host.apply(PendingInput::Wheel {
        delta_y: 1.0,
        precise: false,
        x: 10,
        y: 10,
        mods: 0,
    });
    assert_eq!(host.wheel_carry, 0.0);
    host.apply(PendingInput::MouseLeave);
}

#[test]
fn mac_host_right_mouse_reaches_the_router_as_button_2() {
    let Some((mut host, fake)) = seeded_host() else {
        return;
    };
    host.router.render_frame(&mut host.app, &mut host.host);
    let (x, y) = host.app.test_cell_center_px(2, 1).expect("layout");
    fake.lock()
        .unwrap()
        .push_incoming(b"\x1b[?1000h\x1b[?1006h");
    host.app.test_pump_all_sessions();
    host.apply(PendingInput::MouseDown {
        button: MouseButton::Right,
        x,
        y,
        mods: 0,
    });
    host.apply(PendingInput::MouseUp {
        button: MouseButton::Right,
        x,
        y,
    });
    let sent = outgoing(&fake);
    assert!(sent.starts_with(b"\x1b[<2;"), "{sent:?}");
    assert!(sent.ends_with(b"m"), "{sent:?}");
}
