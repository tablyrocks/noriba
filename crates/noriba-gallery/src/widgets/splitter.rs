//! The sidebar/right-side splitter (spec §3.2 #13, drag rules in
//! spec §4.4). A 6px column that is mostly invisible until hovered; the
//! grip is three small dots at the vertical centre.

use crate::primitives::{InteractionState, Rect, RoundedRect};
use crate::tokens::{Palette, Radius};
use crate::widgets::Sidebar;
use noriba_render::Canvas;

/// Drag bookkeeping for one splitter (spec §4.4). Pure arithmetic — the
/// window-level `SetCapture` / cursor handling is P3's job.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitterDragState {
    pub dragging: bool,
    pub start_mouse_x: f32,
    /// Sidebar width at the moment the drag began.
    pub start_width: f32,
}

impl SplitterDragState {
    pub fn idle() -> Self {
        Self {
            dragging: false,
            start_mouse_x: 0.0,
            start_width: Sidebar::DEFAULT_WIDTH_PX,
        }
    }

    pub fn begin(&mut self, mouse_x: f32, sidebar_width: f32) {
        self.dragging = true;
        self.start_mouse_x = mouse_x;
        self.start_width = sidebar_width;
    }

    /// The sidebar width implied by the pointer being at `mouse_x`,
    /// clamped to spec §4.4's 200..=500 range. `None` when no drag is in
    /// progress, so callers can't accidentally resize on a stray move.
    pub fn sidebar_width_at(&self, mouse_x: f32) -> Option<f32> {
        if !self.dragging {
            return None;
        }
        Some(
            (self.start_width + (mouse_x - self.start_mouse_x))
                .clamp(Sidebar::MIN_WIDTH_PX, Sidebar::MAX_WIDTH_PX),
        )
    }

    pub fn end(&mut self) {
        // Reset the whole state, not just `dragging`: `SplitterDragState`
        // derives `PartialEq`, and leaving stale `start_mouse_x` /
        // `start_width` behind would make two logically-idle states
        // compare unequal depending on drag history.
        *self = Self::idle();
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }
}

impl Default for SplitterDragState {
    fn default() -> Self {
        Self::idle()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Splitter {
    pub rect: Rect,
    pub state: InteractionState,
    pub drag: SplitterDragState,
}

impl Splitter {
    pub const WIDTH_PX: f32 = 6.0;
    pub const DOT_SIZE_PX: f32 = 3.0;
    pub const DOT_GAP_PX: f32 = 4.0;
    pub const DOT_COUNT: usize = 3;

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            state: InteractionState::Idle,
            drag: SplitterDragState::idle(),
        }
    }

    pub fn with_state(mut self, state: InteractionState) -> Self {
        self.state = state;
        self
    }

    pub fn with_drag(mut self, drag: SplitterDragState) -> Self {
        self.drag = drag;
        self
    }

    /// Three dots stacked at the vertical centre of the column.
    pub fn dot_rects(&self) -> [Rect; Self::DOT_COUNT] {
        let span = Self::DOT_SIZE_PX * Self::DOT_COUNT as f32
            + Self::DOT_GAP_PX * (Self::DOT_COUNT - 1) as f32;
        let top = self.rect.y + (self.rect.height - span) / 2.0;
        let x = self.rect.x + (self.rect.width - Self::DOT_SIZE_PX) / 2.0;
        std::array::from_fn(|i| {
            Rect::new(
                x,
                top + i as f32 * (Self::DOT_SIZE_PX + Self::DOT_GAP_PX),
                Self::DOT_SIZE_PX,
                Self::DOT_SIZE_PX,
            )
        })
    }

    /// True while the pointer should show `IDC_SIZEWE` (spec §4.4).
    pub fn wants_resize_cursor(&self) -> bool {
        self.drag.is_dragging()
            || matches!(
                self.state,
                InteractionState::Hover | InteractionState::Pressed
            )
    }

    /// Square hit region — the column is too narrow for corner rounding
    /// to matter, and a forgiving target beats a pretty one here.
    pub fn hit_test(&self, point: (f32, f32)) -> bool {
        point.0 >= self.rect.x
            && point.0 <= self.rect.right()
            && point.1 >= self.rect.y
            && point.1 <= self.rect.bottom()
    }
}

impl Splitter {
    /// No `fonts` parameter: the splitter draws only
    /// dots, so requiring it would be dead weight at every call site.
    pub fn draw(&self, canvas: &mut dyn Canvas, palette: &Palette) {
        // Track: invisible at rest, mint while hovered, teal-soft
        // while actually dragging.
        let track = if self.drag.is_dragging() {
            Some((palette.primary_soft, 0.9))
        } else if matches!(
            self.state,
            InteractionState::Hover | InteractionState::Pressed
        ) {
            Some((palette.surface_subtle, 1.0))
        } else {
            None
        };
        if track.is_some() {
            RoundedRect {
                rect: self.rect,
                radius: Radius::Full,
                fill: track,
                stroke: None,
            }
            .draw(canvas);
        }

        let dot_color = if self.drag.is_dragging() {
            palette.primary
        } else {
            palette.outline_variant
        };
        for dot in self.dot_rects() {
            RoundedRect {
                rect: dot,
                radius: Radius::Full,
                fill: Some((dot_color, 1.0)),
                stroke: None,
            }
            .draw(canvas);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn splitter() -> Splitter {
        Splitter::new(Rect::new(288.0, 0.0, Splitter::WIDTH_PX, 600.0))
    }

    #[test]
    fn drag_starts_idle_at_the_default_sidebar_width() {
        let d = SplitterDragState::idle();
        assert!(!d.is_dragging());
        assert_eq!(d.start_width, Sidebar::DEFAULT_WIDTH_PX);
        assert_eq!(d.sidebar_width_at(400.0), None);
    }

    #[test]
    fn dragging_right_widens_by_the_pointer_delta() {
        let mut d = SplitterDragState::idle();
        d.begin(288.0, 288.0);
        assert_eq!(d.sidebar_width_at(338.0), Some(338.0));
        assert_eq!(d.sidebar_width_at(268.0), Some(268.0));
    }

    #[test]
    fn width_is_clamped_to_the_spec_range() {
        let mut d = SplitterDragState::idle();
        d.begin(288.0, 288.0);
        assert_eq!(d.sidebar_width_at(-10_000.0), Some(Sidebar::MIN_WIDTH_PX));
        assert_eq!(d.sidebar_width_at(10_000.0), Some(Sidebar::MAX_WIDTH_PX));
    }

    #[test]
    fn ending_a_drag_stops_reporting_widths() {
        let mut d = SplitterDragState::idle();
        d.begin(288.0, 288.0);
        d.end();
        assert!(!d.is_dragging());
        assert_eq!(d.sidebar_width_at(400.0), None);
    }

    #[test]
    fn ending_a_drag_fully_resets_to_idle() {
        // Not just `dragging`: a state that has been through a drag must
        // compare equal to a fresh `idle()`, or downstream `!=` change
        // detection (Phase 3) would see spurious differences.
        let mut d = SplitterDragState::idle();
        d.begin(288.0, 338.0);
        d.end();
        assert_eq!(d, SplitterDragState::idle());
    }

    #[test]
    fn dots_are_centred_and_evenly_spaced() {
        let dots = splitter().dot_rects();
        let span = dots[2].bottom() - dots[0].y;
        // Centred vertically in a 600px column.
        assert!((dots[0].y + span / 2.0 - 300.0).abs() < 0.01);
        assert_eq!(
            dots[1].y - dots[0].y,
            Splitter::DOT_SIZE_PX + Splitter::DOT_GAP_PX
        );
        // Centred horizontally in the 6px column.
        assert_eq!(
            dots[0].x,
            288.0 + (Splitter::WIDTH_PX - Splitter::DOT_SIZE_PX) / 2.0
        );
    }

    fn dot_fill(dot: Rect, color: crate::tokens::Rgb) -> noriba_render::DrawCmd {
        noriba_render::DrawCmd::FillRoundedRect {
            bounds: noriba_render::Bounds::from(dot),
            radius: Splitter::DOT_SIZE_PX / 2.0,
            paint: noriba_render::Paint::Solid(color.with_alpha(1.0)),
        }
    }

    #[test]
    fn idle_draw_paints_only_the_three_outline_dots() {
        use crate::tokens::Palette;
        use noriba_render::RecordingCanvas;

        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let s = splitter();
        let mut canvas = RecordingCanvas::new(1.0);
        s.draw(&mut canvas, &palette);
        let expected: Vec<_> = s
            .dot_rects()
            .into_iter()
            .map(|d| dot_fill(d, palette.outline_variant))
            .collect();
        assert_eq!(canvas.cmds, expected);
    }

    #[test]
    fn dragging_draw_paints_the_teal_soft_track_then_teal_dots() {
        use crate::tokens::Palette;
        use noriba_render::{Bounds, DrawCmd, Paint, RecordingCanvas};

        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let mut d = SplitterDragState::idle();
        d.begin(288.0, 288.0);
        let s = splitter().with_drag(d);
        let mut canvas = RecordingCanvas::new(1.0);
        s.draw(&mut canvas, &palette);
        let mut expected = vec![DrawCmd::FillRoundedRect {
            bounds: Bounds::from(s.rect),
            radius: s.rect.height / 2.0,
            paint: Paint::Solid(palette.primary_soft.with_alpha(0.9)),
        }];
        expected.extend(
            s.dot_rects()
                .into_iter()
                .map(|dot| dot_fill(dot, palette.primary)),
        );
        assert_eq!(canvas.cmds, expected);
    }

    #[test]
    fn hit_test_covers_the_column_and_nothing_else() {
        let s = splitter();
        assert!(s.hit_test((290.0, 300.0)));
        assert!(!s.hit_test((287.0, 300.0)));
        assert!(!s.hit_test((295.0, 300.0)));
    }

    #[test]
    fn resize_cursor_shows_on_hover_and_throughout_a_drag() {
        assert!(!splitter().wants_resize_cursor());
        assert!(
            splitter()
                .with_state(InteractionState::Hover)
                .wants_resize_cursor()
        );
        let mut d = SplitterDragState::idle();
        d.begin(288.0, 288.0);
        // Still true even though the pointer has left the column.
        assert!(splitter().with_drag(d).wants_resize_cursor());
    }
}
