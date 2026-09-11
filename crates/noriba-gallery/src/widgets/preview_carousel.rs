//! Horizontal preview strip (spec §3.2 #11, mechanics in spec §4.3).
//! Always fits exactly `VISIBLE_COUNT` cards in the viewport; the nav
//! buttons shift the track one card at a time and are disabled whenever
//! there is nothing to scroll to.

use crate::primitives::{IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::Radius;
use crate::widgets::{IconButton, IconButtonSize, IconButtonVariant, PreviewCard, PreviewCardHit};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewCarouselHit {
    Prev,
    Next,
    Card(usize),
    CardClose(usize),
}

#[derive(Debug, Clone)]
pub struct PreviewCarousel {
    pub rect: Rect,
    pub cards: Vec<PreviewCard>,
    /// Index of the leftmost card currently in the viewport.
    pub leftmost_index: usize,
    pub prev_state: InteractionState,
    pub next_state: InteractionState,
}

impl PreviewCarousel {
    /// Cards visible at once (spec §4.3 "N=5").
    pub const VISIBLE_COUNT: usize = 5;
    pub const NAV_BUTTON_WIDTH_PX: f32 = 28.0;
    pub const NAV_GAP_PX: f32 = 8.0;
    pub const CARD_GAP_PX: f32 = 12.0;

    pub fn new(rect: Rect) -> Self {
        Self {
            rect,
            cards: Vec::new(),
            leftmost_index: 0,
            prev_state: InteractionState::Idle,
            next_state: InteractionState::Idle,
        }
    }

    pub fn with_cards(mut self, cards: Vec<PreviewCard>) -> Self {
        self.cards = cards;
        self.leftmost_index = self.leftmost_index.min(self.max_leftmost_index());
        self
    }

    /// Clamped so the track can never scroll past the last full page.
    pub fn with_leftmost_index(mut self, index: usize) -> Self {
        self.leftmost_index = index.min(self.max_leftmost_index());
        self
    }

    pub fn with_nav_states(mut self, prev: InteractionState, next: InteractionState) -> Self {
        self.prev_state = prev;
        self.next_state = next;
        self
    }

    /// The clipped area between the two nav buttons.
    pub fn viewport_rect(&self) -> Rect {
        let inset = Self::NAV_BUTTON_WIDTH_PX + Self::NAV_GAP_PX;
        Rect::new(
            self.rect.x + inset,
            self.rect.y,
            (self.rect.width - inset * 2.0).max(0.0),
            self.rect.height,
        )
    }

    /// spec §4.3: `(visible_area - (N-1) * gap) / N`.
    pub fn card_width(&self) -> f32 {
        let n = Self::VISIBLE_COUNT as f32;
        ((self.viewport_rect().width - (n - 1.0) * Self::CARD_GAP_PX) / n).max(0.0)
    }

    /// spec §4.3: `-leftmost_index * (card_width + gap)`.
    pub fn translate_x(&self) -> f32 {
        -(self.leftmost_index as f32) * (self.card_width() + Self::CARD_GAP_PX)
    }

    pub fn can_scroll(&self) -> bool {
        self.cards.len() > Self::VISIBLE_COUNT
    }

    pub fn max_leftmost_index(&self) -> usize {
        self.cards.len().saturating_sub(Self::VISIBLE_COUNT)
    }

    pub fn card_rect(&self, index: usize) -> Option<Rect> {
        if index >= self.cards.len() {
            return None;
        }
        let viewport = self.viewport_rect();
        let width = self.card_width();
        Some(Rect::new(
            viewport.x + self.translate_x() + index as f32 * (width + Self::CARD_GAP_PX),
            viewport.y,
            width,
            PreviewCard::HEIGHT_PX,
        ))
    }

    /// A copy of card `index` carrying the geometry this carousel
    /// computed for it.
    pub fn positioned_card(&self, index: usize) -> Option<PreviewCard> {
        let rect = self.card_rect(index)?;
        let mut card = self.cards.get(index)?.clone();
        card.rect = rect;
        Some(card)
    }

    fn nav_rect(&self, on_the_right: bool) -> Rect {
        let dim = Self::NAV_BUTTON_WIDTH_PX;
        let x = if on_the_right {
            self.rect.right() - dim
        } else {
            self.rect.x
        };
        Rect::new(x, self.rect.y + (self.rect.height - dim) / 2.0, dim, dim)
    }

    /// Disabled at the left edge and whenever every card already fits
    /// (spec §4.3: "Session 数 ≤ N → `<` `>` 無効化").
    pub fn prev_button(&self) -> IconButton {
        let state = if !self.can_scroll() || self.leftmost_index == 0 {
            InteractionState::Disabled
        } else {
            self.prev_state
        };
        IconButton::new(self.nav_rect(false), IconName::ChevronLeft)
            .with_size(IconButtonSize::Sm)
            .with_variant(IconButtonVariant::Ghost)
            .with_state(state)
    }

    pub fn next_button(&self) -> IconButton {
        let state = if !self.can_scroll() || self.leftmost_index >= self.max_leftmost_index() {
            InteractionState::Disabled
        } else {
            self.next_state
        };
        IconButton::new(self.nav_rect(true), IconName::ChevronRight)
            .with_size(IconButtonSize::Sm)
            .with_variant(IconButtonVariant::Ghost)
            .with_state(state)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<PreviewCarouselHit> {
        let prev = self.prev_button();
        if prev.state != InteractionState::Disabled
            && hit_test_rounded_rect(&prev.rect, Radius::Full.px(prev.rect.height), point)
        {
            return Some(PreviewCarouselHit::Prev);
        }
        let next = self.next_button();
        if next.state != InteractionState::Disabled
            && hit_test_rounded_rect(&next.rect, Radius::Full.px(next.rect.height), point)
        {
            return Some(PreviewCarouselHit::Next);
        }
        // Cards are clipped to the viewport, so a point outside it can
        // never land on a partially scrolled card.
        let viewport = self.viewport_rect();
        if point.0 < viewport.x || point.0 > viewport.right() {
            return None;
        }
        for index in 0..self.cards.len() {
            if let Some(card) = self.positioned_card(index) {
                match card.hit_test(point) {
                    Some(PreviewCardHit::Close) => {
                        return Some(PreviewCarouselHit::CardClose(index));
                    }
                    Some(PreviewCardHit::Card) => return Some(PreviewCarouselHit::Card(index)),
                    None => {}
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cards(n: usize) -> Vec<PreviewCard> {
        (0..n)
            .map(|i| PreviewCard::new(Rect::new(0.0, 0.0, 0.0, 0.0), format!("term-{i}")))
            .collect()
    }

    fn carousel(n: usize) -> PreviewCarousel {
        PreviewCarousel::new(Rect::new(0.0, 0.0, 1000.0, PreviewCard::HEIGHT_PX))
            .with_cards(cards(n))
    }

    #[test]
    fn viewport_sits_between_the_nav_buttons() {
        let c = carousel(7);
        let inset = PreviewCarousel::NAV_BUTTON_WIDTH_PX + PreviewCarousel::NAV_GAP_PX;
        assert_eq!(c.viewport_rect().x, inset);
        assert_eq!(c.viewport_rect().width, 1000.0 - inset * 2.0);
    }

    #[test]
    fn card_width_matches_the_spec_formula() {
        let c = carousel(7);
        let n = PreviewCarousel::VISIBLE_COUNT as f32;
        let expected = (c.viewport_rect().width - (n - 1.0) * PreviewCarousel::CARD_GAP_PX) / n;
        assert_eq!(c.card_width(), expected);
    }

    #[test]
    fn exactly_five_cards_span_the_viewport() {
        let c = carousel(5);
        let first = c.card_rect(0).unwrap();
        let last = c.card_rect(4).unwrap();
        let viewport = c.viewport_rect();
        assert_eq!(first.x, viewport.x);
        assert!((last.right() - viewport.right()).abs() < 0.01);
    }

    #[test]
    fn translate_x_shifts_by_one_card_plus_gap_per_index() {
        let c = carousel(8).with_leftmost_index(2);
        assert_eq!(
            c.translate_x(),
            -2.0 * (c.card_width() + PreviewCarousel::CARD_GAP_PX)
        );
    }

    #[test]
    fn leftmost_index_is_clamped_to_the_last_full_page() {
        let c = carousel(7).with_leftmost_index(99);
        assert_eq!(c.leftmost_index, 2);
        assert_eq!(c.max_leftmost_index(), 2);
    }

    #[test]
    fn nav_is_disabled_when_every_card_already_fits() {
        let c = carousel(5);
        assert!(!c.can_scroll());
        assert_eq!(c.prev_button().state, InteractionState::Disabled);
        assert_eq!(c.next_button().state, InteractionState::Disabled);
    }

    #[test]
    fn nav_disables_only_at_the_edge_it_has_reached() {
        let at_start = carousel(8).with_leftmost_index(0);
        assert_eq!(at_start.prev_button().state, InteractionState::Disabled);
        assert_ne!(at_start.next_button().state, InteractionState::Disabled);

        let at_end = carousel(8).with_leftmost_index(3);
        assert_ne!(at_end.prev_button().state, InteractionState::Disabled);
        assert_eq!(at_end.next_button().state, InteractionState::Disabled);
    }

    #[test]
    fn hit_test_finds_the_nav_buttons_when_enabled() {
        let c = carousel(8).with_leftmost_index(1);
        let p = c.prev_button().rect;
        let n = c.next_button().rect;
        assert_eq!(
            c.hit_test((p.x + p.width / 2.0, p.y + p.height / 2.0)),
            Some(PreviewCarouselHit::Prev)
        );
        assert_eq!(
            c.hit_test((n.x + n.width / 2.0, n.y + n.height / 2.0)),
            Some(PreviewCarouselHit::Next)
        );
    }

    #[test]
    fn hit_test_ignores_a_disabled_nav_button() {
        let c = carousel(5);
        let p = c.prev_button().rect;
        assert_eq!(
            c.hit_test((p.x + p.width / 2.0, p.y + p.height / 2.0)),
            None
        );
    }

    #[test]
    fn hit_test_maps_cards_and_their_close_buttons_by_index() {
        let c = carousel(8);
        let card2 = c.positioned_card(2).unwrap();
        assert_eq!(
            c.hit_test((
                card2.rect.x + card2.rect.width / 2.0,
                card2.rect.bottom() - 20.0
            )),
            Some(PreviewCarouselHit::Card(2))
        );
        let close = card2.close_button().rect;
        assert_eq!(
            c.hit_test((close.x + close.width / 2.0, close.y + close.height / 2.0)),
            Some(PreviewCarouselHit::CardClose(2))
        );
    }

    #[test]
    fn hit_test_ignores_cards_scrolled_out_of_the_viewport() {
        let c = carousel(8).with_leftmost_index(3);
        let card0 = c.positioned_card(0).unwrap();
        // Card 0 is now left of the viewport.
        assert!(card0.rect.right() < c.viewport_rect().x);
        assert_eq!(c.hit_test((card0.rect.x + 10.0, card0.rect.y + 60.0)), None);
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, ElevationShadow};
    use crate::tokens::Palette;
    use crate::widgets::FakeGridSample;
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };

    impl PreviewCarousel {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            sample: &FakeGridSample,
            shadow: &ElevationShadow,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            self.prev_button().draw(ctx, fonts, palette, dpi_scale)?;
            self.next_button().draw(ctx, fonts, palette, dpi_scale)?;

            let viewport = self.viewport_rect();
            // The viewport clip is generous vertically so each card's
            // Level 1 shadow is not sheared off at the top and bottom.
            let clip = D2D_RECT_F {
                left: viewport.x,
                top: viewport.y - 24.0,
                right: viewport.right(),
                bottom: viewport.bottom() + 24.0,
            };
            unsafe { ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
            let mut result = Ok(());
            for index in 0..self.cards.len() {
                if let Some(card) = self.positioned_card(index) {
                    // Skip cards entirely outside the viewport — the clip
                    // would hide them anyway, and each one costs a scaled
                    // grid draw.
                    if card.rect.right() < viewport.x || card.rect.x > viewport.right() {
                        continue;
                    }
                    result = card.draw(ctx, fonts, palette, sample, shadow, dpi_scale);
                    if result.is_err() {
                        break;
                    }
                }
            }
            unsafe { ctx.PopAxisAlignedClip() };
            result
        }
    }
}
