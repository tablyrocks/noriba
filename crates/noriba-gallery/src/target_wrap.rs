//! Wrapping of a link / path target for the "Open this link?" confirmation
//! modal (Issue #3). Pure and OS-independent: the real modal
//! (`noriba-gui`) and the gallery showcase both call it, so the two always
//! show the same lines.

use noriba_terminal::char_cell_width;

use crate::tokens::TextStyle;
use crate::widgets::ModalFrame;

/// Longest a wrapped line may be, in terminal cells (CJK / wide = 2).
pub const TARGET_LINE_CELLS: usize = 56;
/// Most lines shown; a longer target shows head + `…` + tail instead.
pub const TARGET_MAX_LINES: usize = 6;
const HEAD_LINES: usize = 3;
const TAIL_LINES: usize = 2;

/// Wraps `target` into lines of at most `max_cells` cells. More than
/// `max_lines` lines become the first 3, a line `…`, and the last 2, so the
/// start and the end are always visible. `max_lines` must be at least 6.
pub fn wrap_target(target: &str, max_cells: usize, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0usize;
    for ch in target.chars() {
        let w = char_cell_width(ch) as usize;
        if cur_w + w > max_cells && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            cur_w = 0;
        }
        cur.push(ch);
        cur_w += w;
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.len() > max_lines {
        let tail = lines.split_off(lines.len() - TAIL_LINES);
        lines.truncate(HEAD_LINES);
        lines.push("…".to_string());
        lines.extend(tail);
    }
    lines
}

/// `wrap_target` with the modal's own limits.
pub fn wrap_modal_target(target: &str) -> Vec<String> {
    wrap_target(target, TARGET_LINE_CELLS, TARGET_MAX_LINES)
}

/// Height of a confirm modal with `lines` body lines (title, padding, the
/// lines as `draw_modal_body_lines` lays them out, footer), never below the
/// 200 DIP of the two-line confirms.
pub fn confirm_height(lines: usize) -> f32 {
    let line_h = TextStyle::BodyMd.line_height_px();
    let fitted = ModalFrame::TITLE_HEIGHT_DIP
        + ModalFrame::BODY_PADDING_DIP * 2.0
        + lines as f32 * (line_h + 4.0)
        + ModalFrame::FOOTER_HEIGHT_DIP;
    fitted.max(200.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(s: &str) -> usize {
        s.chars().map(|c| char_cell_width(c) as usize).sum()
    }

    #[test]
    fn confirm_height_grows_with_lines_and_never_drops_below_200() {
        assert_eq!(confirm_height(2), 200.0);
        assert!(confirm_height(7) > confirm_height(5));
        let line_h = TextStyle::BodyMd.line_height_px();
        assert!(confirm_height(7) >= 7.0 * (line_h + 4.0));
    }

    #[test]
    fn a_short_target_is_one_line() {
        assert_eq!(
            wrap_modal_target("https://a.example/x"),
            ["https://a.example/x"]
        );
        assert!(wrap_modal_target("").is_empty());
    }

    #[test]
    fn an_exact_fit_stays_on_one_line_and_one_more_cell_wraps() {
        let s = "a".repeat(56);
        assert_eq!(wrap_modal_target(&s), std::slice::from_ref(&s));
        let l = wrap_modal_target(&format!("{s}b"));
        assert_eq!(l, [s, "b".to_string()]);
    }

    #[test]
    fn wide_characters_count_two_cells() {
        let s = "あ".repeat(29); // 58 cells
        let l = wrap_modal_target(&s);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], "あ".repeat(28));
        assert!(l.iter().all(|x| cells(x) <= 56));
        // A wide char never straddles the limit: 55 narrow + 1 wide -> wide wraps.
        let l = wrap_modal_target(&format!("{}あ", "a".repeat(55)));
        assert_eq!(l, ["a".repeat(55), "あ".to_string()]);
    }

    #[test]
    fn six_lines_are_shown_in_full() {
        let s = "x".repeat(56 * 6);
        let l = wrap_modal_target(&s);
        assert_eq!(l.len(), 6);
        assert!(!l.contains(&"…".to_string()));
    }

    #[test]
    fn a_longer_target_shows_three_head_lines_an_ellipsis_and_two_tail_lines() {
        let s: String = (0..56 * 8)
            .map(|i| char::from(b'a' + (i % 26) as u8))
            .collect();
        let l = wrap_modal_target(&s);
        assert_eq!(l.len(), 6);
        assert_eq!(l[3], "…");
        assert!(s.starts_with(&l[0]) && l[0].len() == 56);
        assert!(s.ends_with(&l[5]));
        assert_eq!(l[4], &s[56 * 6..56 * 7]);
        assert!(l.iter().all(|x| cells(x) <= 56));
    }
}
