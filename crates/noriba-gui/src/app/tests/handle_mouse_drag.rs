use super::super::{ClickRoute, drag_button, drag_should_route_to_pty, pty_pressed_buttons};
use crate::window::{MB_LEFT, MB_MIDDLE, MB_RIGHT, MouseButton};
use noriba_terminal::MouseTrackingMode;

// I1: bare hover (no button held) must never reach the PTY under
// ?1002 — that's ?1003 territory, a documented non-goal.
#[test]
fn bare_hover_under_button_event_stays_local() {
    assert_eq!(
        drag_should_route_to_pty(MouseTrackingMode::ButtonEvent, 0, 0),
        ClickRoute::Selection,
    );
}

#[test]
fn left_button_held_under_button_event_goes_to_pty() {
    assert_eq!(
        drag_should_route_to_pty(MouseTrackingMode::ButtonEvent, MB_LEFT, 0),
        ClickRoute::Pty,
    );
}

#[test]
fn middle_or_right_held_also_counts_as_drag() {
    assert_eq!(
        drag_should_route_to_pty(MouseTrackingMode::ButtonEvent, MB_MIDDLE, 0),
        ClickRoute::Pty,
    );
    assert_eq!(
        drag_should_route_to_pty(MouseTrackingMode::ButtonEvent, MB_RIGHT, 0),
        ClickRoute::Pty,
    );
}

#[test]
fn normal_tracking_never_routes_drag_to_pty() {
    assert_eq!(
        drag_should_route_to_pty(MouseTrackingMode::Normal, MB_LEFT, 0),
        ClickRoute::Selection,
    );
}

#[test]
fn shift_forces_selection_even_with_button_held() {
    assert_eq!(
        drag_should_route_to_pty(
            MouseTrackingMode::ButtonEvent,
            MB_LEFT,
            /* MOD_SHIFT */ 4
        ),
        ClickRoute::Selection,
    );
}

#[test]
fn drag_button_names_the_lowest_held_button() {
    assert_eq!(drag_button(MB_LEFT), MouseButton::Left);
    assert_eq!(drag_button(MB_RIGHT), MouseButton::Right);
    assert_eq!(drag_button(MB_MIDDLE), MouseButton::Middle);
    assert_eq!(drag_button(MB_LEFT | MB_RIGHT), MouseButton::Left);
    assert_eq!(drag_button(MB_MIDDLE | MB_RIGHT), MouseButton::Middle);
}

#[test]
fn only_buttons_whose_press_went_to_the_pty_are_kept() {
    let all = MB_LEFT | MB_MIDDLE | MB_RIGHT;
    assert_eq!(pty_pressed_buttons(all, &[None, None, None]), 0);
    assert_eq!(
        pty_pressed_buttons(all, &[Some(ClickRoute::Pty), None, None]),
        MB_LEFT
    );
    assert_eq!(
        pty_pressed_buttons(all, &[None, None, Some(ClickRoute::Pty)]),
        MB_RIGHT
    );
    assert_eq!(
        pty_pressed_buttons(
            all,
            &[Some(ClickRoute::Selection), None, Some(ClickRoute::Pty)]
        ),
        MB_RIGHT
    );
    // A pressed route without the matching held bit reports nothing.
    assert_eq!(
        pty_pressed_buttons(MB_LEFT, &[None, None, Some(ClickRoute::Pty)]),
        0
    );
}
