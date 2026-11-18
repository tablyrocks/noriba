//! Pure text layout arithmetic — no Direct2D, no DirectWrite.
//!
//! Widgets need to know how wide a string will be before they can place
//! anything next to it. That measurement can only come from DirectWrite,
//! but everything built on top of it is ordinary arithmetic. Keeping the
//! arithmetic here, behind a trait, is what lets it be unit-tested on any
//! target — the gallery binary cannot be run by CI or by an agent, so
//! logic that hides behind D2D is logic nobody checks.

use crate::tokens::TextStyle;
use unicode_segmentation::UnicodeSegmentation;

/// The one thing layout code needs from the font stack.
///
/// A trait rather than a concrete `&FontLoader` so pure-data geometry and
/// its tests never reach DirectWrite: `FontLoader` owns COM objects and
/// cannot be constructed off-Windows, which would drag every widget's
/// geometry test behind a `cfg`.
pub trait TextMeasure {
    /// Advance width of `text` in `style`, in DIPs at 96 DPI.
    ///
    /// Infallible: a failed measurement must degrade to a slightly wrong
    /// width, never to a missing UI. Implementations log and fall back.
    fn measure(&self, style: TextStyle, text: &str) -> f32;
}

/// The character used to mark elided text. One grapheme, present in both
/// bundled families.
pub const ELLIPSIS: &str = "…";

/// How much a string may exceed its budget and still count as fitting.
///
/// A budget and the width it is compared against reach this module
/// through different f32 arithmetic: a widget asks `preferred_width` for
/// `pad * 2 + label`, while its draw path derives the same quantity from
/// absolute coordinates as `rect.right() - x - pad`. Those agree
/// mathematically and disagree in the last bits — by up to ~1e-4 px at
/// the coordinates a real window produces. With no tolerance a widget
/// sized to exactly its preferred width elides its own label, which is
/// the bug this module exists to prevent, returning as an ellipsis
/// instead of as a wrap. Bit-exact agreement cannot be guaranteed in
/// general, and less so once a layout engine owns the rectangles, so the
/// tolerance belongs here rather than in each widget.
///
/// One hundredth of a pixel is far below anything visible, and
/// `Text::draw` draws with `clip: true`, so a string that
/// overruns its rect by this much is clipped, never drawn outside it.
pub const FIT_TOLERANCE_PX: f32 = 0.01;

/// Whether `w` fits a budget of `max_w`, within `FIT_TOLERANCE_PX`.
fn fits(w: f32, max_w: f32) -> bool {
    w <= max_w + FIT_TOLERANCE_PX
}

/// Shorten `text` from the middle until it measures at most `max_w`,
/// within `FIT_TOLERANCE_PX`.
///
/// Middle rather than tail because the strings this elides are terminal
/// and project names, and a terminal name carries its distinguishing part
/// at the end — `Payment Webhook (:4242)` truncated at the tail loses the
/// port that tells it apart from its neighbours.
///
/// `measure` is taken as an argument so this function has no DirectWrite
/// dependency and can be tested with a fake on any target.
///
/// Assumes `measure` is monotonic non-decreasing in the number of
/// graphemes — the search's upper bound (the whole string plus an
/// ellipsis cannot fit if the whole string did not) rests on it.
pub fn middle_truncate(text: &str, max_w: f32, measure: impl Fn(&str) -> f32) -> String {
    if text.is_empty() {
        return String::new();
    }
    if fits(measure(text), max_w) {
        return text.to_string();
    }
    if !fits(measure(ELLIPSIS), max_w) {
        // The box cannot even hold the marker; drawing a lone ellipsis
        // wider than its rect is worse than drawing nothing.
        return String::new();
    }

    let graphemes: Vec<&str> = text.graphemes(true).collect();

    // Binary search the largest `k` (graphemes kept, split around the
    // ellipsis) that still fits. Invariant: `lo` always fits, `hi` never
    // does. `lo = 0` is the bare ellipsis, checked to fit above; `hi =
    // len` is the whole string plus an ellipsis, which is wider than the
    // whole string and so cannot fit.
    let mut lo = 0usize;
    let mut hi = graphemes.len();
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if fits(measure(&compose(&graphemes, mid)), max_w) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    compose(&graphemes, lo)
}

/// Shorten `text` from the start, keeping its tail: `…` plus the last
/// graphemes that still measure at most `max_w` (spec D7). Meant for paths,
/// whose distinguishing part is the end.
///
/// Same contract as `middle_truncate`: a box too small for the marker yields
/// an empty string, and `measure` must be monotonic in the grapheme count.
pub fn start_truncate(text: &str, max_w: f32, measure: impl Fn(&str) -> f32) -> String {
    if text.is_empty() {
        return String::new();
    }
    if fits(measure(text), max_w) {
        return text.to_string();
    }
    if !fits(measure(ELLIPSIS), max_w) {
        return String::new();
    }
    let graphemes: Vec<&str> = text.graphemes(true).collect();
    let compose_tail = |k: usize| -> String {
        let mut out = String::from(ELLIPSIS);
        for piece in &graphemes[graphemes.len() - k..] {
            out.push_str(piece);
        }
        out
    };
    // Invariant: `lo` tails fit, `hi` never does (`len` tails plus the
    // marker is wider than the whole string, which did not fit).
    let mut lo = 0usize;
    let mut hi = graphemes.len();
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if fits(measure(&compose_tail(mid)), max_w) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    compose_tail(lo)
}

/// Shorten `text` from the end, keeping its head: the first graphemes that
/// still measure at most `max_w` (with the marker), then `…` (#144, the tray
/// popup's long titles and details).
///
/// Same contract as `middle_truncate`: a box too small for the marker yields
/// an empty string, and `measure` must be monotonic in the grapheme count.
pub fn end_truncate(text: &str, max_w: f32, measure: impl Fn(&str) -> f32) -> String {
    if text.is_empty() {
        return String::new();
    }
    if fits(measure(text), max_w) {
        return text.to_string();
    }
    if !fits(measure(ELLIPSIS), max_w) {
        return String::new();
    }
    let graphemes: Vec<&str> = text.graphemes(true).collect();
    let compose_head = |k: usize| -> String {
        let mut out: String = graphemes[..k].concat();
        out.push_str(ELLIPSIS);
        out
    };
    // Invariant: `lo` heads fit, `hi` never does.
    let mut lo = 0usize;
    let mut hi = graphemes.len();
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if fits(measure(&compose_head(mid)), max_w) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    compose_head(lo)
}

/// Fold `text` into at most `max_lines` lines of at most `max_w` each, breaking
/// between graphemes, and end the last line with `…` when text remains (#238,
/// the rail and icon button tooltip's long project names).
///
/// Graphemes rather than words because CJK project names have no spaces to
/// break at. Not `TextRun { wrap: true }` because that cannot report how many
/// lines it made, so a line cap with `…` is impossible there. Spaces are kept
/// verbatim. Every line takes at least one grapheme, even one that does not
/// fit, so the fold always progresses. Same contract as `end_truncate`:
/// `measure` must be monotonic in the grapheme count.
pub fn wrap_graphemes(
    text: &str,
    max_w: f32,
    max_lines: usize,
    measure: impl Fn(&str) -> f32,
) -> Vec<String> {
    let graphemes: Vec<&str> = text.graphemes(true).collect();
    let mut lines = Vec::new();
    let mut start = 0usize;
    while start < graphemes.len() && lines.len() < max_lines {
        let rest = graphemes.len() - start;
        // Invariant: `lo` graphemes are taken (one is forced), `hi` never fit.
        let mut lo = 1usize;
        let mut hi = rest + 1;
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if fits(measure(&graphemes[start..start + mid].concat()), max_w) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        if lines.len() + 1 == max_lines && start + lo < graphemes.len() {
            // Text remains after the last line: it takes all of it, shortened.
            lines.push(end_truncate(&graphemes[start..].concat(), max_w, &measure));
            break;
        }
        lines.push(graphemes[start..start + lo].concat());
        start += lo;
    }
    lines
}

/// Keep `k` graphemes, `ceil(k/2)` from the front and the rest from the
/// back, with the ellipsis between them.
fn compose(graphemes: &[&str], k: usize) -> String {
    let head = k.div_ceil(2);
    let tail = k - head;
    let mut out = String::new();
    for piece in &graphemes[..head] {
        out.push_str(piece);
    }
    out.push_str(ELLIPSIS);
    for piece in &graphemes[graphemes.len() - tail..] {
        out.push_str(piece);
    }
    out
}

/// A `TextMeasure` for unit tests: every grapheme is `per_grapheme` wide.
///
/// Lets widget geometry tests keep running on every target — `FontLoader`
/// owns COM objects and cannot be built off-Windows. Declared outside
/// `mod tests` (rather than `pub(super)` inside it) so other modules'
/// tests can use it too.
#[cfg(test)]
pub(crate) struct FixedAdvance {
    pub per_grapheme: f32,
}

#[cfg(test)]
impl FixedAdvance {
    pub fn new(per_grapheme: f32) -> Self {
        Self { per_grapheme }
    }
}

#[cfg(test)]
impl TextMeasure for FixedAdvance {
    fn measure(&self, _style: TextStyle, text: &str) -> f32 {
        self.per_grapheme * text.graphemes(true).count() as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One unit per grapheme. Deliberately not character or byte based —
    /// it has to agree with what `middle_truncate` splits on.
    fn fake(text: &str) -> f32 {
        text.graphemes(true).count() as f32
    }

    #[test]
    fn text_that_fits_is_returned_unchanged() {
        let out = middle_truncate("abcdef", 6.0, fake);
        assert_eq!(out, "abcdef");
    }

    #[test]
    fn end_truncate_keeps_the_head_and_ends_with_the_marker() {
        assert_eq!(end_truncate("abcdef", 6.0, fake), "abcdef");
        assert_eq!(end_truncate("abcdef", 4.0, fake), "abc…");
        assert_eq!(end_truncate("abcdef", 1.0, fake), "…");
        assert_eq!(end_truncate("abcdef", 0.5, fake), "");
        assert_eq!(end_truncate("", 4.0, fake), "");
    }

    #[test]
    fn wrap_graphemes_keeps_a_fitting_text_on_one_line() {
        assert_eq!(wrap_graphemes("abc", 5.0, 3, fake), vec!["abc"]);
    }

    #[test]
    fn wrap_graphemes_breaks_cjk_names_between_graphemes() {
        assert_eq!(
            wrap_graphemes("PM反省会の議事録", 4.0, 3, fake),
            vec!["PM反省", "会の議事", "録"]
        );
    }

    #[test]
    fn wrap_graphemes_ends_the_last_line_with_the_marker_when_text_remains() {
        assert_eq!(
            wrap_graphemes("abcdefghijkl", 3.0, 3, fake),
            vec!["abc", "def", "gh…"]
        );
    }

    #[test]
    fn wrap_graphemes_takes_one_grapheme_per_line_when_none_fits() {
        assert_eq!(wrap_graphemes("ab", 0.5, 3, fake), vec!["a", "b"]);
    }

    #[test]
    fn wrap_graphemes_of_nothing_is_no_line() {
        assert!(wrap_graphemes("", 4.0, 3, fake).is_empty());
        assert!(wrap_graphemes("abc", 4.0, 0, fake).is_empty());
    }

    #[test]
    fn wrap_graphemes_exact_fit_across_lines_has_no_marker() {
        assert_eq!(wrap_graphemes("abcdef", 3.0, 3, fake), vec!["abc", "def"]);
    }

    #[test]
    fn wrap_graphemes_keeps_a_lone_grapheme_on_the_last_line() {
        assert_eq!(wrap_graphemes("ab", 0.5, 2, fake), vec!["a", "b"]);
        assert_eq!(wrap_graphemes("a", 0.5, 1, fake), vec!["a"]);
    }

    #[test]
    fn wrap_graphemes_does_not_panic_when_nothing_fits_at_the_last_line() {
        assert_eq!(wrap_graphemes("abcd", 0.5, 2, fake).len(), 2);
    }

    #[test]
    fn one_unit_over_drops_from_the_middle() {
        // "abcdef" is 6; at 5 the widest fit is 2 head + 2 tail + marker.
        assert_eq!(middle_truncate("abcdef", 5.0, fake), "ab…ef");
    }

    #[test]
    fn result_never_exceeds_the_budget() {
        for max_w in [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0] {
            let out = middle_truncate("abcdefghij", max_w, fake);
            assert!(
                fits(fake(&out), max_w),
                "max_w {max_w} produced {out:?} of width {}",
                fake(&out)
            );
        }
    }

    #[test]
    fn a_budget_short_by_a_float_hair_still_fits() {
        // The bug this guards: a widget sized to exactly its preferred
        // width derives its text budget through different arithmetic and
        // lands a few ulp short. Without a tolerance that elides a label
        // which was supposed to fit exactly. These two numbers are a real
        // pair produced by PillButton's own two paths.
        //
        // The measurer is per-grapheme rather than constant so the
        // pre-fix failure is the one the real bug produces — "P…" — and
        // not the empty string a constant measurer falls into when the
        // ellipsis is deemed not to fit either.
        let label_w = 32.210026_f32;
        let budget = 32.20996_f32;
        let per = label_w / 3.0;
        let measure = move |s: &str| per * s.graphemes(true).count() as f32;
        assert!(budget < label_w, "the premise of this test");
        assert_eq!(middle_truncate("PS5", budget, measure), "PS5");
    }

    #[test]
    fn keeps_the_first_and_last_grapheme_when_there_is_room() {
        let out = middle_truncate("Payment Webhook (:4242)", 12.0, fake);
        assert!(out.starts_with('P'), "{out:?}");
        assert!(out.ends_with(')'), "{out:?}");
        assert!(out.contains(ELLIPSIS), "{out:?}");
    }

    #[test]
    fn a_box_narrower_than_the_marker_yields_nothing() {
        assert_eq!(middle_truncate("abcdef", 0.5, fake), "");
    }

    #[test]
    fn empty_input_yields_empty_output() {
        assert_eq!(middle_truncate("", 100.0, fake), "");
    }

    #[test]
    fn never_splits_a_grapheme_cluster() {
        // A ZWJ family emoji is a single grapheme made of several scalars.
        let input = "a👨‍👩‍👦b👩‍💻c";
        let allowed: Vec<&str> = input.graphemes(true).collect();
        for max_w in [1.0, 2.0, 3.0, 4.0, 5.0] {
            let out = middle_truncate(input, max_w, fake);
            for piece in out.graphemes(true) {
                assert!(
                    piece == ELLIPSIS || allowed.contains(&piece),
                    "max_w {max_w} produced {out:?}, which contains {piece:?} — \
                     not a grapheme of the input"
                );
            }
        }
    }

    #[test]
    fn start_truncate_keeps_the_tail() {
        let m = |s: &str| s.graphemes(true).count() as f32 * 10.0;
        assert_eq!(start_truncate("~/projects/noriba", 70.0, m), "…noriba");
        assert_eq!(start_truncate("abc", 100.0, m), "abc");
        assert_eq!(start_truncate("abc", 5.0, m), "");
    }

    #[test]
    fn the_ellipsis_is_a_single_grapheme() {
        // `compose` assumes this when it reasons about budgets.
        assert_eq!(ELLIPSIS.graphemes(true).count(), 1);
    }
}
