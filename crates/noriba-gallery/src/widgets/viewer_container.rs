//! The file viewer card (v0.5.0, spec §4.2). Same dark card language as
//! `MainTerminalContainer`; the body is left empty because the platform
//! WebView covers it. Header layout "B": left = file name pill and the
//! `Preview | Raw` segments; right = `✨ Updated`, `📋 Quote | Plain`, ✕.

use crate::primitives::{
    ElevationShadow, IconName, InteractionState, Rect, RoundedRect, StrokeSpec, Text,
};
use crate::text_layout::TextMeasure;
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::{
    BrowserHeader, IconButton, IconButtonSize, IconButtonVariant, PaneFace, draw_pane_switch,
};
use noriba_render::Canvas;

struct Plan {
    pill: Rect,
    mode: [Rect; 2],
    copy: [Rect; 2],
    page: Rect,
    pane: Option<[Rect; 2]>,
}

#[derive(Debug, Clone)]
pub struct ViewerContainer {
    pub rect: Rect,
    pub file_name: String,
    /// `true` when the Raw segment is selected.
    pub mode_raw: bool,
    /// `true` when the Plain copy format is selected.
    pub copy_plain: bool,
    /// Opacity of the `✨ Updated` flash; `0.0` hides it.
    pub updated_alpha: f32,
    /// Centred in the body (load failures, WebView unavailable).
    pub status_text: Option<String>,
    pub close_state: InteractionState,
    /// v0.5.8: a PDF card swaps `Preview | Raw` for the page indicator.
    pub is_pdf: bool,
    /// `(current page, page count)` of the PDF, once known.
    pub pdf_page: Option<(u32, u32)>,
    /// v0.5.13: a code card swaps `Preview | Raw` for its language name.
    pub language: Option<String>,
    /// #169: the `[file | web]` switch, set only when the terminal also
    /// has a web pane; the value is the face in front (always `File` here).
    pub pane_switch: Option<PaneFace>,
}

impl ViewerContainer {
    pub const HEADER_HEIGHT_PX: f32 = 44.0;
    pub const BODY_PADDING_PX: f32 = 10.0;
    /// The radius of the body's two bottom corners (inside the card's own).
    pub const BODY_RADIUS_PX: f32 = 8.0;
    pub const PAD_X: f32 = 16.0;
    pub const RADIUS: Radius = Radius::Default;
    pub const NAME_STYLE: TextStyle = TextStyle::LabelMd;
    pub const SEGMENT_STYLE: TextStyle = TextStyle::LabelSm;
    pub const NAME_PILL_HEIGHT_PX: f32 = 26.0;
    pub const NAME_PILL_PAD_X: f32 = 12.0;
    pub const SEGMENT_HEIGHT_PX: f32 = 26.0;
    pub const SEGMENT_PAD_X: f32 = 10.0;
    pub const GAP_PX: f32 = 8.0;
    /// Narrower than this the file pill is dropped instead of drawn.
    pub const NAME_PILL_MIN_PX: f32 = 48.0;
    pub const MODE_LABELS: [&'static str; 2] = ["Preview", "Raw"];
    pub const COPY_LABELS: [&'static str; 2] = ["\u{1F4CB} Quote", "Plain"];
    pub const UPDATED_LABEL: &'static str = "\u{2728} Updated";
    /// The outlined chip around the `✨ Updated` text.
    pub const UPDATED_CHIP_PAD_X: f32 = 8.0;
    pub const UPDATED_CHIP_PAD_Y: f32 = 4.0;

    pub fn new(rect: Rect, file_name: impl Into<String>) -> Self {
        Self {
            rect,
            file_name: file_name.into(),
            mode_raw: false,
            copy_plain: false,
            updated_alpha: 0.0,
            status_text: None,
            close_state: InteractionState::Idle,
            is_pdf: false,
            pdf_page: None,
            language: None,
            pane_switch: None,
        }
    }

    pub fn with_pdf(mut self, is_pdf: bool, page: Option<(u32, u32)>) -> Self {
        self.is_pdf = is_pdf;
        self.pdf_page = page;
        self
    }

    pub fn with_language(mut self, language: Option<String>) -> Self {
        self.language = language;
        self
    }

    pub fn with_pane_switch(mut self, face: Option<PaneFace>) -> Self {
        self.pane_switch = face;
        self
    }

    /// The `[file | web]` switch just left of the close button; `None`
    /// without a web pane, zero-width rects when the card is too narrow.
    pub fn pane_segments(&self, m: &dyn TextMeasure) -> Option<[Rect; 2]> {
        self.plan(m).pane
    }

    /// Whether the card shows an indicator instead of `Preview | Raw`.
    fn has_indicator(&self) -> bool {
        self.is_pdf || self.language.is_some()
    }

    /// The header indicator: the PDF page (`p.3 / 12`), else the language
    /// name of a code card, else empty.
    pub fn indicator_text(&self) -> String {
        if self.is_pdf {
            return match self.pdf_page {
                // A restored view knows its page before the page count arrives.
                Some((p, 0)) => format!("p.{p}"),
                Some((p, n)) => format!("p.{p} / {n}"),
                None => String::new(),
            };
        }
        self.language.clone().unwrap_or_default()
    }

    /// The indicator's text rect (`None` for Markdown or when hidden).
    pub fn indicator_rect(&self, m: &dyn TextMeasure) -> Option<Rect> {
        let r = self.plan(m).page;
        (r.width > 0.0).then_some(r)
    }

    pub fn with_mode_raw(mut self, raw: bool) -> Self {
        self.mode_raw = raw;
        self
    }

    pub fn with_copy_plain(mut self, plain: bool) -> Self {
        self.copy_plain = plain;
        self
    }

    pub fn with_updated_alpha(mut self, alpha: f32) -> Self {
        self.updated_alpha = alpha;
        self
    }

    pub fn with_status_text(mut self, text: Option<String>) -> Self {
        self.status_text = text;
        self
    }

    pub fn header_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y,
            self.rect.width,
            Self::HEADER_HEIGHT_PX,
        )
    }

    /// Where the page goes: below the header, inset by `BODY_PADDING_PX`
    /// on the sides and bottom so it clears the card's rounded corners.
    pub fn body_rect(&self) -> Rect {
        let pad = Self::BODY_PADDING_PX;
        Rect::new(
            self.rect.x + pad,
            self.rect.y + Self::HEADER_HEIGHT_PX,
            (self.rect.width - pad * 2.0).max(0.0),
            (self.rect.height - Self::HEADER_HEIGHT_PX - pad).max(0.0),
        )
    }

    pub fn close_button(&self) -> IconButton {
        let header = self.header_rect();
        let dim = IconButtonSize::Sm.dim_px();
        IconButton::new(
            Rect::new(
                header.right() - Self::PAD_X - dim,
                header.y + (header.height - dim) / 2.0,
                dim,
                dim,
            ),
            IconName::Close,
        )
        .with_size(IconButtonSize::Sm)
        .with_variant(IconButtonVariant::Ghost)
        .with_state(self.close_state)
    }

    fn segment_widths(m: &dyn TextMeasure, labels: [&str; 2]) -> [f32; 2] {
        labels.map(|l| m.measure(Self::SEGMENT_STYLE, l) + Self::SEGMENT_PAD_X * 2.0)
    }

    fn segments_at(&self, x: f32, widths: [f32; 2]) -> [Rect; 2] {
        let header = self.header_rect();
        let y = header.y + (header.height - Self::SEGMENT_HEIGHT_PX) / 2.0;
        [
            Rect::new(x, y, widths[0], Self::SEGMENT_HEIGHT_PX),
            Rect::new(x + widths[0], y, widths[1], Self::SEGMENT_HEIGHT_PX),
        ]
    }

    /// `📋 Quote | Plain`, right-aligned just left of the close button.
    /// Zero-width (see `plan`) when the card is too narrow to show it.
    pub fn copy_segments(&self, m: &dyn TextMeasure) -> [Rect; 2] {
        self.plan(m).copy
    }

    /// `Preview | Raw`, right of the name pill. Zero-width when hidden.
    pub fn mode_segments(&self, m: &dyn TextMeasure) -> [Rect; 2] {
        self.plan(m).mode
    }

    /// The file-name pill; zero-width when hidden.
    pub fn name_pill_rect(&self, m: &dyn TextMeasure) -> Rect {
        self.plan(m).pill
    }

    /// Header layout that never overlaps at any width. Controls drop in
    /// this order as the card narrows: the file pill, then `✨ Updated`
    /// (handled by `updated_rect`), then the mode segments, then the copy
    /// segments; the close button always stays. A dropped control keeps a
    /// zero-width rect so callers need no special case.
    fn plan(&self, m: &dyn TextMeasure) -> Plan {
        let header = self.header_rect();
        let x0 = header.x + Self::PAD_X;
        let close_x = self.close_button().rect.x;
        let cw = Self::segment_widths(m, Self::COPY_LABELS);
        // The pane switch outranks every other control but the close button.
        let pane_w = BrowserHeader::SEGMENT_WIDTH_PX;
        let pane_left = close_x - Self::GAP_PX - pane_w * 2.0;
        let pane_visible = self.pane_switch.is_some() && pane_left >= x0;
        let pane = self.pane_switch.map(|_| {
            if pane_visible {
                self.segments_at(pane_left, [pane_w, pane_w])
            } else {
                let y = header.y + (header.height - Self::SEGMENT_HEIGHT_PX) / 2.0;
                [Rect::new(close_x, y, 0.0, Self::SEGMENT_HEIGHT_PX); 2]
            }
        });
        let edge = if pane_visible { pane_left } else { close_x };
        let mw = if self.has_indicator() {
            [0.0, 0.0]
        } else {
            Self::segment_widths(m, Self::MODE_LABELS)
        };
        let none_at = |x: f32| {
            let y = header.y + (header.height - Self::SEGMENT_HEIGHT_PX) / 2.0;
            [Rect::new(x, y, 0.0, Self::SEGMENT_HEIGHT_PX); 2]
        };

        let copy_left = edge - Self::GAP_PX - cw[0] - cw[1];
        let copy_visible = copy_left >= x0;
        let copy = if copy_visible {
            self.segments_at(copy_left, cw)
        } else {
            none_at(edge)
        };
        let copy_edge = if copy_visible { copy_left } else { edge };
        let seg_y = header.y + (header.height - Self::SEGMENT_HEIGHT_PX) / 2.0;
        let right_limit = copy_edge;
        // A PDF or code card reserves room for the indicator right of the pill.
        let pw = if self.has_indicator() {
            m.measure(Self::SEGMENT_STYLE, &self.indicator_text())
        } else {
            0.0
        };
        let reserve = if pw > 0.0 { pw + Self::GAP_PX } else { 0.0 };

        let mode_visible = x0 + mw[0] + mw[1] + Self::GAP_PX <= right_limit;
        let pill_y = header.y + (header.height - Self::NAME_PILL_HEIGHT_PX) / 2.0;
        let hidden_pill = Rect::new(x0, pill_y, 0.0, Self::NAME_PILL_HEIGHT_PX);
        let (pill, mode) = if mode_visible {
            let avail = right_limit - Self::GAP_PX - (mw[0] + mw[1]) - Self::GAP_PX - x0 - reserve;
            let natural =
                m.measure(Self::NAME_STYLE, &self.pill_label()) + Self::NAME_PILL_PAD_X * 2.0;
            let width = natural.min(avail);
            if width >= Self::NAME_PILL_MIN_PX {
                let pill = Rect::new(x0, pill_y, width, Self::NAME_PILL_HEIGHT_PX);
                (pill, self.segments_at(pill.right() + Self::GAP_PX, mw))
            } else {
                (hidden_pill, self.segments_at(x0, mw))
            }
        } else {
            (hidden_pill, none_at(x0))
        };
        let (mode, page) = if self.has_indicator() {
            let px = if pill.width > 0.0 {
                pill.right() + Self::GAP_PX
            } else {
                x0
            };
            let page = if pw > 0.0 && mode_visible && px + pw + Self::GAP_PX <= right_limit {
                Rect::new(px, seg_y, pw, Self::SEGMENT_HEIGHT_PX)
            } else {
                Rect::new(px, seg_y, 0.0, Self::SEGMENT_HEIGHT_PX)
            };
            (none_at(x0), page)
        } else {
            (mode, Rect::new(x0, seg_y, 0.0, Self::SEGMENT_HEIGHT_PX))
        };
        Plan {
            pill,
            mode,
            copy,
            page,
            pane,
        }
    }

    /// The pill's text: `📄 ` plus the file name, middle-elided so the
    /// whole label fits the pill's inner width (spec §4.2).
    pub fn pill_text(&self, m: &dyn TextMeasure) -> String {
        const PREFIX: &str = "\u{1F4C4} ";
        let inner = (self.name_pill_rect(m).width - Self::NAME_PILL_PAD_X * 2.0).max(0.0);
        let room = inner - m.measure(Self::NAME_STYLE, PREFIX);
        let name = crate::text_layout::middle_truncate(&self.file_name, room.max(0.0), |t| {
            m.measure(Self::NAME_STYLE, t)
        });
        format!("{PREFIX}{name}")
    }

    /// The outlined chip drawn around `updated_rect`'s text.
    pub fn updated_chip_rect(&self, m: &dyn TextMeasure) -> Option<Rect> {
        self.updated_rect(m).map(|r| {
            Rect::new(
                r.x - Self::UPDATED_CHIP_PAD_X,
                r.y - Self::UPDATED_CHIP_PAD_Y,
                r.width + 2.0 * Self::UPDATED_CHIP_PAD_X,
                r.height + 2.0 * Self::UPDATED_CHIP_PAD_Y,
            )
        })
    }

    /// `✨ Updated`'s text, left of the copy segments; `None` while hidden
    /// or when its chip would not fit between the two segment groups.
    pub fn updated_rect(&self, m: &dyn TextMeasure) -> Option<Rect> {
        if self.updated_alpha <= 0.0 {
            return None;
        }
        let copy = self.copy_segments(m);
        let width = m.measure(Self::SEGMENT_STYLE, Self::UPDATED_LABEL);
        // The gap is kept to the chip drawn around the text, not the text.
        let x = copy[0].x - Self::GAP_PX - Self::UPDATED_CHIP_PAD_X - width;
        let mode = self.mode_segments(m);
        let left = if let Some(p) = self.indicator_rect(m) {
            p.right()
        } else if self.has_indicator() && self.name_pill_rect(m).width > 0.0 {
            self.name_pill_rect(m).right()
        } else if mode[1].width > 0.0 {
            mode[1].right()
        } else {
            self.header_rect().x + Self::PAD_X
        };
        if copy[0].width <= 0.0 || x - Self::UPDATED_CHIP_PAD_X < left + Self::GAP_PX {
            return None;
        }
        let lh = Self::SEGMENT_STYLE.line_height_px();
        Some(Rect::new(
            x,
            copy[0].y + (copy[0].height - lh) / 2.0,
            width,
            lh,
        ))
    }

    fn pill_label(&self) -> String {
        format!("\u{1F4C4} {}", self.file_name)
    }

    fn draw_segments(
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        rects: [Rect; 2],
        labels: [&str; 2],
        selected: usize,
    ) {
        if rects[0].width <= 0.0 {
            return;
        }
        let outer = Rect::new(
            rects[0].x,
            rects[0].y,
            rects[1].right() - rects[0].x,
            rects[0].height,
        );
        RoundedRect {
            rect: outer,
            radius: Radius::Full,
            fill: None,
            stroke: Some(StrokeSpec {
                color: palette.terminal_border,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);
        let lh = Self::SEGMENT_STYLE.line_height_px();
        for (i, (r, label)) in rects.iter().zip(labels).enumerate() {
            let on = i == selected;
            if on {
                RoundedRect {
                    rect: *r,
                    radius: Radius::Full,
                    fill: Some((palette.primary, 0.9)),
                    stroke: None,
                }
                .draw(canvas);
            }
            Text::new(
                Rect::new(
                    r.x + Self::SEGMENT_PAD_X,
                    r.y + (r.height - lh) / 2.0,
                    (r.width - Self::SEGMENT_PAD_X * 2.0).max(0.0),
                    lh,
                ),
                label,
                Self::SEGMENT_STYLE,
                if on {
                    palette.terminal_bg
                } else {
                    palette.terminal_fg
                },
            )
            .draw(canvas, fonts);
        }
    }

    /// `glow` must be an `Elevation::TerminalGlow` shadow baked at
    /// `Radius::Default`.
    pub fn draw(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        glow: &ElevationShadow,
    ) {
        glow.draw(canvas, self.rect);
        RoundedRect {
            rect: self.rect,
            radius: Self::RADIUS,
            fill: Some((palette.terminal_bg, 1.0)),
            stroke: None,
        }
        .draw(canvas);
        crate::widgets::draw_clipped_header_band(
            canvas,
            self.rect,
            self.header_rect(),
            Self::RADIUS,
            palette.terminal_header,
        );

        let pill = self.name_pill_rect(fonts);
        if pill.width > 0.0 {
            RoundedRect {
                rect: pill,
                radius: Radius::Full,
                fill: Some((palette.on_primary_soft, 0.8)),
                stroke: Some(StrokeSpec {
                    color: palette.primary,
                    alpha: 0.4,
                    width_px: 1.0,
                }),
            }
            .draw(canvas);
            let lh = Self::NAME_STYLE.line_height_px();
            Text::new(
                Rect::new(
                    pill.x + Self::NAME_PILL_PAD_X,
                    pill.y + (pill.height - lh) / 2.0,
                    (pill.width - Self::NAME_PILL_PAD_X * 2.0).max(0.0),
                    lh,
                ),
                self.pill_text(fonts),
                Self::NAME_STYLE,
                palette.primary_soft,
            )
            .draw(canvas, fonts);
        }

        Self::draw_segments(
            canvas,
            fonts,
            palette,
            self.mode_segments(fonts),
            Self::MODE_LABELS,
            usize::from(self.mode_raw),
        );
        Self::draw_segments(
            canvas,
            fonts,
            palette,
            self.copy_segments(fonts),
            Self::COPY_LABELS,
            usize::from(self.copy_plain),
        );

        if let Some(r) = self.indicator_rect(fonts) {
            let lh = Self::SEGMENT_STYLE.line_height_px();
            Text::new(
                Rect::new(r.x, r.y + (r.height - lh) / 2.0, r.width, lh),
                self.indicator_text(),
                Self::SEGMENT_STYLE,
                palette.outline,
            )
            .draw(canvas, fonts);
        }
        if let (Some(r), Some(chip)) = (self.updated_rect(fonts), self.updated_chip_rect(fonts)) {
            let a = self.updated_alpha.clamp(0.0, 1.0);
            RoundedRect {
                rect: chip,
                radius: Radius::Full,
                fill: None,
                stroke: Some(StrokeSpec {
                    color: palette.attention,
                    alpha: a,
                    width_px: 1.0,
                }),
            }
            .draw(canvas);
            Text::new(
                r,
                Self::UPDATED_LABEL,
                Self::SEGMENT_STYLE,
                palette.attention,
            )
            .with_alpha(a)
            .draw(canvas, fonts);
        }

        if let (Some(face), Some(rects)) = (self.pane_switch, self.pane_segments(fonts)) {
            draw_pane_switch(canvas, fonts, palette, rects, face);
        }
        self.close_button()
            .with_tint(palette.terminal_fg)
            .draw(canvas, fonts, palette);

        if let Some(text) = &self.status_text {
            let body = self.body_rect();
            let lh = TextStyle::LabelMd.line_height_px();
            Text::new(
                Rect::new(body.x, body.y + (body.height - lh) / 2.0, body.width, lh),
                text.clone(),
                TextStyle::LabelMd,
                palette.outline,
            )
            .centered()
            .draw(canvas, fonts);
        }

        RoundedRect {
            rect: self.rect,
            radius: Self::RADIUS,
            fill: None,
            stroke: Some(StrokeSpec {
                color: palette.terminal_border,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_layout::FixedAdvance;
    use crate::widgets::PaneFace;

    fn card() -> ViewerContainer {
        ViewerContainer::new(Rect::new(0.0, 0.0, 600.0, 400.0), "README.md")
    }

    #[test]
    fn body_is_below_the_header_inside_the_padding() {
        let c = card();
        assert_eq!(c.header_rect().height, ViewerContainer::HEADER_HEIGHT_PX);
        let b = c.body_rect();
        assert_eq!(b.y, ViewerContainer::HEADER_HEIGHT_PX);
        assert_eq!(b.x, ViewerContainer::BODY_PADDING_PX);
        assert_eq!(b.width, 600.0 - 2.0 * ViewerContainer::BODY_PADDING_PX);
    }

    #[test]
    fn the_pane_switch_sits_left_of_close_and_pushes_the_copy_segments_left() {
        let m = FixedAdvance::new(7.0);
        assert!(card().pane_segments(&m).is_none());
        let plain_copy = card().copy_segments(&m);
        let c = card().with_pane_switch(Some(PaneFace::File));
        let seg = c.pane_segments(&m).expect("a web pane exists");
        assert!(seg[0].width > 0.0 && seg[1].right() <= c.close_button().rect.x);
        let copy = c.copy_segments(&m);
        assert!(copy[1].right() <= seg[0].x, "{copy:?} {seg:?}");
        assert!(copy[0].x < plain_copy[0].x);
    }

    #[test]
    fn a_narrow_card_keeps_the_pane_switch_and_drops_the_copy_segments_first() {
        let m = FixedAdvance::new(7.0);
        let c = ViewerContainer::new(Rect::new(0.0, 0.0, 200.0, 300.0), "README.md")
            .with_pane_switch(Some(PaneFace::File));
        let seg = c.pane_segments(&m).expect("a web pane exists");
        assert!(seg[0].width > 0.0, "{seg:?}");
        assert_eq!(c.copy_segments(&m)[0].width, 0.0);
        assert!(seg[1].right() <= c.close_button().rect.x);
    }

    #[test]
    fn mode_segments_are_left_and_copy_segments_are_right_of_centre() {
        let c = card();
        let m = FixedAdvance::new(7.0);
        let mode = c.mode_segments(&m);
        let copy = c.copy_segments(&m);
        assert!(mode[1].right() < 300.0, "{mode:?}");
        assert!(copy[0].x > 300.0, "{copy:?}");
        assert!(copy[1].right() < c.close_button().rect.x, "{copy:?}");
    }

    #[test]
    fn long_file_names_never_overlap_the_mode_segments() {
        let c = ViewerContainer::new(
            Rect::new(0.0, 0.0, 420.0, 400.0),
            "a-very-long-file-name-that-does-not-fit-anywhere.md",
        );
        let m = FixedAdvance::new(7.0);
        let pill = c.name_pill_rect(&m);
        assert!(pill.right() <= c.mode_segments(&m)[0].x, "{pill:?}");
        assert!(c.mode_segments(&m)[1].right() <= c.copy_segments(&m)[0].x);
    }

    #[test]
    fn updated_is_hidden_at_zero_alpha_and_sits_between_the_groups() {
        let m = FixedAdvance::new(7.0);
        assert!(card().updated_rect(&m).is_none());
        let c = card().with_updated_alpha(1.0);
        let u = c.updated_rect(&m).expect("fits at 600 wide");
        assert!(u.x > c.mode_segments(&m)[1].right());
        assert!(u.right() < c.copy_segments(&m)[0].x);
    }

    /// The drawn chip (not just its text) keeps the header gap to the copy
    /// segments on its right and to the mode segments on its left; the text
    /// used to sit `GAP_PX` from the segments while the chip drawn around
    /// it reached them with no margin at all.
    #[test]
    fn the_updated_chip_keeps_the_header_gap_to_both_segment_groups() {
        let m = FixedAdvance::new(7.0);
        let c = card().with_updated_alpha(1.0);
        let chip = c.updated_chip_rect(&m).expect("fits at 600 wide");
        let text = c.updated_rect(&m).unwrap();
        assert!(
            chip.x < text.x && text.right() < chip.right(),
            "{chip:?} {text:?}"
        );
        let copy = c.copy_segments(&m)[0];
        let mode = c.mode_segments(&m)[1];
        assert!(
            copy.x - chip.right() >= ViewerContainer::GAP_PX - 0.01,
            "chip {chip:?} copy {copy:?}"
        );
        assert!(chip.x - mode.right() >= ViewerContainer::GAP_PX - 0.01);
    }

    fn pdf_card(w: f32) -> ViewerContainer {
        ViewerContainer::new(Rect::new(0.0, 0.0, w, 400.0), "report.pdf")
            .with_pdf(true, Some((3, 12)))
    }

    #[test]
    fn a_pdf_card_hides_the_mode_segments_and_shows_the_page_indicator() {
        let c = pdf_card(600.0);
        let m = FixedAdvance::new(7.0);
        assert!(
            c.mode_segments(&m).iter().all(|r| r.width == 0.0),
            "{:?}",
            c.mode_segments(&m)
        );
        let page = c.indicator_rect(&m).expect("indicator");
        assert!(page.x > c.name_pill_rect(&m).right(), "right of the pill");
        assert_eq!(c.indicator_text(), "p.3 / 12");
        assert!(card().indicator_rect(&m).is_none(), "Markdown has none");
    }

    /// M2 (final review): a restored view has `pages: 0` until the page
    /// reports the count; the indicator never shows `/ 0`.
    #[test]
    fn the_page_indicator_omits_an_unknown_page_count() {
        let m = FixedAdvance::new(7.0);
        let c = pdf_card(600.0).with_pdf(true, Some((4, 0)));
        assert_eq!(c.indicator_text(), "p.4");
        let full = pdf_card(600.0).indicator_rect(&m).expect("indicator");
        let short = c.indicator_rect(&m).expect("indicator");
        assert!(short.width < full.width, "{short:?} {full:?}");
    }

    #[test]
    fn a_pdf_cards_updated_chip_sits_between_the_page_indicator_and_the_copy_segments() {
        let m = FixedAdvance::new(7.0);
        let c = pdf_card(600.0).with_updated_alpha(1.0);
        let u = c.updated_chip_rect(&m).expect("updated fits at 600");
        let copy = c.copy_segments(&m);
        let page = c.indicator_rect(&m).expect("indicator");
        assert!(
            u.right() + ViewerContainer::GAP_PX <= copy[0].x + 0.01,
            "{u:?} {copy:?}"
        );
        assert!(
            page.right() + ViewerContainer::GAP_PX <= u.x + 0.01,
            "{page:?} {u:?}"
        );
    }

    #[test]
    fn pdf_controls_never_overlap_at_any_width() {
        let m = FixedAdvance::new(7.0);
        for w in (120..900).step_by(7) {
            let c = pdf_card(w as f32).with_updated_alpha(1.0);
            let mut rects = vec![c.name_pill_rect(&m), c.close_button().rect];
            rects.extend(c.copy_segments(&m));
            rects.extend(c.indicator_rect(&m));
            rects.extend(c.updated_chip_rect(&m));
            let rects: Vec<Rect> = rects.into_iter().filter(|r| r.width > 0.0).collect();
            for (i, a) in rects.iter().enumerate() {
                for b in &rects[i + 1..] {
                    assert!(
                        a.right() <= b.x + 0.01 || b.right() <= a.x + 0.01,
                        "overlap at {w}: {a:?} {b:?}"
                    );
                }
            }
        }
    }

    fn code_card(w: f32) -> ViewerContainer {
        ViewerContainer::new(Rect::new(0.0, 0.0, w, 400.0), "main.rs")
            .with_language(Some("Rust".into()))
    }

    #[test]
    fn a_code_card_hides_the_mode_segments_and_shows_the_language() {
        let m = FixedAdvance::new(7.0);
        let c = code_card(600.0);
        assert!(c.mode_segments(&m).iter().all(|r| r.width == 0.0));
        assert_eq!(c.indicator_text(), "Rust");
        let r = c.indicator_rect(&m).expect("language label");
        assert!(r.x > c.name_pill_rect(&m).right());
        assert!(card().indicator_rect(&m).is_none());
    }

    #[test]
    fn a_code_cards_updated_chip_sits_right_of_the_language() {
        let m = FixedAdvance::new(7.0);
        let c = code_card(600.0).with_updated_alpha(1.0);
        let u = c.updated_chip_rect(&m).expect("updated fits at 600");
        let copy = c.copy_segments(&m);
        let lang = c.indicator_rect(&m).expect("language label");
        assert!(u.right() + ViewerContainer::GAP_PX <= copy[0].x + 0.01);
        assert!(lang.right() + ViewerContainer::GAP_PX <= u.x + 0.01);
    }

    #[test]
    fn code_controls_never_overlap_at_any_width() {
        let m = FixedAdvance::new(7.0);
        for w in (120..900).step_by(7) {
            let c = code_card(w as f32).with_updated_alpha(1.0);
            let mut rects = vec![c.name_pill_rect(&m), c.close_button().rect];
            rects.extend(c.copy_segments(&m));
            rects.extend(c.indicator_rect(&m));
            rects.extend(c.updated_chip_rect(&m));
            let rects: Vec<Rect> = rects.into_iter().filter(|r| r.width > 0.0).collect();
            for (i, a) in rects.iter().enumerate() {
                for b in &rects[i + 1..] {
                    assert!(
                        a.right() <= b.x + 0.01 || b.right() <= a.x + 0.01,
                        "overlap at {w}: {a:?} {b:?}"
                    );
                }
            }
        }
    }

    fn overlaps(a: &Rect, b: &Rect) -> bool {
        a.width > 0.0
            && b.width > 0.0
            && a.x < b.right()
            && b.x < a.right()
            && a.y < b.bottom()
            && b.y < a.bottom()
    }

    fn assert_no_overlap(width: f32) {
        let m = FixedAdvance::new(7.0);
        let c = ViewerContainer::new(Rect::new(0.0, 0.0, width, 300.0), "README.md")
            .with_updated_alpha(1.0);
        let mode = c.mode_segments(&m);
        let copy = c.copy_segments(&m);
        let mut items = vec![
            ("pill", c.name_pill_rect(&m)),
            ("mode0", mode[0]),
            ("mode1", mode[1]),
            ("copy0", copy[0]),
            ("copy1", copy[1]),
            ("close", c.close_button().rect),
        ];
        if let Some(u) = c.updated_chip_rect(&m) {
            items.push(("updated", u));
        }
        let header = c.header_rect();
        for (n, r) in &items {
            if r.width > 0.0 {
                assert!(
                    r.x >= header.x && r.right() <= header.right(),
                    "{n} outside at {width}: {r:?}"
                );
            }
        }
        for (i, (na, a)) in items.iter().enumerate() {
            for (nb, b) in &items[i + 1..] {
                assert!(
                    !overlaps(a, b),
                    "{na} overlaps {nb} at {width}: {a:?} {b:?}"
                );
            }
        }
    }

    #[test]
    fn controls_never_overlap_at_any_width() {
        for w in [120.0, 200.0, 300.0, 420.0, 600.0, 900.0] {
            assert_no_overlap(w);
        }
        let mut w = 100.0;
        while w < 700.0 {
            assert_no_overlap(w);
            w += 7.0;
        }
    }

    #[test]
    fn narrow_cards_drop_the_pill_first_then_the_mode_segments() {
        let m = FixedAdvance::new(7.0);
        let at = |w: f32| ViewerContainer::new(Rect::new(0.0, 0.0, w, 300.0), "README.md");
        let c = at(340.0);
        assert_eq!(c.name_pill_rect(&m).width, 0.0);
        assert!(c.mode_segments(&m)[0].width > 0.0);
        assert!(c.copy_segments(&m)[0].width > 0.0);
        let c = at(300.0);
        assert_eq!(c.mode_segments(&m)[0].width, 0.0);
        assert!(c.copy_segments(&m)[0].width > 0.0);
        let c = at(120.0);
        assert_eq!(c.mode_segments(&m)[0].width, 0.0);
        assert_eq!(c.copy_segments(&m)[0].width, 0.0);
    }

    #[test]
    fn long_names_are_middle_elided_to_fit_the_pill() {
        let m = FixedAdvance::new(7.0);
        let c = ViewerContainer::new(
            Rect::new(0.0, 0.0, 520.0, 300.0),
            "a-very-long-file-name-that-does-not-fit-anywhere.md",
        );
        let pill = c.name_pill_rect(&m);
        assert!(pill.width > 0.0);
        let text = c.pill_text(&m);
        assert!(text.contains('\u{2026}'), "{text}");
        assert!(text.ends_with(".md"), "{text}");
        assert!(text.starts_with("\u{1F4C4} a-"), "{text}");
        let w = m.measure(ViewerContainer::NAME_STYLE, &text);
        assert!(
            w <= pill.width - ViewerContainer::NAME_PILL_PAD_X * 2.0 + 0.01,
            "{w}"
        );
    }
}
