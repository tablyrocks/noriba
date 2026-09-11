//! Scaled terminal grid renderer (spec §3.2 #9) plus the canned grid the
//! gallery feeds it.
//!
//! spec §3.2 says to reuse `noriba_render::Renderer::draw_grid` under a
//! scale transform, but that type owns its own device and swapchain and
//! presents inside `draw()`, so it cannot nest inside the gallery's
//! frame. P2 keeps the mechanic (a `SetTransform` scale) and issues the
//! cell loop itself against the shared device context.

use crate::primitives::Rect;
use noriba_terminal::{Cell, Color, Row};

// `resolve_fg` (below) is pure but its only consumers are `mod tests` and
// the Windows-only `draw` impl in `win_impl`; gate its imports the same
// way so they don't trip `unused_imports` on a non-Windows, non-test build.
#[cfg(any(test, target_os = "windows"))]
use crate::tokens::{Palette, Rgb};

/// A fixed, hand-written grid used as preview/main-terminal content in
/// the gallery. Real grids arrive from `noriba_terminal::Terminal` in P3.
#[derive(Debug, Clone)]
pub struct FakeGridSample {
    rows: Vec<Row>,
    cols: u16,
}

impl FakeGridSample {
    /// Build a grid from `(text, fg)` lines. Text longer than `cols` is
    /// truncated; shorter lines keep their trailing blanks.
    pub fn from_lines(cols: u16, lines: &[(&str, Color)]) -> Self {
        let rows = lines
            .iter()
            .map(|(text, fg)| {
                let mut row = Row::blank(cols);
                for (index, ch) in text.chars().take(cols as usize).enumerate() {
                    row.cells[index] = Cell {
                        ch,
                        fg: *fg,
                        ..Cell::default()
                    };
                }
                row
            })
            .collect();
        Self { rows, cols }
    }

    /// The dev-server transcript from the mockup's active preview card.
    pub fn dev_server() -> Self {
        Self::from_lines(
            72,
            &[
                (
                    "- ready started server on 0.0.0.0:3000",
                    Color::Rgb(0x2D, 0xD4, 0xBF),
                ),
                ("- info loaded env from .env.local", Color::Default),
                ("- event compiled client in 412ms", Color::Default),
                ("GET /api/v1/cart 200 (18ms)", Color::Rgb(0x7D, 0xD3, 0xFC)),
                (
                    "GET /api/user/session 200 (19ms)",
                    Color::Rgb(0x7D, 0xD3, 0xFC),
                ),
                ("- event compiled /checkout in 218 ms", Color::Default),
                ("[webpack] fast refresh enabled", Color::Indexed(8)),
                ("$ git diff --stat", Color::Rgb(0xFF, 0xFF, 0xFF)),
            ],
        )
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn cols(&self) -> u16 {
        self.cols
    }

    pub fn line_count(&self) -> usize {
        self.rows.len()
    }
}

/// Draws a `FakeGridSample` into `rect`, scaled by `scale`.
#[derive(Debug, Clone, Copy)]
pub struct ScaledTerminalRenderer {
    pub rect: Rect,
    /// 1.0 = full size (MainTerminalContainer), ~0.45 = preview card.
    pub scale: f32,
    pub cell_w_px: f32,
    pub cell_h_px: f32,
}

impl ScaledTerminalRenderer {
    /// JetBrains Mono at `TextStyle::CodeBody` (13px): advance is
    /// 13 * 0.60, line box is the token's 22px line-height.
    pub const CELL_W_PX: f32 = 7.8;
    pub const CELL_H_PX: f32 = 22.0;
    /// Inset between the rect edge and the first cell.
    pub const PAD_PX: f32 = 8.0;

    pub fn new(rect: Rect, scale: f32) -> Self {
        Self {
            rect,
            scale: scale.max(0.01),
            cell_w_px: Self::CELL_W_PX,
            cell_h_px: Self::CELL_H_PX,
        }
    }

    /// How many columns fit in `rect` at the current scale.
    pub fn visible_cols(&self) -> u16 {
        let usable = (self.rect.width - Self::PAD_PX * 2.0).max(0.0);
        (usable / (self.cell_w_px * self.scale)).floor().max(0.0) as u16
    }

    /// How many rows fit in `rect` at the current scale.
    pub fn visible_rows(&self) -> u16 {
        let usable = (self.rect.height - Self::PAD_PX * 2.0).max(0.0);
        (usable / (self.cell_h_px * self.scale)).floor().max(0.0) as u16
    }
}

/// Map a terminal cell colour onto the palette. The gallery sample
/// only uses `Rgb`, `Default`, and a couple of `Indexed` values; the
/// 256-colour cube is a P3 concern (`noriba-render` already owns a
/// full palette for the real renderer).
///
/// Pure — no D2D type touches this — but its only callers are `mod tests`
/// and the Windows-only `draw` impl in `win_impl`, so it is compiled only
/// where one of those exists; otherwise it is dead code under `-D warnings`.
#[cfg(any(test, target_os = "windows"))]
fn resolve_fg(color: Color, palette: &Palette) -> Rgb {
    match color {
        Color::Rgb(r, g, b) => Rgb::new(r, g, b),
        Color::Indexed(index) => match index {
            1 | 9 => palette.syntax_rose,
            2 | 10 => palette.syntax_mint,
            3 | 11 => palette.syntax_amber,
            4 | 12 => palette.syntax_sky,
            6 | 14 => palette.syntax_cyan,
            _ => palette.terminal_fg,
        },
        Color::Default => palette.terminal_fg,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_lines_truncates_to_the_column_count() {
        let s = FakeGridSample::from_lines(4, &[("abcdefg", Color::Default)]);
        assert_eq!(s.cols(), 4);
        assert_eq!(s.rows()[0].len(), 4);
        let text: String = s.rows()[0].cells.iter().map(|c| c.ch).collect();
        assert_eq!(text, "abcd");
    }

    #[test]
    fn from_lines_pads_short_lines_with_blanks() {
        let s = FakeGridSample::from_lines(6, &[("ab", Color::Default)]);
        let text: String = s.rows()[0].cells.iter().map(|c| c.ch).collect();
        assert_eq!(text, "ab    ");
    }

    #[test]
    fn from_lines_keeps_the_per_line_foreground() {
        let teal = Color::Rgb(0x2D, 0xD4, 0xBF);
        let s = FakeGridSample::from_lines(4, &[("ok", teal)]);
        assert_eq!(s.rows()[0].cells[0].fg, teal);
        // Untouched trailing cells keep the terminal default.
        assert_eq!(s.rows()[0].cells[3].fg, Color::Default);
    }

    #[test]
    fn dev_server_sample_has_eight_lines() {
        assert_eq!(FakeGridSample::dev_server().line_count(), 8);
    }

    #[test]
    fn halving_the_scale_roughly_doubles_the_visible_grid() {
        let full = ScaledTerminalRenderer::new(Rect::new(0.0, 0.0, 800.0, 440.0), 1.0);
        let half = ScaledTerminalRenderer::new(Rect::new(0.0, 0.0, 800.0, 440.0), 0.5);
        assert!(half.visible_cols() >= full.visible_cols() * 2);
        assert!(half.visible_rows() >= full.visible_rows() * 2);
    }

    #[test]
    fn a_rect_smaller_than_its_padding_shows_nothing() {
        let tiny = ScaledTerminalRenderer::new(Rect::new(0.0, 0.0, 4.0, 4.0), 1.0);
        assert_eq!(tiny.visible_cols(), 0);
        assert_eq!(tiny.visible_rows(), 0);
    }

    #[test]
    fn scale_is_clamped_away_from_zero() {
        assert!(ScaledTerminalRenderer::new(Rect::new(0.0, 0.0, 10.0, 10.0), 0.0).scale > 0.0);
    }

    #[test]
    fn resolve_fg_rgb_round_trips_the_channel_values() {
        let palette = Palette::mint_and_sky_studio_light();
        assert_eq!(
            resolve_fg(Color::Rgb(0x12, 0x34, 0x56), &palette),
            Rgb::new(0x12, 0x34, 0x56)
        );
    }

    #[test]
    fn resolve_fg_default_is_the_terminal_fg_token() {
        let palette = Palette::mint_and_sky_studio_light();
        assert_eq!(resolve_fg(Color::Default, &palette), palette.terminal_fg);
    }

    #[test]
    fn resolve_fg_a_mapped_index_differs_from_default() {
        let palette = Palette::mint_and_sky_studio_light();
        assert_ne!(
            resolve_fg(Color::Indexed(2), &palette),
            resolve_fg(Color::Default, &palette)
        );
    }

    #[test]
    fn resolve_fg_an_unmapped_index_falls_back_to_terminal_fg() {
        let palette = Palette::mint_and_sky_studio_light();
        assert_eq!(
            resolve_fg(Color::Indexed(200), &palette),
            palette.terminal_fg
        );
    }
}

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use crate::fonts::FontLoader;
    use crate::primitives::{DrawError, Text};
    use crate::tokens::TextStyle;
    use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
    use windows::Win32::Graphics::Direct2D::{
        D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, ID2D1DeviceContext,
    };
    use windows_numerics::Matrix3x2;

    fn to_d2d_color(rgb: Rgb, alpha: f32) -> D2D1_COLOR_F {
        let [r, g, b, a] = rgb.to_rgba_f32(alpha);
        D2D1_COLOR_F { r, g, b, a }
    }

    impl ScaledTerminalRenderer {
        pub fn draw(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            sample: &FakeGridSample,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            let clip = D2D_RECT_F {
                left: self.rect.x,
                top: self.rect.y,
                right: self.rect.right(),
                bottom: self.rect.bottom(),
            };
            // PushAxisAlignedClip / PopAxisAlignedClip / SetTransform /
            // FillRectangle all return `()` via Deref — no `?` on any of
            // them.
            // Mint the brush BEFORE pushing the clip. A `?` between push
            // and pop would return with the clip still stacked on the
            // shared context and corrupt every later draw in the frame.
            let bg = unsafe {
                ctx.CreateSolidColorBrush(&to_d2d_color(palette.terminal_bg, 1.0), None)
                    .map_err(|e| DrawError::D2d(format!("terminal bg brush: {e}")))?
            };
            unsafe {
                ctx.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                ctx.FillRectangle(&clip, &bg);
            }

            // Local (unscaled) grid coordinates map to the screen via
            // scale-then-translate: world = origin + scale * local.
            let origin_x = self.rect.x + Self::PAD_PX;
            let origin_y = self.rect.y + Self::PAD_PX;
            let transform = Matrix3x2::scale(self.scale, self.scale)
                * Matrix3x2::translation(origin_x, origin_y);
            unsafe { ctx.SetTransform(&transform) };

            let result = self.draw_cells(ctx, fonts, palette, sample, dpi_scale);

            unsafe {
                ctx.SetTransform(&Matrix3x2::identity());
                ctx.PopAxisAlignedClip();
            }
            result
        }

        /// Emits one `Text` per run of consecutive cells sharing a
        /// foreground colour — far fewer DrawText calls than per-cell,
        /// and the monospace advance keeps the runs aligned.
        fn draw_cells(
            &self,
            ctx: &ID2D1DeviceContext,
            fonts: &FontLoader,
            palette: &Palette,
            sample: &FakeGridSample,
            dpi_scale: f32,
        ) -> Result<(), DrawError> {
            let max_rows = (self.visible_rows() as usize).min(sample.line_count());
            let max_cols = (self.visible_cols() as usize).min(sample.cols() as usize);

            // `Cell::attrs` (bold / italic / underline / reverse) is
            // ignored here — SGR-faithful rendering is what the real
            // `noriba-render::Renderer` is for; the gallery only needs
            // legible colour runs.
            for (row_index, row) in sample.rows().iter().take(max_rows).enumerate() {
                let y = row_index as f32 * self.cell_h_px;
                let mut col = 0usize;
                while col < max_cols {
                    let fg = row.cells[col].fg;
                    let start = col;
                    let mut run = String::new();
                    while col < max_cols && row.cells[col].fg == fg {
                        run.push(row.cells[col].ch);
                        col += 1;
                    }
                    if run.trim().is_empty() {
                        continue;
                    }
                    let width = (col - start) as f32 * self.cell_w_px;
                    Text::new(
                        Rect::new(start as f32 * self.cell_w_px, y, width, self.cell_h_px),
                        run,
                        TextStyle::CodeBody,
                        resolve_fg(fg, palette),
                    )
                    .draw(ctx, fonts, dpi_scale)?;
                }
            }
            Ok(())
        }
    }
}
