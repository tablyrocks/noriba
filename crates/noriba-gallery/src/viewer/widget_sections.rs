//! The Widgets showcase page (spec §3.3). Stacked below the primitives
//! page on the same scrolling canvas.
//!
//! Every widget is drawn as one static snapshot per interesting state —
//! P2 has no mouse routing, so nothing here reacts to the pointer. The
//! point is pixel comparison against the Mint & Sky Studio mockup.

#![cfg(target_os = "windows")]

use crate::fonts::FontLoader;
use crate::primitives::{DrawError, ElevationShadow, IconName, InteractionState, Rect, Text};
use crate::tokens::{Palette, TextStyle};
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
use crate::widgets::{
    Badge, FakeGridSample, IconButton, IconButtonSize, IconButtonVariant, MainTerminalContainer,
    PillButton, PillButtonVariant, PreviewCard, PreviewCarousel, ProjectHeader, ProjectNode,
    ScaledTerminalRenderer, Sidebar, SidebarHeader, Splitter, SplitterDragState, TerminalListItem,
};
use windows::Win32::Graphics::Direct2D::ID2D1DeviceContext;

/// Every state a button-like widget is shown in, left to right.
const STATES: [InteractionState; 6] = [
    InteractionState::Idle,
    InteractionState::Hover,
    InteractionState::Pressed,
    InteractionState::Focused,
    InteractionState::Active,
    InteractionState::Disabled,
];

const BUTTON_ROW_H: f32 = 56.0;
const SIDEBAR_SAMPLE_H: f32 = 380.0;
const MAIN_TERMINAL_SAMPLE_H: f32 = 320.0;

/// Height of the widgets page. Hand-maintained alongside
/// `draw_widgets_page` — if you add a section, add its height here or
/// the canvas will clamp scrolling before the last section.
pub fn calculate_total_height() -> f32 {
    let header = 60.0;
    let buttons = CAPTION_HEIGHT + BUTTON_ROW_H * 3.0 + SECTION_GAP // PillButton
        + CAPTION_HEIGHT + BUTTON_ROW_H * 2.0 + SECTION_GAP          // IconButton
        + CAPTION_HEIGHT + BUTTON_ROW_H + SECTION_GAP; // Badge
    let sidebar = CAPTION_HEIGHT + SidebarHeader::HEIGHT_PX + SECTION_GAP
        + CAPTION_HEIGHT + BUTTON_ROW_H + SECTION_GAP                 // TerminalListItem
        + CAPTION_HEIGHT + 200.0 + SECTION_GAP                        // ProjectNode
        + CAPTION_HEIGHT + SIDEBAR_SAMPLE_H + SECTION_GAP; // Sidebar
    let right = CAPTION_HEIGHT + ProjectHeader::HEIGHT_PX + SECTION_GAP
        + CAPTION_HEIGHT + 160.0 + SECTION_GAP                        // ScaledTerminalRenderer
        + CAPTION_HEIGHT + PreviewCard::HEIGHT_PX + SECTION_GAP       // PreviewCard
        + CAPTION_HEIGHT + PreviewCard::HEIGHT_PX + SECTION_GAP       // PreviewCarousel
        + CAPTION_HEIGHT + MAIN_TERMINAL_SAMPLE_H + SECTION_GAP       // MainTerminalContainer
        + CAPTION_HEIGHT + 160.0 + SECTION_GAP; // Splitter
    header + buttons + sidebar + right + 80.0
}

/// `elevation_shadows` is the `Viewer`'s pre-baked array, indexed
/// `[0] = Level1`, `[1] = Level2`, `[2] = TerminalGlow`.
pub fn draw_widgets_page(
    ctx: &ID2D1DeviceContext,
    fonts: &FontLoader,
    palette: &Palette,
    elevation_shadows: &[ElevationShadow],
    canvas_width: f32,
    top_y: f32,
) -> Result<(), DrawError> {
    let level1 = &elevation_shadows[0];
    let glow = &elevation_shadows[2];
    let sample = FakeGridSample::dev_server();
    let content_w = canvas_width - CANVAS_PAD_X * 2.0;
    let mut y = top_y + 20.0;

    Text::new(
        Rect::new(CANVAS_PAD_X, y, content_w, 40.0),
        "Widgets (P2)",
        TextStyle::HeadlineMd,
        palette.on_surface,
    )
    .draw(ctx, fonts, 1.0)?;
    y += 60.0;

    // ── buttons & badges ──
    // The Active column looks identical to Idle on purpose: spec §6.5
    // scopes Active to list rows ("list item bg = ..."), and no pill in
    // this UI is a selection target. Said in the caption so visual QA
    // does not read it as a bug.
    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "PillButton — Primary / Secondary / Ghost × 6 states (Active = Idle by design, §6.5)",
    )?;
    y += CAPTION_HEIGHT;
    for (row, variant) in [
        PillButtonVariant::Primary,
        PillButtonVariant::Secondary,
        PillButtonVariant::Ghost,
    ]
    .into_iter()
    .enumerate()
    {
        let row_y = y + row as f32 * BUTTON_ROW_H;
        for (col, state) in STATES.into_iter().enumerate() {
            PillButton::new(
                Rect::new(CANVAS_PAD_X + col as f32 * 150.0, row_y, 132.0, 36.0),
                "New Project",
            )
            .with_variant(variant)
            .with_leading_icon(IconName::Add)
            .with_state(state)
            .draw(ctx, fonts, palette, 1.0)?;
        }
    }
    y += BUTTON_ROW_H * 3.0 + SECTION_GAP;

    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "IconButton — Ghost (row 1) / Filled (row 2), Sm × 6 states",
    )?;
    y += CAPTION_HEIGHT;
    for (row, variant) in [IconButtonVariant::Ghost, IconButtonVariant::Filled]
        .into_iter()
        .enumerate()
    {
        let row_y = y + row as f32 * BUTTON_ROW_H;
        for (col, state) in STATES.into_iter().enumerate() {
            IconButton::new(
                Rect::new(CANVAS_PAD_X + col as f32 * 60.0, row_y, 28.0, 28.0),
                IconName::Add,
            )
            .with_size(IconButtonSize::Sm)
            .with_variant(variant)
            .with_state(state)
            .draw(ctx, fonts, palette, 1.0)?;
        }
        // Every icon in the set, at Md, after the state run.
        for (col, icon) in [
            IconName::Edit,
            IconName::Delete,
            IconName::Close,
            IconName::ChevronLeft,
            IconName::ChevronRight,
            IconName::ChevronDown,
            IconName::Terminal,
        ]
        .into_iter()
        .enumerate()
        {
            IconButton::new(
                Rect::new(
                    CANVAS_PAD_X + 400.0 + col as f32 * 52.0,
                    row_y - 4.0,
                    36.0,
                    36.0,
                ),
                icon,
            )
            .with_size(IconButtonSize::Md)
            .with_variant(variant)
            .draw(ctx, fonts, palette, 1.0)?;
        }
    }
    y += BUTTON_ROW_H * 2.0 + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "Badge — count 1 / 10 / 999")?;
    y += CAPTION_HEIGHT;
    let mut badge_x = CANVAS_PAD_X;
    for count in [1u32, 10, 999] {
        let w = Badge::preferred_width(count, fonts);
        Badge::new(Rect::new(badge_x, y + 8.0, w, Badge::HEIGHT_PX), count)
            .draw(ctx, fonts, palette, 1.0)?;
        badge_x += w + 16.0;
    }
    y += BUTTON_ROW_H + SECTION_GAP;

    // ── sidebar family ──
    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "SidebarHeader — label + Filled add button",
    )?;
    y += CAPTION_HEIGHT;
    SidebarHeader::new(Rect::new(
        CANVAS_PAD_X,
        y,
        Sidebar::DEFAULT_WIDTH_PX,
        SidebarHeader::HEIGHT_PX,
    ))
    .draw(ctx, fonts, palette, 1.0)?;
    y += SidebarHeader::HEIGHT_PX + SECTION_GAP;

    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "TerminalListItem — idle / hover / active / focused",
    )?;
    y += CAPTION_HEIGHT;
    for (col, state) in [
        InteractionState::Idle,
        InteractionState::Hover,
        InteractionState::Active,
        InteractionState::Focused,
    ]
    .into_iter()
    .enumerate()
    {
        TerminalListItem::new(
            Rect::new(
                CANVAS_PAD_X + col as f32 * 240.0,
                y + 8.0,
                220.0,
                TerminalListItem::HEIGHT_PX,
            ),
            "Next.js (:3000)",
        )
        .with_state(state)
        .draw(ctx, fonts, palette, 1.0)?;
    }
    y += BUTTON_ROW_H + SECTION_GAP;

    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "ProjectNode — collapsed / expanded / hover / Default project",
    )?;
    y += CAPTION_HEIGHT;
    let node_items = || {
        vec![
            TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Next.js (:3000)")
                .with_state(InteractionState::Active),
            TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Go Gin API (:8080)"),
            TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Redis Worker"),
        ]
    };
    // Left to right: collapsed, expanded+active, hover, Default project.
    let variants: [ProjectNode; 4] = [
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "AI Inference"),
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "NextGen E-Commerce")
            .with_expanded(true)
            .with_state(InteractionState::Active),
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Infra & DevOps")
            .with_state(InteractionState::Hover),
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Default")
            .with_default_flag(true)
            .with_state(InteractionState::Hover),
    ];
    for (col, template) in variants.into_iter().enumerate() {
        let mut node = template.with_items(node_items());
        node.rect = Rect::new(CANVAS_PAD_X + col as f32 * 280.0, y, 264.0, 0.0);
        node.draw(ctx, fonts, palette, 1.0)?;
    }
    y += 200.0 + SECTION_GAP;

    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "Sidebar — full container at 288px (mockup w-72)",
    )?;
    y += CAPTION_HEIGHT;
    Sidebar::new(Rect::new(
        CANVAS_PAD_X,
        y,
        Sidebar::DEFAULT_WIDTH_PX,
        SIDEBAR_SAMPLE_H,
    ))
    .with_nodes(vec![
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "NextGen E-Commerce")
            .with_expanded(true)
            .with_state(InteractionState::Active)
            .with_items(node_items()),
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "AI Inference Service")
            .with_items(node_items()),
        ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Default")
            .with_default_flag(true)
            .with_items(node_items()),
    ])
    .draw(ctx, fonts, palette, level1, 1.0)?;
    y += SIDEBAR_SAMPLE_H + SECTION_GAP;

    // ── right side family ──
    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "ProjectHeader — name + rename/delete + [+ PS5][+ PS7][+ WSL]",
    )?;
    y += CAPTION_HEIGHT;
    ProjectHeader::new(
        Rect::new(CANVAS_PAD_X, y, content_w, ProjectHeader::HEIGHT_PX),
        "NextGen E-Commerce",
    )
    .draw(ctx, fonts, palette, 1.0)?;
    y += ProjectHeader::HEIGHT_PX + SECTION_GAP;

    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "ScaledTerminalRenderer — 0.4x / 0.5x / 0.6x",
    )?;
    y += CAPTION_HEIGHT;
    for (col, scale) in [0.4f32, 0.5, 0.6].into_iter().enumerate() {
        ScaledTerminalRenderer::new(
            Rect::new(CANVAS_PAD_X + col as f32 * 300.0, y, 280.0, 150.0),
            scale,
        )
        .draw(ctx, fonts, palette, &sample, 1.0)?;
    }
    y += 160.0 + SECTION_GAP;

    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "PreviewCard — idle / hover / active",
    )?;
    y += CAPTION_HEIGHT;
    for (col, state) in [
        InteractionState::Idle,
        InteractionState::Hover,
        InteractionState::Active,
    ]
    .into_iter()
    .enumerate()
    {
        PreviewCard::new(
            Rect::new(
                CANVAS_PAD_X + col as f32 * 200.0,
                y,
                180.0,
                PreviewCard::HEIGHT_PX,
            ),
            "Next.js :3000",
        )
        .with_state(state)
        .draw(ctx, fonts, palette, &sample, level1, 1.0)?;
    }
    y += PreviewCard::HEIGHT_PX + SECTION_GAP;

    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "PreviewCarousel — 7 cards, fit 5, scrolled to index 1",
    )?;
    y += CAPTION_HEIGHT;
    let carousel_cards: Vec<PreviewCard> = [
        "Next.js :3000",
        "Go Gin :8080",
        "Redis Worker",
        "Postgres DB",
        "Jest Runner",
        "Stripe Webhook",
        "Storybook",
    ]
    .into_iter()
    .enumerate()
    .map(|(i, name)| {
        let card = PreviewCard::new(Rect::new(0.0, 0.0, 0.0, 0.0), name);
        if i == 1 {
            card.with_state(InteractionState::Active)
        } else {
            card
        }
    })
    .collect();
    PreviewCarousel::new(Rect::new(
        CANVAS_PAD_X,
        y,
        content_w,
        PreviewCard::HEIGHT_PX,
    ))
    .with_cards(carousel_cards)
    .with_leftmost_index(1)
    .draw(ctx, fonts, palette, &sample, level1, 1.0)?;
    y += PreviewCard::HEIGHT_PX + SECTION_GAP;

    draw_caption(
        ctx,
        fonts,
        palette,
        y,
        "MainTerminalContainer — full-resolution grid + TerminalGlow",
    )?;
    y += CAPTION_HEIGHT;
    MainTerminalContainer::new(
        Rect::new(CANVAS_PAD_X, y, content_w, MAIN_TERMINAL_SAMPLE_H),
        "Next.js :3000",
    )
    .draw(ctx, fonts, palette, &sample, glow, 1.0)?;
    y += MAIN_TERMINAL_SAMPLE_H + SECTION_GAP;

    draw_caption(ctx, fonts, palette, y, "Splitter — idle / hover / dragging")?;
    y += CAPTION_HEIGHT;
    let mut dragging = SplitterDragState::idle();
    dragging.begin(0.0, Sidebar::DEFAULT_WIDTH_PX);
    let splitters = [
        Splitter::new(Rect::new(CANVAS_PAD_X, y, Splitter::WIDTH_PX, 140.0)),
        Splitter::new(Rect::new(CANVAS_PAD_X + 80.0, y, Splitter::WIDTH_PX, 140.0))
            .with_state(InteractionState::Hover),
        Splitter::new(Rect::new(
            CANVAS_PAD_X + 160.0,
            y,
            Splitter::WIDTH_PX,
            140.0,
        ))
        .with_drag(dragging),
    ];
    for s in splitters {
        s.draw(ctx, palette)?;
    }

    Ok(())
}
