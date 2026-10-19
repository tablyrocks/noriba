//! Folded text search over a document's text (case and whitespace runs are
//! folded), reporting the original lines of each match.

/// Matches beyond this many are dropped and reported as truncated.
pub const MAX_MATCHES: usize = 100;
/// Folded characters of context kept on each side of a match.
pub const EXCERPT_CONTEXT: usize = 40;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextMatch {
    pub first_line: u32,
    pub last_line: u32,
    pub excerpt: String,
    pub matched: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum FindError {
    EmptyQuery,
}

/// Fold for comparison: lowercase, and every whitespace run becomes one space.
pub fn fold(text: &str) -> String {
    folded_chars(text).into_iter().map(|(c, _)| c).collect()
}

/// Folded chars, each with the byte offset of its origin in `text` (a
/// whitespace run maps to its first byte). A char that lowercases to several
/// chars yields all of them at the same offset.
fn folded_chars(text: &str) -> Vec<(char, usize)> {
    let mut out = Vec::with_capacity(text.len());
    let mut in_space = false;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() {
            if !in_space {
                out.push((' ', i));
                in_space = true;
            }
        } else {
            in_space = false;
            out.extend(c.to_lowercase().map(|l| (l, i)));
        }
    }
    out
}

/// Find every non-overlapping match of `query` in `text`. The bool is true
/// when more than [`MAX_MATCHES`] matches exist and the rest were dropped.
pub fn find_in_text(text: &str, query: &str) -> Result<(Vec<TextMatch>, bool), FindError> {
    let needle: Vec<char> = fold(query.trim()).chars().collect();
    if needle.is_empty() {
        return Err(FindError::EmptyQuery);
    }
    let folded = folded_chars(text);
    let chars: Vec<char> = folded.iter().map(|&(c, _)| c).collect();
    // Byte offset of each line start; a byte's line is the count of starts <= it.
    let mut starts = vec![0usize];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    let line_of = |byte: usize| starts.partition_point(|&s| s <= byte) as u32;

    let mut matches = Vec::new();
    let mut i = 0;
    while i + needle.len() <= chars.len() {
        if chars[i..i + needle.len()] != needle[..] {
            i += 1;
            continue;
        }
        if matches.len() == MAX_MATCHES {
            return Ok((matches, true));
        }
        let end = i + needle.len();
        let lo = i.saturating_sub(EXCERPT_CONTEXT);
        let hi = (end + EXCERPT_CONTEXT).min(chars.len());
        let mut excerpt = String::new();
        if lo > 0 {
            excerpt.push('…');
        }
        excerpt.extend(&chars[lo..hi]);
        if hi < chars.len() {
            excerpt.push('…');
        }
        matches.push(TextMatch {
            first_line: line_of(folded[i].1),
            last_line: line_of(folded[end - 1].1),
            excerpt,
            matched: chars[i..end].iter().collect(),
        });
        i = end;
    }
    Ok((matches, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Alpha\nbeta GAMMA\n\ndelta  beta\n";

    #[test]
    fn find_folds_case_and_whitespace_and_reports_lines() {
        let (m, truncated) = find_in_text(TEXT, "BETA").unwrap();
        assert!(!truncated);
        assert_eq!(
            m.iter()
                .map(|m| (m.first_line, m.last_line))
                .collect::<Vec<_>>(),
            vec![(2, 2), (4, 4)]
        );
        assert_eq!(m[0].matched, "beta");
        assert!(m[0].excerpt.contains("beta gamma"), "{}", m[0].excerpt);
        let (m, _) = find_in_text(TEXT, "gamma   delta").unwrap();
        assert_eq!(
            (m[0].first_line, m[0].last_line),
            (2, 4),
            "a query with a space matches across lines"
        );
        assert_eq!(
            find_in_text(TEXT, "  beta ").unwrap().0.len(),
            2,
            "the query is trimmed"
        );
        assert_eq!(find_in_text(TEXT, "zzz").unwrap(), (vec![], false));
        assert_eq!(find_in_text(TEXT, "   "), Err(FindError::EmptyQuery));
        let (m, _) = find_in_text("設計書\nビューア\n", "ビューア").unwrap();
        assert_eq!((m[0].first_line, m[0].last_line), (2, 2));
    }

    #[test]
    fn excerpts_are_bounded_and_matches_are_capped() {
        let long = format!("{}needle{}", "a".repeat(100), "b".repeat(100));
        let (m, _) = find_in_text(&long, "needle").unwrap();
        assert!(m[0].excerpt.starts_with('…') && m[0].excerpt.ends_with('…'));
        assert_eq!(
            m[0].excerpt.chars().count(),
            1 + EXCERPT_CONTEXT + "needle".len() + EXCERPT_CONTEXT + 1
        );
        let (m, _) = find_in_text("needle at the start", "needle").unwrap();
        assert!(!m[0].excerpt.starts_with('…'));
        let many = "x\n".repeat(150);
        let (m, truncated) = find_in_text(&many, "x").unwrap();
        assert_eq!((m.len(), truncated), (MAX_MATCHES, true));
    }
}
