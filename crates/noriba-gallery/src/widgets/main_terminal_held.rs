//! #438: the header's held-delivery element, an hourglass and a `Deliver` pill left of the
//! close button. Kept apart from `main_terminal_container` for the file size limit.

use crate::primitives::Rect;
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::{
    BADGE_SIZE_PX, BadgeKind, HeaderAction, MainTerminalContainer, PillButton, PillButtonVariant,
    draw_mark,
};
use noriba_render::Canvas;

/// The tooltip of the hourglass and the `Deliver` pill. Only a count is shown (#438).
pub fn held_tooltip(count: usize) -> String {
    let noun = if count == 1 { "message" } else { "messages" };
    format!("{count} {noun} waiting for your input")
}

/// The same while the deliveries are parked: their program is gone, so `Deliver`
/// types them to whatever reads the terminal now.
pub fn parked_tooltip(count: usize) -> String {
    let (noun, pronoun) = if count == 1 {
        ("message", "it")
    } else {
        ("messages", "them")
    };
    format!("{count} {noun} held for a program that has ended; Deliver types {pronoun} here")
}

impl MainTerminalContainer {
    pub const DELIVER_LABEL: &str = "Deliver";

    /// The `Deliver` pill, left of the close button; `None` without held deliveries.
    pub fn deliver_button(&self) -> Option<PillButton> {
        self.held()
            .filter(|&n| n > 0 && self.header_action() == HeaderAction::Close)?;
        let close = self.close_button().rect;
        // The same size and variant as the dead header's `Reconnect` pill.
        let width = Self::RECONNECT_BUTTON_WIDTH_PX;
        Some(
            PillButton::new(
                Rect::new(close.x - Self::GAP_PX - width, close.y, width, close.height),
                Self::DELIVER_LABEL,
            )
            .with_variant(PillButtonVariant::Primary)
            .with_text_style(TextStyle::LabelMd),
        )
    }

    /// The hourglass, left of the pill.
    pub fn held_icon_rect(&self) -> Option<Rect> {
        let pill = self.deliver_button()?.rect;
        Some(Rect::new(
            pill.x - Self::GAP_PX - BADGE_SIZE_PX,
            pill.y + (pill.height - BADGE_SIZE_PX) / 2.0,
            BADGE_SIZE_PX,
            BADGE_SIZE_PX,
        ))
    }

    /// Draws the hourglass and the pill, if any.
    pub(crate) fn draw_held(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        if let (Some(icon), Some(button)) = (self.held_icon_rect(), self.deliver_button()) {
            draw_mark(canvas, fonts, icon, BadgeKind::MsgHeld, palette.terminal_fg);
            button.draw(canvas, fonts, palette);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_layout::FixedAdvance;
    use crate::ui_fonts::UiFonts;
    use crate::widgets::{MainTerminalContainerHit, PreviewsButton, StatusLabel, StatusTone};
    use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
    use std::rc::Rc;

    fn container(width: f32) -> MainTerminalContainer {
        MainTerminalContainer::new(Rect::new(0.0, 0.0, width, 500.0), "n".repeat(20))
            .with_status_label(Some(StatusLabel::plain(
                "x".repeat(200),
                StatusTone::Running,
            )))
    }

    fn held(width: f32) -> MainTerminalContainer {
        container(width).with_held(Some(1))
    }

    fn centre(r: Rect) -> (f32, f32) {
        (r.x + r.width / 2.0, r.y + r.height / 2.0)
    }

    fn inside(outer: Rect, r: Rect) -> bool {
        r.x >= outer.x
            && r.right() <= outer.right()
            && r.y >= outer.y
            && r.bottom() <= outer.bottom()
    }

    fn assert_untouched(value: Option<usize>) {
        let m = FixedAdvance::new(10.0);
        let base = container(600.0).with_previews_button(Some(PreviewsButton::Hide));
        let c = base.clone().with_held(value);
        assert!(c.deliver_button().is_none());
        assert!(c.held_icon_rect().is_none());
        assert_eq!(c.status_label_rect(&m), base.status_label_rect(&m));
        assert_eq!(c.name_pill_rect(&m), base.name_pill_rect(&m));
        assert_eq!(
            c.previews_button().map(|b| b.rect),
            base.previews_button().map(|b| b.rect)
        );
    }

    #[test]
    fn no_held_deliveries_leave_the_header_as_it_is() {
        assert_untouched(None);
    }

    #[test]
    fn some_zero_is_treated_as_none() {
        assert_untouched(Some(0));
    }

    #[test]
    fn the_deliver_pill_sits_left_of_the_close_button_and_the_icon_left_of_the_pill() {
        let c = held(900.0);
        assert_eq!(c.held(), Some(1));
        let close = c.close_button().rect;
        let pill = c.deliver_button().expect("pill").rect;
        let icon = c.held_icon_rect().expect("icon");
        assert_eq!(pill.right(), close.x - MainTerminalContainer::GAP_PX);
        assert_eq!(icon.right(), pill.x - MainTerminalContainer::GAP_PX);
        assert_eq!((pill.y, pill.height), (close.y, close.height));
        assert_eq!(pill.width, c.dead_reconnect_button().rect.width);
        assert!(inside(c.header_rect(), pill) && inside(c.header_rect(), icon));
    }

    #[test]
    fn the_status_label_stops_before_the_held_icon() {
        let m = FixedAdvance::new(10.0);
        let c = held(900.0);
        let icon = c.held_icon_rect().expect("icon");
        let label = c.status_label_rect(&m).expect("label");
        assert!(label.width > 0.0);
        assert!(label.right() <= icon.x - MainTerminalContainer::PAD_X + 0.01);
    }

    #[test]
    fn a_narrow_header_keeps_everything_apart_and_inside() {
        let m = FixedAdvance::new(10.0);
        let c = held(360.0).with_previews_button(Some(PreviewsButton::Hide));
        // Left to right.
        let rects = [
            c.name_pill_rect(&m),
            c.status_label_rect(&m).expect("label"),
            c.previews_button().expect("previews").rect,
            c.held_icon_rect().expect("icon"),
            c.deliver_button().expect("pill").rect,
            c.close_button().rect,
        ];
        for r in rects {
            assert!(inside(c.header_rect(), r), "{r:?}");
        }
        for pair in rects.windows(2) {
            assert!(pair[0].right() <= pair[1].x + 0.01, "{pair:?}");
        }
        let wide = held(900.0);
        assert_eq!(
            c.deliver_button().expect("pill").rect.width,
            wide.deliver_button().expect("pill").rect.width
        );
        assert_eq!(c.close_button().rect.width, wide.close_button().rect.width);
    }

    #[test]
    fn a_shrunk_label_and_a_short_name_stay_apart() {
        let m = FixedAdvance::new(10.0);
        let short = |width| {
            MainTerminalContainer::new(Rect::new(0.0, 0.0, width, 500.0), "sh")
                .with_status_label(Some(StatusLabel::plain(
                    "x".repeat(200),
                    StatusTone::Running,
                )))
                .with_held(Some(1))
        };
        let c = short(480.0);
        let label = c.status_label_rect(&m).expect("label");
        let wider = short(900.0).status_label_rect(&m).expect("label");
        assert!(label.width > 0.0 && label.width < wider.width, "{label:?}");
        assert!(c.name_pill_rect(&m).right() <= label.x + 0.01);
        assert!(label.right() <= c.held_icon_rect().expect("icon").x);
    }

    #[test]
    fn the_pill_looks_like_the_reconnect_pill() {
        let c = held(900.0);
        assert_eq!(
            c.deliver_button().expect("pill").variant,
            c.dead_reconnect_button().variant
        );
    }

    #[test]
    fn a_click_on_the_pill_hits_deliver() {
        let c = held(900.0);
        let pill = c.deliver_button().expect("pill").rect;
        let icon = c.held_icon_rect().expect("icon");
        assert_eq!(
            c.hit_test(centre(pill)),
            Some(MainTerminalContainerHit::Deliver)
        );
        assert_eq!(c.hit_test(centre(icon)), None);
        assert_eq!(
            c.hit_test(centre(c.close_button().rect)),
            Some(MainTerminalContainerHit::Close)
        );
    }

    #[test]
    fn held_is_ignored_for_reply_recover_and_none() {
        let m = FixedAdvance::new(10.0);
        for action in [
            HeaderAction::Reply,
            HeaderAction::Recover,
            HeaderAction::None,
        ] {
            let base = container(600.0).with_header_action(action);
            let c = base.clone().with_held(Some(2));
            assert!(c.deliver_button().is_none(), "{action:?}");
            assert!(c.held_icon_rect().is_none(), "{action:?}");
            assert_eq!(c.status_label_rect(&m), base.status_label_rect(&m));
        }
    }

    #[test]
    fn the_header_draws_the_hourglass_and_the_pill_without_a_count() {
        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let texts = |c: MainTerminalContainer| {
            let mut canvas = RecordingCanvas::new(1.0);
            c.draw_above_body(&mut canvas, &fonts, &Palette::cool_dark());
            canvas
                .cmds
                .into_iter()
                .filter_map(|cmd| match cmd {
                    DrawCmd::Text { text, .. } => Some(text),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let plain = MainTerminalContainer::new(Rect::new(0.0, 0.0, 900.0, 500.0), "bash");
        let without = texts(plain.clone());
        let with = texts(plain.with_held(Some(7)));
        let added: Vec<&String> = with.iter().filter(|t| !without.contains(t)).collect();
        assert_eq!(added, ["\u{ea5b}", MainTerminalContainer::DELIVER_LABEL]);
        assert_eq!(with.len(), without.len() + 2);
    }

    #[test]
    fn held_tooltip_counts() {
        assert_eq!(held_tooltip(1), "1 message waiting for your input");
        assert_eq!(held_tooltip(3), "3 messages waiting for your input");
    }

    #[test]
    fn parked_tooltip_counts() {
        assert_eq!(
            parked_tooltip(1),
            "1 message held for a program that has ended; Deliver types it here"
        );
        assert_eq!(
            parked_tooltip(3),
            "3 messages held for a program that has ended; Deliver types them here"
        );
    }
}
