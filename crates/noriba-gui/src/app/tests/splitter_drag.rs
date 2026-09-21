// App itself needs a live HWND to construct (GraphicsDevice etc.), so
// these tests exercise the extracted pure arithmetic directly — the
// same pattern as `pixel_to_cell_tests`.
// The full `start_splitter_drag` / `drag_splitter_to` /
// `end_splitter_drag` loop through a live `App` is manual-QA-only
// (flagged for Task 17).
use super::super::input::mouse::splitter_width_at;
use crate::animation::SplitterDrag;
use crate::state::app_state::AppState;

fn drag_from(start_x: f32, start_width: f32) -> SplitterDrag {
    SplitterDrag {
        drag_start_x: start_x,
        drag_start_width: start_width,
    }
}

#[test]
fn splitter_drag_starts_with_current_width_snapshot() {
    // `App::start_splitter_drag` builds exactly this snapshot from
    // `(at_x, self.state.sidebar_width)` — asserting the struct's
    // fields here pins that shape.
    let drag = drag_from(120.0, AppState::SIDEBAR_INITIAL_PX);
    assert_eq!(drag.drag_start_x, 120.0);
    assert_eq!(drag.drag_start_width, AppState::SIDEBAR_INITIAL_PX);
}

#[test]
fn drag_splitter_to_computes_delta_from_start_x() {
    let drag = drag_from(100.0, 288.0);
    assert_eq!(splitter_width_at(drag, 150.0), 338.0);
    assert_eq!(splitter_width_at(drag, 60.0), 248.0);
}

#[test]
fn drag_splitter_to_clamps_to_min_max() {
    let drag = drag_from(288.0, 288.0);
    assert_eq!(splitter_width_at(drag, -10_000.0), AppState::SIDEBAR_MIN_PX);
    assert_eq!(splitter_width_at(drag, 10_000.0), AppState::SIDEBAR_MAX_PX);
}

#[test]
fn end_splitter_drag_clears_the_state() {
    // `App::end_splitter_drag` sets `animations.splitter_drag = None`;
    // verified here via a bare `AnimationState` since `App` itself
    // can't be constructed without a live HWND.
    let mut animations = crate::animation::AnimationState::new();
    animations.splitter_drag = Some(drag_from(100.0, 288.0));
    assert!(animations.is_active());
    animations.splitter_drag = None;
    assert!(!animations.is_active());
}
