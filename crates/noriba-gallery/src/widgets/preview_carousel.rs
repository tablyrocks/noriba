//! Horizontal preview strip (spec §3.2 #11, mechanics in spec §4.3).
//!
//! Cards are true miniatures of `MainTerminalContainer`: the card's
//! height is fixed and the width is derived so the card's body aspect
//! ratio matches the main terminal's body aspect ratio exactly. Nothing
//! else drives the width — the carousel viewport size only affects how
//! many cards are visible, not how large each card is.
//!
//! **Trade-off recorded**: widget #9's P2.5 measurement (2026-09-12) put
//! reliable legibility at scale ≥ 0.50×. At today's card_height (112) and
//! typical main heights, this formula produces scales around 0.30× —
//! below that legibility threshold. The upper spec §4.3 records why that
//! trade-off was accepted here (aspect fidelity over letter-legibility;
//! previews as "recognition, not reading").
//!
//! How many cards are visible is derived from the resulting card width;
//! the nav buttons scroll one card at a time and are disabled when
//! everything already fits.

use crate::primitives::{ElevationShadow, IconName, InteractionState, Rect, hit_test_rounded_rect};
use crate::tokens::{Palette, Radius};
use crate::ui_fonts::UiFonts;
use crate::widgets::{
    IconButton, IconButtonSize, IconButtonVariant, MainTerminalContainer, PreviewCard,
    PreviewCardHit, PreviewDragView, PreviewRow,
};
use noriba_render::{Bounds, Canvas, ClipShape};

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
    /// The `MainTerminalContainer` these cards preview. Its body aspect
    /// ratio drives `card_width` (spec §4.3), so this is not just a copy
    /// for reference — the carousel is coupled to a specific main
    /// terminal, and callers must update it on resize alongside `rect`.
    pub main_rect: Rect,
    pub cards: Vec<PreviewCard>,
    /// Index of the leftmost card currently in the viewport.
    pub leftmost_index: usize,
    pub prev_state: InteractionState,
    pub next_state: InteractionState,
    /// #476: the first `movable` cards can be reordered; `None` means all.
    pub movable: Option<usize>,
    /// #476: the reorder drag to show, if any.
    pub drag: Option<PreviewDragView>,
}

impl PreviewCarousel {
    pub const NAV_BUTTON_WIDTH_PX: f32 = 28.0;
    pub const NAV_GAP_PX: f32 = 8.0;
    pub const CARD_GAP_PX: f32 = 12.0;

    pub fn new(rect: Rect, main_rect: Rect) -> Self {
        Self {
            rect,
            main_rect,
            cards: Vec::new(),
            leftmost_index: 0,
            prev_state: InteractionState::Idle,
            next_state: InteractionState::Idle,
            movable: None,
            drag: None,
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

    /// #476: only the first `movable` cards can be reordered.
    pub fn with_movable(mut self, movable: usize) -> Self {
        self.movable = Some(movable);
        self
    }

    /// #476: the reorder drag to show.
    pub fn with_drag(mut self, drag: Option<PreviewDragView>) -> Self {
        self.drag = drag;
        self
    }

    /// The row's geometry as this carousel lays it out.
    pub fn row(&self) -> PreviewRow {
        let count = self.cards.len();
        PreviewRow {
            viewport: self.viewport_rect(),
            card_width: self.card_width(),
            leftmost: self.leftmost_index,
            visible: self.visible_count(),
            count,
            movable: self.movable.unwrap_or(count).min(count),
        }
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

    /// spec §4.3: `main.width × (card body height / main body height)`.
    ///
    /// Body heights (chrome excluded) drive the ratio so the preview's
    /// body reads as a faithful miniature of the main terminal's body,
    /// not distorted by the two containers' different header heights.
    ///
    /// A degenerate `main_rect` (zero or near-zero width or body) can
    /// only reduce the result to zero, never NaN — division uses a
    /// clamped denominator.
    pub fn card_width(&self) -> f32 {
        let card_body_h = (PreviewCard::HEIGHT_PX - PreviewCard::HEADER_HEIGHT_PX).max(1.0);
        let main_body_h =
            (self.main_rect.height - MainTerminalContainer::HEADER_HEIGHT_PX).max(1.0);
        (self.main_rect.width * card_body_h / main_body_h).max(0.0)
    }

    /// How many cards fit in the viewport at the current `card_width`.
    /// Purely width-driven since spec §4.3's revision: cards are sized
    /// to preview the main terminal, so how many are visible is the
    /// consequence, not the input.
    pub fn visible_count(&self) -> usize {
        let cw = self.card_width();
        let viewport_w = self.viewport_rect().width;
        if cw <= 0.0 || viewport_w < cw {
            return 0;
        }
        // n cards need `n × card_width + (n − 1) × gap` DIPs; solve for n.
        let n = ((viewport_w + Self::CARD_GAP_PX) / (cw + Self::CARD_GAP_PX)).floor();
        (n.max(0.0) as usize).min(self.cards.len())
    }

    /// spec §4.3: `-leftmost_index * (card_width + gap)`.
    pub fn translate_x(&self) -> f32 {
        -(self.leftmost_index as f32) * (self.card_width() + Self::CARD_GAP_PX)
    }

    pub fn can_scroll(&self) -> bool {
        self.cards.len() > self.visible_count()
    }

    pub fn max_leftmost_index(&self) -> usize {
        self.cards.len().saturating_sub(self.visible_count())
    }

    pub fn card_rect(&self, index: usize) -> Option<Rect> {
        if index >= self.cards.len() {
            return None;
        }
        Some(self.row().card_rect(index))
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

impl PreviewCarousel {
    pub fn draw(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        shadow: &ElevationShadow,
    ) {
        self.prev_button().draw(canvas, fonts, palette);
        self.next_button().draw(canvas, fonts, palette);

        let viewport = self.viewport_rect();
        // The viewport clip has generous headroom so each card's Level 1
        // shadow and border stroke are not sheared off at the edges (#161).
        let clip = Bounds {
            left: viewport.x - Self::NAV_GAP_PX,
            top: viewport.y - 24.0,
            right: viewport.right() + Self::NAV_GAP_PX,
            bottom: viewport.bottom() + 24.0,
        };
        canvas.push_clip(ClipShape::Rect {
            bounds: clip,
            antialiased: true,
        });
        for index in 0..self.cards.len() {
            if let Some(card) = self.positioned_card(index) {
                // Skip cards entirely outside the viewport — the clip
                // would hide them anyway, and each one costs a scaled
                // grid draw.
                if card.rect.right() < viewport.x || card.rect.x > viewport.right() {
                    continue;
                }
                card.draw(canvas, fonts, palette, shadow);
            }
        }
        if let Some(drag) = &self.drag
            && let Some(source) = self.cards.get(drag.source)
        {
            let row = self.row();
            row.draw_drag_marks(canvas, palette, drag);
            let mut floating = source.clone();
            floating.rect = row.floating_rect(drag);
            floating.draw(canvas, fonts, palette, shadow);
        }
        canvas.pop_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::MainTerminalContainer;

    fn cards(n: usize) -> Vec<PreviewCard> {
        (0..n)
            .map(|i| PreviewCard::new(Rect::new(0.0, 0.0, 0.0, 0.0), format!("term-{i}")))
            .collect()
    }

    /// Default fixture: carousel 1000 DIP wide, main 800 × 320 DIP.
    /// card_width = 800 × 84 / 276 ≈ 243.48; visible_count = 3 in the
    /// ≈928 DIP viewport.
    fn carousel(n: usize) -> PreviewCarousel {
        PreviewCarousel::new(
            Rect::new(0.0, 0.0, 1000.0, PreviewCard::HEIGHT_PX),
            Rect::new(0.0, 0.0, 800.0, 320.0),
        )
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
    fn card_width_matches_main_body_aspect_ratio() {
        // main = 800 × 320 → main_body_h = 320 − 44 = 276
        // card_width = 800 × (112 − 28) / 276 = 800 × 84 / 276 ≈ 243.48
        let c = carousel(5);
        let expected = 800.0 * 84.0 / 276.0;
        assert!((c.card_width() - expected).abs() < 0.01);
    }

    #[test]
    fn card_width_scales_with_a_shorter_main() {
        // A shorter main terminal → the same fixed card_height covers a
        // larger fraction of it → wider cards. Sanity check that the
        // formula is not accidentally width-only.
        let tall = PreviewCarousel::new(
            Rect::new(0.0, 0.0, 1000.0, PreviewCard::HEIGHT_PX),
            Rect::new(0.0, 0.0, 800.0, 500.0),
        );
        let short = PreviewCarousel::new(
            Rect::new(0.0, 0.0, 1000.0, PreviewCard::HEIGHT_PX),
            Rect::new(0.0, 0.0, 800.0, 200.0),
        );
        assert!(short.card_width() > tall.card_width());
    }

    #[test]
    fn card_width_zero_when_main_is_degenerate() {
        // A zero-width main terminal must not blow up the division.
        let c = PreviewCarousel::new(
            Rect::new(0.0, 0.0, 1000.0, PreviewCard::HEIGHT_PX),
            Rect::new(0.0, 0.0, 0.0, 320.0),
        )
        .with_cards(cards(5));
        assert_eq!(c.card_width(), 0.0);
    }

    #[test]
    fn visible_count_is_width_driven() {
        // viewport_w = 1000 − 72 = 928. card_width ≈ 243.48.
        // n = floor((928 + 12) / (243.48 + 12)) = floor(940 / 255.48) = 3.
        let c = carousel(7);
        assert_eq!(c.visible_count(), 3);
    }

    #[test]
    fn visible_count_is_zero_when_card_wider_than_viewport() {
        // Make card wider than viewport: card_width = main.width × 84 / (main.height − 44).
        // Pick main = 4000 × 100 → card = 4000 × 84 / 56 = 6000 > 928.
        let c = PreviewCarousel::new(
            Rect::new(0.0, 0.0, 1000.0, PreviewCard::HEIGHT_PX),
            Rect::new(0.0, 0.0, 4000.0, 100.0),
        )
        .with_cards(cards(5));
        assert_eq!(c.visible_count(), 0);
    }

    #[test]
    fn exactly_visible_count_cards_fit_the_viewport_left_aligned() {
        // With visible_count = 3 the first three cards sit flush left and
        // the third one ends before the viewport's right edge.
        let c = carousel(3);
        let viewport = c.viewport_rect();
        let first = c.card_rect(0).unwrap();
        let last = c.card_rect(2).unwrap();
        assert_eq!(first.x, viewport.x);
        assert!(last.right() <= viewport.right() + 0.01);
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
        // 7 cards, visible = 3 → max leftmost = 4.
        let c = carousel(7).with_leftmost_index(99);
        assert_eq!(c.leftmost_index, 4);
        assert_eq!(c.max_leftmost_index(), 4);
    }

    #[test]
    fn nav_is_disabled_when_every_card_already_fits() {
        // 3 cards, visible = 3 → nothing to scroll.
        let c = carousel(3);
        assert!(!c.can_scroll());
        assert_eq!(c.prev_button().state, InteractionState::Disabled);
        assert_eq!(c.next_button().state, InteractionState::Disabled);
    }

    #[test]
    fn nav_disables_only_at_the_edge_it_has_reached() {
        // 8 cards, visible = 3 → max leftmost = 5.
        let at_start = carousel(8).with_leftmost_index(0);
        assert_eq!(at_start.prev_button().state, InteractionState::Disabled);
        assert_ne!(at_start.next_button().state, InteractionState::Disabled);

        let at_end = carousel(8).with_leftmost_index(5);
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
        let c = carousel(2);
        let p = c.prev_button().rect;
        assert_eq!(
            c.hit_test((p.x + p.width / 2.0, p.y + p.height / 2.0)),
            None
        );
    }

    #[test]
    fn hit_test_maps_cards_and_their_close_buttons_by_index() {
        // Card 1 is inside the viewport at leftmost = 0 (visible = 2).
        let c = carousel(8);
        let card1 = c.positioned_card(1).unwrap();
        assert_eq!(
            c.hit_test((
                card1.rect.x + card1.rect.width / 2.0,
                card1.rect.bottom() - 20.0
            )),
            Some(PreviewCarouselHit::Card(1))
        );
        let close = card1.close_button().rect;
        assert_eq!(
            c.hit_test((close.x + close.width / 2.0, close.y + close.height / 2.0)),
            Some(PreviewCarouselHit::CardClose(1))
        );
    }

    #[test]
    fn hit_test_ignores_cards_scrolled_out_of_the_viewport() {
        // 8 cards, visible = 2, leftmost = 3 → cards 0..3 are all off screen.
        let c = carousel(8).with_leftmost_index(3);
        let card0 = c.positioned_card(0).unwrap();
        assert!(card0.rect.right() < c.viewport_rect().x);
        assert_eq!(c.hit_test((card0.rect.x + 10.0, card0.rect.y + 60.0)), None);
    }

    #[test]
    fn card_and_nav_button_share_the_same_vertical_centre() {
        // Regression for the vertical mismatch between the card and the
        // chevron buttons: the card was top-aligned in the carousel rect
        // while `nav_rect` centres its buttons vertically, so the two
        // slid apart by (carousel.height - card.height) / 2. Pin the
        // shared centre-y so a future layout tweak cannot silently
        // reintroduce the drift.
        let c = PreviewCarousel::new(
            // Carousel taller than the card on purpose, so the drift
            // this test protects against would actually be observable.
            Rect::new(0.0, 0.0, 1000.0, PreviewCard::HEIGHT_PX + 40.0),
            Rect::new(0.0, 0.0, 800.0, 320.0),
        )
        .with_cards(cards(3));
        let card = c.card_rect(0).unwrap();
        let card_centre_y = card.y + card.height / 2.0;
        let nav = c.prev_button().rect;
        let nav_centre_y = nav.y + nav.height / 2.0;
        assert!((card_centre_y - nav_centre_y).abs() < 0.01);
    }

    #[test]
    fn body_aspect_reference_matches_main_terminal_containers_header() {
        // Guard: the formula uses MainTerminalContainer::HEADER_HEIGHT_PX to
        // isolate the body. If that constant ever moves this test fails and
        // whoever changed it must revisit the aspect derivation.
        assert_eq!(MainTerminalContainer::HEADER_HEIGHT_PX, 44.0);
    }

    #[test]
    fn carousel_draw_clip_expands_horizontally_by_nav_gap() {
        use noriba_render::{
            ClipShape, DrawCmd, FakeFontLoader, RecordingCanvas, RenderError, ShadowFactory,
            ShadowId, ShadowSpec,
        };
        use std::rc::Rc;
        struct DummyShadowFactory;
        impl ShadowFactory for DummyShadowFactory {
            fn create_shadow(&mut self, _spec: &ShadowSpec) -> Result<ShadowId, RenderError> {
                Ok(ShadowId(1))
            }
        }
        let mut factory = DummyShadowFactory;
        let shadow = ElevationShadow::new_baked(
            &mut factory,
            crate::tokens::Elevation::Level1,
            20.0,
            &Palette::for_theme(noriba_config::AppTheme::default()),
        )
        .expect("bake");
        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let palette = Palette::cool_dark();
        let c = carousel(3);
        let mut canvas = RecordingCanvas::new(1.0);
        c.draw(&mut canvas, &fonts, &palette, &shadow);
        let clip_cmd = canvas
            .cmds
            .iter()
            .find_map(|cmd| match cmd {
                DrawCmd::PushClip(ClipShape::Rect { bounds, .. }) => Some(*bounds),
                _ => None,
            })
            .expect("PushClip");
        let viewport = c.viewport_rect();
        assert_eq!(clip_cmd.left, viewport.x - PreviewCarousel::NAV_GAP_PX);
        assert_eq!(
            clip_cmd.right,
            viewport.right() + PreviewCarousel::NAV_GAP_PX
        );
        assert_eq!(clip_cmd.top, viewport.y - 24.0);
        assert_eq!(clip_cmd.bottom, viewport.bottom() + 24.0);
    }
}
