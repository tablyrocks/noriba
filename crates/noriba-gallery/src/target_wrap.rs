//! Wrapping of a link / path target for the "Open this link?" confirmation
//! modal (Issue #3). Pure and OS-independent: the real modal
//! (`noriba-gui`) and the gallery showcase both call it, so the two always
//! show the same lines.

use noriba_terminal::char_cell_width;

use crate::tokens::TextStyle;
use crate::widgets::ModalFrame;

/// Longest a wrapped line may be, in terminal cells (CJK / wide = 2). The
/// target is drawn in `TextStyle::CodeBody` (monospace, 0.6 em per cell), so
/// 44 cells are 44 x 7.8 = 343 DIP, inside the 360 DIP body of the modal.
pub const TARGET_LINE_CELLS: usize = 44;
/// Advance of one cell of the monospace font, in em.
pub const MONO_CELL_EM: f32 = 0.6;
/// Most lines shown; a longer target shows head + `…` + tail instead.
pub const TARGET_MAX_LINES: usize = 6;
const HEAD_LINES: usize = 3;
const TAIL_LINES: usize = 2;
/// Leading cells of a target that are always shown, even when it is cut to
/// head + `…` + tail (a wide glyph may end a line one cell early).
pub const TARGET_HEAD_CELLS: usize = HEAD_LINES * (TARGET_LINE_CELLS - 1);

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

/// What the confirmation is about, for its texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenTarget {
    Url,
    Folder,
    File,
    /// A page that noriba's own browser pane will open (#169).
    NoribaBrowser,
}

/// Title of the OpenExternal confirmation.
pub fn open_title(target: OpenTarget) -> &'static str {
    match target {
        OpenTarget::Url => "Open this link?",
        OpenTarget::Folder => "Open this folder?",
        OpenTarget::File => "Open this file?",
        OpenTarget::NoribaBrowser => "Open this link in noriba?",
    }
}

/// First body line of the OpenExternal confirmation.
pub fn open_intro(target: OpenTarget, is_macos: bool) -> &'static str {
    match target {
        OpenTarget::Url => "Your default browser will open:",
        OpenTarget::Folder if is_macos => "Finder will open:",
        OpenTarget::Folder => "File Explorer will open:",
        OpenTarget::File => "Your default app will open:",
        OpenTarget::NoribaBrowser => "noriba's browser will open a page on:",
    }
}

/// The intro line, then the whole target wrapped (head + `…` + tail when
/// long). Line 0 is prose; every later line is the target (drawn in mono).
pub fn open_body_lines(target: OpenTarget, is_macos: bool, shown: &str) -> Vec<String> {
    let mut lines = vec![open_intro(target, is_macos).to_string()];
    lines.extend(wrap_modal_target(shown));
    lines
}

/// Index of the first target line in `open_body_lines`.
pub const OPEN_TARGET_FIRST_LINE: usize = 1;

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

/// Height of the noriba-browser link confirmation (#169): the intro, a host
/// line in the headline style (the registrable domain emphasized), then the
/// full URL in `url_lines` mono lines, dim. Never below 200 DIP.
pub fn browser_confirm_height(url_lines: usize) -> f32 {
    browser_confirm_height_with_host(1, url_lines)
}

/// Cells of the headline (18 px proportional) host a line holds: the body is
/// 360 DIP wide, and a wide letter takes about 12 DIP, so 26 always fit.
pub const HOST_LINE_CELLS: usize = 26;

/// The destination host as the headline lines of the link confirmation: each
/// line is `(dim, strong)` (the subdomain dim, the registrable domain and
/// port emphasized). The host is never elided: a long one wraps over as many
/// lines as it needs (`usize::MAX` lines), so the real app and the gallery
/// sample show the same thing.
pub fn wrap_host(subdomain: &str, registrable_and_port: &str) -> Vec<(String, String)> {
    let full = format!("{subdomain}{registrable_and_port}");
    let dim_chars = subdomain.chars().count();
    let mut offset = 0;
    wrap_target(&full, HOST_LINE_CELLS, usize::MAX)
        .into_iter()
        .map(|line| {
            let n = line.chars().count();
            let dim_n = dim_chars.saturating_sub(offset).min(n);
            offset += n;
            (
                line.chars().take(dim_n).collect(),
                line.chars().skip(dim_n).collect(),
            )
        })
        .collect()
}

/// `browser_confirm_height` for a host wrapped over `host_lines` headline
/// rows (at least one).
pub fn browser_confirm_height_with_host(host_lines: usize, url_lines: usize) -> f32 {
    let intro = TextStyle::BodyMd.line_height_px() + 4.0;
    let host = TextStyle::HeadlineSm.line_height_px() * host_lines.max(1) as f32 + 8.0;
    let url = TextStyle::CodeBody.line_height_px() + 4.0;
    let fitted = ModalFrame::TITLE_HEIGHT_DIP
        + ModalFrame::BODY_PADDING_DIP * 2.0
        + intro
        + host
        + url_lines as f32 * url
        + ModalFrame::FOOTER_HEIGHT_DIP;
    fitted.max(200.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_confirmation_holds_its_rows_and_grows_with_its_url_lines() {
        // The drawn rows (intro, host line, n URL lines) always fit between
        // the title and the footer, however many URL lines there are.
        let body_of = |h: f32| h - ModalFrame::TITLE_HEIGHT_DIP - ModalFrame::FOOTER_HEIGHT_DIP;
        let rows = |n: usize| {
            ModalFrame::BODY_PADDING_DIP * 2.0
                + TextStyle::BodyMd.line_height_px()
                + TextStyle::HeadlineSm.line_height_px()
                + n as f32 * TextStyle::CodeBody.line_height_px()
        };
        for n in 1..=6 {
            assert!(body_of(browser_confirm_height(n)) >= rows(n), "{n} lines");
        }
        assert!(browser_confirm_height(6) > browser_confirm_height(1));
        assert!(browser_confirm_height(1) >= 200.0);
    }

    #[test]
    fn a_spoofing_host_wraps_whole_with_the_subdomain_dim() {
        let lines = wrap_host("accounts.google.com.verify-session.", "example.net");
        assert!(lines.len() > 1, "{lines:?}");
        // Never elided: the lines put back together are the whole host.
        let whole: String = lines.iter().map(|(d, s)| format!("{d}{s}")).collect();
        assert_eq!(whole, "accounts.google.com.verify-session.example.net");
        assert!(!whole.contains('…'));
        assert!(
            lines
                .iter()
                .all(|(d, s)| d.chars().count() + s.chars().count() <= HOST_LINE_CELLS)
        );
        // The registrable domain is the emphasized tail.
        assert_eq!(lines.last().unwrap().1, "example.net");
        // One host line is the plain height, each extra one adds a headline row.
        assert_eq!(
            browser_confirm_height_with_host(1, 2),
            browser_confirm_height(2)
        );
        let row = TextStyle::HeadlineSm.line_height_px();
        assert!(
            browser_confirm_height_with_host(3, 6) - browser_confirm_height_with_host(1, 6)
                >= 2.0 * row - 0.01
        );
    }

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
    fn a_full_line_of_cells_fits_the_modal_body() {
        let size = TextStyle::CodeBody.size_px();
        let body = ModalFrame::DEFAULT_WIDTH_DIP - ModalFrame::BODY_PADDING_DIP * 2.0;
        assert!(TARGET_LINE_CELLS as f32 * MONO_CELL_EM * size <= body);
    }

    #[test]
    fn open_texts_per_target() {
        assert_eq!(open_title(OpenTarget::Url), "Open this link?");
        assert_eq!(open_title(OpenTarget::Folder), "Open this folder?");
        assert_eq!(open_title(OpenTarget::File), "Open this file?");
        assert_eq!(open_intro(OpenTarget::Folder, true), "Finder will open:");
        assert_eq!(
            open_intro(OpenTarget::Folder, false),
            "File Explorer will open:"
        );
        let lines = open_body_lines(OpenTarget::Url, false, "https://a.example/x");
        assert_eq!(
            lines,
            ["Your default browser will open:", "https://a.example/x"]
        );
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
        let s = "a".repeat(TARGET_LINE_CELLS);
        assert_eq!(wrap_modal_target(&s), std::slice::from_ref(&s));
        let l = wrap_modal_target(&format!("{s}b"));
        assert_eq!(l, [s, "b".to_string()]);
    }

    #[test]
    fn wide_characters_count_two_cells() {
        let s = "あ".repeat(TARGET_LINE_CELLS / 2 + 1);
        let l = wrap_modal_target(&s);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], "あ".repeat(TARGET_LINE_CELLS / 2));
        assert!(l.iter().all(|x| cells(x) <= TARGET_LINE_CELLS));
        // A wide char never straddles the limit: 55 narrow + 1 wide -> wide wraps.
        let l = wrap_modal_target(&format!("{}あ", "a".repeat(TARGET_LINE_CELLS - 1)));
        assert_eq!(l, ["a".repeat(TARGET_LINE_CELLS - 1), "あ".to_string()]);
    }

    #[test]
    fn six_lines_are_shown_in_full() {
        let s = "x".repeat(TARGET_LINE_CELLS * 6);
        let l = wrap_modal_target(&s);
        assert_eq!(l.len(), 6);
        assert!(!l.contains(&"…".to_string()));
    }

    #[test]
    fn a_longer_target_shows_three_head_lines_an_ellipsis_and_two_tail_lines() {
        let s: String = (0..TARGET_LINE_CELLS * 8)
            .map(|i| char::from(b'a' + (i % 26) as u8))
            .collect();
        let l = wrap_modal_target(&s);
        assert_eq!(l.len(), 6);
        assert_eq!(l[3], "…");
        assert!(s.starts_with(&l[0]) && l[0].len() == TARGET_LINE_CELLS);
        assert!(s.ends_with(&l[5]));
        assert_eq!(l[4], &s[TARGET_LINE_CELLS * 6..TARGET_LINE_CELLS * 7]);
        assert!(l.iter().all(|x| cells(x) <= TARGET_LINE_CELLS));
    }
}
