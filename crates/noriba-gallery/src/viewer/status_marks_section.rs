//! The #158 unified status marks on the Widgets page: every status dot on both surfaces it sits
//! on, every monochrome glyph mark, a row and a card caught at the top of the bounce, and a working
//! agent's row caught mid-spin (#272), and a row and a card holding deliveries (#438).
//! Kept apart from `widget_sections` to keep that file under the size limit.

use crate::primitives::{ElevationShadow, InteractionState, Rect, Text};
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::viewer::sections::{CANVAS_PAD_X, CAPTION_HEIGHT, SECTION_GAP, draw_caption};
use crate::widgets::status_motion::{DotMotion, MotionPhase, RowMotion};
use crate::widgets::{
    BADGE_SIZE_PX, BadgeKind, DotSurface, PreviewCard, STATUS_DOT_PX, StatusDot, TerminalBadges,
    TerminalListItem, WaitKind, draw_mark, draw_status_dot,
};
use noriba_render::{Bounds, Canvas};

const STRIP_H: f32 = 36.0;
const STRIP_GAP: f32 = 8.0;
const CELL_W: f32 = 150.0;
const ROW_W: f32 = 320.0;
/// The distance from one mark to the next in the marks strip.
const MARK_CELL_W: f32 = 100.0;
/// Space between the motion samples and the held-delivery samples (#438).
const HELD_GAP: f32 = 16.0;
/// The bounce phase of the squashed apex of the hop (the keyframe at 0.42 of the 650 ms hop).
const APEX: MotionPhase = MotionPhase(0.114);
/// The spin phase a working agent is frozen at in the showcase (an eighth of a turn).
const SPIN: MotionPhase = MotionPhase(0.125);

/// The height of the section (the page height is hand-maintained from it).
pub const HEIGHT: f32 = CAPTION_HEIGHT
    + (STRIP_H + STRIP_GAP) * 3.0
    + PreviewCard::HEIGHT_PX * 2.0
    + HELD_GAP
    + 16.0
    + SECTION_GAP;

const DOTS: [(StatusDot, &str); 7] = [
    (StatusDot::Waiting, "Waiting"),
    (StatusDot::Done, "Done"),
    (StatusDot::Error, "Error"),
    (StatusDot::Failed, "Failed"),
    (StatusDot::Running, "Running"),
    (StatusDot::AgentIdle, "AgentIdle"),
    (StatusDot::Process, "Process"),
];

const MARKS: [(BadgeKind, &str); 11] = [
    (BadgeKind::MsgAutoEnter, "msg auto"),
    (BadgeKind::MsgManual, "msg paste"),
    (BadgeKind::MsgHeld, "msg held"),
    (BadgeKind::Dead, "exited"),
    (BadgeKind::Bell, "bell"),
    (BadgeKind::ViewerOpened, "viewer"),
    (BadgeKind::RemoteStale, "stale"),
    (BadgeKind::RemoteMac, "macOS"),
    (BadgeKind::RemoteWindows, "Windows"),
    (BadgeKind::RemoteLinux, "Linux"),
    (BadgeKind::RemoteOther, "other"),
];

/// Draw the section at `top_y`; returns its height.
pub fn draw_status_marks_section(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    shadow: &ElevationShadow,
    canvas_width: f32,
    top_y: f32,
) -> f32 {
    let content_w = canvas_width - CANVAS_PAD_X * 2.0;
    let mut y = top_y;
    draw_caption(
        canvas,
        fonts,
        palette,
        y,
        "Status marks (#158) - dots on a panel / on the terminal header, glyph marks, bounce apex, working spinner, held delivery (#438)",
    );
    y += CAPTION_HEIGHT;

    for (on, fill, ink) in [
        (DotSurface::Panel, palette.surface, palette.on_surface),
        (
            DotSurface::TerminalHeader,
            palette.terminal_header,
            palette.terminal_fg,
        ),
    ] {
        strip(canvas, CANVAS_PAD_X, y, content_w, fill.with_alpha(1.0));
        for (i, (dot, name)) in DOTS.iter().enumerate() {
            let x = CANVAS_PAD_X + 12.0 + i as f32 * CELL_W;
            draw_status_dot(
                canvas,
                palette,
                (x + STATUS_DOT_PX / 2.0, y + STRIP_H / 2.0),
                *dot,
                on,
                dot_motion(*dot),
            );
            label(canvas, fonts, x + STATUS_DOT_PX + 8.0, y, name, ink);
        }
        y += STRIP_H + STRIP_GAP;
    }

    strip(
        canvas,
        CANVAS_PAD_X,
        y,
        content_w,
        palette.surface.with_alpha(1.0),
    );
    for (i, (kind, name)) in MARKS.iter().enumerate() {
        let x = CANVAS_PAD_X + 12.0 + i as f32 * MARK_CELL_W;
        let slot = Rect::new(
            x,
            y + (STRIP_H - BADGE_SIZE_PX) / 2.0,
            BADGE_SIZE_PX,
            BADGE_SIZE_PX,
        );
        draw_mark(canvas, fonts, slot, *kind, palette.on_surface);
        label(
            canvas,
            fonts,
            x + BADGE_SIZE_PX + 6.0,
            y,
            name,
            palette.on_surface,
        );
    }
    y += STRIP_H + STRIP_GAP;

    let waiting = TerminalBadges {
        attention: Some(WaitKind::Permission),
        ..TerminalBadges::default()
    };
    TerminalListItem::new(
        Rect::new(CANVAS_PAD_X, y, ROW_W, TerminalListItem::HEIGHT_PX),
        "claude",
    )
    .with_state(InteractionState::Idle)
    .with_badges(waiting)
    .with_motion(Some(RowMotion {
        bounce: Some(APEX),
        spin: None,
    }))
    .draw(canvas, fonts, palette);
    PreviewCard::new(
        Rect::new(
            CANVAS_PAD_X + ROW_W + 24.0,
            y,
            240.0,
            PreviewCard::HEIGHT_PX,
        ),
        "claude",
    )
    .with_badges(waiting)
    .with_motion(DotMotion {
        bounce: Some(APEX),
        spin: None,
    })
    .draw(canvas, fonts, palette, shadow);

    // The working agent row, caught an eighth of a turn into the spin, beside the waiting card.
    let working = TerminalBadges {
        running: true,
        ..TerminalBadges::default()
    };
    TerminalListItem::new(
        Rect::new(
            CANVAS_PAD_X + ROW_W + 24.0 + 240.0 + 24.0,
            y,
            ROW_W,
            TerminalListItem::HEIGHT_PX,
        ),
        "claude",
    )
    .with_state(InteractionState::Idle)
    .with_badges(working)
    .with_motion(Some(RowMotion {
        bounce: None,
        spin: Some(SPIN),
    }))
    .draw(canvas, fonts, palette);

    // #438: a row and a card whose messaging mark is the hourglass.
    y += PreviewCard::HEIGHT_PX + HELD_GAP;
    let held = TerminalBadges {
        messaging_badge: Some(BadgeKind::MsgHeld),
        ..TerminalBadges::default()
    };
    TerminalListItem::new(
        Rect::new(CANVAS_PAD_X, y, ROW_W, TerminalListItem::HEIGHT_PX),
        "claude",
    )
    .with_badges(held)
    .draw(canvas, fonts, palette);
    PreviewCard::new(
        Rect::new(
            CANVAS_PAD_X + ROW_W + 24.0,
            y,
            240.0,
            PreviewCard::HEIGHT_PX,
        ),
        "claude",
    )
    .with_badges(held)
    .draw(canvas, fonts, palette, shadow);

    HEIGHT
}

/// The motion of a dot in the DOTS strip: Running is frozen at a fixed spin phase.
fn dot_motion(dot: StatusDot) -> DotMotion {
    if dot == StatusDot::Running {
        DotMotion {
            bounce: None,
            spin: Some(SPIN),
        }
    } else {
        DotMotion::default()
    }
}

fn strip(canvas: &mut dyn Canvas, x: f32, y: f32, w: f32, fill: noriba_render::Color) {
    canvas.fill_rect(Bounds::new(x, y, x + w, y + STRIP_H), fill);
}

fn label(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    x: f32,
    y: f32,
    text: &str,
    ink: crate::tokens::Rgb,
) {
    Text::new(
        Rect::new(x, y + (STRIP_H - 16.0) / 2.0, 120.0, 16.0),
        text,
        TextStyle::LabelSm,
        ink,
    )
    .draw(canvas, fonts);
}
