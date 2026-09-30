//! Minimal path glob for manifest `paths`: `*` (within one segment),
//! `**` (zero or more segments) and `?` (one byte). Case-sensitive,
//! `/`-separated, relative to the repository root.

pub fn matches(pattern: &str, path: &str) -> bool {
    let p: Vec<&str> = pattern.split('/').collect();
    let s: Vec<&str> = path.split('/').collect();
    match_segments(&p, &s)
}

fn match_segments(p: &[&str], s: &[&str]) -> bool {
    match p.split_first() {
        None => s.is_empty(),
        Some((&"**", rest)) => (0..=s.len()).any(|i| match_segments(rest, &s[i..])),
        Some((seg, rest)) => {
            !s.is_empty()
                && match_segment(seg.as_bytes(), s[0].as_bytes())
                && match_segments(rest, &s[1..])
        }
    }
}

fn match_segment(p: &[u8], s: &[u8]) -> bool {
    match p.split_first() {
        None => s.is_empty(),
        Some((b'*', rest)) => (0..=s.len()).any(|i| match_segment(rest, &s[i..])),
        Some((b'?', rest)) => !s.is_empty() && match_segment(rest, &s[1..]),
        Some((c, rest)) => s.first() == Some(c) && match_segment(rest, &s[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn literal_and_star() {
        assert!(matches("crates/a/src/lib.rs", "crates/a/src/lib.rs"));
        assert!(matches("crates/*/src/lib.rs", "crates/a/src/lib.rs"));
        assert!(!matches("crates/*/lib.rs", "crates/a/src/lib.rs"));
        assert!(matches(
            "crates/a/src/clipboard*",
            "crates/a/src/clipboard.rs"
        ));
        assert!(matches("crates/a/src/clipboard*", "crates/a/src/clipboard"));
    }

    #[test]
    fn double_star_matches_zero_or_more_segments() {
        assert!(matches("crates/a/**", "crates/a/x.rs"));
        assert!(matches("crates/a/**", "crates/a/b/c/x.rs"));
        assert!(matches("crates/**/x.rs", "crates/x.rs"));
        assert!(matches("crates/**/x.rs", "crates/a/b/x.rs"));
        assert!(!matches("crates/a/**", "crates/b/x.rs"));
    }

    #[test]
    fn question_mark_and_case() {
        assert!(matches("a/?.rs", "a/b.rs"));
        assert!(!matches("a/?.rs", "a/bc.rs"));
        assert!(!matches("a/B.rs", "a/b.rs"));
    }
}
