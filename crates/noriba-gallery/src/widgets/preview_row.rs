//! The geometry of the preview carousel's card row, and of a reorder drag in
//! it (#476). The one place that computes card positions, drop slots, the
//! insertion line and the floating card, for the gallery widget, the widget
//! tree's draw walk and the drop itself.

use crate::primitives::{Rect, RoundedRect};
use crate::tokens::{Palette, Radius};
use crate::widgets::{PreviewCard, PreviewCarousel};
use noriba_render::Canvas;

/// The card row as one frame lays it out. Only whole cards are visible.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PreviewRow {
    /// The clipped area between the two nav buttons.
    pub viewport: Rect,
    pub card_width: f32,
    /// Index of the leftmost visible card.
    pub leftmost: usize,
    /// How many cards are visible.
    pub visible: usize,
    /// How many cards there are.
    pub count: usize,
    /// The first `movable` cards can be reordered (this PC's terminals); the
    /// cards after them keep their place.
    pub movable: usize,
}

/// A reorder drag shown by the carousel (#476).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewDragView {
    /// Index of the dragged card in the whole row.
    pub source: usize,
    /// Pointer x in window DIP.
    pub pointer_x: f32,
    /// Press offset inside the card, so the floating card keeps its grip.
    pub grab_dx: f32,
}

impl PreviewRow {
    /// Thickness of the insertion line.
    pub const DROP_LINE_PX: f32 = 2.0;
    /// How much of the surface colour is laid over the dragged card's origin.
    const SOURCE_VEIL: f32 = 0.6;

    /// Where card `index` is, also when it is scrolled out of view.
    pub fn card_rect(&self, index: usize) -> Rect {
        let step = self.card_width + PreviewCarousel::CARD_GAP_PX;
        // Centre the card vertically inside the carousel so its middle
        // aligns with the nav buttons, which are centred the same way.
        // Anchoring the card to `viewport.y` would leave the whole slack
        // pooled below the card.
        let y = self.viewport.y + (self.viewport.height - PreviewCard::HEIGHT_PX) / 2.0;
        Rect::new(
            self.viewport.x + (index as f32 - self.leftmost as f32) * step,
            y,
            self.card_width,
            PreviewCard::HEIGHT_PX,
        )
    }

    fn end(&self) -> usize {
        self.leftmost + self.visible
    }

    /// The slot `0..=movable` (source still present) a drop at `pointer_x`
    /// lands in: the first visible movable card whose centre is right of the
    /// pointer, else the slot after the last visible movable card. A NaN
    /// pointer matches no card.
    pub fn drop_slot(&self, pointer_x: f32) -> usize {
        let end = self.end().min(self.movable);
        (self.leftmost..end)
            .find(|&i| self.card_rect(i).x + self.card_width / 2.0 > pointer_x)
            .unwrap_or(end)
    }

    /// Whether dropping here changes the order (not the source's own slots).
    pub fn drop_moves(&self, drag: &PreviewDragView) -> bool {
        let slot = self.drop_slot(drag.pointer_x);
        slot != drag.source && slot != drag.source + 1
    }

    /// The insertion line, centred in the gap before the slot's card. `None`
    /// when the drop changes nothing or the slot is out of view.
    pub fn line_rect(&self, drag: &PreviewDragView) -> Option<Rect> {
        let slot = self.drop_slot(drag.pointer_x);
        if !self.drop_moves(drag) || slot < self.leftmost || slot > self.end() {
            return None;
        }
        let card = self.card_rect(slot);
        Some(Rect::new(
            card.x - PreviewCarousel::CARD_GAP_PX / 2.0 - Self::DROP_LINE_PX / 2.0,
            card.y,
            Self::DROP_LINE_PX,
            card.height,
        ))
    }

    /// The floating card: it follows the pointer sideways only and stays
    /// inside the viewport.
    pub fn floating_rect(&self, drag: &PreviewDragView) -> Rect {
        let lo = self.viewport.x;
        let hi = (self.viewport.right() - self.card_width).max(lo);
        let card = self.card_rect(self.leftmost);
        Rect::new(
            (drag.pointer_x - drag.grab_dx).clamp(lo, hi),
            card.y,
            card.width,
            card.height,
        )
    }

    /// Dims the source card (the canvas has no group opacity) and draws the
    /// insertion line. The caller draws the floating card on top.
    pub fn draw_drag_marks(
        &self,
        canvas: &mut dyn Canvas,
        palette: &Palette,
        drag: &PreviewDragView,
    ) {
        if (self.leftmost..self.end()).contains(&drag.source) {
            RoundedRect {
                rect: self.card_rect(drag.source),
                radius: PreviewCard::RADIUS,
                fill: Some((palette.surface, Self::SOURCE_VEIL)),
                stroke: None,
            }
            .draw(canvas);
        }
        if let Some(rect) = self.line_rect(drag) {
            RoundedRect {
                rect,
                radius: Radius::Full,
                fill: Some((palette.primary, 1.0)),
                stroke: None,
            }
            .draw(canvas);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cards of 100 at x = 50, 162, 274 (the visible ones).
    fn row(leftmost: usize, count: usize, movable: usize) -> PreviewRow {
        PreviewRow {
            viewport: Rect::new(50.0, 10.0, 330.0, 112.0),
            card_width: 100.0,
            leftmost,
            visible: 3.min(count),
            count,
            movable,
        }
    }

    fn drag(source: usize, pointer_x: f32) -> PreviewDragView {
        PreviewDragView {
            source,
            pointer_x,
            grab_dx: 20.0,
        }
    }

    #[test]
    fn the_slot_is_before_the_first_card_whose_centre_is_right_of_the_pointer() {
        let r = row(0, 3, 3);
        for (x, slot) in [(-9.0, 0), (99.0, 0), (101.0, 1), (213.0, 2), (999.0, 3)] {
            assert_eq!(r.drop_slot(x), slot, "{x}");
        }
        assert_eq!(r.drop_slot(f32::NAN), 3);
    }

    #[test]
    fn the_slot_follows_the_scroll_and_stays_in_view() {
        let r = row(2, 6, 6);
        assert_eq!(r.drop_slot(0.0), 2);
        assert_eq!(r.drop_slot(101.0), 3);
        assert_eq!(r.drop_slot(999.0), 5);
    }

    #[test]
    fn no_slot_lies_past_the_movable_cards() {
        assert_eq!(row(0, 3, 2).drop_slot(999.0), 2);
        // Only fixed cards in view: after the last movable one, and no line.
        let r = row(3, 6, 2);
        assert_eq!(r.drop_slot(60.0), 2);
        assert_eq!(r.line_rect(&drag(0, 60.0)), None);
    }

    #[test]
    fn the_line_is_in_the_gap_of_a_slot_that_moves_the_card() {
        let r = row(0, 3, 3);
        // The source's own two slots change nothing.
        assert!(!r.drop_moves(&drag(1, 101.0)));
        assert_eq!(r.line_rect(&drag(1, 101.0)), None);
        assert_eq!(r.line_rect(&drag(1, 213.0)), None);
        for (x, centre) in [(0.0, 44.0), (999.0, 380.0)] {
            let line = r.line_rect(&drag(1, x)).expect("a line");
            assert_eq!(line.x + line.width / 2.0, centre);
            assert_eq!((line.y, line.height), (10.0, 112.0));
        }
    }

    #[test]
    fn the_floating_card_keeps_its_grip_and_stays_in_the_viewport() {
        let r = row(0, 3, 3);
        assert_eq!(r.floating_rect(&drag(0, 170.0)).x, 150.0);
        assert_eq!(r.floating_rect(&drag(0, -50.0)).x, 50.0);
        assert_eq!(r.floating_rect(&drag(0, 900.0)).x, 280.0);
    }
}
