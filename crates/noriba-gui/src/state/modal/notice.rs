//! #359: a message with one OK button (a terminal that could not be started).
//! Built from plain paragraphs; wrapping and the line cap live here so the
//! modal stays pure and testable on any host.

use std::time::Instant;

use noriba_gallery::target_wrap::wrap_target;

use super::{Modal, ModalAnimation, ModalForm};

/// Cells per wrapped line of a notice.
pub const NOTICE_LINE_CELLS: usize = 52;
/// Most lines a notice shows; the last kept line becomes `…` past this.
pub const NOTICE_MAX_LINES: usize = 14;
/// Most lines one paragraph may wrap to.
const NOTICE_PARAGRAPH_MAX_LINES: usize = 6;

impl Modal {
    /// One OK button; Esc, Enter, OK and a scrim click close it.
    /// Each paragraph is wrapped to `NOTICE_LINE_CELLS` cells (at most 6 lines
    /// each); the total is capped at `NOTICE_MAX_LINES`, the last kept line
    /// replaced by `…`.
    pub fn notice(title: impl Into<String>, paragraphs: &[String]) -> Self {
        let mut lines: Vec<String> = paragraphs
            .iter()
            .flat_map(|p| wrap_target(p, NOTICE_LINE_CELLS, NOTICE_PARAGRAPH_MAX_LINES))
            .collect();
        if lines.len() > NOTICE_MAX_LINES {
            lines.truncate(NOTICE_MAX_LINES);
            lines[NOTICE_MAX_LINES - 1] = "…".to_string();
        }
        Self {
            form: ModalForm::Notice {
                title: title.into(),
                lines,
            },
            animation: ModalAnimation::Opening {
                started_at: Instant::now(),
            },
            scrim_close_ok: true,
            focused_ordinal: 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::modal::{ModalKeyAction, handle_modal_key};
    use crate::widget_id::WidgetId;
    use crate::widget_tree::node::ModalFormView;
    use noriba_gallery::primitives::{KeyMods, Rect};

    fn long_text() -> String {
        "word ".repeat(40)
    }

    #[test]
    fn short_paragraph_is_one_unchanged_line() {
        let modal = Modal::notice("T", &["Could not start.".to_string()]);
        let ModalForm::Notice { title, lines } = &modal.form else {
            panic!("notice builds a Notice form");
        };
        assert_eq!(title, "T");
        assert_eq!(lines, &vec!["Could not start.".to_string()]);
    }

    #[test]
    fn long_paragraph_wraps_to_at_most_six_lines_of_52_cells() {
        let modal = Modal::notice("T", &[long_text()]);
        let ModalForm::Notice { lines, .. } = &modal.form else {
            panic!("Notice form");
        };
        assert!(lines.len() > 1 && lines.len() <= 6, "{} lines", lines.len());
        for l in lines {
            assert!(l.chars().count() <= NOTICE_LINE_CELLS, "too wide: {l:?}");
        }
    }

    #[test]
    fn empty_paragraph_yields_no_line() {
        let modal = Modal::notice("T", &[String::new(), "a".to_string()]);
        let ModalForm::Notice { lines, .. } = &modal.form else {
            panic!("Notice form");
        };
        assert_eq!(lines, &vec!["a".to_string()]);
    }

    #[test]
    fn total_is_capped_at_14_lines_with_an_ellipsis_last() {
        let paragraphs: Vec<String> = (0..20).map(|i| format!("line {i}")).collect();
        let modal = Modal::notice("T", &paragraphs);
        let ModalForm::Notice { lines, .. } = &modal.form else {
            panic!("Notice form");
        };
        assert_eq!(lines.len(), NOTICE_MAX_LINES);
        assert_eq!(lines.last().map(String::as_str), Some("…"));
        assert_eq!(lines[0], "line 0");
    }

    #[test]
    fn notice_has_one_focusable_ok_and_closes_on_scrim() {
        let modal = Modal::notice("T", &["x".to_string()]);
        assert_eq!(modal.form.kind_name(), "Notice");
        assert!(modal.scrim_close_ok);
        assert_eq!(modal.focusable_count(), 1);
        assert_eq!(modal.initial_focus(), WidgetId::ModalPrimaryButton);
        assert_eq!(modal.focused_widget_id(), WidgetId::ModalPrimaryButton);
    }

    #[test]
    fn enter_confirms_and_escape_cancels() {
        let mut modal = Modal::notice("T", &["x".to_string()]);
        let none = KeyMods::default();
        assert!(matches!(
            handle_modal_key(&mut modal, 0x0D, none, None),
            ModalKeyAction::Confirm
        ));
        assert!(matches!(
            handle_modal_key(&mut modal, 0x1B, none, None),
            ModalKeyAction::Cancel
        ));
    }

    #[test]
    fn form_view_is_one_primary_ok_button() {
        let mut modal = Modal::notice("Could not start", &["why".to_string()]);
        let ModalFormView::Confirm {
            title,
            body_lines,
            buttons,
            ..
        } = modal.build_form_view(&[], Rect::new(0.0, 0.0, 1280.0, 800.0))
        else {
            panic!("Notice is drawn as a Confirm view");
        };
        assert_eq!(title, "Could not start");
        assert_eq!(body_lines, vec!["why".to_string()]);
        assert_eq!(buttons.len(), 1);
        assert_eq!(buttons[0].label, "OK");
        assert_eq!(buttons[0].widget_id, WidgetId::ModalPrimaryButton);
        assert!(buttons[0].focused);
    }

    #[test]
    fn desired_height_is_at_least_200_and_grows_with_lines() {
        let one = Modal::notice("T", &["a".to_string()]).desired_size().1;
        let many: Vec<String> = (0..10).map(|i| format!("l{i}")).collect();
        let ten = Modal::notice("T", &many).desired_size().1;
        assert!(one >= 200.0, "{one}");
        assert!(ten > one, "{ten} <= {one}");
    }
}
