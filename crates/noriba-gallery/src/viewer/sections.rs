//! Layout of the primitives showcase for the gallery viewer.
//!
//! Each section is rendered as: a caption Text at the top-left, then
//! the primitive samples arranged in a row. Sections are stacked
//! vertically with `SECTION_GAP` between them.

#![cfg(target_os = "windows")]

use crate::fonts::LegacyFontLoader;
use crate::legacy::legacy_ctx;
use crate::primitives::{
    DrawError, ElevationShadow, FocusRing, Icon, IconName, Rect, RoundedRect, StrokeSpec, Text,
};
use crate::tokens::{Elevation, Palette, Radius, TextStyle};
use crate::ui_fonts::UiFonts;
use noriba_render::Canvas;
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

pub(crate) const CANVAS_PAD_X: f32 = 32.0;
pub(crate) const SECTION_GAP: f32 = 32.0;
pub(crate) const CAPTION_HEIGHT: f32 = 32.0;
const SAMPLE_ROW_HEIGHT: f32 = 100.0;

/// Total height of the primitives page in device pixels. `Viewer` uses
/// this to clamp scroll_y so the user can't scroll into empty space.
pub fn calculate_total_height() -> f32 {
    // 5 sections (Text, RoundedRect, Icon, ElevationShadow, FocusRing)
    // + 1 page header + trailing margin.
    let header = 60.0;
    let sections = 5;
    header + (CAPTION_HEIGHT + SAMPLE_ROW_HEIGHT + SECTION_GAP) * sections as f32 + 40.0
}

/// Render every primitive section starting at `top_y` on the canvas
/// (which the caller has already offset by -scroll_y_dip).
///
/// `elevation_shadows` must be pre-baked (via `ElevationShadow::new_baked`)
/// *before* `begin_draw` — baking swaps the shared device context's
/// render target and must not run mid-frame. See `ElevationShadow::new_baked`.
pub fn draw_primitives_page(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    elevation_shadows: &[ElevationShadow],
    canvas_width: f32,
    top_y: f32,
) {
    let ctx = legacy_ctx(canvas);
    // Every primitive still draws through the legacy D2D hatch.
    let fonts = fonts.legacy();
    let mut y = top_y + 20.0;

    // Page header.
    let _ = Text::new(
        Rect::new(CANVAS_PAD_X, y, canvas_width - CANVAS_PAD_X * 2.0, 40.0),
        "Primitives (P1)",
        TextStyle::HeadlineMd,
        palette.on_surface,
    )
    .draw(&ctx, fonts);
    y += 60.0;

    // ── Section 1: Text ──
    let _ = draw_caption(
        &ctx,
        fonts,
        palette,
        y,
        "Text — Plus Jakarta Sans / JetBrains Mono",
    );
    y += CAPTION_HEIGHT;
    let _ = draw_text_samples(&ctx, fonts, palette, y);
    y += SAMPLE_ROW_HEIGHT + SECTION_GAP;

    // ── Section 2: RoundedRect ──
    let _ = draw_caption(
        &ctx,
        fonts,
        palette,
        y,
        "RoundedRect — pill / card / stroke variants",
    );
    y += CAPTION_HEIGHT;
    let _ = draw_rounded_rect_samples(&ctx, palette, y);
    y += SAMPLE_ROW_HEIGHT + SECTION_GAP;

    // ── Section 3: Icon ──
    let _ = draw_caption(&ctx, fonts, palette, y, "Icon — Material Symbols Rounded");
    y += CAPTION_HEIGHT;
    let _ = draw_icon_samples(&ctx, fonts, palette, y);
    y += SAMPLE_ROW_HEIGHT + SECTION_GAP;

    // ── Section 4: ElevationShadow ──
    let _ = draw_caption(
        &ctx,
        fonts,
        palette,
        y,
        "ElevationShadow — Level1 / Level2 / TerminalGlow",
    );
    y += CAPTION_HEIGHT;
    let _ = draw_elevation_samples(&ctx, elevation_shadows, palette, y);
    y += SAMPLE_ROW_HEIGHT + SECTION_GAP;

    // ── Section 5: FocusRing ──
    let _ = draw_caption(
        &ctx,
        fonts,
        palette,
        y,
        "FocusRing — 1.5px teal border + 4px halo",
    );
    y += CAPTION_HEIGHT;
    let _ = draw_focus_ring_samples(&ctx, palette, y);

    let _ = y; // suppress unused_variable if new sections are appended below
}

pub(crate) fn draw_caption(
    ctx: &ID2D1DeviceContext,
    fonts: &LegacyFontLoader,
    palette: &Palette,
    y: f32,
    text: &str,
) -> Result<(), DrawError> {
    Text::new(
        Rect::new(CANVAS_PAD_X, y, 1200.0, CAPTION_HEIGHT),
        text,
        TextStyle::HeadlineSm,
        palette.on_surface_variant,
    )
    .draw(ctx, fonts)
}

fn draw_text_samples(
    ctx: &ID2D1DeviceContext,
    fonts: &LegacyFontLoader,
    palette: &Palette,
    y: f32,
) -> Result<(), DrawError> {
    let styles = [
        ("HeadlineMd 22/600", TextStyle::HeadlineMd),
        ("HeadlineSm 18/600", TextStyle::HeadlineSm),
        ("BodyMd 14/400", TextStyle::BodyMd),
        ("LabelLg 13/600 mono", TextStyle::LabelLg),
        ("CodeBody 13/400 mono", TextStyle::CodeBody),
    ];
    let mut x = CANVAS_PAD_X;
    for (label, style) in styles {
        Text::new(
            Rect::new(x, y, 232.0, 40.0),
            label,
            style,
            palette.on_surface,
        )
        .draw(ctx, fonts)?;
        x += 242.0;
    }
    Ok(())
}

fn draw_rounded_rect_samples(
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    y: f32,
) -> Result<(), DrawError> {
    // Pill button-like.
    RoundedRect {
        rect: Rect::new(CANVAS_PAD_X, y + 20.0, 160.0, 40.0),
        radius: Radius::Full,
        fill: Some((palette.primary_teal, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    // Default card.
    RoundedRect {
        rect: Rect::new(CANVAS_PAD_X + 200.0, y, 200.0, 90.0),
        radius: Radius::Default,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    // Md card in mint subtle.
    RoundedRect {
        rect: Rect::new(CANVAS_PAD_X + 430.0, y, 220.0, 90.0),
        radius: Radius::Md,
        fill: Some((palette.surface_mint_subtle, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    // Sm badge-ish pill.
    RoundedRect {
        rect: Rect::new(CANVAS_PAD_X + 680.0, y + 30.0, 60.0, 24.0),
        radius: Radius::Full,
        fill: Some((palette.secondary_sky_soft, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    Ok(())
}

fn draw_icon_samples(
    ctx: &ID2D1DeviceContext,
    fonts: &LegacyFontLoader,
    palette: &Palette,
    y: f32,
) -> Result<(), DrawError> {
    let icons = [
        IconName::Add,
        IconName::Edit,
        IconName::Delete,
        IconName::Close,
        IconName::ChevronLeft,
        IconName::ChevronRight,
        IconName::ChevronDown,
        IconName::Terminal,
        IconName::Bell,
    ];
    let mut x = CANVAS_PAD_X;
    for name in icons {
        Icon::new(
            Rect::new(x, y + 20.0, 40.0, 40.0),
            name,
            24.0,
            palette.on_surface,
        )
        .draw(ctx, fonts)?;
        x += 56.0;
    }
    Ok(())
}

fn draw_elevation_samples(
    ctx: &ID2D1DeviceContext,
    elevation_shadows: &[ElevationShadow],
    palette: &Palette,
    y: f32,
) -> Result<(), DrawError> {
    let xs = [CANVAS_PAD_X, CANVAS_PAD_X + 220.0, CANVAS_PAD_X + 440.0];
    for (shadow, x) in elevation_shadows.iter().zip(xs) {
        let card_rect = Rect::new(x, y + 15.0, 180.0, 70.0);
        shadow.draw(ctx, card_rect)?;
        let level = shadow.level;
        let card_fill = if level == Elevation::TerminalGlow {
            (palette.terminal_bg, 1.0)
        } else {
            (palette.surface_card, 1.0)
        };
        RoundedRect {
            rect: card_rect,
            radius: Radius::Default,
            fill: Some(card_fill),
            stroke: if level == Elevation::TerminalGlow {
                Some(StrokeSpec {
                    color: palette.terminal_border,
                    alpha: 1.0,
                    width_px: 1.0,
                })
            } else {
                None
            },
        }
        .draw(ctx)?;
    }
    Ok(())
}

fn draw_focus_ring_samples(
    ctx: &ID2D1DeviceContext,
    palette: &Palette,
    y: f32,
) -> Result<(), DrawError> {
    // Draw two host RoundedRects (pill and card) then a FocusRing on
    // each so the viewer sees the ring on the actual widget shape.
    let pill_rect = Rect::new(CANVAS_PAD_X + 20.0, y + 30.0, 160.0, 40.0);
    RoundedRect {
        rect: pill_rect,
        radius: Radius::Full,
        fill: Some((palette.surface_card, 1.0)),
        stroke: Some(StrokeSpec {
            color: palette.outline_variant,
            alpha: 1.0,
            width_px: 1.0,
        }),
    }
    .draw(ctx)?;
    FocusRing::new(pill_rect, Radius::Full).draw(ctx, palette)?;

    let card_rect = Rect::new(CANVAS_PAD_X + 240.0, y + 10.0, 200.0, 80.0);
    RoundedRect {
        rect: card_rect,
        radius: Radius::Default,
        fill: Some((palette.surface_card, 1.0)),
        stroke: None,
    }
    .draw(ctx)?;
    FocusRing::new(card_rect, Radius::Default).draw(ctx, palette)?;
    Ok(())
}
