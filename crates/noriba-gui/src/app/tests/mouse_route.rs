use super::super::{ClickRoute, route_mouse_pure};
use noriba_terminal::MouseTrackingMode;

// Shift alone with tracking off → selection
#[test]
fn tracking_off_always_selection() {
    assert_eq!(
        route_mouse_pure(MouseTrackingMode::Off, 0),
        ClickRoute::Selection,
    );
    assert_eq!(
        route_mouse_pure(MouseTrackingMode::Off, /* MOD_SHIFT */ 4),
        ClickRoute::Selection,
    );
}

#[test]
fn tracking_on_no_shift_goes_to_pty() {
    assert_eq!(
        route_mouse_pure(MouseTrackingMode::Normal, 0),
        ClickRoute::Pty,
    );
    assert_eq!(
        route_mouse_pure(MouseTrackingMode::ButtonEvent, 0),
        ClickRoute::Pty,
    );
}

#[test]
fn shift_forces_selection_even_when_tracking_active() {
    assert_eq!(
        route_mouse_pure(MouseTrackingMode::Normal, /* MOD_SHIFT */ 4),
        ClickRoute::Selection,
    );
    assert_eq!(
        route_mouse_pure(MouseTrackingMode::ButtonEvent, /* MOD_SHIFT */ 4),
        ClickRoute::Selection,
    );
}
