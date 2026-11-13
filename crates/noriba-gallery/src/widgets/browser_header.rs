//! The browser pane's card header (#169, spec §5.4):
//! `[<][>][reload] lock <url>   [file|web] [open externally] [close]`.
//!
//! The URL is drawn in three pieces so a lookalike host cannot hide behind
//! a long subdomain: the registrable domain (and port) is always drawn in
//! full in the normal colour; the scheme and subdomain before it are dim
//! and elided from the left, the path after it is dim and elided from the
//! right. `HeaderUrl` mirrors `noriba_viewer::web::UrlDisplay` field for
//! field (this crate does not depend on `noriba-viewer`); it holds the
//! query, so it must never be logged.

use crate::primitives::{
    ElevationShadow, Icon, IconName, InteractionState, Rect, RoundedRect, StrokeSpec, Text,
    TruncateMode,
};
use crate::text_layout::TextMeasure;
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::{
    DotSurface, IconButton, IconButtonSize, IconButtonVariant, PillButton, PillButtonVariant,
    StatusLabel, StatusTone, draw_status_label,
};
use noriba_render::Canvas;

/// Which pane of a terminal is in front (only drawn when both exist).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneFace {
    File,
    Web,
}

/// A URL cut into the pieces the header draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderUrl {
    /// `"https://"`.
    pub scheme: String,
    /// Everything before the registrable domain, with its trailing dot.
    pub subdomain: String,
    /// The registrable domain; never elided.
    pub registrable: String,
    /// `":3000"` or empty; never elided.
    pub port: String,
    /// Path, query and fragment.
    pub rest: String,
}

/// What the lock area says about the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderSecurity {
    /// https with no certificate error: a lock.
    Secure,
    /// http: an open lock and `Not secure`.
    NotSecure,
    /// The last navigation did not parse (`about:blank`, an engine error
    /// page): no lock and a muted URL, so the header does not look trusted.
    Other,
}

/// The URL as drawn in one width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FittedUrl {
    /// Scheme + subdomain, elided from the left (`…session.`).
    pub dim_head: String,
    /// Registrable domain + port, never elided.
    pub strong: String,
    /// The rest, elided from the right (`/verify/…`).
    pub dim_tail: String,
}

/// Share of the room left after the domain that the path keeps at least.
const TAIL_MIN_SHARE: f32 = 0.4;

/// The URL as drawn in `width`: registrable + port never elided; subdomain
/// elided from the left ("…session."), rest from the right ("/verify/…").
pub fn fit_header_url(url: &HeaderUrl, width: f32, measure: &dyn Fn(&str) -> f32) -> FittedUrl {
    let strong = format!("{}{}", url.registrable, url.port);
    let head = format!("{}{}", url.scheme, url.subdomain);
    let avail = (width - measure(&strong)).max(0.0);
    let (head_w, tail_w) = (measure(&head), measure(&url.rest));
    if head_w + tail_w <= avail {
        return FittedUrl {
            dim_head: head,
            strong,
            dim_tail: url.rest.clone(),
        };
    }
    // The path keeps at least its share, or whatever the head leaves free.
    let tail_budget = (avail - head_w).max(avail * TAIL_MIN_SHARE).min(tail_w);
    let tail = elide_right(&url.rest, tail_budget, measure);
    let head = elide_left(&head, avail - measure(&tail), measure);
    FittedUrl {
        dim_head: head,
        strong,
        dim_tail: tail,
    }
}

/// `text` if it fits, else the longest `…` + suffix that does (empty when
/// not even the marker fits).
fn elide_left(text: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return text.to_string();
    }
    let starts: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    for &i in &starts {
        let cand = format!("…{}", &text[i..]);
        if measure(&cand) <= max_w {
            return cand;
        }
    }
    String::new()
}

/// `text` if it fits, else the longest prefix + `…` that does (empty when
/// not even the marker fits).
fn elide_right(text: &str, max_w: f32, measure: &dyn Fn(&str) -> f32) -> String {
    if measure(text) <= max_w {
        return text.to_string();
    }
    let ends: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
        .collect();
    for &i in ends.iter().rev() {
        let cand = format!("{}…", &text[..i]);
        if measure(&cand) <= max_w {
            return cand;
        }
    }
    String::new()
}

/// Geometry shared by every control of the header.
struct Plan {
    back: IconButton,
    forward: IconButton,
    reload: IconButton,
    url: Rect,
    pane: Option<[Rect; 2]>,
    open: IconButton,
    notice: Option<Rect>,
    close: IconButton,
}

#[derive(Debug, Clone)]
pub struct BrowserHeader {
    pub rect: Rect,
    pub url: HeaderUrl,
    pub security: HeaderSecurity,
    pub can_back: bool,
    pub can_forward: bool,
    pub loading: bool,
    pub pane_switch: Option<PaneFace>,
    /// A notice in its own slot right of the URL field (`Saved report.pdf`,
    /// `Copied`); it never replaces the URL, the lock or the domain.
    pub status_text: Option<String>,
    /// The notice's tone, as #213's status label colours it.
    pub notice_tone: StatusTone,
    /// The notice's action (`Show in folder`, `Reload`).
    pub notice_action: Option<String>,
    /// Centred in the body (WebView2 Runtime missing, page crashed).
    pub body_text: Option<String>,
    /// A button under the body text (`Reload` after a repeated crash).
    pub body_action: Option<String>,
}

impl BrowserHeader {
    pub const NOT_SECURE_LABEL: &'static str = "Not secure";
    pub const HEADER_HEIGHT_PX: f32 = 44.0;
    pub const BODY_PADDING_PX: f32 = 10.0;
    pub const PAD_X: f32 = 16.0;
    pub const GAP_PX: f32 = 8.0;
    /// Gap between the three navigation buttons.
    pub const NAV_GAP_PX: f32 = 4.0;
    pub const URL_HEIGHT_PX: f32 = 28.0;
    pub const URL_PAD_X: f32 = 10.0;
    /// The URL field never gets narrower than this to make room for the
    /// pane switch or the open button; they drop instead.
    pub const URL_MIN_PX: f32 = 64.0;
    /// Below this URL width `Not secure` is the open lock alone.
    pub const NOT_SECURE_LABEL_MIN_URL_PX: f32 = 220.0;
    pub const LOCK_PX: f32 = 16.0;
    pub const SEGMENT_HEIGHT_PX: f32 = 26.0;
    pub const SEGMENT_WIDTH_PX: f32 = 34.0;
    /// The notice slot is not worth drawing below this width.
    pub const NOTICE_FLOOR_PX: f32 = 48.0;
    /// Controls give way for a notice until it has at least this much.
    pub const NOTICE_COMFORT_PX: f32 = 96.0;
    pub const BODY_BUTTON_HEIGHT_PX: f32 = 32.0;
    pub const URL_STYLE: TextStyle = TextStyle::LabelMd;
    pub const NOTICE_STYLE: TextStyle = TextStyle::LabelSm;
    pub const RADIUS: Radius = Radius::Default;

    pub fn new(rect: Rect, url: HeaderUrl) -> Self {
        Self {
            rect,
            url,
            security: HeaderSecurity::Secure,
            can_back: false,
            can_forward: false,
            loading: false,
            pane_switch: None,
            status_text: None,
            notice_tone: StatusTone::Neutral,
            notice_action: None,
            body_text: None,
            body_action: None,
        }
    }

    pub fn with_nav(mut self, can_back: bool, can_forward: bool) -> Self {
        self.can_back = can_back;
        self.can_forward = can_forward;
        self
    }

    pub fn with_loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn with_security(mut self, s: HeaderSecurity) -> Self {
        self.security = s;
        self
    }

    pub fn with_pane_switch(mut self, face: Option<PaneFace>) -> Self {
        self.pane_switch = face;
        self
    }

    pub fn with_status(mut self, text: Option<String>, action: Option<String>) -> Self {
        self.status_text = text;
        self.notice_action = action;
        self
    }

    pub fn with_status_tone(mut self, tone: StatusTone) -> Self {
        self.notice_tone = tone;
        self
    }

    pub fn with_body_action(mut self, label: Option<String>) -> Self {
        self.body_action = label;
        self
    }

    pub fn with_body_text(mut self, text: Option<String>) -> Self {
        self.body_text = text;
        self
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn header_rect(&self) -> Rect {
        Rect::new(
            self.rect.x,
            self.rect.y,
            self.rect.width,
            Self::HEADER_HEIGHT_PX,
        )
    }

    /// Same geometry as `ViewerContainer::body_rect`.
    pub fn body_rect(&self) -> Rect {
        let pad = Self::BODY_PADDING_PX;
        Rect::new(
            self.rect.x + pad,
            self.rect.y + Self::HEADER_HEIGHT_PX,
            (self.rect.width - pad * 2.0).max(0.0),
            (self.rect.height - Self::HEADER_HEIGHT_PX - pad).max(0.0),
        )
    }

    fn button(&self, x: f32, icon: IconName, state: InteractionState) -> IconButton {
        let header = self.header_rect();
        let dim = IconButtonSize::Sm.dim_px();
        IconButton::new(
            Rect::new(x, header.y + (header.height - dim) / 2.0, dim, dim),
            icon,
        )
        .with_size(IconButtonSize::Sm)
        .with_variant(IconButtonVariant::Ghost)
        .with_state(state)
    }

    /// Layout that never overlaps at any width. The navigation buttons and
    /// the close button always stay; the URL field gives way first, then
    /// the open button drops, then the pane switch (a dropped control keeps
    /// a zero-width rect so callers need no special case). The field is
    /// never made narrower than it takes to draw the registrable domain
    /// whole (`strong_w`), so those controls drop before the domain is cut.
    fn plan(&self, strong_w: f32, notice_w: f32) -> Plan {
        let header = self.header_rect();
        let dim = IconButtonSize::Sm.dim_px();
        let nav = |on: bool| {
            if on {
                InteractionState::Idle
            } else {
                InteractionState::Disabled
            }
        };
        let x0 = header.x + Self::PAD_X;
        let step = dim + Self::NAV_GAP_PX;
        let back = self.button(x0, IconName::ArrowBack, nav(self.can_back));
        let forward = self.button(x0 + step, IconName::ArrowForward, nav(self.can_forward));
        let reload_icon = if self.loading {
            IconName::Stop
        } else {
            IconName::Refresh
        };
        let reload = self.button(x0 + step * 2.0, reload_icon, InteractionState::Idle);
        let url_left = reload.rect.right() + Self::GAP_PX;
        let close = self.button(
            header.right() - Self::PAD_X - dim,
            IconName::Close,
            InteractionState::Idle,
        );
        let mut right = close.rect.x - Self::GAP_PX;
        let lock_w = if self.security == HeaderSecurity::Other {
            0.0
        } else {
            Self::LOCK_PX + 6.0
        };
        let url_min = Self::URL_MIN_PX.max(Self::URL_PAD_X * 2.0 + lock_w + strong_w);
        let seg_y = header.y + (header.height - Self::SEGMENT_HEIGHT_PX) / 2.0;
        let seg_w = Self::SEGMENT_WIDTH_PX;
        let none_at = |x: f32| {
            [
                Rect::new(x, seg_y, 0.0, Self::SEGMENT_HEIGHT_PX),
                Rect::new(x, seg_y, 0.0, Self::SEGMENT_HEIGHT_PX),
            ]
        };

        // Room beyond the field's minimum, spent on the pane switch, the open
        // button and the notice slot. A notice outranks the controls only
        // when they would leave it less than `NOTICE_COMFORT_PX`.
        let room = right - url_left - url_min;
        let pane_cost = seg_w * 2.0 + Self::GAP_PX;
        let open_cost = dim + Self::GAP_PX;
        let pane_ok = self.pane_switch.is_some() && room >= pane_cost;
        let open_ok = room - if pane_ok { pane_cost } else { 0.0 } >= open_cost;
        let (mut want_pane, mut want_open) = (pane_ok, open_ok);
        let leftover = |p: bool, o: bool| {
            room - if p { pane_cost } else { 0.0 } - if o { open_cost } else { 0.0 }
        };
        if notice_w > 0.0 {
            let need = Self::NOTICE_COMFORT_PX + Self::GAP_PX;
            let tries = [(pane_ok, open_ok), (pane_ok, false), (false, false)];
            let (p, o) = tries
                .into_iter()
                .find(|&(p, o)| leftover(p, o) >= need)
                .unwrap_or((false, false));
            (want_pane, want_open) = (p, o);
        }

        let mut pane = self.pane_switch.map(|_| none_at(right));
        if want_pane {
            let left = right - seg_w * 2.0;
            pane = Some([
                Rect::new(left, seg_y, seg_w, Self::SEGMENT_HEIGHT_PX),
                Rect::new(left + seg_w, seg_y, seg_w, Self::SEGMENT_HEIGHT_PX),
            ]);
            right = left - Self::GAP_PX;
        }
        let mut open = self.button(right, IconName::OpenInNew, InteractionState::Idle);
        open.rect.width = 0.0;
        if want_open {
            open = self.button(right - dim, IconName::OpenInNew, InteractionState::Idle);
            right = open.rect.x - Self::GAP_PX;
        }
        let mut notice = None;
        if notice_w > 0.0 {
            let free = right - url_left - url_min - Self::GAP_PX;
            let w = notice_w.min(free);
            if w >= Self::NOTICE_FLOOR_PX.min(notice_w) {
                let lh = Self::NOTICE_STYLE.line_height_px();
                notice = Some(Rect::new(
                    right - w,
                    header.y + (header.height - lh) / 2.0,
                    w,
                    lh,
                ));
                right -= w + Self::GAP_PX;
            }
        }
        let url = Rect::new(
            url_left,
            header.y + (header.height - Self::URL_HEIGHT_PX) / 2.0,
            (right - url_left).max(0.0),
            Self::URL_HEIGHT_PX,
        );
        Plan {
            back,
            forward,
            reload,
            url,
            pane,
            open,
            notice,
            close,
        }
    }

    /// The notice's natural width: its text, then its action.
    fn notice_width(&self, m: &dyn TextMeasure) -> f32 {
        let Some(text) = &self.status_text else {
            return 0.0;
        };
        let action = self
            .notice_action
            .as_ref()
            .map_or(0.0, |a| Self::GAP_PX + m.measure(Self::NOTICE_STYLE, a));
        m.measure(Self::NOTICE_STYLE, text) + action
    }

    fn plan_for(&self, m: &dyn TextMeasure) -> Plan {
        self.plan(self.strong_width(m), self.notice_width(m))
    }

    /// The registrable domain and port as drawn: the width the field keeps.
    fn strong_width(&self, m: &dyn TextMeasure) -> f32 {
        let strong = format!("{}{}", self.url.registrable, self.url.port);
        m.measure(Self::URL_STYLE, &strong)
    }

    pub fn back_button(&self) -> IconButton {
        self.plan(0.0, 0.0).back
    }

    pub fn forward_button(&self) -> IconButton {
        self.plan(0.0, 0.0).forward
    }

    /// The stop glyph while loading, the reload arrow otherwise.
    pub fn reload_button(&self) -> IconButton {
        self.plan(0.0, 0.0).reload
    }

    /// Zero-width when the header is too narrow to show it.
    pub fn open_external_button(&self, m: &dyn TextMeasure) -> IconButton {
        self.plan_for(m).open
    }

    pub fn close_button(&self) -> IconButton {
        self.plan(0.0, 0.0).close
    }

    /// The URL field (also the click target that copies the URL).
    pub fn url_rect(&self, m: &dyn TextMeasure) -> Rect {
        self.plan_for(m).url
    }

    /// `None` unless both panes exist; zero-width rects when too narrow.
    pub fn pane_segments(&self, m: &dyn TextMeasure) -> Option<[Rect; 2]> {
        self.plan_for(m).pane
    }

    /// The notice's slot, right of the URL field; `None` without a notice
    /// or without room for one (the field never gives way for it).
    pub fn notice_rect(&self, m: &dyn TextMeasure) -> Option<Rect> {
        self.status_text.as_ref()?;
        self.plan_for(m).notice
    }

    /// The notice's action, right-aligned in the slot.
    pub fn notice_action_rect(&self, m: &dyn TextMeasure) -> Option<Rect> {
        let action = self.notice_action.as_ref()?;
        let slot = self.notice_rect(m)?;
        let w = m.measure(Self::NOTICE_STYLE, action).min(slot.width);
        Some(Rect::new(slot.right() - w, slot.y, w, slot.height))
    }

    /// The button under the body text; `None` without an action.
    pub fn body_action_rect(&self, m: &dyn TextMeasure) -> Option<Rect> {
        let label = self.body_action.as_ref()?;
        let body = self.body_rect();
        let w = (m.measure(TextStyle::LabelLg, label) + 40.0).min(body.width);
        let lh = TextStyle::LabelMd.line_height_px();
        let top = body.y + (body.height - (lh + 8.0 + Self::BODY_BUTTON_HEIGHT_PX)) / 2.0;
        Some(Rect::new(
            body.x + (body.width - w) / 2.0,
            top.max(body.y) + lh + 8.0,
            w,
            Self::BODY_BUTTON_HEIGHT_PX,
        ))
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
        self.draw_card(canvas, fonts, palette);
    }

    /// Everything `draw` paints except the glow (which needs a baked shadow).
    pub fn draw_card(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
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

        let plan = self.plan_for(fonts);
        for b in [&plan.back, &plan.forward, &plan.reload, &plan.close] {
            b.clone()
                .with_tint(palette.terminal_fg)
                .draw(canvas, fonts, palette);
        }
        if plan.open.rect.width > 0.0 {
            plan.open
                .clone()
                .with_tint(palette.terminal_fg)
                .draw(canvas, fonts, palette);
        }
        if let (Some(face), Some(rects)) = (self.pane_switch, plan.pane) {
            draw_pane_switch(canvas, fonts, palette, rects, face);
        }
        self.draw_url_field(canvas, fonts, palette, plan.url);
        self.draw_notice(canvas, fonts, palette);

        if let Some(text) = &self.body_text {
            let body = self.body_rect();
            let lh = TextStyle::LabelMd.line_height_px();
            let y = match self.body_action_rect(fonts) {
                Some(b) => b.y - 8.0 - lh,
                None => body.y + (body.height - lh) / 2.0,
            };
            Text::new(
                Rect::new(body.x, y, body.width, lh),
                text.clone(),
                TextStyle::LabelMd,
                palette.outline,
            )
            .centered()
            .draw(canvas, fonts);
        }
        if let (Some(label), Some(r)) = (&self.body_action, self.body_action_rect(fonts)) {
            PillButton::new(r, label.clone())
                .with_variant(PillButtonVariant::Primary)
                .draw(canvas, fonts, palette);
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

    fn draw_url_field(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        url: Rect,
    ) {
        if url.width <= 0.0 {
            return;
        }
        RoundedRect {
            rect: url,
            radius: Radius::Full,
            fill: Some((palette.terminal_bg, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.terminal_border,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);
        let mut x = url.x + Self::URL_PAD_X;
        let lock_y = url.y + (url.height - Self::LOCK_PX) / 2.0;
        let lock = |x: f32, name, color| {
            Icon::new(
                Rect::new(x, lock_y, Self::LOCK_PX, Self::LOCK_PX),
                name,
                14.0,
                color,
            )
        };
        match self.security {
            HeaderSecurity::Secure => {
                lock(x, IconName::Lock, palette.terminal_fg).draw(canvas, fonts);
                x += Self::LOCK_PX + 6.0;
            }
            HeaderSecurity::NotSecure => {
                lock(x, IconName::LockOpen, palette.attention).draw(canvas, fonts);
                x += Self::LOCK_PX + 6.0;
                if url.width >= Self::NOT_SECURE_LABEL_MIN_URL_PX {
                    let w = fonts.measure(Self::NOTICE_STYLE, Self::NOT_SECURE_LABEL);
                    let lh = Self::NOTICE_STYLE.line_height_px();
                    Text::new(
                        Rect::new(x, url.y + (url.height - lh) / 2.0, w + 1.0, lh),
                        Self::NOT_SECURE_LABEL,
                        Self::NOTICE_STYLE,
                        palette.attention,
                    )
                    .with_truncate(TruncateMode::None)
                    .draw(canvas, fonts);
                    x += w + 6.0;
                }
            }
            HeaderSecurity::Other => {}
        }
        let room = (url.right() - Self::URL_PAD_X - x).max(0.0);
        let measure = |s: &str| fonts.measure(Self::URL_STYLE, s);
        let fitted = fit_header_url(&self.url, room, &measure);
        let (dim, strong) = match self.security {
            HeaderSecurity::Other => (palette.outline_variant, palette.outline),
            _ => (palette.outline, palette.terminal_fg),
        };
        let lh = Self::URL_STYLE.line_height_px();
        let ty = url.y + (url.height - lh) / 2.0;
        for (piece, color) in [
            (&fitted.dim_head, dim),
            (&fitted.strong, strong),
            (&fitted.dim_tail, dim),
        ] {
            if piece.is_empty() {
                continue;
            }
            let w = measure(piece) + 1.0;
            // A field too narrow for the whole domain clips it instead of
            // letting it run over the buttons beside the field.
            let clipped = w.min((url.right() - Self::URL_PAD_X - x).max(0.0));
            Text::new(
                Rect::new(x, ty, clipped, lh),
                piece.clone(),
                Self::URL_STYLE,
                color,
            )
            .with_truncate(TruncateMode::None)
            .draw(canvas, fonts);
            x += w - 1.0;
        }
    }

    /// The notice in its slot, drawn like #213's status label: tone colour on
    /// the terminal header, then the action in the link colour.
    fn draw_notice(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        let (Some(text), Some(slot)) = (&self.status_text, self.notice_rect(fonts)) else {
            return;
        };
        let action = self.notice_action_rect(fonts);
        let text_w = action.map_or(slot.width, |a| (a.x - Self::GAP_PX - slot.x).max(0.0));
        draw_status_label(
            canvas,
            fonts,
            palette,
            Rect::new(slot.x, slot.y, text_w, slot.height),
            &StatusLabel::plain(text.clone(), self.notice_tone),
            Self::NOTICE_STYLE,
            DotSurface::TerminalHeader,
        );
        if let (Some(r), Some(label)) = (action, &self.notice_action) {
            Text::new(r, label.clone(), Self::NOTICE_STYLE, palette.primary)
                .with_truncate(TruncateMode::None)
                .draw(canvas, fonts);
        }
    }
}

/// The `[file | web]` switch, shared by the browser header and the file
/// viewer's header: two icon segments in one outline, the front pane filled.
pub fn draw_pane_switch(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rects: [Rect; 2],
    face: PaneFace,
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
    let front = usize::from(face == PaneFace::Web);
    for (i, (r, icon)) in rects
        .iter()
        .zip([IconName::Description, IconName::Language])
        .enumerate()
    {
        let on = i == front;
        if on {
            RoundedRect {
                rect: *r,
                radius: Radius::Full,
                fill: Some((palette.primary, 0.9)),
                stroke: None,
            }
            .draw(canvas);
        }
        let dim = 16.0;
        Icon::new(
            Rect::new(
                r.x + (r.width - dim) / 2.0,
                r.y + (r.height - dim) / 2.0,
                dim,
                dim,
            ),
            icon,
            dim,
            if on {
                palette.terminal_bg
            } else {
                palette.terminal_fg
            },
        )
        .draw(canvas, fonts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_layout::FixedAdvance;

    fn spoof() -> HeaderUrl {
        HeaderUrl {
            scheme: "https://".into(),
            subdomain: "accounts.google.com.verify-session.".into(),
            registrable: "example.net".into(),
            port: String::new(),
            rest: "/verify/abcdef/ghijkl".into(),
        }
    }

    #[test]
    fn the_registrable_domain_is_never_elided() {
        let m = |s: &str| s.chars().count() as f32 * 7.0;
        let u = spoof();
        for width in [60.0, 120.0, 200.0, 400.0] {
            let f = fit_header_url(&u, width, &m);
            assert_eq!(f.strong, "example.net", "width {width}");
        }
        let f = fit_header_url(&u, 260.0, &m);
        assert!(
            f.dim_head.starts_with('…') && f.dim_head.ends_with("session."),
            "{f:?}"
        );
        assert!(
            f.dim_tail.starts_with("/verify/") && f.dim_tail.ends_with('…'),
            "{f:?}"
        );
    }

    #[test]
    fn the_port_is_never_elided_with_the_domain() {
        let m = |s: &str| s.chars().count() as f32 * 7.0;
        let u = HeaderUrl {
            scheme: "http://".into(),
            subdomain: String::new(),
            registrable: "localhost".into(),
            port: ":3000".into(),
            rest: "/a/long/path/that/does/not/fit".into(),
        };
        let f = fit_header_url(&u, 150.0, &m);
        assert_eq!(f.strong, "localhost:3000");
    }

    #[test]
    fn a_url_that_fits_is_shown_whole() {
        let m = |s: &str| s.chars().count() as f32 * 7.0;
        let u = spoof();
        let f = fit_header_url(&u, 2000.0, &m);
        assert_eq!(f.dim_head, "https://accounts.google.com.verify-session.");
        assert_eq!(f.dim_tail, "/verify/abcdef/ghijkl");
    }

    #[test]
    fn the_fitted_pieces_never_exceed_the_width_unless_the_domain_alone_does() {
        let m = |s: &str| s.chars().count() as f32 * 7.0;
        let u = spoof();
        for width in [90.0, 140.0, 200.0, 260.0, 333.0] {
            let f = fit_header_url(&u, width, &m);
            let total = m(&f.dim_head) + m(&f.strong) + m(&f.dim_tail);
            assert!(
                total <= width.max(m("example.net")) + 0.01,
                "{width}: {f:?}"
            );
        }
    }

    #[test]
    fn the_pane_switch_shows_only_when_both_panes_exist_and_every_control_fits_at_narrow_widths() {
        let m = FixedAdvance::new(7.0);
        let none =
            BrowserHeader::new(Rect::new(0.0, 0.0, 320.0, 100.0), spoof()).with_pane_switch(None);
        assert!(none.pane_segments(&m).is_none());
        for width in [320.0, 480.0] {
            let h = BrowserHeader::new(Rect::new(0.0, 0.0, width, 100.0), spoof())
                .with_pane_switch(Some(PaneFace::Web));
            let seg = h.pane_segments(&m).expect("both panes exist");
            let url = h.url_rect(&m);
            let (back, fwd, rel, close) = (
                h.back_button().rect,
                h.forward_button().rect,
                h.reload_button().rect,
                h.close_button().rect,
            );
            assert!(back.right() <= fwd.x && fwd.right() <= rel.x, "{width}");
            assert!(rel.right() <= url.x, "{width}");
            assert!(url.width > 0.0, "the URL keeps some room at {width}");
            assert!(url.right() <= seg[0].x || seg[0].width == 0.0, "{width}");
            assert!(close.right() <= h.rect().right(), "{width}");
            if width >= 480.0 {
                assert!(seg[0].width > 0.0 && seg[1].width > 0.0);
                assert!(seg[1].right() <= close.x);
            }
        }
    }

    #[test]
    fn the_pane_switch_and_open_button_drop_before_the_domain_is_cut() {
        let m = FixedAdvance::new(7.0);
        // Lock slot, the field's two paddings and "example.net" at 7 DIP a glyph.
        let needed = BrowserHeader::URL_PAD_X * 2.0 + BrowserHeader::LOCK_PX + 6.0 + 77.0;
        for width in (300..=700).step_by(10) {
            let h = BrowserHeader::new(Rect::new(0.0, 0.0, width as f32, 100.0), spoof())
                .with_pane_switch(Some(PaneFace::Web));
            let url = h.url_rect(&m);
            let pane = h.pane_segments(&m).expect("both panes exist")[0].width;
            let open = h.open_external_button(&m).rect.width;
            if pane > 0.0 || open > 0.0 {
                assert!(url.width >= needed, "{width}: {} < {needed}", url.width);
            }
        }
        // The open button goes first: some width keeps the switch without it.
        let kept = (300..=700).step_by(10).any(|w| {
            let h = BrowserHeader::new(Rect::new(0.0, 0.0, w as f32, 100.0), spoof())
                .with_pane_switch(Some(PaneFace::Web));
            h.pane_segments(&m).unwrap()[0].width > 0.0
                && h.open_external_button(&m).rect.width == 0.0
        });
        assert!(kept);
    }

    #[test]
    fn a_notice_gets_its_own_slot_and_never_takes_the_url_field() {
        let m = FixedAdvance::new(7.0);
        let plain = BrowserHeader::new(Rect::new(0.0, 0.0, 640.0, 100.0), spoof());
        let h = plain.clone().with_status(
            Some("Saved report.pdf".into()),
            Some("Show in folder".into()),
        );
        let slot = h.notice_rect(&m).expect("a 640 DIP header has room");
        let url = h.url_rect(&m);
        assert!(url.right() <= slot.x, "{url:?} {slot:?}");
        assert!(slot.right() <= h.close_button().rect.x);
        let action = h.notice_action_rect(&m).expect("action fits");
        assert!(action.x >= slot.x && action.right() <= slot.right() + 0.01);
        // The field keeps the whole domain (lock + "example.net" at 7 DIP).
        let needed = BrowserHeader::URL_PAD_X * 2.0 + BrowserHeader::LOCK_PX + 6.0 + 77.0;
        for width in (300..=700).step_by(10) {
            let h = BrowserHeader::new(Rect::new(0.0, 0.0, width as f32, 100.0), spoof())
                .with_pane_switch(Some(PaneFace::Web))
                .with_status(Some("Saved report.pdf".into()), None);
            assert!(h.url_rect(&m).width >= needed, "{width}");
            if let Some(slot) = h.notice_rect(&m) {
                assert!(h.url_rect(&m).right() <= slot.x, "{width}");
            }
        }
    }

    #[test]
    fn a_crashed_page_offers_a_reload_button_in_the_body() {
        let m = FixedAdvance::new(7.0);
        let none = BrowserHeader::new(Rect::new(0.0, 0.0, 580.0, 120.0), spoof());
        assert!(none.body_action_rect(&m).is_none());
        let h = none
            .with_body_text(Some("Page crashed".into()))
            .with_body_action(Some("Reload".into()));
        let b = h.body_action_rect(&m).expect("body button");
        let body = h.body_rect();
        assert!(b.x >= body.x && b.right() <= body.right());
        assert!(
            b.y >= body.y && b.bottom() <= body.bottom(),
            "{b:?} {body:?}"
        );
        assert!(b.width > 0.0);
    }

    #[test]
    fn open_targets_for_noriba_browser_have_their_own_texts() {
        use crate::target_wrap::{OpenTarget, open_intro, open_title};
        assert_eq!(
            open_title(OpenTarget::NoribaBrowser),
            "Open this link in noriba?"
        );
        assert_ne!(
            open_intro(OpenTarget::NoribaBrowser, false),
            open_intro(OpenTarget::Url, false)
        );
    }
}
