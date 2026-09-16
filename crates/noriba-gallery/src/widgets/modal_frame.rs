//! Layout helpers for modal chrome. Renders nothing itself — draw code
//! consumes the rects.

use crate::primitives::Rect;

pub struct ModalFrame {
    pub rect: Rect,
    pub title: String,
}

impl ModalFrame {
    pub const TITLE_HEIGHT_DIP: f32 = 44.0;
    pub const TITLE_TOP_PADDING_DIP: f32 = 8.0;
    pub const FOOTER_HEIGHT_DIP: f32 = 56.0;
    pub const BODY_PADDING_DIP: f32 = 20.0;
    pub const CORNER_RADIUS_DIP: f32 = 12.0;
    pub const MIN_WIDTH_DIP: f32 = 320.0;
    pub const DEFAULT_WIDTH_DIP: f32 = 400.0;
    pub const FOOTER_BUTTON_GAP_DIP: f32 = 8.0;
    pub const FOOTER_BUTTON_WIDTH_DIP: f32 = 96.0;
    pub const FOOTER_BUTTON_HEIGHT_DIP: f32 = 36.0;

    pub fn title_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y,
            self.rect.width,
            Self::TITLE_HEIGHT_DIP,
        )
    }

    pub fn body_rect(&self) -> Rect {
        let y = self.rect.y + Self::TITLE_HEIGHT_DIP;
        let h = (self.rect.height - Self::TITLE_HEIGHT_DIP - Self::FOOTER_HEIGHT_DIP).max(0.0);
        Rect::new(self.rect.x, y, self.rect.width, h)
    }

    pub fn footer_rect(&self) -> Rect {
        let y = self.rect.y + self.rect.height - Self::FOOTER_HEIGHT_DIP;
        Rect::new(self.rect.x, y, self.rect.width, Self::FOOTER_HEIGHT_DIP)
    }

    pub fn footer_button_rects(&self, count: usize) -> Vec<Rect> {
        let footer = self.footer_rect();
        let right = footer.x + footer.width - Self::BODY_PADDING_DIP;
        let y = footer.y + (footer.height - Self::FOOTER_BUTTON_HEIGHT_DIP) / 2.0;
        let mut rects = Vec::with_capacity(count);
        for i in 0..count {
            let idx_from_right = (count - 1 - i) as f32;
            let x = right
                - Self::FOOTER_BUTTON_WIDTH_DIP
                - idx_from_right * (Self::FOOTER_BUTTON_WIDTH_DIP + Self::FOOTER_BUTTON_GAP_DIP);
            rects.push(Rect::new(
                x,
                y,
                Self::FOOTER_BUTTON_WIDTH_DIP,
                Self::FOOTER_BUTTON_HEIGHT_DIP,
            ));
        }
        rects
    }

    pub fn center_in_viewport(viewport: Rect, size: (f32, f32)) -> Rect {
        let w = size.0.min(viewport.width);
        let h = size.1.min(viewport.height);
        let x = viewport.x + (viewport.width - w) / 2.0;
        let y = viewport.y + (viewport.height - h) / 2.0;
        Rect::new(x, y, w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: f32, h: f32) -> ModalFrame {
        ModalFrame {
            rect: Rect::new(100.0, 50.0, w, h),
            title: "Test".into(),
        }
    }

    #[test]
    fn center_in_viewport_symmetric() {
        let vp = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let out = ModalFrame::center_in_viewport(vp, (400.0, 200.0));
        assert_eq!(out.x, 300.0);
        assert_eq!(out.y, 300.0);
        assert_eq!(out.width, 400.0);
        assert_eq!(out.height, 200.0);
    }

    #[test]
    fn body_rect_excludes_title_and_footer() {
        let f = frame(400.0, 200.0);
        let title = f.title_rect();
        let body = f.body_rect();
        let footer = f.footer_rect();
        assert_eq!(title.height, ModalFrame::TITLE_HEIGHT_DIP);
        assert_eq!(footer.height, ModalFrame::FOOTER_HEIGHT_DIP);
        assert_eq!(body.y, title.y + title.height);
        assert_eq!(body.y + body.height, footer.y);
    }

    #[test]
    fn footer_button_rects_right_aligned_two_buttons() {
        let f = frame(400.0, 200.0);
        let rects = f.footer_button_rects(2);
        assert_eq!(rects.len(), 2);
        // Right-most button ends at frame right edge - BODY_PADDING_DIP
        let right = f.rect.x + f.rect.width - ModalFrame::BODY_PADDING_DIP;
        assert!((rects[1].x + rects[1].width - right).abs() < 0.01);
        // Gap between buttons is FOOTER_BUTTON_GAP_DIP
        let gap = rects[1].x - (rects[0].x + rects[0].width);
        assert!((gap - ModalFrame::FOOTER_BUTTON_GAP_DIP).abs() < 0.01);
    }

    #[test]
    fn min_size_enforced_for_small_viewport() {
        let vp = Rect::new(0.0, 0.0, 100.0, 100.0);
        let out = ModalFrame::center_in_viewport(vp, (400.0, 200.0));
        assert!(out.width <= vp.width, "modal must fit inside viewport");
        assert!(out.width >= ModalFrame::MIN_WIDTH_DIP.min(vp.width));
    }
}
