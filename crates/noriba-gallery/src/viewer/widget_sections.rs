//! The Widgets showcase page (spec §3.3). Stacked below the primitives
//! page on the same scrolling canvas.
//!
//! Every widget is drawn as one static snapshot per interesting state —
//! P2 has no mouse routing, so nothing here reacts to the pointer. The
//! point is pixel comparison against the Mint & Sky Studio mockup.

use crate::primitives::{ElevationShadow, IconName, InteractionState, Rect, Text};
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
use crate::widgets::{
    Badge, IconButton, IconButtonSize, IconButtonVariant, MainTerminalContainer, PillButton,
    PillButtonVariant, PreviewCard, PreviewCarousel, ProjectHeader, ProjectNode, RailProject,
    RailTerminal, ScaledTerminalRenderer, Sidebar, SidebarHeader, SidebarRail, Splitter,
    SplitterDragState, TOAST_HEIGHT, TOAST_WIDTH, TerminalBadges, TerminalListItem,
    ToastNotification, ViewerContainer,
};
use noriba_render::{Canvas, GridPainter};
use noriba_terminal::{Row, Terminal};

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
const VIEWER_SAMPLE_H: f32 = 220.0;
/// v0.5.1: the expanded sidebar next to the collapsed rail.
const RAIL_SAMPLE_H: f32 = 560.0;
const MAIN_TERMINAL_SAMPLE_H: f32 = 320.0;
/// Column pitch for the PillButton showcase row. Was `150.0`; widened once
/// the pill was sized to its own label instead of a hardcoded 132px box.
const COLUMN_PITCH: f32 = 170.0;
/// One `ScaledTerminalRenderer` card. Roughly the footprint a P3 preview
/// card gives its grid, so the judgement made here transfers.
const SCALED_SAMPLE_W: f32 = 220.0;
const SCALED_SAMPLE_H: f32 = 160.0;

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
    let right = CAPTION_HEIGHT + ProjectHeader::HEIGHT_PX + ProjectHeader::HEIGHT_PX + 8.0 + SECTION_GAP
        + CAPTION_HEIGHT + PreviewCard::HEIGHT_PX + SECTION_GAP       // PreviewCard
        + CAPTION_HEIGHT + PreviewCard::HEIGHT_PX + SECTION_GAP       // PreviewCarousel
        + CAPTION_HEIGHT + MAIN_TERMINAL_SAMPLE_H + SECTION_GAP       // MainTerminalContainer
        + CAPTION_HEIGHT + SCALED_SAMPLE_H + SECTION_GAP              // ScaledTerminalRenderer
        + CAPTION_HEIGHT + 160.0 + SECTION_GAP                        // Splitter
        + CAPTION_HEIGHT + TOAST_HEIGHT + SECTION_GAP                 // ToastNotification
        + CAPTION_HEIGHT + VIEWER_SAMPLE_H + SECTION_GAP // ViewerContainer
        + CAPTION_HEIGHT + VIEWER_SAMPLE_H + SECTION_GAP // ViewerContainer (PDF)
        + CAPTION_HEIGHT + VIEWER_SAMPLE_H + SECTION_GAP // ViewerContainer (code)
        + CAPTION_HEIGHT + RAIL_SAMPLE_H + SECTION_GAP; // SidebarRail (last: keeps earlier tiles stable)
    header + buttons + sidebar + right + 80.0
}

/// `elevation_shadows` is the `Viewer`'s pre-baked array, indexed
/// `[0] = Level1`, `[1] = Level2`, `[2] = TerminalGlow`. `painter` and
/// `sample` are only used by the `ScaledTerminalRenderer` section.
///
/// The argument list is long because this is a showcase entry point: it
/// takes one borrow per `Viewer`-owned resource any section might need.
/// Bundling them into a context struct would add a type whose only
/// purpose is to satisfy the lint. Same call made by `GridPainter::paint`.
#[allow(clippy::too_many_arguments)]
pub fn draw_widgets_page(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    elevation_shadows: &[ElevationShadow],
    painter: &mut GridPainter,
    sample: &Terminal,
    canvas_width: f32,
    top_y: f32,
) {
    let level1 = &elevation_shadows[0];
    let glow = &elevation_shadows[2];
    let content_w = canvas_width - CANVAS_PAD_X * 2.0;
    let mut y = top_y + 20.0;

    Text::new(
        Rect::new(CANVAS_PAD_X, y, content_w, 40.0),
        "Widgets (P2)",
        TextStyle::HeadlineMd,
        palette.on_surface,
    )
    .draw(canvas, fonts);
    y += 60.0;

    // ── buttons & badges ──
    // The Active column looks identical to Idle on purpose: spec §6.5
    // scopes Active to list rows ("list item bg = ..."), and no pill in
    // this UI is a selection target. Said in the caption so visual QA
    // does not read it as a bug.
    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "PillButton — Primary / Secondary / Ghost × 6 states (Active = Idle by design, §6.5)",
    );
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
            // Size the pill to its own label. 132.0 was hardcoded here and
            // was 6px short of what "New Project" needs, which is how the
            // wrapping bug first showed up.
            let probe = PillButton::new(Rect::new(0.0, 0.0, 0.0, 36.0), "New Project")
                .with_variant(variant)
                .with_leading_icon(IconName::Add);
            let w = probe.preferred_width(fonts);
            let mut b = probe.with_state(state);
            // `rect` is a public field and `PillButton` has no `with_rect`
            // builder — assign it directly rather than inventing one.
            b.rect = Rect::new(CANVAS_PAD_X + col as f32 * COLUMN_PITCH, row_y, w, 36.0);
            b.draw(canvas, fonts, palette);
        }
    }
    y += BUTTON_ROW_H * 3.0 + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "IconButton — Ghost (row 1) / Filled (row 2), Sm × 6 states",
    );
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
            .draw(canvas, fonts, palette);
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
            .draw(canvas, fonts, palette);
        }
    }
    y += BUTTON_ROW_H * 2.0 + SECTION_GAP;

    draw_caption(canvas, fonts, palette, y, "Badge — count 1 / 10 / 999");
    y += CAPTION_HEIGHT;
    let mut badge_x = CANVAS_PAD_X;
    for count in [1u32, 10, 999] {
        let w = Badge::preferred_width(count, fonts);
        Badge::new(Rect::new(badge_x, y + 8.0, w, Badge::HEIGHT_PX), count)
            .draw(canvas, fonts, palette);
        badge_x += w + 16.0;
    }
    y += BUTTON_ROW_H + SECTION_GAP;

    // ── sidebar family ──
    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "SidebarHeader — label + settings, Filled add and collapse buttons",
    );
    y += CAPTION_HEIGHT;
    SidebarHeader::new(Rect::new(
        CANVAS_PAD_X,
        y,
        Sidebar::DEFAULT_WIDTH_PX,
        SidebarHeader::HEIGHT_PX,
    ))
    .draw(canvas, fonts, palette);
    y += SidebarHeader::HEIGHT_PX + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "TerminalListItem — idle / hover / active / focused / unread bell / waiting (v0.4.23)",
    );
    y += CAPTION_HEIGHT;
    // Six samples at 200px pitch keep the row inside the 1280 DIP
    // snapshot page.
    for (col, (state, bell, waiting)) in [
        (InteractionState::Idle, false, false),
        (InteractionState::Hover, false, false),
        (InteractionState::Active, false, false),
        (InteractionState::Focused, false, false),
        (InteractionState::Idle, true, false),
        (InteractionState::Idle, false, true),
    ]
    .into_iter()
    .enumerate()
    {
        TerminalListItem::new(
            Rect::new(
                CANVAS_PAD_X + col as f32 * 200.0,
                y + 8.0,
                190.0,
                TerminalListItem::HEIGHT_PX,
            ),
            "Next.js (:3000)",
        )
        .with_state(state)
        .with_badges(TerminalBadges {
            bell,
            attention: waiting,
            ..TerminalBadges::default()
        })
        .draw(canvas, fonts, palette);
    }
    y += BUTTON_ROW_H + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "ProjectNode — collapsed / expanded / hover / Default project",
    );
    y += CAPTION_HEIGHT;
    let node_items = || {
        vec![
            TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Next.js (:3000)")
                .with_state(InteractionState::Active),
            TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), "Go Gin API (:8080)"),
            // Deliberately too long for the column: this is the sample
            // that makes middle truncation visible in a manual QA. The
            // tail matters — the port is what tells two sessions apart —
            // which is why the ellipsis goes in the middle.
            TerminalListItem::new(
                Rect::new(0.0, 0.0, 0.0, 0.0),
                "Payment Webhook Listener (:4242)",
            ),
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
        node.draw(canvas, fonts, palette);
    }
    y += 200.0 + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "Sidebar — full container at 288px (mockup w-72)",
    );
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
    .draw(canvas, fonts, palette, level1);
    y += SIDEBAR_SAMPLE_H + SECTION_GAP;

    // ── right side family ──
    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "ProjectHeader — name + rename/delete + [+] (2nd row: an over-long name)",
    );
    y += CAPTION_HEIGHT;
    ProjectHeader::new(
        Rect::new(CANVAS_PAD_X, y, content_w, ProjectHeader::HEIGHT_PX),
        "NextGen E-Commerce",
    )
    .draw(canvas, fonts, palette);
    y += ProjectHeader::HEIGHT_PX + 8.0;
    ProjectHeader::new(
        Rect::new(CANVAS_PAD_X, y, content_w, ProjectHeader::HEIGHT_PX),
        "NextGen E-Commerce Platform — Staging Environment (ap-northeast-1) / feature-payments-refactor / webhook-retry-backoff-phase-2",
    )
    .draw(canvas, fonts, palette);
    y += ProjectHeader::HEIGHT_PX + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "PreviewCard — idle / hover / active / dead / unread bell / waiting (v0.4.23)",
    );
    y += CAPTION_HEIGHT;
    // Seven samples at 175px pitch keep the row inside the 1280 DIP
    // snapshot page.
    for (col, (state, is_dead, bell, waiting, name)) in [
        (InteractionState::Idle, false, false, false, "Next.js :3000"),
        (
            InteractionState::Hover,
            false,
            false,
            false,
            "Next.js :3000",
        ),
        (
            InteractionState::Active,
            false,
            false,
            false,
            "Next.js :3000",
        ),
        (
            InteractionState::Idle,
            true,
            false,
            false,
            "Crashed (exit 1)",
        ),
        (
            InteractionState::Active,
            true,
            false,
            false,
            "Crashed (exit 101)",
        ),
        (
            InteractionState::Idle,
            false,
            true,
            false,
            "Bell Alert :3000",
        ),
        (InteractionState::Idle, false, false, true, "Waiting :3000"),
    ]
    .into_iter()
    .enumerate()
    {
        PreviewCard::new(
            Rect::new(
                CANVAS_PAD_X + col as f32 * 175.0,
                y,
                165.0,
                PreviewCard::HEIGHT_PX,
            ),
            name,
        )
        .with_state(state)
        .with_badges(TerminalBadges {
            dead: is_dead,
            bell,
            attention: waiting,
            ..TerminalBadges::default()
        })
        .draw(canvas, fonts, palette, level1);
    }
    y += PreviewCard::HEIGHT_PX + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "PreviewCarousel — 7 cards, fit 5, scrolled to index 1",
    );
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
    // Use the MainTerminalContainer showcase's dimensions as the virtual
    // main terminal that drives card sizing, so what the gallery shows here
    // is what P3 would produce given the same widths. Position doesn't
    // matter to card_width(), only width and height.
    PreviewCarousel::new(
        Rect::new(CANVAS_PAD_X, y, content_w, PreviewCard::HEIGHT_PX),
        Rect::new(0.0, 0.0, content_w, MAIN_TERMINAL_SAMPLE_H),
    )
    .with_cards(carousel_cards)
    .with_leftmost_index(1)
    .draw(canvas, fonts, palette, level1);
    y += PreviewCard::HEIGHT_PX + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "MainTerminalContainer — full-resolution grid + TerminalGlow",
    );
    y += CAPTION_HEIGHT;
    MainTerminalContainer::new(
        Rect::new(CANVAS_PAD_X, y, content_w, MAIN_TERMINAL_SAMPLE_H),
        "Next.js :3000",
    )
    .draw(canvas, fonts, palette, glow);
    y += MAIN_TERMINAL_SAMPLE_H + SECTION_GAP;

    // ── ScaledTerminalRenderer (widget #9) ──
    // The real `GridPainter` under a scale transform, next door to the
    // faked `TerminalBackdrop` above so the two can be compared directly.
    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "ScaledTerminalRenderer — the real renderer at 0.40 / 0.45 / 0.50 / 0.60x",
    );
    y += CAPTION_HEIGHT;
    {
        let cols = sample.cols();
        // `lines` comes from the collected snapshot rather than from
        // `viewport_rows()`: `GridPainter::paint` indexes `rows[0..lines]`
        // directly, so a row the terminal declined to hand over must
        // shorten the draw instead of running off the end of the slice.
        let rows: Vec<&Row> = (0..sample.viewport_rows())
            .filter_map(|r| sample.visible_row(r))
            .collect();
        let lines = rows.len() as u16;
        for (col, scale) in [0.40_f32, 0.45, 0.50, 0.60].iter().enumerate() {
            let rect = Rect::new(
                CANVAS_PAD_X + col as f32 * (SCALED_SAMPLE_W + 16.0),
                y,
                SCALED_SAMPLE_W,
                SCALED_SAMPLE_H,
            );
            ScaledTerminalRenderer::new(rect, *scale).draw(canvas, painter, &rows, cols, lines);
        }
    }
    y += SCALED_SAMPLE_H + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "Splitter — idle / hover / dragging",
    );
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
        s.draw(canvas, palette);
    }
    y += 160.0 + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "ToastNotification — session crash recovery (v0.4.2)",
    );
    y += CAPTION_HEIGHT;
    let toast_samples = [
        ("PowerShell (exit 1)", Some(1)),
        ("cargo test (:8080)", Some(101)),
        ("WSL bash (unexpected exit)", None),
    ];
    for (col, (name, code)) in toast_samples.into_iter().enumerate() {
        let card = ToastNotification::new_crash(
            Rect::new(
                CANVAS_PAD_X + col as f32 * (TOAST_WIDTH + 16.0),
                y,
                TOAST_WIDTH,
                TOAST_HEIGHT,
            ),
            name,
            code,
            None,
        );
        card.draw_with_shadow(canvas, fonts, palette, Some(level1));
    }
    y += TOAST_HEIGHT + SECTION_GAP;

    // ── ViewerContainer (v0.5.0) ──
    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "ViewerContainer — file viewer card header + TerminalGlow",
    );
    y += CAPTION_HEIGHT;
    ViewerContainer::new(
        Rect::new(CANVAS_PAD_X, y, content_w, VIEWER_SAMPLE_H),
        "README.md",
    )
    .with_updated_alpha(1.0)
    .draw(canvas, fonts, palette, glow);
    y += VIEWER_SAMPLE_H + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "ViewerContainer — PDF: page indicator (v0.5.8)",
    );
    y += CAPTION_HEIGHT;
    ViewerContainer::new(
        Rect::new(CANVAS_PAD_X, y, content_w, VIEWER_SAMPLE_H),
        "report.pdf",
    )
    .with_pdf(true, Some((3, 12)))
    .draw(canvas, fonts, palette, glow);
    y += VIEWER_SAMPLE_H + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "ViewerContainer — code: language label (v0.5.13)",
    );
    y += CAPTION_HEIGHT;
    ViewerContainer::new(
        Rect::new(CANVAS_PAD_X, y, content_w, VIEWER_SAMPLE_H),
        "main.rs",
    )
    .with_language(Some("Rust".into()))
    .draw(canvas, fonts, palette, glow);
    y += VIEWER_SAMPLE_H + SECTION_GAP;

    draw_sidebar_rail_section(canvas, fonts, palette, level1, y);
}

/// v0.5.1: one workspace drawn as the expanded sidebar and as the rail.
fn draw_sidebar_rail_section(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    level1: &ElevationShadow,
    mut y: f32,
) {
    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "Sidebar (expanded) | SidebarRail (collapsed, same workspace)",
    );
    y += CAPTION_HEIGHT;

    let badges = |running, attention, failed, dead, viewer_unseen| TerminalBadges {
        running,
        attention,
        bell: false,
        failed,
        dead,
        viewer_unseen,
        messaging_badge: None,
        remote: None,
        stale: false,
    };
    let none = TerminalBadges::default();
    // (name, active, expanded, [(terminal, active, badges)])
    type Terminal<'a> = (&'a str, bool, TerminalBadges);
    let workspace: Vec<(&str, bool, bool, Vec<Terminal>)> = vec![
        (
            "noriba",
            true,
            true,
            vec![
                ("claude", true, badges(true, false, false, false, false)),
                ("codex", false, badges(false, true, false, false, false)),
                (
                    "cargo test",
                    false,
                    badges(true, false, false, false, false),
                ),
                ("shell", false, none),
            ],
        ),
        ("blog", false, false, vec![("hugo", false, none)]),
        (
            "tsukune",
            false,
            true,
            vec![
                ("server", false, badges(false, false, true, true, false)),
                ("docs", false, badges(false, false, false, false, true)),
            ],
        ),
        (
            "日本語プロジェクト",
            false,
            false,
            vec![("zsh", false, none)],
        ),
    ];

    let nodes: Vec<ProjectNode> = workspace
        .iter()
        .map(|(name, active, expanded, terminals)| {
            let items = terminals
                .iter()
                .map(|(t, a, b)| {
                    TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), *t)
                        .with_state(if *a {
                            InteractionState::Active
                        } else {
                            InteractionState::Idle
                        })
                        .with_badges(*b)
                })
                .collect();
            ProjectNode::new(Rect::new(0.0, 0.0, 0.0, 0.0), *name)
                .with_expanded(*expanded)
                .with_state(if *active {
                    InteractionState::Active
                } else {
                    InteractionState::Idle
                })
                .with_items(items)
        })
        .collect();
    Sidebar::new(Rect::new(
        CANVAS_PAD_X,
        y,
        Sidebar::DEFAULT_WIDTH_PX,
        RAIL_SAMPLE_H,
    ))
    .with_nodes(nodes)
    .draw(canvas, fonts, palette, level1);

    let projects = workspace
        .iter()
        .map(|(name, active, expanded, terminals)| RailProject {
            name: (*name).to_string(),
            active: *active,
            expanded: *expanded,
            terminals: terminals
                .iter()
                .map(|(_, a, b)| RailTerminal {
                    active: *a,
                    badges: *b,
                })
                .collect(),
        })
        .collect();
    SidebarRail::new(Rect::new(
        CANVAS_PAD_X + Sidebar::DEFAULT_WIDTH_PX + 40.0,
        y,
        SidebarRail::WIDTH_PX,
        RAIL_SAMPLE_H,
    ))
    .with_projects(projects)
    .draw(canvas, fonts, palette, level1);
}
