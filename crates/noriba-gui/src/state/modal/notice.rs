//! #359: a message with one OK button (a terminal that could not be started).
//! Built from plain paragraphs; wrapping and the line cap live here so the
//! modal stays pure and testable on any host.

use std::time::Instant;

use noriba_gallery::target_wrap::TARGET_LINE_CELLS;
use noriba_terminal::char_cell_width;

use super::{Modal, ModalAnimation, ModalForm};

/// Cells per wrapped line of a notice. The body is drawn in the monospace
/// style (like the open-target lines), so this is the open-target budget.
pub const NOTICE_LINE_CELLS: usize = TARGET_LINE_CELLS;
/// Most lines a notice shows; the last kept line becomes `…` past this.
pub const NOTICE_MAX_LINES: usize = 14;
/// Most lines one paragraph may wrap to.
const NOTICE_PARAGRAPH_MAX_LINES: usize = 6;

/// Width of `s` in terminal cells.
fn cells(s: &str) -> usize {
    s.chars().map(|c| char_cell_width(c) as usize).sum()
}

/// Wraps one paragraph to `NOTICE_LINE_CELLS` cells, breaking at the last
/// space that fits (the space is dropped) or right after a wide (CJK)
/// character. A token longer than a line is cut by cells, like
/// `wrap_target`. More than `NOTICE_PARAGRAPH_MAX_LINES` lines become the
/// first 3, a line `…`, and the last 2.
fn wrap_paragraph(p: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0usize;
    for ch in p.chars() {
        let w = char_cell_width(ch) as usize;
        let mut dropped = false;
        while cur_w + w > NOTICE_LINE_CELLS && !cur.is_empty() {
            if ch == ' ' {
                lines.push(std::mem::take(&mut cur));
                cur_w = 0;
                dropped = true;
                break;
            }
            // The last break point: (end of the line, start of the rest).
            let mut best: Option<(usize, usize)> = None;
            for (i, c) in cur.char_indices() {
                if c == ' ' && i > 0 {
                    best = Some((i, i + 1));
                } else if char_cell_width(c) == 2 {
                    best = Some((i + c.len_utf8(), i + c.len_utf8()));
                }
            }
            let rest = match best {
                Some((end, start)) => {
                    let rest = cur[start..].to_string();
                    cur.truncate(end);
                    rest
                }
                None => String::new(),
            };
            lines.push(std::mem::replace(&mut cur, rest));
            cur_w = cells(&cur);
        }
        if dropped {
            continue;
        }
        if ch == ' ' && cur.is_empty() {
            continue;
        }
        cur.push(ch);
        cur_w += w;
    }
    let cur = cur.trim_end();
    if !cur.is_empty() {
        lines.push(cur.to_string());
    }
    if lines.len() > NOTICE_PARAGRAPH_MAX_LINES {
        let tail = lines.split_off(lines.len() - 2);
        lines.truncate(3);
        lines.push("…".to_string());
        lines.extend(tail);
    }
    lines
}

impl Modal {
    /// The wrapped body lines of a Notice; `None` for any other modal.
    #[doc(hidden)]
    pub fn notice_lines(&self) -> Option<&[String]> {
        match &self.form {
            ModalForm::Notice { lines, .. } => Some(lines),
            _ => None,
        }
    }

    /// One OK button; Esc, Enter, OK and a scrim click close it.
    /// Each paragraph is wrapped to `NOTICE_LINE_CELLS` cells at spaces or
    /// after a wide character (at most 6 lines each); the total is capped at
    /// `NOTICE_MAX_LINES`, the last kept line replaced by `…`.
    pub fn notice(title: impl Into<String>, paragraphs: &[String]) -> Self {
        let mut lines: Vec<String> = paragraphs.iter().flat_map(|p| wrap_paragraph(p)).collect();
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
    fn a_full_line_of_cells_fits_the_notice_body() {
        let size = noriba_gallery::tokens::TextStyle::CodeBody.size_px();
        let body = noriba_gallery::widgets::ModalFrame::DEFAULT_WIDTH_DIP
            - noriba_gallery::widgets::ModalFrame::BODY_PADDING_DIP * 2.0;
        assert!(
            NOTICE_LINE_CELLS as f32 * noriba_gallery::target_wrap::MONO_CELL_EM * size <= body
        );
    }

    #[test]
    fn english_prose_breaks_only_at_spaces() {
        let text = "PowerShell 7 (pwsh.exe) could not be started. The system cannot find the file specified. (os error 2)";
        let modal = Modal::notice("T", &[text.to_string()]);
        let ModalForm::Notice { lines, .. } = &modal.form else {
            panic!("Notice form");
        };
        assert!(lines.len() > 1);
        assert_eq!(lines.join(" "), text);
        for l in lines {
            assert!(cells(l) <= NOTICE_LINE_CELLS, "too wide: {l:?}");
        }
    }

    #[test]
    fn a_path_without_spaces_is_cut_by_cells() {
        let path = "C:\\".to_string() + &"abcdefghij".repeat(12);
        assert_eq!(path.chars().count(), 123);
        let modal = Modal::notice("T", std::slice::from_ref(&path));
        let ModalForm::Notice { lines, .. } = &modal.form else {
            panic!("Notice form");
        };
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].chars().count(), NOTICE_LINE_CELLS);
        assert_eq!(lines.concat(), path);
    }

    fn notice_lines(paragraph: &str) -> Vec<String> {
        let modal = Modal::notice("T", &[paragraph.to_string()]);
        let ModalForm::Notice { lines, .. } = modal.form else {
            panic!("Notice form");
        };
        lines
    }

    #[test]
    fn a_paragraph_past_six_lines_keeps_three_head_an_ellipsis_and_two_tail() {
        // 80 words wrap to 9 lines of 8 or 9 words before the elision.
        let lines = notice_lines(&"word ".repeat(80));
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[3], "…");
        let full = ["word"; 9].join(" ");
        for l in &lines[..3] {
            assert_eq!(l, &full);
            assert_eq!(cells(l), 44);
        }
        assert_eq!(lines[4], full);
        assert_eq!(lines[5], ["word"; 80 - 9 * 8].join(" "));
    }

    #[test]
    fn a_long_path_is_cut_by_cells_then_elided() {
        let path = "abcdefghij".repeat(40);
        let lines = notice_lines(&path);
        assert_eq!(lines.len(), 6);
        assert_eq!(lines[3], "…");
        // 400 cells = 9 full lines of 44 and one of 4.
        assert_eq!(lines[0], path[..44]);
        assert_eq!(lines[2], path[88..132]);
        assert_eq!(lines[4], path[path.len() - 48..path.len() - 4]);
        assert_eq!(lines[5], path[path.len() - 4..]);
    }

    #[test]
    fn a_break_is_allowed_right_after_a_wide_character() {
        let text = "failed to spawn: 指定されたファイルが見つかりません。 (os error 2)";
        let lines = notice_lines(text);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[0].starts_with("failed to spawn: 指定"));
        assert_eq!(
            format!("{}{}", lines[0], lines[1]).replace(' ', ""),
            text.replace(' ', "")
        );
        for l in &lines {
            assert!(cells(l) <= NOTICE_LINE_CELLS, "too wide: {l:?}");
        }
    }

    #[test]
    fn cjk_text_fits_44_cells_per_line() {
        let text = "ファイルが見つかりません。".repeat(6);
        let modal = Modal::notice("T", &[text]);
        let ModalForm::Notice { lines, .. } = &modal.form else {
            panic!("Notice form");
        };
        assert!(lines.len() > 1);
        for l in lines {
            assert!(cells(l) <= NOTICE_LINE_CELLS, "too wide: {l:?}");
        }
        assert_eq!(cells(&lines[0]), 44);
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
    fn long_paragraph_wraps_to_at_most_six_lines_of_line_cells() {
        let modal = Modal::notice("T", &[long_text()]);
        let ModalForm::Notice { lines, .. } = &modal.form else {
            panic!("Notice form");
        };
        assert!(lines.len() > 1 && lines.len() <= 6, "{} lines", lines.len());
        for l in lines {
            assert!(cells(l) <= NOTICE_LINE_CELLS, "too wide: {l:?}");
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
            mono_from,
            ..
        } = modal.build_form_view(&[], Rect::new(0.0, 0.0, 1280.0, 800.0))
        else {
            panic!("Notice is drawn as a Confirm view");
        };
        assert_eq!(title, "Could not start");
        assert_eq!(mono_from, Some(0));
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
