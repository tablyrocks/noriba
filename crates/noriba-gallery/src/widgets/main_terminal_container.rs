//! The focused terminal window (spec §3.2 #12). Same dark card language
//! as PreviewCard but at full resolution, with a taller header carrying
//! the session name as a teal pill.

use crate::primitives::{
    ElevationShadow, IconName, InteractionState, Rect, RoundedRect, StrokeSpec, Text,
    hit_test_rounded_rect,
};
use crate::text_layout::TextMeasure;
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::status_motion::MotionPhase;
use crate::widgets::{
    DotSurface, IconButton, IconButtonSize, IconButtonVariant, PillButton, PillButtonVariant,
    StatusLabel, TerminalBackdrop, draw_status_label,
};
use noriba_render::Canvas;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainTerminalContainerHit {
    Close,
    /// #438: the `Deliver` pill of a header with held deliveries.
    Deliver,
    /// v0.5.17: the `⌨ Type` button of a remote terminal that takes replies.
    Reply,
    /// #213: the `Reconnect` pill of a dead terminal's header.
    Reconnect,
    /// #213: the `Close` pill of a dead terminal's header.
    CloseTerminal,
    /// #139: the double-arrow button that hides / shows the preview carousel.
    Previews,
    /// The terminal viewport — P3 routes clicks here into selection /
    /// mouse-reporting.
    Body,
}

/// v0.5.17: what sits at the right end of the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderAction {
    /// Nothing (a remote terminal that cannot take replies). The header
    /// geometry is unchanged so the pill and label stay put.
    None,
    /// The close button (a local terminal).
    Close,
    /// The `⌨ Type` button (a remote terminal that shares its screen).
    Reply,
    /// #213: a dead local terminal — `[ Reconnect ]` and `[ Close ]` pills.
    Recover,
}

/// #139: which way the header's previews button points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewsButton {
    /// The carousel is showing; the button hides it (draws `DoubleArrowUp`).
    Hide,
    /// The carousel is hidden; the button shows it (draws `DoubleArrowDown`).
    Show,
}

#[derive(Debug, Clone)]
pub struct MainTerminalContainer {
    pub rect: Rect,
    pub session_name: String,
    pub close_state: InteractionState,
    /// v0.4.6: header status label. `None` hides it entirely.
    pub status_label: Option<StatusLabel>,
    /// #87 / v0.5.17: the close button, the reply button, or nothing.
    header_action: HeaderAction,
    /// v0.5.17: the reply panel is open (the reply button is drawn filled).
    reply_open: bool,
    /// #139: the previews button, or nothing (header geometry unchanged).
    previews_button: Option<PreviewsButton>,
    previews_state: InteractionState,
    previews_label: Option<String>,
    /// #272: spin phase of a working agent's header dot; `None` = a still arc.
    spin: Option<MotionPhase>,
    /// #438: how many deliveries wait for the person's input.
    held: Option<usize>,
}

impl MainTerminalContainer {
    /// Mockup's `h-11`.
    pub const HEADER_HEIGHT_PX: f32 = 44.0;
    pub const PAD_X: f32 = 16.0;
    pub const NAME_PILL_HEIGHT_PX: f32 = 26.0;
    pub const NAME_PILL_PAD_X: f32 = 12.0;
    pub const RADIUS: Radius = Radius::Default;
    pub const NAME_STYLE: TextStyle = TextStyle::LabelMd;
    /// Uniform inset from `body_rect` on every side used to keep the
    /// terminal grid clear of the card's rounded bottom corners.
    /// A rectangular grid whose bottom-left / bottom-right corners fall
    /// inside a radius-R rounded rect must be inset by at least
    /// `R * (1 - 1/√2) ≈ 0.293 · R`; with `RADIUS::Default` = 20 DIP
    /// that lower bound is ≈ 5.86 DIP. 10 DIP leaves visual and
    /// glyph-antialias margin above the touch-the-arc point, on all
    /// four sides for consistent breathing room (the top edge is
    /// geometrically flush with the header but paying the same padding
    /// there matches the sides).
    pub const BODY_PADDING_PX: f32 = 10.0;

    /// Gap between `name_pill`'s right edge and the status label's left edge.
    pub const STATUS_LABEL_GAP_PX: f32 = 8.0;
    pub const STATUS_LABEL_STYLE: TextStyle = TextStyle::LabelSm;

    /// v0.5.17: the reply button's label and fixed width (fixed so the reply
    /// panel can be laid out without measuring text).
    pub const REPLY_LABEL: &str = "⌨ Type";
    pub const REPLY_BUTTON_WIDTH_PX: f32 = 84.0;

    /// #213: the dead-terminal header pills' labels and fixed widths.
    pub const RECONNECT_LABEL: &str = "Reconnect";
    pub const RECONNECT_BUTTON_WIDTH_PX: f32 = 104.0;
    pub const CLOSE_LABEL: &str = "Close";
    pub const CLOSE_PILL_WIDTH_PX: f32 = 68.0;

    /// #139: gap between the previews button and the header action slot.
    pub const GAP_PX: f32 = 8.0;

    pub fn new(rect: Rect, session_name: impl Into<String>) -> Self {
        Self {
            rect,
            session_name: session_name.into(),
            close_state: InteractionState::Idle,
            status_label: None,
            header_action: HeaderAction::Close,
            reply_open: false,
            previews_button: None,
            previews_state: InteractionState::Idle,
            previews_label: None,
            spin: None,
            held: None,
        }
    }

    /// #272: the spin phase of this frame for a working agent's header dot.
    pub fn with_spin(mut self, spin: Option<MotionPhase>) -> Self {
        self.spin = spin;
        self
    }

    /// #438: `Some(n)`: `n` deliveries wait for the person's input. Drawn only with
    /// `HeaderAction::Close`.
    pub fn with_held(mut self, held: Option<usize>) -> Self {
        self.held = held;
        self
    }

    pub fn held(&self) -> Option<usize> {
        self.held
    }

    /// #139: shows the previews button (`None` leaves the header as it was).
    pub fn with_previews_button(mut self, button: Option<PreviewsButton>) -> Self {
        self.previews_button = button;
        self
    }

    pub fn with_previews_state(mut self, state: InteractionState) -> Self {
        self.previews_state = state;
        self
    }

    /// #139: the previews button's tooltip / accessible label.
    pub fn with_previews_label(mut self, label: impl Into<String>) -> Self {
        self.previews_label = Some(label.into());
        self
    }

    /// #87 / v0.5.17: what the header's right end holds (and hit-tests).
    pub fn with_header_action(mut self, action: HeaderAction) -> Self {
        self.header_action = action;
        self
    }

    pub fn header_action(&self) -> HeaderAction {
        self.header_action
    }

    /// v0.5.17: draws the reply button as pressed while its panel is open.
    pub fn with_reply_open(mut self, open: bool) -> Self {
        self.reply_open = open;
        self
    }

    pub fn with_close_state(mut self, state: InteractionState) -> Self {
        self.close_state = state;
        self
    }

    /// v0.4.6: sets the header status label. `None` hides it.
    pub fn with_status_label(mut self, label: Option<StatusLabel>) -> Self {
        self.status_label = label;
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

    pub fn body_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y + Self::HEADER_HEIGHT_PX,
            self.rect.width,
            (self.rect.height - Self::HEADER_HEIGHT_PX).max(0.0),
        )
    }

    /// `body_rect` shrunk by `BODY_PADDING_PX` on every side — the
    /// safe zone the terminal grid should paint into so it clears the
    /// card's rounded bottom corners. Callers size cols/rows to this
    /// rect and centre the grid inside it, not inside the raw
    /// `body_rect`; the leftover strip between the two is visible as
    /// the card's own dark fill and softens the transition from
    /// header pill to grid content.
    pub fn grid_area_rect(&self) -> Rect {
        let body = self.body_rect();
        let pad = Self::BODY_PADDING_PX;
        Rect::new(
            body.x + pad,
            body.y + pad,
            (body.width - pad * 2.0).max(0.0),
            (body.height - pad * 2.0).max(0.0),
        )
    }

    pub fn name_pill_rect(&self, m: &dyn TextMeasure) -> Rect {
        let header = self.header_rect();
        let pill_x = header.x + Self::PAD_X;
        // Cap the pill so it can never overlap the close button — leave
        // one `PAD_X` gap between the pill's right edge and the close
        // button's left edge. Without this cap the pill would inherit
        // the raw text width and, for a long session name (typical of
        // `C:\WINDOWS\System32\WindowsPowerShell\v1.0\powershell.exe`)
        // against a narrow container (e.g. after a splitter drag right),
        // spill past the close button and, at the extreme, out of the
        // container itself. `Text` inside the pill elides to its own
        // rect so shrinking the pill also shrinks the visible text.
        let close_x = self.header_limit_x();
        let available = (close_x - pill_x - Self::PAD_X).max(0.0);
        let natural = m.measure(Self::NAME_STYLE, &self.session_name) + Self::NAME_PILL_PAD_X * 2.0;
        let width = natural.min(available);
        Rect::new(
            pill_x,
            header.y + (header.height - Self::NAME_PILL_HEIGHT_PX) / 2.0,
            width,
            Self::NAME_PILL_HEIGHT_PX,
        )
    }

    /// v0.4.6: `Some` only while `status_label` is set — positioned
    /// `STATUS_LABEL_GAP_PX` to the right of `name_pill_rect`, vertically
    /// centred with it, and clamped so it never collides with the close
    /// button (mirrors `name_pill_rect`'s own clamp against the close
    /// button).
    pub fn status_label_rect(&self, m: &dyn TextMeasure) -> Option<Rect> {
        let label = self.status_label.as_ref()?;
        let pill = self.name_pill_rect(m);
        let close_x = self.header_limit_x();
        let x = pill.right() + Self::STATUS_LABEL_GAP_PX;
        let available = (close_x - Self::PAD_X - x).max(0.0);
        let width = label.measure(m, Self::STATUS_LABEL_STYLE).min(available);
        let lh = Self::STATUS_LABEL_STYLE.line_height_px();
        Some(Rect::new(x, pill.y + (pill.height - lh) / 2.0, width, lh))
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

    /// v0.5.17: the reply button, in the close button's slot (right-aligned,
    /// same height, wider).
    pub fn reply_button(&self) -> PillButton {
        let close = self.close_button().rect;
        let width = Self::REPLY_BUTTON_WIDTH_PX;
        PillButton::new(
            Rect::new(close.right() - width, close.y, width, close.height),
            Self::REPLY_LABEL,
        )
        .with_variant(if self.reply_open {
            PillButtonVariant::Primary
        } else {
            PillButtonVariant::Secondary
        })
        .with_text_style(TextStyle::LabelMd)
    }

    /// #213: the `Close` pill of a dead terminal, in the close button's slot.
    pub fn dead_close_button(&self) -> PillButton {
        let close = self.close_button().rect;
        let width = Self::CLOSE_PILL_WIDTH_PX;
        PillButton::new(
            Rect::new(close.right() - width, close.y, width, close.height),
            Self::CLOSE_LABEL,
        )
        .with_variant(PillButtonVariant::Secondary)
        .with_text_style(TextStyle::LabelMd)
    }

    /// #213: the `Reconnect` pill of a dead terminal, left of the `Close` pill.
    pub fn dead_reconnect_button(&self) -> PillButton {
        let close = self.dead_close_button().rect;
        let width = Self::RECONNECT_BUTTON_WIDTH_PX;
        PillButton::new(
            Rect::new(close.x - Self::GAP_PX - width, close.y, width, close.height),
            Self::RECONNECT_LABEL,
        )
        .with_variant(PillButtonVariant::Primary)
        .with_text_style(TextStyle::LabelMd)
    }

    /// #139: the previews button, left of the header action slot, vertically
    /// centred like the close button. `None` while no button is shown.
    pub fn previews_button(&self) -> Option<IconButton> {
        let kind = self.previews_button?;
        let header = self.header_rect();
        let dim = IconButtonSize::Sm.dim_px();
        let icon = match kind {
            PreviewsButton::Hide => IconName::DoubleArrowUp,
            PreviewsButton::Show => IconName::DoubleArrowDown,
        };
        let mut button = IconButton::new(
            Rect::new(
                self.header_action_x() - Self::GAP_PX - dim,
                header.y + (header.height - dim) / 2.0,
                dim,
                dim,
            ),
            icon,
        )
        .with_size(IconButtonSize::Sm)
        .with_variant(IconButtonVariant::Ghost)
        .with_state(self.previews_state);
        if let Some(label) = &self.previews_label {
            button = button.with_label(label.clone());
        }
        Some(button)
    }

    /// The left edge of everything the pill and status label must stop short
    /// of: the previews button when present, else the header action slot.
    fn header_limit_x(&self) -> f32 {
        match self.previews_button() {
            Some(b) => b.rect.x,
            None => self.header_action_x(),
        }
    }

    /// The left edge of the header's right-end slot: the pill and the status
    /// label stop one `PAD_X` short of it.
    fn header_action_x(&self) -> f32 {
        match self.header_action {
            HeaderAction::Reply => self.reply_button().rect.x,
            HeaderAction::Recover => self.dead_reconnect_button().rect.x,
            HeaderAction::None | HeaderAction::Close => self
                .held_icon_rect()
                .map_or_else(|| self.close_button().rect.x, |icon| icon.x),
        }
    }

    pub fn backdrop(&self) -> TerminalBackdrop {
        TerminalBackdrop::new(self.body_rect(), TextStyle::CodeBody)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<MainTerminalContainerHit> {
        if let Some(b) = self.previews_button()
            && hit_test_rounded_rect(&b.rect, Radius::Full.px(b.rect.height), point)
        {
            return Some(MainTerminalContainerHit::Previews);
        }
        match self.header_action {
            HeaderAction::Close => {
                let close = self.close_button().rect;
                if hit_test_rounded_rect(&close, Radius::Full.px(close.height), point) {
                    return Some(MainTerminalContainerHit::Close);
                }
                if let Some(pill) = self.deliver_button().map(|b| b.rect)
                    && hit_test_rounded_rect(&pill, Radius::Full.px(pill.height), point)
                {
                    return Some(MainTerminalContainerHit::Deliver);
                }
            }
            HeaderAction::Reply => {
                let reply = self.reply_button().rect;
                if hit_test_rounded_rect(&reply, Radius::Full.px(reply.height), point) {
                    return Some(MainTerminalContainerHit::Reply);
                }
            }
            HeaderAction::Recover => {
                let rec = self.dead_reconnect_button().rect;
                if hit_test_rounded_rect(&rec, Radius::Full.px(rec.height), point) {
                    return Some(MainTerminalContainerHit::Reconnect);
                }
                let close = self.dead_close_button().rect;
                if hit_test_rounded_rect(&close, Radius::Full.px(close.height), point) {
                    return Some(MainTerminalContainerHit::CloseTerminal);
                }
            }
            HeaderAction::None => {}
        }
        let body = self.body_rect();
        if point.0 >= body.x
            && point.0 <= body.right()
            && point.1 >= body.y
            && point.1 <= body.bottom()
        {
            return Some(MainTerminalContainerHit::Body);
        }
        None
    }
}

impl MainTerminalContainer {
    /// Shadow + card fill + header band — everything that must be
    /// painted BEFORE the body (real grid or fake backdrop). Split out
    /// so `noriba-gui`'s P3 draw walk can inject `GridPainter`'s real
    /// grid between this and `draw_above_body` (see `draw` below for
    /// the gallery's own fake-grid composition of the same halves).
    ///
    /// `glow` must be an `Elevation::TerminalGlow` shadow baked at
    /// `Radius::Default` (20px) before the frame started.
    pub fn draw_below_body(
        &self,
        canvas: &mut dyn Canvas,
        _fonts: &UiFonts,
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

        // Same clip-then-paint-the-whole-card idiom as PreviewCard, so
        // the header band inherits the container's rounded top corners.
        crate::widgets::draw_clipped_header_band(
            canvas,
            self.rect,
            self.header_rect(),
            Self::RADIUS,
            palette.terminal_header,
        );
    }

    /// Name pill + close button + border — everything painted AFTER
    /// the body, over whatever grid `draw_below_body`'s caller drew
    /// in between.
    pub fn draw_above_body(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        // Session-name pill: dark teal chip with a teal hairline,
        // matching the mockup's `bg-teal-950/80 border-teal-500/40`.
        let pill = self.name_pill_rect(fonts);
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
            self.session_name.clone(),
            Self::NAME_STYLE,
            palette.primary_soft,
        )
        .draw(canvas, fonts);

        if let (Some(label), Some(label_rect)) = (&self.status_label, self.status_label_rect(fonts))
        {
            draw_status_label(
                canvas,
                fonts,
                palette,
                label_rect,
                label,
                Self::STATUS_LABEL_STYLE,
                DotSurface::TerminalHeader,
                self.spin,
            );
        }

        match self.header_action {
            HeaderAction::Close => {
                self.close_button()
                    .with_tint(palette.terminal_fg)
                    .draw(canvas, fonts, palette);
                self.draw_held(canvas, fonts, palette);
            }
            HeaderAction::Reply => self.reply_button().draw(canvas, fonts, palette),
            HeaderAction::Recover => {
                self.dead_reconnect_button().draw(canvas, fonts, palette);
                self.dead_close_button().draw(canvas, fonts, palette);
            }
            HeaderAction::None => {}
        }
        if let Some(b) = self.previews_button() {
            b.with_tint(palette.terminal_fg)
                .draw(canvas, fonts, palette);
        }

        // Border last so it sits over both the band and the grid.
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

    /// `glow` must be an `Elevation::TerminalGlow` shadow baked at
    /// `Radius::Default` (20px) before the frame started. Convenience
    /// wrapper used by the gallery bin, which has no real grid to
    /// inject — it draws the same fake `TerminalBackdrop` P2 always
    /// drew between the two halves.
    pub fn draw(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        glow: &ElevationShadow,
    ) {
        self.draw_below_body(canvas, fonts, palette, glow);
        self.backdrop().draw(canvas, fonts, palette);
        self.draw_above_body(canvas, fonts, palette);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_layout::FixedAdvance;
    use crate::widgets::StatusTone;

    fn container() -> MainTerminalContainer {
        MainTerminalContainer::new(Rect::new(0.0, 0.0, 900.0, 500.0), "Next.js :3000")
    }

    #[test]
    fn header_and_body_tile_the_container() {
        let c = container();
        assert_eq!(
            c.header_rect().height,
            MainTerminalContainer::HEADER_HEIGHT_PX
        );
        assert_eq!(c.header_rect().bottom(), c.body_rect().y);
        assert_eq!(c.body_rect().bottom(), c.rect.bottom());
    }

    #[test]
    fn name_pill_hugs_the_label_with_padding_on_both_sides() {
        let m = FixedAdvance::new(10.0);
        let c = container();
        let pill = c.name_pill_rect(&m);
        let text = m.measure(MainTerminalContainer::NAME_STYLE, "Next.js :3000");
        assert_eq!(
            pill.width,
            text + MainTerminalContainer::NAME_PILL_PAD_X * 2.0
        );
        assert_eq!(pill.x, MainTerminalContainer::PAD_X);
    }

    #[test]
    fn name_pill_clamps_when_it_would_collide_with_the_close_button() {
        // A narrow container with a session name longer than the header
        // can fit. Without the clamp the pill's raw text-width would
        // extend past — or right through — the close button; with the
        // clamp it stops one PAD_X short of the close button's left
        // edge. Regression for the splitter-drag overflow (2026-09-15).
        let m = FixedAdvance::new(10.0);
        let narrow = MainTerminalContainer::new(
            Rect::new(0.0, 0.0, 300.0, 500.0),
            "C:\\WINDOWS\\System32\\WindowsPowerShell\\v1.0\\powershell.exe",
        );
        let pill = narrow.name_pill_rect(&m);
        let close_x = narrow.close_button().rect.x;
        assert!(pill.right() <= close_x - MainTerminalContainer::PAD_X + 0.01);
    }

    #[test]
    fn close_button_sits_at_the_right_of_the_header() {
        let c = container();
        let b = c.close_button().rect;
        assert_eq!(b.right(), 900.0 - MainTerminalContainer::PAD_X);
        assert!(b.y >= c.header_rect().y && b.bottom() <= c.header_rect().bottom());
    }

    #[test]
    fn backdrop_fills_the_body() {
        let c = container();
        assert_eq!(c.backdrop().rect, c.body_rect());
    }

    #[test]
    fn hit_test_close_beats_body_and_the_header_is_inert() {
        let c = container();
        let b = c.close_button().rect;
        assert_eq!(
            c.hit_test((b.x + b.width / 2.0, b.y + b.height / 2.0)),
            Some(MainTerminalContainerHit::Close)
        );
        assert_eq!(
            c.hit_test((400.0, 300.0)),
            Some(MainTerminalContainerHit::Body)
        );
        // Header, but not on the close button: nothing to click.
        assert_eq!(c.hit_test((400.0, 10.0)), None);
    }

    #[test]
    fn the_reply_button_takes_the_close_slot_and_the_label_stops_before_it() {
        let m = FixedAdvance::new(10.0);
        let c = container()
            .with_header_action(HeaderAction::Reply)
            .with_status_label(Some(StatusLabel::plain(
                "x".repeat(200),
                StatusTone::Running,
            )));
        let reply = c.reply_button().rect;
        assert_eq!(reply.right(), c.close_button().rect.right());
        assert_eq!(reply.width, MainTerminalContainer::REPLY_BUTTON_WIDTH_PX);
        let label = c.status_label_rect(&m).expect("label");
        assert!(label.right() <= reply.x - MainTerminalContainer::PAD_X + 0.01);
        let centre = (reply.x + reply.width / 2.0, reply.y + reply.height / 2.0);
        assert_eq!(c.hit_test(centre), Some(MainTerminalContainerHit::Reply));
        // Without the reply action the same point is inert header.
        let none = container().with_header_action(HeaderAction::None);
        assert_eq!(none.hit_test(centre), None);
    }

    #[test]
    fn the_recover_pills_take_the_close_slot_and_the_label_stops_before_them() {
        let m = FixedAdvance::new(10.0);
        let c = container()
            .with_header_action(HeaderAction::Recover)
            .with_status_label(Some(StatusLabel::plain(
                "x".repeat(200),
                StatusTone::Failed,
            )));
        let close = c.dead_close_button().rect;
        let rec = c.dead_reconnect_button().rect;
        assert_eq!(close.right(), c.close_button().rect.right());
        assert!(rec.right() < close.x, "pills must not overlap");
        let label = c.status_label_rect(&m).expect("label");
        assert!(label.right() <= rec.x - MainTerminalContainer::PAD_X + 0.01);
        let centre = |r: Rect| (r.x + r.width / 2.0, r.y + r.height / 2.0);
        assert_eq!(
            c.hit_test(centre(rec)),
            Some(MainTerminalContainerHit::Reconnect)
        );
        assert_eq!(
            c.hit_test(centre(close)),
            Some(MainTerminalContainerHit::CloseTerminal)
        );
    }

    fn with_previews(a: HeaderAction, b: PreviewsButton) -> MainTerminalContainer {
        container()
            .with_header_action(a)
            .with_previews_button(Some(b))
    }

    #[test]
    fn no_previews_button_leaves_the_header_geometry_unchanged() {
        let m = FixedAdvance::new(10.0);
        let long = "C:\\WINDOWS\\System32\\WindowsPowerShell\\v1.0\\powershell.exe";
        for action in [HeaderAction::None, HeaderAction::Close, HeaderAction::Reply] {
            let base = MainTerminalContainer::new(Rect::new(0.0, 0.0, 300.0, 500.0), long)
                .with_header_action(action)
                .with_status_label(Some(StatusLabel::plain("running", StatusTone::Running)));
            let none = base.clone().with_previews_button(None);
            assert!(none.previews_button().is_none());
            // The v0.5.29 clamp: stop PAD_X short of the action slot.
            let slot_x = match action {
                HeaderAction::Reply => base.reply_button().rect.x,
                _ => base.close_button().rect.x,
            };
            let pill = none.name_pill_rect(&m);
            assert_eq!(pill.width, (slot_x - 16.0 - 16.0).max(0.0));
            assert_eq!(none.name_pill_rect(&m), base.name_pill_rect(&m));
            assert_eq!(none.status_label_rect(&m), base.status_label_rect(&m));
            assert_eq!(none.close_button().rect, base.close_button().rect);
        }
    }

    #[test]
    fn the_previews_button_sits_left_of_the_close_slot() {
        for action in [HeaderAction::Close, HeaderAction::None] {
            let c = with_previews(action, PreviewsButton::Hide);
            let b = c.previews_button().expect("button").rect;
            let close = c.close_button().rect;
            assert_eq!(b.right(), close.x - MainTerminalContainer::GAP_PX);
            assert_eq!(b.y, close.y);
            assert_eq!(b.height, close.height);
        }
    }

    #[test]
    fn the_previews_button_sits_left_of_the_reply_button() {
        let c = with_previews(HeaderAction::Reply, PreviewsButton::Show);
        let b = c.previews_button().expect("button").rect;
        assert_eq!(
            b.right(),
            c.reply_button().rect.x - MainTerminalContainer::GAP_PX
        );
    }

    #[test]
    fn a_long_name_stops_before_the_previews_button() {
        let m = FixedAdvance::new(10.0);
        let c = MainTerminalContainer::new(Rect::new(0.0, 0.0, 300.0, 500.0), "n".repeat(200))
            .with_previews_button(Some(PreviewsButton::Hide))
            .with_status_label(Some(StatusLabel::plain(
                "x".repeat(200),
                StatusTone::Running,
            )));
        let b = c.previews_button().expect("button").rect;
        assert!(c.name_pill_rect(&m).right() <= b.x - MainTerminalContainer::PAD_X + 0.01);
        let label = c.status_label_rect(&m).expect("label");
        // A pill that fills the room leaves the label no width at all.
        assert!(label.width == 0.0 || label.right() <= b.x - MainTerminalContainer::PAD_X + 0.01);
    }

    #[test]
    fn hit_test_reports_previews() {
        let c = with_previews(HeaderAction::Close, PreviewsButton::Hide);
        let b = c.previews_button().expect("button").rect;
        assert_eq!(
            c.hit_test((b.x + b.width / 2.0, b.y + b.height / 2.0)),
            Some(MainTerminalContainerHit::Previews)
        );
    }

    #[test]
    fn the_previews_label_lands_on_the_button() {
        let c = with_previews(HeaderAction::Close, PreviewsButton::Hide)
            .with_previews_label("Hide previews");
        assert_eq!(
            c.previews_button().expect("button").label.as_deref(),
            Some("Hide previews")
        );
    }

    #[test]
    fn hide_draws_the_up_arrow_and_show_the_down_arrow() {
        use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
        use std::rc::Rc;

        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let palette = Palette::cool_dark();
        for (kind, cp, other) in [
            (PreviewsButton::Hide, "\u{eacf}", "\u{ead0}"),
            (PreviewsButton::Show, "\u{ead0}", "\u{eacf}"),
        ] {
            let c = with_previews(HeaderAction::Close, kind);
            let mut canvas = RecordingCanvas::new(1.0);
            c.draw_above_body(&mut canvas, &fonts, &palette);
            let drawn = |g: &str| {
                canvas
                    .cmds
                    .iter()
                    .any(|cmd| matches!(cmd, DrawCmd::Text { text, .. } if text == g))
            };
            assert!(drawn(cp), "{kind:?} should draw {cp:?}");
            assert!(!drawn(other));
        }
    }

    #[test]
    fn with_spin_reaches_the_status_label() {
        use crate::widgets::{LabelPart, StatusDot};
        use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
        use std::f32::consts::{FRAC_PI_2, TAU};
        use std::rc::Rc;

        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let palette = Palette::cool_dark();
        let c = container()
            .with_status_label(Some(StatusLabel::new(
                vec![LabelPart::Dot(StatusDot::Running)],
                StatusTone::Running,
            )))
            .with_spin(Some(MotionPhase(0.5)));
        let mut canvas = RecordingCanvas::new(1.0);
        c.draw_above_body(&mut canvas, &fonts, &palette);
        let starts: Vec<f32> = canvas
            .cmds
            .iter()
            .filter_map(|cmd| match cmd {
                DrawCmd::StrokeArc { start_rad, .. } => Some(*start_rad),
                _ => None,
            })
            .collect();
        assert_eq!(starts.len(), 1, "{starts:?}");
        let d = (starts[0] - FRAC_PI_2).rem_euclid(TAU);
        assert!(d < 1e-4 || d > TAU - 1e-4, "{}", starts[0]);
    }

    #[test]
    fn status_label_rect_is_none_without_a_label() {
        assert!(
            container()
                .status_label_rect(&FixedAdvance::new(10.0))
                .is_none()
        );
    }

    #[test]
    fn status_label_rect_sits_gap_right_of_the_name_pill_and_is_vertically_centred() {
        let m = FixedAdvance::new(10.0);
        let c =
            container().with_status_label(Some(StatusLabel::plain("running", StatusTone::Running)));
        let pill = c.name_pill_rect(&m);
        let label = c.status_label_rect(&m).expect("label rect present");
        assert_eq!(
            label.x,
            pill.right() + MainTerminalContainer::STATUS_LABEL_GAP_PX
        );
        assert_eq!(
            label.y + label.height / 2.0,
            pill.y + pill.height / 2.0,
            "label vertically centred on the pill"
        );
    }

    #[test]
    fn main_terminal_container_status_label_supports_all_status_tones() {
        let p = Palette::cool_dark();
        assert_eq!(StatusTone::Running.color(&p), p.status_running);
        assert_eq!(StatusTone::Success.color(&p), p.status_success);
        assert_eq!(StatusTone::Failed.color(&p), p.status_failed);
        assert_eq!(StatusTone::Waiting.color(&p), p.attention);

        let m = FixedAdvance::new(10.0);
        for tone in [
            StatusTone::Waiting,
            StatusTone::Success,
            StatusTone::Failed,
            StatusTone::Running,
        ] {
            let c = container().with_status_label(Some(StatusLabel::plain("Status", tone)));
            assert!(c.status_label_rect(&m).is_some());
            assert_eq!(c.status_label.as_ref().unwrap().tone, tone);
        }
    }
}
