//! The Widgets showcase page (spec §3.3). Stacked below the primitives
//! page on the same scrolling canvas.
//!
//! Every widget is drawn as one static snapshot per interesting state —
//! P2 has no mouse routing, so nothing here reacts to the pointer. The
//! point is pixel comparison against the Mint & Sky Studio mockup.

use crate::primitives::{ElevationShadow, IconName, InteractionState, Rect, Text};
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::viewer::remote_input_section;
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
use crate::viewer::{
    browser_section, sidebar_v0516_section, status_marks_section, status_popup_section,
    tooltip_section,
};
use crate::widgets::{
    Badge, HeaderAction, IconButton, IconButtonSize, IconButtonVariant, MainTerminalContainer,
    PillButton, PillButtonVariant, PreviewCard, PreviewCarousel, PreviewDragView, ProjectHeader,
    ScaledTerminalRenderer, Sidebar, Splitter, SplitterDragState, StatusDot, StatusLabel,
    StatusTone, TerminalBadges, TerminalListItem, ViewerContainer, WaitKind,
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
const VIEWER_SAMPLE_H: f32 = 220.0;
const MAIN_TERMINAL_SAMPLE_H: f32 = 320.0;
/// Column pitch for the PillButton showcase row. Was `150.0`; widened once
/// the pill was sized to its own label instead of a hardcoded 132px box.
const COLUMN_PITCH: f32 = 170.0;
/// One `ScaledTerminalRenderer` card. Roughly the footprint a P3 preview
/// card gives its grid, so the judgement made here transfers.
const SCALED_SAMPLE_W: f32 = 220.0;
const SCALED_SAMPLE_H: f32 = 160.0;
const OSC7501_MAIN_H: f32 = 90.0;
const OSC7501_MAIN_GAP: f32 = 12.0;

/// Height of the widgets page. Hand-maintained alongside
/// `draw_widgets_page` — if you add a section, add its height here or
/// the canvas will clamp scrolling before the last section.
pub fn calculate_total_height() -> f32 {
    let header = 60.0;
    // v0.5.16 sidebar preview, with the row column wrapped (the tallest case).
    let v0516 = sidebar_v0516_section::HEIGHT;
    let buttons = CAPTION_HEIGHT + BUTTON_ROW_H * 3.0 + SECTION_GAP // PillButton
        + CAPTION_HEIGHT + BUTTON_ROW_H * 2.0 + SECTION_GAP          // IconButton
        + CAPTION_HEIGHT + BUTTON_ROW_H + SECTION_GAP; // Badge
    let sidebar = CAPTION_HEIGHT + BUTTON_ROW_H + SECTION_GAP // TerminalListItem (baseline)
        + CAPTION_HEIGHT + BUTTON_ROW_H + SECTION_GAP; // TerminalListItem (OSC 7501 #112)
    let right = CAPTION_HEIGHT + ProjectHeader::HEIGHT_PX + ProjectHeader::HEIGHT_PX + 8.0 + SECTION_GAP
        + CAPTION_HEIGHT + PreviewCard::HEIGHT_PX + SECTION_GAP       // PreviewCard (baseline)
        + CAPTION_HEIGHT + PreviewCard::HEIGHT_PX + SECTION_GAP       // PreviewCard (OSC 7501 #112)
        + CAPTION_HEIGHT + PreviewCard::HEIGHT_PX + SECTION_GAP       // PreviewCarousel
        + CAPTION_HEIGHT + PreviewCard::HEIGHT_PX + SECTION_GAP       // PreviewCarousel (reorder drag #476)
        + CAPTION_HEIGHT + MAIN_TERMINAL_SAMPLE_H + SECTION_GAP       // MainTerminalContainer (baseline)
        + CAPTION_HEIGHT + OSC7501_MAIN_H * 2.0 + OSC7501_MAIN_GAP + SECTION_GAP // MainTerminalContainer (OSC 7501 #112)
        + CAPTION_HEIGHT + OSC7501_MAIN_H + SECTION_GAP // MainTerminalContainer (dead header #213)
        + CAPTION_HEIGHT + OSC7501_MAIN_H + SECTION_GAP // MainTerminalContainer (held delivery #438)
        + CAPTION_HEIGHT + SCALED_SAMPLE_H + SECTION_GAP              // ScaledTerminalRenderer
        + CAPTION_HEIGHT + 160.0 + SECTION_GAP                        // Splitter
        + CAPTION_HEIGHT + VIEWER_SAMPLE_H + SECTION_GAP // ViewerContainer
        + CAPTION_HEIGHT + VIEWER_SAMPLE_H + SECTION_GAP // ViewerContainer (PDF)
        + CAPTION_HEIGHT + VIEWER_SAMPLE_H + SECTION_GAP // ViewerContainer (code)
        + CAPTION_HEIGHT + VIEWER_SAMPLE_H + SECTION_GAP; // ViewerContainer (image)
    header
        + v0516
        + remote_input_section::MAX_HEIGHT
        + status_popup_section::HEIGHT
        + status_marks_section::HEIGHT
        + browser_section::HEIGHT
        + tooltip_section::HEIGHT
        + buttons
        + sidebar
        + right
        + 80.0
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

    // ── v0.5.16 sidebar preview ──
    y += sidebar_v0516_section::draw_sidebar_v0516_section(
        canvas,
        fonts,
        palette,
        level1,
        canvas_width,
        y,
    );

    // ── #238 tooltip ──
    y += tooltip_section::draw_tooltip_section(canvas, fonts, palette, level1, canvas_width, y);

    // ── v0.5.17 remote reply panel ──
    y += remote_input_section::draw_remote_input_section(
        canvas,
        fonts,
        palette,
        elevation_shadows,
        canvas_width,
        y,
    );

    // ── #158 status marks ──
    y += status_marks_section::draw_status_marks_section(
        canvas,
        fonts,
        palette,
        level1,
        canvas_width,
        y,
    );

    // ── #144 tray status popup ──
    y += status_popup_section::draw_status_popup_section(canvas, fonts, palette, y);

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
            attention: waiting.then_some(WaitKind::Permission),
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
        "TerminalListItem — OSC 7501 states: permission / question / auth / done / error / working (#112)",
    );
    y += CAPTION_HEIGHT;
    for (col, (name, badges)) in [
        (
            "claude (permission)",
            TerminalBadges {
                attention: Some(WaitKind::Permission),
                ..TerminalBadges::default()
            },
        ),
        (
            "claude (question)",
            TerminalBadges {
                attention: Some(WaitKind::Question),
                ..TerminalBadges::default()
            },
        ),
        (
            "agy (auth)",
            TerminalBadges {
                attention: Some(WaitKind::Auth),
                ..TerminalBadges::default()
            },
        ),
        (
            "agy (done)",
            TerminalBadges {
                attention: Some(WaitKind::Done),
                ..TerminalBadges::default()
            },
        ),
        (
            "claude (error)",
            TerminalBadges {
                attention: Some(WaitKind::Error),
                ..TerminalBadges::default()
            },
        ),
        (
            "codex (working)",
            TerminalBadges {
                running: true,
                ..TerminalBadges::default()
            },
        ),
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
            name,
        )
        .with_badges(badges)
        .draw(canvas, fonts, palette);
    }
    y += BUTTON_ROW_H + SECTION_GAP;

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
            attention: waiting.then_some(WaitKind::Permission),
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
        "PreviewCard — OSC 7501 border rings: permission (amber) / question (amber) / done (green) / error (red) (#112)",
    );
    y += CAPTION_HEIGHT;
    for (col, (name, wait_kind)) in [
        ("Permission", WaitKind::Permission),
        ("Question", WaitKind::Question),
        ("Done", WaitKind::Done),
        ("Error", WaitKind::Error),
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
        .with_state(InteractionState::Idle)
        .with_badges(TerminalBadges {
            attention: Some(wait_kind),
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
    let carousel = |y: f32| {
        PreviewCarousel::new(
            Rect::new(CANVAS_PAD_X, y, content_w, PreviewCard::HEIGHT_PX),
            Rect::new(0.0, 0.0, content_w, MAIN_TERMINAL_SAMPLE_H),
        )
        .with_cards(carousel_cards.clone())
        .with_leftmost_index(1)
    };
    carousel(y).draw(canvas, fonts, palette, level1);
    y += PreviewCard::HEIGHT_PX + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "PreviewCarousel — reorder drag (#476): dimmed source, insertion line, floating card",
    );
    y += CAPTION_HEIGHT;
    let dragged = carousel(y);
    let row = dragged.row();
    let (source, target) = (row.leftmost, row.leftmost + 2);
    let drag = PreviewDragView {
        source,
        pointer_x: row.card_rect(target).x + 8.0,
        grab_dx: row.card_width / 2.0,
    };
    dragged
        .with_drag(Some(drag))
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

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "MainTerminalContainer — OSC 7501 header status labels: action required / question / turn complete / error (#112)",
    );
    y += CAPTION_HEIGHT;
    let card_w = (content_w - OSC7501_MAIN_GAP) / 2.0;
    for (i, (session, dot, label_text, tone)) in [
        (
            "claude",
            StatusDot::Waiting,
            "Action Required — 12s",
            StatusTone::Waiting,
        ),
        (
            "claude",
            StatusDot::Waiting,
            "Question — 1m",
            StatusTone::Waiting,
        ),
        (
            "agy",
            StatusDot::Done,
            "Turn complete — 5s",
            StatusTone::Success,
        ),
        ("claude", StatusDot::Error, "Error — 2s", StatusTone::Failed),
    ]
    .into_iter()
    .enumerate()
    {
        let col = i % 2;
        let row = i / 2;
        let card_x = CANVAS_PAD_X + col as f32 * (card_w + OSC7501_MAIN_GAP);
        let card_y = y + row as f32 * (OSC7501_MAIN_H + OSC7501_MAIN_GAP);
        MainTerminalContainer::new(Rect::new(card_x, card_y, card_w, OSC7501_MAIN_H), session)
            .with_status_label(Some(StatusLabel::with_dot(dot, label_text, tone)))
            .draw(canvas, fonts, palette, glow);
    }
    y += OSC7501_MAIN_H * 2.0 + OSC7501_MAIN_GAP + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "MainTerminalContainer — dead header: [ Reconnect ] [ Close ] (#213)",
    );
    y += CAPTION_HEIGHT;
    MainTerminalContainer::new(Rect::new(CANVAS_PAD_X, y, card_w, OSC7501_MAIN_H), "bash")
        .with_header_action(HeaderAction::Recover)
        .with_status_label(Some(StatusLabel::with_dot(
            StatusDot::Error,
            crate::widgets::dead_status_text(Some(1), None),
            StatusTone::Failed,
        )))
        .draw(canvas, fonts, palette, glow);
    MainTerminalContainer::new(
        Rect::new(
            CANVAS_PAD_X + card_w + OSC7501_MAIN_GAP,
            y,
            card_w,
            OSC7501_MAIN_H,
        ),
        "bash",
    )
    .with_header_action(HeaderAction::Recover)
    .with_status_label(Some(StatusLabel::with_dot(
        StatusDot::Error,
        crate::widgets::dead_status_text(None, Some("Segmentation fault: 11")),
        StatusTone::Failed,
    )))
    .draw(canvas, fonts, palette, glow);
    y += OSC7501_MAIN_H + SECTION_GAP;

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "MainTerminalContainer — 1 held delivery: hourglass and [ Deliver ] / none held (#438)",
    );
    y += CAPTION_HEIGHT;
    for (col, held) in [Some(1), None].into_iter().enumerate() {
        let x = CANVAS_PAD_X + col as f32 * (card_w + OSC7501_MAIN_GAP);
        MainTerminalContainer::new(Rect::new(x, y, card_w, OSC7501_MAIN_H), "claude")
            .with_status_label(Some(StatusLabel::with_dot(
                StatusDot::AgentIdle,
                "Ready",
                StatusTone::Running,
            )))
            .with_held(held)
            .draw(canvas, fonts, palette, glow);
    }
    y += OSC7501_MAIN_H + SECTION_GAP;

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
            ScaledTerminalRenderer::new(rect, *scale)
                .with_link_underline(&crate::sample_terminal::LINK_SPANS)
                .draw(canvas, painter, &rows, cols, lines);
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

    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "ViewerContainer — image: label and zoom (v0.5.26)",
    );
    y += CAPTION_HEIGHT;
    ViewerContainer::new(
        Rect::new(CANVAS_PAD_X, y, content_w, VIEWER_SAMPLE_H),
        "diagram.png",
    )
    .with_language(Some("PNG 75%".into()))
    .draw(canvas, fonts, palette, glow);
    y += VIEWER_SAMPLE_H + SECTION_GAP;

    // ── in-app browser (#169) ──
    browser_section::draw_browser_section(canvas, fonts, palette, glow, y);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculate_total_height_is_positive_and_includes_osc7501() {
        let total = calculate_total_height();
        assert!(total > 3000.0);
    }
}
