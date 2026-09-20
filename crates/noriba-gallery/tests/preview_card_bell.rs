//! Integration tests for unread bell indicator in PreviewCard.

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::PreviewCard;

#[test]
fn preview_card_defaults_has_unread_bell_to_false() {
    let card = PreviewCard::new(
        Rect::new(0.0, 0.0, 180.0, PreviewCard::HEIGHT_PX),
        "Next.js :3000",
    );
    assert!(!card.has_unread_bell);
}

#[test]
fn preview_card_with_unread_bell_builder() {
    let card = PreviewCard::new(
        Rect::new(0.0, 0.0, 180.0, PreviewCard::HEIGHT_PX),
        "Next.js :3000",
    )
    .with_unread_bell(true);
    assert!(card.has_unread_bell);

    let card_cleared = card.with_unread_bell(false);
    assert!(!card_cleared.has_unread_bell);
}

#[test]
fn preview_card_unread_bell_rect_sits_left_of_close_button() {
    let card = PreviewCard::new(
        Rect::new(0.0, 0.0, 180.0, PreviewCard::HEIGHT_PX),
        "Next.js :3000",
    );
    assert!(card.unread_bell_rect().is_none());

    let card_with_bell = card.with_unread_bell(true);
    let bell_rect = card_with_bell
        .unread_bell_rect()
        .expect("bell rect should be Some");
    let close_rect = card_with_bell.close_button().rect;

    assert_eq!(bell_rect.width, 16.0);
    assert_eq!(bell_rect.height, 16.0);
    assert!(bell_rect.right() <= close_rect.x);
    assert!(bell_rect.y >= card_with_bell.header_rect().y);
    assert!(bell_rect.bottom() <= card_with_bell.header_rect().bottom());
}
