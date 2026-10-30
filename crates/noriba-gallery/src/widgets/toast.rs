//! Toast notification widget for session crash recovery (v0.4.2).
//!
//! Provides toast card layout, button bounds, hit testing, and rendering
//! for abnormal session terminations.

use crate::primitives::{ElevationShadow, Icon, IconName, Rect, RoundedRect, StrokeSpec, Text};
use crate::tokens::{Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::preview_card::StatusTone;
use crate::widgets::status_label::LABEL_DOT_GAP_PX;
use crate::widgets::{DotSurface, STATUS_DOT_PX, StatusDot, draw_status_dot};
use noriba_render::Canvas;

pub const TOAST_WIDTH: f32 = 320.0;
pub const TOAST_HEIGHT: f32 = 88.0;
pub const TOAST_MARGIN_X: f32 = 16.0;
pub const TOAST_MARGIN_Y: f32 = 16.0;
pub const TOAST_GAP: f32 = 8.0;
/// Longest notice line drawn (the card is 320 px wide); longer text is
/// shortened in the middle.
const NOTICE_MAX_CHARS: usize = 38;

/// Calculate the axis-aligned bounding box for a toast card stacked from
/// the bottom-right corner upwards by index (0 is bottom-most).
pub fn toast_card_rect(bottom_right: (f32, f32), index: usize) -> Rect {
    let right = bottom_right.0 - TOAST_MARGIN_X;
    let bottom = bottom_right.1 - TOAST_MARGIN_Y - (index as f32) * (TOAST_HEIGHT + TOAST_GAP);
    Rect::new(
        right - TOAST_WIDTH,
        bottom - TOAST_HEIGHT,
        TOAST_WIDTH,
        TOAST_HEIGHT,
    )
}

/// Calculate the dismiss button rect (top-right close icon) within a card.
pub fn toast_dismiss_button_rect(card: Rect) -> Rect {
    Rect::new(card.right() - 26.0, card.y + 8.0, 18.0, 18.0)
}

/// Calculate the Reconnect CTA button rect within a card.
pub fn toast_reconnect_button_rect(card: Rect) -> Rect {
    Rect::new(card.x + 14.0, card.bottom() - 34.0, 96.0, 24.0)
}

/// Calculate the Delete CTA button rect within a card.
pub fn toast_delete_button_rect(card: Rect) -> Rect {
    Rect::new(card.x + 118.0, card.bottom() - 34.0, 80.0, 24.0)
}

/// Calculate the "Open reports folder" CTA button rect within a card
/// (v0.4.8 `StartupCrash` toast). Wider than Reconnect since it has no
/// sibling Delete button to share the row with.
pub fn toast_open_folder_button_rect(card: Rect) -> Rect {
    Rect::new(card.x + 14.0, card.bottom() - 34.0, 170.0, 24.0)
}

/// Subtitle line of a session-crash (`ToastData::Crash`) card. A signal
/// death (unix; `signal` is the `strsignal` text, e.g. `"Segmentation
/// fault: 11"`) wins over the exit code, because portable-pty reports
/// code 1 for every signal death. With `signal == None` the text is
/// byte-identical to v0.4.2..mac.4 so pixel baselines are unchanged.
pub fn crash_toast_subtitle(exit_code: Option<u32>, signal: Option<&str>) -> String {
    match (signal.filter(|s| !s.is_empty()), exit_code) {
        (Some(sig), _) => format!("Terminated by signal: {sig}"),
        (None, Some(code)) => format!("Process exited with code {code}"),
        (None, None) => "Process exited unexpectedly".to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastHit {
    Card,
    Reconnect,
    Delete,
    Dismiss,
    /// v0.4.8: `StartupCrash` toast's "Open reports folder" button.
    OpenFolder,
}

/// v0.4.6: the payload that determines a toast card's layout and legal
/// actions. `Crash` is the v0.4.2 session-crash card; `Completion` is
/// the new command-finished card, which coexists with it in the same
/// bottom-right stack and supports Dismiss only (no Reconnect/Delete).
#[derive(Debug, Clone, PartialEq)]
pub enum ToastData {
    Crash {
        exit_code: Option<u32>,
        /// v0.5.0-mac.5a: the signal name when the shell was killed by a
        /// signal (unix only; always `None` on Windows).
        signal: Option<String>,
    },
    Completion {
        command: Option<String>,
        exit_code: Option<i32>,
        duration: std::time::Duration,
    },
    /// v0.4.8: a crash report was found from a *previous* launch (the
    /// process detects this at startup, before any session exists — see
    /// `crash::startup_detect`). `summary` is already truncated to 60
    /// chars by the caller.
    StartupCrash { summary: String },
    /// v0.5.19: a one-line notice (`text` is the whole message).
    Notice { text: String },
}

#[derive(Debug, Clone)]
pub struct ToastNotification {
    pub rect: Rect,
    pub terminal_name: String,
    pub data: ToastData,
}

impl ToastNotification {
    pub fn new_crash(
        rect: Rect,
        terminal_name: impl Into<String>,
        exit_code: Option<u32>,
        signal: Option<String>,
    ) -> Self {
        Self {
            rect,
            terminal_name: terminal_name.into(),
            data: ToastData::Crash { exit_code, signal },
        }
    }

    pub fn new_completion(
        rect: Rect,
        terminal_name: impl Into<String>,
        command: Option<String>,
        exit_code: Option<i32>,
        duration: std::time::Duration,
    ) -> Self {
        Self {
            rect,
            terminal_name: terminal_name.into(),
            data: ToastData::Completion {
                command,
                exit_code,
                duration,
            },
        }
    }

    /// v0.4.8: a `StartupCrash` toast card has no `terminal_name` — the
    /// crash happened before any session existed.
    pub fn new_startup_crash(rect: Rect, summary: impl Into<String>) -> Self {
        Self {
            rect,
            terminal_name: String::new(),
            data: ToastData::StartupCrash {
                summary: summary.into(),
            },
        }
    }

    /// v0.5.19: a one-line notice card (no terminal, only `[✕]`).
    pub fn new_notice(rect: Rect, text: impl Into<String>) -> Self {
        Self {
            rect,
            terminal_name: String::new(),
            data: ToastData::Notice { text: text.into() },
        }
    }

    /// Which action buttons this card's layout draws (and hit-tests),
    /// beyond the card body itself. `Crash` gets the full v0.4.2 CTA
    /// row; `Completion` gets only the `[✕]` dismiss button; `StartupCrash`
    /// gets `[Open reports folder]` + `[✕]`.
    pub fn action_buttons(&self) -> &'static [ToastHit] {
        match self.data {
            ToastData::Crash { .. } => &[ToastHit::Reconnect, ToastHit::Delete, ToastHit::Dismiss],
            ToastData::Completion { .. } | ToastData::Notice { .. } => &[ToastHit::Dismiss],
            ToastData::StartupCrash { .. } => &[ToastHit::OpenFolder, ToastHit::Dismiss],
        }
    }

    pub fn reconnect_button_rect(&self) -> Rect {
        toast_reconnect_button_rect(self.rect)
    }

    pub fn delete_button_rect(&self) -> Rect {
        toast_delete_button_rect(self.rect)
    }

    pub fn dismiss_button_rect(&self) -> Rect {
        toast_dismiss_button_rect(self.rect)
    }

    pub fn open_folder_button_rect(&self) -> Rect {
        toast_open_folder_button_rect(self.rect)
    }

    pub fn hit_test(&self, point: (f32, f32)) -> Option<ToastHit> {
        if self.dismiss_button_rect().contains_point(point) {
            return Some(ToastHit::Dismiss);
        }
        if matches!(self.data, ToastData::Crash { .. }) {
            if self.reconnect_button_rect().contains_point(point) {
                return Some(ToastHit::Reconnect);
            }
            if self.delete_button_rect().contains_point(point) {
                return Some(ToastHit::Delete);
            }
        }
        if matches!(self.data, ToastData::StartupCrash { .. })
            && self.open_folder_button_rect().contains_point(point)
        {
            return Some(ToastHit::OpenFolder);
        }
        if self.rect.contains_point(point) {
            return Some(ToastHit::Card);
        }
        None
    }
}

/// Shortens `s` to at most `max_chars` characters by replacing its middle
/// with `…`, keeping both the start (what it is) and the end (the file name).
fn ellipsize_middle(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars || max_chars < 3 {
        return s.to_string();
    }
    let keep = max_chars - 1;
    let head = keep / 2;
    let tail = keep - head;
    let mut out: String = s.chars().take(head).collect();
    out.push('…');
    out.extend(s.chars().skip(count - tail));
    out
}

/// Truncates `s` to at most `max_chars` characters, appending `…` when
/// truncated. Multibyte-safe (counts chars, not bytes).
fn truncate_head(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

impl ToastNotification {
    pub fn draw(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        self.draw_with_shadow(canvas, fonts, palette, None)
    }

    pub fn draw_with_shadow(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        shadow: Option<&ElevationShadow>,
    ) {
        if let Some(shadow) = shadow {
            shadow.draw(canvas, self.rect);
        }

        // Card background and subtle border — shared by both layouts.
        RoundedRect {
            rect: self.rect,
            radius: Radius::Sm,
            fill: Some((palette.surface, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);

        match &self.data {
            ToastData::Crash { exit_code, signal } => {
                self.draw_crash_body(canvas, fonts, palette, *exit_code, signal.as_deref())
            }
            ToastData::Completion {
                command,
                exit_code,
                duration,
            } => self.draw_completion_body(
                canvas,
                fonts,
                palette,
                command.as_deref(),
                *exit_code,
                *duration,
            ),
            ToastData::StartupCrash { summary } => {
                self.draw_startup_crash_body(canvas, fonts, palette, summary)
            }
            ToastData::Notice { text } => self.draw_notice_body(canvas, fonts, palette, text),
        }

        self.draw_dismiss_button(canvas, fonts, palette)
    }

    /// The title line of the two crash cards: the Failed dot, then `title` in the header text color.
    fn draw_crash_title(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        title: &str,
    ) {
        let title_lh = TextStyle::LabelMd.line_height_px();
        let dis_rect = self.dismiss_button_rect();
        let title_width = (dis_rect.x - (self.rect.x + 14.0) - 4.0).max(0.0);
        let text_x = self.rect.x + 14.0 + STATUS_DOT_PX + LABEL_DOT_GAP_PX;
        draw_status_dot(
            canvas,
            palette,
            (
                self.rect.x + 14.0 + STATUS_DOT_PX / 2.0,
                self.rect.y + 10.0 + title_lh / 2.0,
            ),
            StatusDot::Failed,
            DotSurface::Panel,
            None,
        );
        Text::new(
            Rect::new(
                text_x,
                self.rect.y + 10.0,
                (title_width - STATUS_DOT_PX - LABEL_DOT_GAP_PX).max(0.0),
                title_lh,
            ),
            title.to_string(),
            TextStyle::LabelMd,
            palette.terminal_fg,
        )
        .draw(canvas, fonts);
    }

    fn draw_crash_body(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        exit_code: Option<u32>,
        signal: Option<&str>,
    ) {
        // 1) Failed dot + title text (#158: a drawn dot, not the warning emoji)
        self.draw_crash_title(canvas, fonts, palette, &self.terminal_name);
        let title_lh = TextStyle::LabelMd.line_height_px();

        // 2) Subtitle text
        let subtitle = crash_toast_subtitle(exit_code, signal);
        let sub_lh = TextStyle::LabelXs.line_height_px();
        Text::new(
            Rect::new(
                self.rect.x + 14.0,
                self.rect.y + 10.0 + title_lh + 2.0,
                (self.rect.width - 28.0).max(0.0),
                sub_lh,
            ),
            subtitle,
            TextStyle::LabelXs,
            palette.on_surface_variant,
        )
        .draw(canvas, fonts);

        // 3) [ Reconnect ] button
        let rec_rect = self.reconnect_button_rect();
        RoundedRect {
            rect: rec_rect,
            radius: Radius::Xs,
            fill: Some((palette.primary, 1.0)),
            stroke: None,
        }
        .draw(canvas);
        let rec_lh = TextStyle::LabelSm.line_height_px();
        Text::new(
            Rect::new(
                rec_rect.x,
                rec_rect.y + (rec_rect.height - rec_lh) / 2.0,
                rec_rect.width,
                rec_lh,
            ),
            "Reconnect",
            TextStyle::LabelSm,
            palette.on_primary,
        )
        .centered()
        .draw(canvas, fonts);

        // 4) [ Delete ] button
        let del_rect = self.delete_button_rect();
        RoundedRect {
            rect: del_rect,
            radius: Radius::Xs,
            fill: Some((palette.surface, 1.0)),
            stroke: Some(StrokeSpec {
                color: palette.outline_variant,
                alpha: 1.0,
                width_px: 1.0,
            }),
        }
        .draw(canvas);
        let del_lh = TextStyle::LabelSm.line_height_px();
        Text::new(
            Rect::new(
                del_rect.x,
                del_rect.y + (del_rect.height - del_lh) / 2.0,
                del_rect.width,
                del_lh,
            ),
            "Delete",
            TextStyle::LabelSm,
            palette.status_failed,
        )
        .centered()
        .draw(canvas, fonts);
    }

    fn draw_completion_body(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        command: Option<&str>,
        exit_code: Option<i32>,
        duration: std::time::Duration,
    ) {
        let (dot, tone) = match exit_code {
            Some(0) | None => (StatusDot::Done, StatusTone::Success),
            Some(_) => (StatusDot::Failed, StatusTone::Failed),
        };

        // 1) Status dot + terminal name header
        let title = self.terminal_name.clone();
        let title_lh = TextStyle::LabelMd.line_height_px();
        let dis_rect = self.dismiss_button_rect();
        let title_width = (dis_rect.x - (self.rect.x + 14.0) - 4.0).max(0.0);
        let text_x = self.rect.x + 14.0 + STATUS_DOT_PX + LABEL_DOT_GAP_PX;
        draw_status_dot(
            canvas,
            palette,
            (
                self.rect.x + 14.0 + STATUS_DOT_PX / 2.0,
                self.rect.y + 10.0 + title_lh / 2.0,
            ),
            dot,
            DotSurface::Panel,
            None,
        );
        Text::new(
            Rect::new(
                text_x,
                self.rect.y + 10.0,
                (title_width - STATUS_DOT_PX - LABEL_DOT_GAP_PX).max(0.0),
                title_lh,
            ),
            title,
            TextStyle::LabelMd,
            tone.color(palette),
        )
        .draw(canvas, fonts);

        // 2) `{command} (exit N in Ms)` subtitle
        let code_str = exit_code
            .map(|c| format!("exit {c}"))
            .unwrap_or_else(|| "exit ?".to_string());
        let head = truncate_head(command.unwrap_or(""), 60);
        let subtitle = if head.is_empty() {
            format!("({code_str} in {}s)", duration.as_secs())
        } else {
            format!("{head} ({code_str} in {}s)", duration.as_secs())
        };
        let sub_lh = TextStyle::LabelXs.line_height_px();
        Text::new(
            Rect::new(
                self.rect.x + 14.0,
                self.rect.y + 10.0 + title_lh + 2.0,
                (self.rect.width - 28.0).max(0.0),
                sub_lh,
            ),
            subtitle,
            TextStyle::LabelXs,
            palette.on_surface_variant,
        )
        .draw(canvas, fonts);
    }

    fn draw_startup_crash_body(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        summary: &str,
    ) {
        // 1) Failed dot + title text (#158: a drawn dot, not the warning emoji)
        self.draw_crash_title(canvas, fonts, palette, "Previous session crashed");
        let title_lh = TextStyle::LabelMd.line_height_px();

        // 2) Summary text (already truncated to 60 chars by the caller)
        let sub_lh = TextStyle::LabelXs.line_height_px();
        Text::new(
            Rect::new(
                self.rect.x + 14.0,
                self.rect.y + 10.0 + title_lh + 2.0,
                (self.rect.width - 28.0).max(0.0),
                sub_lh,
            ),
            summary,
            TextStyle::LabelXs,
            palette.on_surface_variant,
        )
        .draw(canvas, fonts);

        // 3) [ Open reports folder ] button
        let folder_rect = self.open_folder_button_rect();
        RoundedRect {
            rect: folder_rect,
            radius: Radius::Xs,
            fill: Some((palette.primary, 1.0)),
            stroke: None,
        }
        .draw(canvas);
        let folder_lh = TextStyle::LabelSm.line_height_px();
        Text::new(
            Rect::new(
                folder_rect.x,
                folder_rect.y + (folder_rect.height - folder_lh) / 2.0,
                folder_rect.width,
                folder_lh,
            ),
            "Open reports folder",
            TextStyle::LabelSm,
            palette.on_primary,
        )
        .centered()
        .draw(canvas, fonts);
    }

    fn draw_notice_body(
        &self,
        canvas: &mut dyn Canvas,
        fonts: &UiFonts,
        palette: &Palette,
        text: &str,
    ) {
        // One line, centred vertically, clear of the dismiss button.
        let lh = TextStyle::LabelMd.line_height_px();
        let dis_rect = self.dismiss_button_rect();
        let width = (dis_rect.x - (self.rect.x + 14.0) - 4.0).max(0.0);
        Text::new(
            Rect::new(
                self.rect.x + 14.0,
                self.rect.y + (self.rect.height - lh) / 2.0,
                width,
                lh,
            ),
            ellipsize_middle(text, NOTICE_MAX_CHARS),
            TextStyle::LabelMd,
            palette.terminal_fg,
        )
        .draw(canvas, fonts);
    }

    fn draw_dismiss_button(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
        let dis_rect = self.dismiss_button_rect();
        let icon_dim = 14.0;
        let icon_rect = Rect::new(
            dis_rect.x + (dis_rect.width - icon_dim) / 2.0,
            dis_rect.y + (dis_rect.height - icon_dim) / 2.0,
            icon_dim,
            icon_dim,
        );
        let close_icon = Icon::new(icon_rect, IconName::Close, icon_dim, palette.outline);
        // Canvas ops are infallible (a failure is deferred to the
        // frame, which then does not present), so the old "✕" text
        // fallback for a failed icon draw has no failure to react to.
        close_icon.draw(canvas, fonts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_subtitle_prefers_the_signal_name() {
        assert_eq!(
            crash_toast_subtitle(Some(1), Some("Segmentation fault: 11")),
            "Terminated by signal: Segmentation fault: 11"
        );
        assert_eq!(
            crash_toast_subtitle(None, Some("Killed: 9")),
            "Terminated by signal: Killed: 9"
        );
    }

    #[test]
    fn crash_subtitle_falls_back_to_the_exit_code() {
        // Byte-identical to the pre-mac.5a text (pixel snapshots rely on it).
        assert_eq!(
            crash_toast_subtitle(Some(1), None),
            "Process exited with code 1"
        );
        assert_eq!(
            crash_toast_subtitle(Some(101), Some("")),
            "Process exited with code 101"
        );
    }

    #[test]
    fn crash_subtitle_without_code_or_signal_is_unexpected_exit() {
        assert_eq!(
            crash_toast_subtitle(None, None),
            "Process exited unexpectedly"
        );
    }

    #[test]
    fn new_crash_stores_the_signal_in_toast_data() {
        let card_rect = Rect::new(100.0, 100.0, TOAST_WIDTH, TOAST_HEIGHT);
        let toast = ToastNotification::new_crash(
            card_rect,
            "terminal 1",
            Some(1),
            Some("Killed: 9".to_string()),
        );
        assert_eq!(
            toast.data,
            ToastData::Crash {
                exit_code: Some(1),
                signal: Some("Killed: 9".to_string()),
            }
        );
    }

    #[test]
    fn toast_card_geometry_stacks_upward() {
        let bottom_right = (800.0, 600.0);
        let card0 = toast_card_rect(bottom_right, 0);
        let card1 = toast_card_rect(bottom_right, 1);

        assert_eq!(card0.width, TOAST_WIDTH);
        assert_eq!(card0.height, TOAST_HEIGHT);
        assert_eq!(card0.right(), 800.0 - TOAST_MARGIN_X);
        assert_eq!(card0.bottom(), 600.0 - TOAST_MARGIN_Y);

        // card1 sits directly above card0
        assert!(card1.bottom() < card0.y);
        assert_eq!(card1.right(), card0.right());
    }

    #[test]
    fn toast_buttons_are_within_card_bounds() {
        let card = Rect::new(100.0, 100.0, TOAST_WIDTH, TOAST_HEIGHT);
        let rec = toast_reconnect_button_rect(card);
        let del = toast_delete_button_rect(card);
        let dis = toast_dismiss_button_rect(card);

        assert!(card.contains_rect(&rec));
        assert!(card.contains_rect(&del));
        assert!(card.contains_rect(&dis));
        assert!(rec.right() < del.x); // Reconnect and Delete don't overlap
    }

    #[test]
    fn toast_hit_test_identifies_buttons_and_card() {
        let card_rect = Rect::new(100.0, 100.0, TOAST_WIDTH, TOAST_HEIGHT);
        let toast = ToastNotification::new_crash(card_rect, "terminal 1", Some(1), None);

        let rec_center = (
            toast.reconnect_button_rect().x + 5.0,
            toast.reconnect_button_rect().y + 5.0,
        );
        assert_eq!(toast.hit_test(rec_center), Some(ToastHit::Reconnect));

        let del_center = (
            toast.delete_button_rect().x + 5.0,
            toast.delete_button_rect().y + 5.0,
        );
        assert_eq!(toast.hit_test(del_center), Some(ToastHit::Delete));

        let dis_center = (
            toast.dismiss_button_rect().x + 2.0,
            toast.dismiss_button_rect().y + 2.0,
        );
        assert_eq!(toast.hit_test(dis_center), Some(ToastHit::Dismiss));

        let card_center = (toast.rect.x + 5.0, toast.rect.y + 5.0);
        assert_eq!(toast.hit_test(card_center), Some(ToastHit::Card));
    }

    #[test]
    fn crash_toast_action_buttons_include_reconnect_and_delete() {
        let card_rect = Rect::new(100.0, 100.0, TOAST_WIDTH, TOAST_HEIGHT);
        let toast = ToastNotification::new_crash(card_rect, "terminal 1", Some(1), None);
        assert_eq!(
            toast.action_buttons(),
            &[ToastHit::Reconnect, ToastHit::Delete, ToastHit::Dismiss]
        );
    }

    #[test]
    fn completion_toast_action_buttons_are_dismiss_only() {
        let card_rect = Rect::new(100.0, 100.0, TOAST_WIDTH, TOAST_HEIGHT);
        let toast = ToastNotification::new_completion(
            card_rect,
            "terminal 1",
            Some("cargo build".to_string()),
            Some(0),
            std::time::Duration::from_secs(12),
        );
        assert_eq!(toast.action_buttons(), &[ToastHit::Dismiss]);
    }

    #[test]
    fn startup_crash_toast_action_buttons_are_open_folder_and_dismiss() {
        let card_rect = Rect::new(100.0, 100.0, TOAST_WIDTH, TOAST_HEIGHT);
        let toast = ToastNotification::new_startup_crash(card_rect, "panic in worker thread");
        assert_eq!(
            toast.action_buttons(),
            &[ToastHit::OpenFolder, ToastHit::Dismiss]
        );
    }

    #[test]
    fn startup_crash_toast_hit_test_identifies_open_folder_and_dismiss() {
        let card_rect = Rect::new(100.0, 100.0, TOAST_WIDTH, TOAST_HEIGHT);
        let toast = ToastNotification::new_startup_crash(card_rect, "panic in worker thread");

        let folder_center = (
            toast.open_folder_button_rect().x + 5.0,
            toast.open_folder_button_rect().y + 5.0,
        );
        assert_eq!(toast.hit_test(folder_center), Some(ToastHit::OpenFolder));

        let dis_center = (
            toast.dismiss_button_rect().x + 2.0,
            toast.dismiss_button_rect().y + 2.0,
        );
        assert_eq!(toast.hit_test(dis_center), Some(ToastHit::Dismiss));
    }

    #[test]
    fn startup_crash_toast_open_folder_button_is_within_card_bounds() {
        let card = Rect::new(100.0, 100.0, TOAST_WIDTH, TOAST_HEIGHT);
        let folder = toast_open_folder_button_rect(card);
        assert!(card.contains_rect(&folder));
    }

    #[test]
    fn the_completion_toast_leads_with_a_dot() {
        use noriba_render::{DrawCmd, FakeFontLoader, Paint};
        use std::rc::Rc;
        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let palette = Palette::for_theme(noriba_config::AppTheme::default());
        let rect = Rect::new(100.0, 100.0, TOAST_WIDTH, TOAST_HEIGHT);
        for (code, dot) in [(Some(0), StatusDot::Done), (Some(1), StatusDot::Failed)] {
            let toast = ToastNotification::new_completion(
                rect,
                "build",
                Some("cargo test".into()),
                code,
                std::time::Duration::from_secs(3),
            );
            let mut c = noriba_render::RecordingCanvas::new(1.0);
            toast.draw(&mut c, &fonts, &palette);
            let want = dot.color(&palette, DotSurface::Panel).with_alpha(1.0);
            let disc = c.cmds.iter().any(|cmd| match cmd {
                DrawCmd::FillRoundedRect {
                    bounds,
                    paint: Paint::Solid(color),
                    ..
                } => (bounds.right - bounds.left - STATUS_DOT_PX).abs() < 0.01 && *color == want,
                _ => false,
            });
            assert!(disc, "no {dot:?} disc");
            let title = c.cmds.iter().find_map(|cmd| match cmd {
                DrawCmd::Text { text, bounds, .. } if bounds.top < rect.y + 12.0 => {
                    Some(text.clone())
                }
                _ => None,
            });
            assert_eq!(title.as_deref(), Some("build"));
        }
    }

    #[test]
    fn notice_toast_has_only_a_dismiss_button() {
        let card_rect = Rect::new(100.0, 100.0, TOAST_WIDTH, TOAST_HEIGHT);
        let toast = ToastNotification::new_notice(card_rect, "File not found: a.md");
        assert_eq!(toast.action_buttons(), &[ToastHit::Dismiss]);
        let dis = (
            toast.dismiss_button_rect().x + 2.0,
            toast.dismiss_button_rect().y + 2.0,
        );
        assert_eq!(toast.hit_test(dis), Some(ToastHit::Dismiss));
        let rec = (
            toast.reconnect_button_rect().x + 5.0,
            toast.reconnect_button_rect().y + 5.0,
        );
        assert_eq!(toast.hit_test(rec), Some(ToastHit::Card));
    }

    #[test]
    fn ellipsize_middle_keeps_both_ends() {
        assert_eq!(ellipsize_middle("short", 10), "short");
        let out = ellipsize_middle("File not found: C:/a/very/long/path/to/notes.md", 20);
        assert_eq!(out.chars().count(), 20);
        assert!(out.starts_with("File not "));
        assert!(out.ends_with("notes.md"));
        assert!(out.contains('…'));
        // Multibyte-safe.
        assert_eq!(
            ellipsize_middle("日本語のファイル名です", 6)
                .chars()
                .count(),
            6
        );
    }

    #[test]
    fn completion_toast_hit_test_ignores_reconnect_and_delete_areas() {
        let card_rect = Rect::new(100.0, 100.0, TOAST_WIDTH, TOAST_HEIGHT);
        let toast = ToastNotification::new_completion(
            card_rect,
            "terminal 1",
            Some("cargo build".to_string()),
            Some(0),
            std::time::Duration::from_secs(12),
        );

        // The v0.4.2 Reconnect/Delete geometry still exists but is not a
        // hit-testable action for a Completion card — it falls through to
        // Card (still inside the card body).
        let rec_center = (
            toast.reconnect_button_rect().x + 5.0,
            toast.reconnect_button_rect().y + 5.0,
        );
        assert_eq!(toast.hit_test(rec_center), Some(ToastHit::Card));

        let dis_center = (
            toast.dismiss_button_rect().x + 2.0,
            toast.dismiss_button_rect().y + 2.0,
        );
        assert_eq!(toast.hit_test(dis_center), Some(ToastHit::Dismiss));
    }
}
