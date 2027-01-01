//! The v0.5.16 sidebar (#90) on the Widgets page: the expanded and collapsed
//! `Sidebar`, two rail-drag samples (#239) and three row variants. Kept apart
//! from `widget_sections` to keep that file under the size limit.

use crate::primitives::{ElevationShadow, InteractionState, Rect, Text, TruncateMode};
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
use crate::widgets::{
    BadgeKind, PanelSection, ProjectRail, RailDragView, RailTile, Sidebar, SidebarListPane,
    SidebarPanel, TerminalBadges, TerminalListItem, WaitKind, heading_text,
};
use noriba_render::Canvas;

/// v0.5.16 preview: the card height, the note above the cards, and the
/// row-variant column (three rows, 8px apart) that sits right of the cards,
/// or wraps 16px below them on a narrow canvas.
const V0516_CARD_H: f32 = 520.0;
const V0516_NOTE_H: f32 = 24.0;
const V0516_ROW_PITCH: f32 = TerminalListItem::HEIGHT_PX + 8.0;
const V0516_ROWS_WRAP_H: f32 = 16.0 + V0516_ROW_PITCH * 3.0 - 8.0;
const V0516_LIST_ROW_H: f32 = 24.0 + V0516_CARD_H + V0516_LIST_CAPTION_H;
/// The caption under the remote list sample (#474).
const V0516_LIST_CAPTION_H: f32 = 20.0;
/// Gap before the remote list sample: narrower than between the other cards,
/// so that it fits beside them on the 1280px snapshot page.
const V0516_REMOTE_LIST_GAP: f32 = 16.0;
/// Extra height when the remote list sample wraps below the other lists.
const V0516_LIST_WRAP_H: f32 = V0516_LIST_ROW_H;

/// Height of the section with the row column wrapped (the tallest case).
pub(super) const HEIGHT: f32 = CAPTION_HEIGHT
    + V0516_NOTE_H
    + V0516_CARD_H
    + V0516_ROWS_WRAP_H
    + V0516_LIST_ROW_H
    + V0516_LIST_WRAP_H
    + SECTION_GAP;

fn v0516_item(
    name: &str,
    secondary: Option<(&str, TruncateMode)>,
    badges: TerminalBadges,
    trailing: Option<&str>,
    active: bool,
) -> TerminalListItem {
    let mut item = TerminalListItem::new(Rect::new(0.0, 0.0, 0.0, 0.0), name)
        .with_state(if active {
            InteractionState::Active
        } else {
            InteractionState::Idle
        })
        .with_badges(badges);
    if let Some((text, mode)) = secondary {
        item = item.with_secondary(text, mode);
    }
    if let Some(t) = trailing {
        item = item.with_trailing(t);
    }
    item
}

/// The v0.5.16 sidebar (#90): the expanded `Sidebar` (rail + panel), the
/// collapsed one (rail alone), two rail-drag samples (#239) and three row variants.
/// Returns the height used: the row column and the remote list sample (#474) add height only
/// when they wrap below the cards.
pub(super) fn draw_sidebar_v0516_section(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    level1: &ElevationShadow,
    canvas_width: f32,
    top_y: f32,
) -> f32 {
    let mut y = top_y;
    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "Sidebar v0.5.16 — expanded (288px) | collapsed (48px) | row variants | list pane (#298)",
    );
    y += CAPTION_HEIGHT;
    Text::new(
        Rect::new(CANVAS_PAD_X, y, 1200.0, V0516_NOTE_H),
        "Preview of the v0.5.16 sidebar (#90): project rail + terminal panel.",
        TextStyle::BodySm,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);
    y += V0516_NOTE_H;

    let none = TerminalBadges::default();
    let waiting = TerminalBadges {
        attention: Some(WaitKind::Permission),
        ..none
    };

    let tile = |name: &str, active: bool, waiting: usize, running: bool| RailTile {
        name: name.to_string(),
        active,
        waiting,
        errors: 0,
        done: 0,
        running,
        agent_idle: false,
        process: false,
        appeal: false,
        attention: false,
    };
    let tiles = || {
        let mut tiles = vec![
            tile("noriba", true, 1, true),
            tile("tsukune", false, 1, false),
            tile("dotfiles", false, 0, false),
            tile("blog", false, 1, false),
            tile("tably-site", false, 0, true),
            tile("infra", false, 0, false),
            tile("experiments", false, 0, false),
            tile("slides", false, 0, false),
            tile("scratch", false, 0, false),
        ];
        // #144: a plain running process shows the static grey dot.
        tiles[5].process = true;
        // #375: the warning mark beside the count disc (top-right) and beside the running dot (bottom-right).
        tiles[0].attention = true;
        tiles[4].attention = true;
        tiles
    };

    let current = PanelSection {
        heading: heading_text("noriba", 5),
        attention: true,
        items: vec![
            v0516_item(
                "claude",
                Some(("~/projects/noriba", TruncateMode::Start)),
                TerminalBadges {
                    running: true,
                    ..none
                },
                None,
                true,
            ),
            v0516_item(
                "codex",
                Some(("~/projects/noriba/docs", TruncateMode::Start)),
                waiting,
                None,
                false,
            ),
            v0516_item(
                "cargo build (process)",
                Some(("~", TruncateMode::Start)),
                TerminalBadges {
                    process: true,
                    ..none
                },
                None,
                false,
            ),
            v0516_item(
                "fmv",
                Some(("AKICHI · fmv", TruncateMode::Middle)),
                TerminalBadges {
                    remote: Some(BadgeKind::RemoteWindows),
                    ..none
                },
                None,
                false,
            ),
            v0516_item(
                "mac",
                Some(("macbook · mac", TruncateMode::Middle)),
                TerminalBadges {
                    remote: Some(BadgeKind::RemoteMac),
                    ..none
                },
                None,
                false,
            ),
        ],
    };
    let elsewhere = PanelSection {
        heading: heading_text("ELSEWHERE", 4),
        attention: false,
        items: vec![
            v0516_item(
                "claude",
                Some(("tsukune", TruncateMode::Middle)),
                waiting,
                Some("2m"),
                false,
            ),
            v0516_item(
                "writer",
                Some(("blog", TruncateMode::Middle)),
                waiting,
                Some("11m"),
                false,
            ),
            v0516_item(
                "deploy",
                Some(("infra", TruncateMode::Middle)),
                TerminalBadges {
                    failed: true,
                    ..none
                },
                None,
                false,
            ),
            v0516_item(
                "zsh",
                Some(("dotfiles", TruncateMode::Middle)),
                TerminalBadges { dead: true, ..none },
                None,
                false,
            ),
        ],
    };

    // Expanded card: rail | 1px divider | panel.
    let sidebar = Sidebar::new(
        Rect::new(CANVAS_PAD_X, y, Sidebar::DEFAULT_WIDTH_PX, V0516_CARD_H),
        false,
    )
    .with_rail(ProjectRail::new(Rect::default()).with_tiles(tiles()))
    .with_panel(
        SidebarPanel::new(Rect::default())
            .with_current(current.clone())
            .with_elsewhere(elsewhere.clone()),
    );
    sidebar.draw(canvas, fonts, palette, level1);
    let card = sidebar.rect;

    // Collapsed card.
    let rail_w = ProjectRail::WIDTH_PX;
    let collapsed = Rect::new(card.right() + 40.0, y, rail_w, V0516_CARD_H);
    Sidebar::new(collapsed, true)
        .with_rail(ProjectRail::new(Rect::default()).with_tiles(tiles()))
        .draw(canvas, fonts, palette, level1);

    // Rail drag (#239): (a) a drag whose slot moves the tile (insertion line), (b) a drag over
    // a no-op slot (no line). Both drag the second tile; `pointer_dy` is the pointer's offset
    // from that tile's top: 150 lands in slot 5 (between `tably-site` and `infra`), 20 in the
    // source's own slot (no line).
    let mut drag_card = |x: f32, pointer_dy: f32| {
        let rect = Rect::new(x, y, rail_w, V0516_CARD_H);
        let base = Sidebar::new(rect, true)
            .with_rail(ProjectRail::new(Rect::default()).with_tiles(tiles()));
        let source = 1;
        let tile = base.rail.tile_rect(source).expect("tile");
        let drag = RailDragView {
            source,
            pointer_y: tile.y + pointer_dy,
            grab_dy: ProjectRail::CELL_PX / 2.0,
        };
        let rail = base.rail.clone().with_drag(Some(drag));
        base.with_rail(rail).draw(canvas, fonts, palette, level1);
    };
    let drag_a_x = collapsed.right() + 40.0;
    drag_card(drag_a_x, 150.0);
    let drag_b_x = drag_a_x + rail_w + 24.0;
    drag_card(drag_b_x, 20.0);
    let drags_right = drag_b_x + rail_w;
    Text::new(
        Rect::new(drag_a_x, y + V0516_CARD_H + 4.0, 280.0, 16.0),
        "Rail drag (#239): moves | no-op",
        TextStyle::BodySm,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    // Row variants, one column of width 239 (the panel's width).
    let col_w = sidebar.panel_rect().map_or(0.0, |r| r.width);
    let wraps = drags_right + 40.0 + col_w + CANVAS_PAD_X > canvas_width;
    let (col_x, mut col_y) = if wraps {
        (CANVAS_PAD_X, y + V0516_CARD_H + 16.0)
    } else {
        (drags_right + 40.0, y)
    };
    let variants = [
        v0516_item(
            "claude",
            Some((
                "~/projects/very/deep/directory/tree/crates/noriba-gui",
                TruncateMode::Start,
            )),
            none,
            None,
            false,
        ),
        v0516_item(
            "fmv",
            Some(("AKICHI · fmv", TruncateMode::Middle)),
            TerminalBadges {
                remote: Some(BadgeKind::RemoteWindows),
                stale: true,
                ..none
            },
            None,
            false,
        ),
        v0516_item(
            "claude",
            Some(("tsukune", TruncateMode::Middle)),
            waiting,
            Some("2m"),
            false,
        ),
    ];
    for mut item in variants {
        item.rect = Rect::new(col_x, col_y, col_w, TerminalListItem::HEIGHT_PX);
        item.draw(canvas, fonts, palette);
        col_y += V0516_ROW_PITCH;
    }

    let rows_h = if wraps { V0516_ROWS_WRAP_H } else { 0.0 };

    // List pane (#298): 4-row list, and 40-row list capped at half the panel and scrolled
    // with disabled insert buttons.
    let list_y = y + V0516_CARD_H + rows_h + 24.0;
    // The first row is a plain-text row (it opens nothing): its label is dimmer.
    let short_rows = vec![
        "Mode  LastWriteTime  Length Name".into(),
        "~/projects/noriba/crates/noriba-gallery/src/widgets/sidebar_list_pane.rs".into(),
        "#298 Sidebar: show a per-terminal list in the lower part of the panel, filled from noriba-cli".into(),
        "サイドバーのターミナル別リスト表示を3行折り返しに対応させる".into(),
    ];
    Sidebar::new(
        Rect::new(
            CANVAS_PAD_X,
            list_y,
            Sidebar::DEFAULT_WIDTH_PX,
            V0516_CARD_H,
        ),
        false,
    )
    .with_rail(ProjectRail::new(Rect::default()).with_tiles(tiles()))
    .with_panel(
        SidebarPanel::new(Rect::default())
            .with_current(current.clone())
            .with_elsewhere(elsewhere.clone()),
    )
    .with_list(
        SidebarListPane::unplaced("FILES · 4", short_rows)
            .with_openable(&[false, true, true, true]),
    )
    .draw(canvas, fonts, palette, level1);

    let many_rows: Vec<String> = (1..=40)
        .map(|i| format!("Issue #{i} — sidebar list item"))
        .collect();
    Sidebar::new(
        Rect::new(
            CANVAS_PAD_X + Sidebar::DEFAULT_WIDTH_PX + 40.0,
            list_y,
            Sidebar::DEFAULT_WIDTH_PX,
            V0516_CARD_H,
        ),
        false,
    )
    .with_rail(ProjectRail::new(Rect::default()).with_tiles(tiles()))
    .with_panel(
        SidebarPanel::new(Rect::default())
            .with_current(current.clone())
            .with_elsewhere(elsewhere.clone()),
    )
    .with_list(
        SidebarListPane::unplaced("ISSUES · 40", many_rows)
            .with_scroll_y(45.0)
            .with_insert_enabled(false),
    )
    .draw(canvas, fonts, palette, level1);

    // Display-only list (#318): no insert buttons, every row in the normal color.
    let progress_rows: Vec<String> = vec![
        "✅ Task 1: protocol flag".into(),
        "✅ Task 2: CLI flag".into(),
        "🔄 Task 3: pane — Stage 1 review, round 2".into(),
        "⬜ Task 4: GUI wiring".into(),
        "⬜ Final whole-branch review".into(),
    ];
    Sidebar::new(
        Rect::new(
            CANVAS_PAD_X + 2.0 * (Sidebar::DEFAULT_WIDTH_PX + 40.0),
            list_y,
            Sidebar::DEFAULT_WIDTH_PX,
            V0516_CARD_H,
        ),
        false,
    )
    .with_rail(ProjectRail::new(Rect::default()).with_tiles(tiles()))
    .with_panel(
        SidebarPanel::new(Rect::default())
            .with_current(current.clone())
            .with_elsewhere(elsewhere.clone()),
    )
    .with_list(
        SidebarListPane::unplaced("PROGRESS · 5", progress_rows)
            .with_openable(&[true, true, false, false, false])
            .with_display_only(true),
    )
    .draw(canvas, fonts, palette, level1);

    // A remote terminal's list (#474): display-only and without a close button.
    let third_right = CANVAS_PAD_X + 3.0 * Sidebar::DEFAULT_WIDTH_PX + 2.0 * 40.0;
    let remote_beside = third_right + V0516_REMOTE_LIST_GAP;
    let list_wraps = remote_beside + Sidebar::DEFAULT_WIDTH_PX > canvas_width;
    let (remote_x, remote_y) = if list_wraps {
        (CANVAS_PAD_X, list_y + V0516_LIST_ROW_H)
    } else {
        (remote_beside, list_y)
    };
    let remote_rows: Vec<String> = vec![
        "✅ Task 1: wire frame".into(),
        "✅ Task 2: list pane".into(),
        "🔄 Task 3: publisher".into(),
        "⬜ Task 4: viewer".into(),
    ];
    Sidebar::new(
        Rect::new(remote_x, remote_y, Sidebar::DEFAULT_WIDTH_PX, V0516_CARD_H),
        false,
    )
    .with_rail(ProjectRail::new(Rect::default()).with_tiles(tiles()))
    .with_panel(
        SidebarPanel::new(Rect::default())
            .with_current(current.clone())
            .with_elsewhere(elsewhere.clone()),
    )
    .with_list(
        SidebarListPane::unplaced("SDD PROGRESS · 4", remote_rows)
            .with_display_only(true)
            .with_closable(false),
    )
    .draw(canvas, fonts, palette, level1);
    Text::new(
        Rect::new(
            remote_x,
            remote_y + V0516_CARD_H + 4.0,
            Sidebar::DEFAULT_WIDTH_PX,
            16.0,
        ),
        "Remote list (no close button)",
        TextStyle::BodySm,
        palette.on_surface_variant,
    )
    .draw(canvas, fonts);

    let list_wrap_h = if list_wraps { V0516_LIST_WRAP_H } else { 0.0 };
    CAPTION_HEIGHT
        + V0516_NOTE_H
        + V0516_CARD_H
        + rows_h
        + V0516_LIST_ROW_H
        + list_wrap_h
        + SECTION_GAP
}
