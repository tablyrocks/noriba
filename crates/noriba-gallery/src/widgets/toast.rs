//! Toast notification widget for session crash recovery (v0.4.2).
//!
//! Provides toast card layout, button bounds, hit testing, and Direct2D
//! rendering for abnormal session terminations.

use crate::primitives::Rect;

pub const TOAST_WIDTH: f32 = 320.0;
pub const TOAST_HEIGHT: f32 = 88.0;
pub const TOAST_MARGIN_X: f32 = 16.0;
pub const TOAST_MARGIN_Y: f32 = 16.0;
pub const TOAST_GAP: f32 = 8.0;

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
    StartupCrash {
        summary: String,
    },
}

#[derive(Debug, Clone)]
pub struct ToastNotification {
    pub rect: Rect,
    pub terminal_name: String,
    pub data: ToastData,
}

impl ToastNotification {
    pub fn new_crash(rect: Rect, terminal_name: impl Into<String>, exit_code: Option<u32>) -> Self {
        Self {
            rect,
            terminal_name: terminal_name.into(),
            data: ToastData::Crash { exit_code },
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

    /// Which action buttons this card's layout draws (and hit-tests),
    /// beyond the card body itself. `Crash` gets the full v0.4.2 CTA
    /// row; `Completion` gets only the `[✕]` dismiss button; `StartupCrash`
    /// gets `[Open reports folder]` + `[✕]`.
    pub fn action_buttons(&self) -> &'static [ToastHit] {
        match self.data {
            ToastData::Crash { .. } => &[ToastHit::Reconnect, ToastHit::Delete, ToastHit::Dismiss],
            ToastData::Completion { .. } => &[ToastHit::Dismiss],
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

/// Truncates `s` to at most `max_chars` characters, appending `…` when
/// truncated. Multibyte-safe (counts chars, not bytes).
#[cfg(target_os = "windows")]
fn truncate_head(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::legacy::{legacy, legacy_ctx};
    use crate::primitives::{ElevationShadow, Icon, IconName, RoundedRect, StrokeSpec, Text};
    use crate::tokens::{Palette, Radius, Rgb, TextStyle};
    use crate::ui_fonts::UiFonts;
    use crate::widgets::preview_card::{STATUS_FAILED_COLOR, STATUS_SUCCESS_COLOR};
    use noriba_render::Canvas;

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
            let ctx = legacy_ctx(canvas);
            if let Some(shadow) = shadow {
                legacy(canvas, shadow.draw(&ctx, self.rect));
            }

            // Card background and subtle border — shared by both layouts.
            legacy(
                canvas,
                RoundedRect {
                    rect: self.rect,
                    radius: Radius::Sm,
                    fill: Some((palette.surface_card, 1.0)),
                    stroke: Some(StrokeSpec {
                        color: palette.outline_variant,
                        alpha: 1.0,
                        width_px: 1.0,
                    }),
                }
                .draw(&ctx),
            );

            match &self.data {
                ToastData::Crash { exit_code } => {
                    self.draw_crash_body(canvas, fonts, palette, *exit_code)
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
            }

            self.draw_dismiss_button(canvas, fonts, palette)
        }

        fn draw_crash_body(
            &self,
            canvas: &mut dyn Canvas,
            fonts: &UiFonts,
            palette: &Palette,
            exit_code: Option<u32>,
        ) {
            let ctx = legacy_ctx(canvas);
            // 1) Warning icon / title text
            let title = format!("⚠ {}", self.terminal_name);
            let title_lh = TextStyle::LabelMd.line_height_px();
            let dis_rect = self.dismiss_button_rect();
            let title_width = (dis_rect.x - (self.rect.x + 14.0) - 4.0).max(0.0);
            legacy(
                canvas,
                Text::new(
                    Rect::new(
                        self.rect.x + 14.0,
                        self.rect.y + 10.0,
                        title_width,
                        title_lh,
                    ),
                    title,
                    TextStyle::LabelMd,
                    palette.terminal_fg,
                )
                .draw(&ctx, fonts.legacy()),
            );

            // 2) Subtitle text
            let subtitle = match exit_code {
                Some(code) => format!("Process exited with code {code}"),
                None => "Process exited unexpectedly".to_string(),
            };
            let sub_lh = TextStyle::LabelXs.line_height_px();
            legacy(
                canvas,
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
                .draw(&ctx, fonts.legacy()),
            );

            // 3) [ Reconnect ] button
            let rec_rect = self.reconnect_button_rect();
            legacy(
                canvas,
                RoundedRect {
                    rect: rec_rect,
                    radius: Radius::Xs,
                    fill: Some((palette.primary_teal, 1.0)),
                    stroke: None,
                }
                .draw(&ctx),
            );
            let rec_lh = TextStyle::LabelSm.line_height_px();
            legacy(
                canvas,
                Text::new(
                    Rect::new(
                        rec_rect.x,
                        rec_rect.y + (rec_rect.height - rec_lh) / 2.0,
                        rec_rect.width,
                        rec_lh,
                    ),
                    "Reconnect",
                    TextStyle::LabelSm,
                    Rgb::new(255, 255, 255),
                )
                .centered()
                .draw(&ctx, fonts.legacy()),
            );

            // 4) [ Delete ] button
            let del_rect = self.delete_button_rect();
            legacy(
                canvas,
                RoundedRect {
                    rect: del_rect,
                    radius: Radius::Xs,
                    fill: Some((palette.surface_card, 1.0)),
                    stroke: Some(StrokeSpec {
                        color: palette.outline_variant,
                        alpha: 1.0,
                        width_px: 1.0,
                    }),
                }
                .draw(&ctx),
            );
            let del_lh = TextStyle::LabelSm.line_height_px();
            legacy(
                canvas,
                Text::new(
                    Rect::new(
                        del_rect.x,
                        del_rect.y + (del_rect.height - del_lh) / 2.0,
                        del_rect.width,
                        del_lh,
                    ),
                    "Delete",
                    TextStyle::LabelSm,
                    Rgb::new(239, 68, 68),
                )
                .centered()
                .draw(&ctx, fonts.legacy()),
            );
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
            let ctx = legacy_ctx(canvas);
            let (glyph, color) = match exit_code {
                Some(0) | None => ("✓", STATUS_SUCCESS_COLOR),
                Some(_) => ("❌", STATUS_FAILED_COLOR),
            };
            let (r, g, b, _) = color;

            // 1) Status glyph + terminal name header
            let title = format!("{glyph} {}", self.terminal_name);
            let title_lh = TextStyle::LabelMd.line_height_px();
            let dis_rect = self.dismiss_button_rect();
            let title_width = (dis_rect.x - (self.rect.x + 14.0) - 4.0).max(0.0);
            legacy(
                canvas,
                Text::new(
                    Rect::new(
                        self.rect.x + 14.0,
                        self.rect.y + 10.0,
                        title_width,
                        title_lh,
                    ),
                    title,
                    TextStyle::LabelMd,
                    Rgb::new(r, g, b),
                )
                .draw(&ctx, fonts.legacy()),
            );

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
            legacy(
                canvas,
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
                .draw(&ctx, fonts.legacy()),
            );
        }

        fn draw_startup_crash_body(
            &self,
            canvas: &mut dyn Canvas,
            fonts: &UiFonts,
            palette: &Palette,
            summary: &str,
        ) {
            let ctx = legacy_ctx(canvas);
            // 1) Warning icon / title text
            let title = "⚠ Previous session crashed";
            let title_lh = TextStyle::LabelMd.line_height_px();
            let dis_rect = self.dismiss_button_rect();
            let title_width = (dis_rect.x - (self.rect.x + 14.0) - 4.0).max(0.0);
            legacy(
                canvas,
                Text::new(
                    Rect::new(
                        self.rect.x + 14.0,
                        self.rect.y + 10.0,
                        title_width,
                        title_lh,
                    ),
                    title,
                    TextStyle::LabelMd,
                    palette.terminal_fg,
                )
                .draw(&ctx, fonts.legacy()),
            );

            // 2) Summary text (already truncated to 60 chars by the caller)
            let sub_lh = TextStyle::LabelXs.line_height_px();
            legacy(
                canvas,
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
                .draw(&ctx, fonts.legacy()),
            );

            // 3) [ Open reports folder ] button
            let folder_rect = self.open_folder_button_rect();
            legacy(
                canvas,
                RoundedRect {
                    rect: folder_rect,
                    radius: Radius::Xs,
                    fill: Some((palette.primary_teal, 1.0)),
                    stroke: None,
                }
                .draw(&ctx),
            );
            let folder_lh = TextStyle::LabelSm.line_height_px();
            legacy(
                canvas,
                Text::new(
                    Rect::new(
                        folder_rect.x,
                        folder_rect.y + (folder_rect.height - folder_lh) / 2.0,
                        folder_rect.width,
                        folder_lh,
                    ),
                    "Open reports folder",
                    TextStyle::LabelSm,
                    Rgb::new(255, 255, 255),
                )
                .centered()
                .draw(&ctx, fonts.legacy()),
            );
        }

        fn draw_dismiss_button(&self, canvas: &mut dyn Canvas, fonts: &UiFonts, palette: &Palette) {
            let ctx = legacy_ctx(canvas);
            let dis_rect = self.dismiss_button_rect();
            let icon_dim = 14.0;
            let icon_rect = Rect::new(
                dis_rect.x + (dis_rect.width - icon_dim) / 2.0,
                dis_rect.y + (dis_rect.height - icon_dim) / 2.0,
                icon_dim,
                icon_dim,
            );
            let close_icon = Icon::new(icon_rect, IconName::Close, icon_dim, palette.outline);
            // A failed icon draw is not an error here: it falls back to a
            // plain "✕" glyph, exactly as before.
            if close_icon.draw(&ctx, fonts.legacy()).is_err() {
                let dis_lh = TextStyle::LabelSm.line_height_px();
                legacy(
                    canvas,
                    Text::new(
                        Rect::new(
                            dis_rect.x,
                            dis_rect.y + (dis_rect.height - dis_lh) / 2.0,
                            dis_rect.width,
                            dis_lh,
                        ),
                        "✕",
                        TextStyle::LabelSm,
                        palette.outline,
                    )
                    .centered()
                    .draw(&ctx, fonts.legacy()),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let toast = ToastNotification::new_crash(card_rect, "terminal 1", Some(1));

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
        let toast = ToastNotification::new_crash(card_rect, "terminal 1", Some(1));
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
