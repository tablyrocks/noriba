//! #158: the one line of status text the main terminal header and the remote
//! input panel draw: the status dot, monochrome
//! marks and plain text on one baseline.

use crate::primitives::{Rect, Text};
use crate::text_layout::TextMeasure;
use crate::tokens::{Palette, TextStyle};
use crate::ui_fonts::UiFonts;
use crate::widgets::status_motion::MotionPhase;
use crate::widgets::{
    BadgeKind, DotMotion, DotSurface, STATUS_DOT_PX, StatusDot, StatusTone, draw_mark,
    draw_status_dot,
};
use noriba_render::Canvas;

/// Gap between a dot and the text after it.
pub const LABEL_DOT_GAP_PX: f32 = 6.0;
/// Width of a mark inside a label (the glyph is centred in it).
pub const LABEL_MARK_PX: f32 = 14.0;
/// Gap between a mark and the text after it.
pub const LABEL_MARK_GAP_PX: f32 = 4.0;

/// One piece of a status label, drawn left to right.
#[derive(Debug, Clone, PartialEq)]
pub enum LabelPart {
    /// The status dot (a shape, never a character).
    Dot(StatusDot),
    /// A monochrome mark glyph (messaging role, host OS).
    Mark(BadgeKind),
    Text(String),
}

/// One line of status, derived from `SessionStatus` by `noriba-gui`'s
/// `main_terminal_status_label` (that conversion cannot live here:
/// `SessionStatus` lives in `noriba-gui`, and the dependency direction only
/// runs `noriba-gui` -> `noriba-gallery`, never the reverse).
#[derive(Debug, Clone, PartialEq)]
pub struct StatusLabel {
    pub parts: Vec<LabelPart>,
    pub tone: StatusTone,
}

impl StatusLabel {
    pub fn new(parts: Vec<LabelPart>, tone: StatusTone) -> Self {
        Self { parts, tone }
    }

    /// A label of plain text.
    pub fn plain(text: impl Into<String>, tone: StatusTone) -> Self {
        Self::new(vec![LabelPart::Text(text.into())], tone)
    }

    /// A label that leads with `dot`, then `text`.
    pub fn with_dot(dot: StatusDot, text: impl Into<String>, tone: StatusTone) -> Self {
        Self::new(
            vec![LabelPart::Dot(dot), LabelPart::Text(text.into())],
            tone,
        )
    }

    /// The text parts joined; dots and marks are omitted.
    pub fn text(&self) -> String {
        self.parts
            .iter()
            .filter_map(|p| match p {
                LabelPart::Text(t) => Some(t.as_str()),
                _ => None,
            })
            .collect()
    }

    /// Width of the whole label in `style`, dot and mark slots included.
    pub fn measure(&self, m: &dyn TextMeasure, style: TextStyle) -> f32 {
        self.parts
            .iter()
            .map(|p| match p {
                LabelPart::Dot(_) => STATUS_DOT_PX + LABEL_DOT_GAP_PX,
                LabelPart::Mark(_) => LABEL_MARK_PX + LABEL_MARK_GAP_PX,
                LabelPart::Text(t) => m.measure(style, t),
            })
            .sum()
    }
}

/// Draw `label` in `rect` (its height is the text line height). `on` picks
/// the palette variant that keeps 3:1 contrast: the dark terminal header, or
/// a panel surface. `spin` is the phase of a working agent's dot (#272); the
/// header dot never bounces.
#[allow(clippy::too_many_arguments)]
pub fn draw_status_label(
    canvas: &mut dyn Canvas,
    fonts: &UiFonts,
    palette: &Palette,
    rect: Rect,
    label: &StatusLabel,
    style: TextStyle,
    on: DotSurface,
    spin: Option<MotionPhase>,
) {
    let text_color = label.tone.color_on(palette, on);
    let mark_color = match on {
        DotSurface::TerminalHeader => palette.terminal_fg,
        DotSurface::Panel => palette.on_surface,
    };
    let mut x = rect.x;
    for part in &label.parts {
        if x >= rect.right() {
            break;
        }
        match part {
            LabelPart::Dot(dot) => {
                let center = (x + STATUS_DOT_PX / 2.0, rect.y + rect.height / 2.0);
                let motion = DotMotion { bounce: None, spin };
                draw_status_dot(canvas, palette, center, *dot, on, motion);
                x += STATUS_DOT_PX + LABEL_DOT_GAP_PX;
            }
            LabelPart::Mark(kind) => {
                let slot = Rect::new(
                    x,
                    rect.y + (rect.height - LABEL_MARK_PX) / 2.0,
                    LABEL_MARK_PX,
                    LABEL_MARK_PX,
                );
                draw_mark(canvas, fonts, slot, *kind, mark_color);
                x += LABEL_MARK_PX + LABEL_MARK_GAP_PX;
            }
            LabelPart::Text(t) => {
                let width = fonts.measure(style, t).min((rect.right() - x).max(0.0));
                Text::new(
                    Rect::new(x, rect.y, width, rect.height),
                    t.clone(),
                    style,
                    text_color,
                )
                .draw(canvas, fonts);
                x += width;
            }
        }
    }
}

/// Header text of a dead terminal. A signal death (unix; `signal` is the
/// `strsignal` text, e.g. `"Segmentation fault: 11"`) wins over the exit
/// code, because portable-pty reports code 1 for every signal death.
pub fn dead_status_text(exit_code: Option<u32>, signal: Option<&str>) -> String {
    match (signal.filter(|s| !s.is_empty()), exit_code) {
        (Some(sig), _) => format!("Terminated by signal: {sig}"),
        (None, Some(code)) => format!("Process exited with code {code}"),
        (None, None) => "Process exited unexpectedly".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text_layout::FixedAdvance;
    use crate::widgets::status_motion::MotionPhase;

    #[test]
    fn status_label_measure_counts_dot_and_mark_slots() {
        let m = FixedAdvance::new(10.0);
        let l = StatusLabel::with_dot(StatusDot::Waiting, "ab", StatusTone::Waiting);
        assert_eq!(l.measure(&m, TextStyle::LabelSm), 8.0 + 6.0 + 20.0);
        let l = StatusLabel::new(
            vec![
                LabelPart::Mark(BadgeKind::MsgAutoEnter),
                LabelPart::Text("a".into()),
            ],
            StatusTone::Running,
        );
        assert_eq!(l.measure(&m, TextStyle::LabelSm), 14.0 + 4.0 + 10.0);
    }

    #[test]
    fn text_joins_the_text_parts_only() {
        let l = StatusLabel::new(
            vec![
                LabelPart::Dot(StatusDot::Done),
                LabelPart::Text("a".into()),
                LabelPart::Mark(BadgeKind::Bell),
                LabelPart::Text("b".into()),
            ],
            StatusTone::Success,
        );
        assert_eq!(l.text(), "ab");
    }

    #[test]
    fn dead_text_prefers_the_signal_name() {
        assert_eq!(
            dead_status_text(Some(1), Some("Segmentation fault: 11")),
            "Terminated by signal: Segmentation fault: 11"
        );
        assert_eq!(
            dead_status_text(None, Some("Killed: 9")),
            "Terminated by signal: Killed: 9"
        );
    }

    #[test]
    fn dead_text_falls_back_to_the_exit_code() {
        assert_eq!(
            dead_status_text(Some(1), None),
            "Process exited with code 1"
        );
        assert_eq!(
            dead_status_text(Some(101), Some("")),
            "Process exited with code 101"
        );
    }

    #[test]
    fn dead_text_without_code_or_signal_is_unexpected_exit() {
        assert_eq!(dead_status_text(None, None), "Process exited unexpectedly");
    }

    /// Whether two angles are the same turn position (modulo 2π, 1e-4).
    fn same_angle(a: f32, b: f32) -> bool {
        use std::f32::consts::TAU;
        let d = (a - b).rem_euclid(TAU);
        d < 1e-4 || d > TAU - 1e-4
    }

    /// The start angle of the one arc a running label draws.
    fn running_label_arc_start(spin: Option<MotionPhase>) -> f32 {
        use noriba_render::{DrawCmd, FakeFontLoader, RecordingCanvas};
        use std::rc::Rc;
        let fonts = UiFonts::new(Rc::new(FakeFontLoader::new())).expect("ui fonts");
        let palette = Palette::cool_dark();
        let label = StatusLabel::new(
            vec![LabelPart::Dot(StatusDot::Running)],
            StatusTone::Running,
        );
        let mut canvas = RecordingCanvas::new(1.0);
        draw_status_label(
            &mut canvas,
            &fonts,
            &palette,
            Rect::new(0.0, 0.0, 200.0, 20.0),
            &label,
            TextStyle::LabelSm,
            DotSurface::TerminalHeader,
            spin,
        );
        let arcs: Vec<f32> = canvas
            .cmds
            .iter()
            .filter_map(|c| match c {
                DrawCmd::StrokeArc { start_rad, .. } => Some(*start_rad),
                _ => None,
            })
            .collect();
        assert_eq!(arcs.len(), 1, "{:?}", canvas.cmds);
        arcs[0]
    }

    #[test]
    fn a_running_label_spins_with_the_given_phase() {
        use std::f32::consts::FRAC_PI_2;
        assert!(same_angle(
            running_label_arc_start(Some(MotionPhase(0.5))),
            FRAC_PI_2
        ));
        assert!(same_angle(running_label_arc_start(None), 3.0 * FRAC_PI_2));
    }
}
