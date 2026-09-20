//! Integration tests for unread bell indicator in TerminalListItem.

use noriba_gallery::primitives::Rect;
use noriba_gallery::widgets::TerminalListItem;

#[test]
fn terminal_list_item_defaults_has_unread_bell_to_false() {
    let item = TerminalListItem::new(
        Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX),
        "Next.js (:3000)",
    );
    assert!(!item.has_unread_bell);
}

#[test]
fn terminal_list_item_with_unread_bell_builder() {
    let item = TerminalListItem::new(
        Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX),
        "Next.js (:3000)",
    )
    .with_unread_bell(true);
    assert!(item.has_unread_bell);

    let item_cleared = item.with_unread_bell(false);
    assert!(!item_cleared.has_unread_bell);
}

#[test]
fn terminal_list_item_unread_bell_rect_present_only_when_bell_active() {
    let item = TerminalListItem::new(
        Rect::new(0.0, 0.0, 220.0, TerminalListItem::HEIGHT_PX),
        "Next.js (:3000)",
    );
    assert!(item.unread_bell_rect().is_none());

    let item_with_bell = item.with_unread_bell(true);
    let bell_rect = item_with_bell
        .unread_bell_rect()
        .expect("bell rect should be Some");
    assert_eq!(bell_rect.width, 16.0);
    assert_eq!(bell_rect.height, 16.0);
    assert_eq!(
        bell_rect.right(),
        item_with_bell.rect.right() - TerminalListItem::PAD_X
    );
    assert!(bell_rect.y >= item_with_bell.rect.y);
    assert!(bell_rect.bottom() <= item_with_bell.rect.bottom());
}
