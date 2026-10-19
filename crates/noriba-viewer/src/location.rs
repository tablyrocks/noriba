//! Locations in the quote form (`12`, `12-20`, `p.3`, `p.3-5`) and the split
//! of a quote argument (`path:12-20 "text"`) into its path and location.

use serde::{Deserialize, Serialize};

/// A line range or a page range, both 1-based and inclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "unit", rename_all = "lowercase")]
pub enum Location {
    Lines { first: u32, last: u32 },
    Pages { first: u32, last: u32 },
}

impl Location {
    pub fn is_pages(self) -> bool {
        matches!(self, Location::Pages { .. })
    }

    pub fn first(self) -> u32 {
        match self {
            Location::Lines { first, .. } | Location::Pages { first, .. } => first,
        }
    }

    pub fn last(self) -> u32 {
        match self {
            Location::Lines { last, .. } | Location::Pages { last, .. } => last,
        }
    }
}

/// `<n>` or `<n>-<m>` with `1 <= n <= m`.
fn parse_range(s: &str) -> Option<(u32, u32)> {
    let num = |t: &str| -> Option<u32> {
        if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        t.parse().ok().filter(|&n| n >= 1)
    };
    let (first, last) = match s.split_once('-') {
        Some((a, b)) => (num(a)?, num(b)?),
        None => {
            let n = num(s)?;
            (n, n)
        }
    };
    (first <= last).then_some((first, last))
}

/// Parse `12`, `12-20`, `p.3` or `p.3-5`.
pub fn parse_location(s: &str) -> Option<Location> {
    if let Some(rest) = s.strip_prefix("p.") {
        let (first, last) = parse_range(rest)?;
        Some(Location::Pages { first, last })
    } else {
        let (first, last) = parse_range(s)?;
        Some(Location::Lines { first, last })
    }
}

/// The inverse of [`parse_location`].
pub fn format_location(loc: Location) -> String {
    let (prefix, first, last) = match loc {
        Location::Lines { first, last } => ("", first, last),
        Location::Pages { first, last } => ("p.", first, last),
    };
    if first == last {
        format!("{prefix}{first}")
    } else {
        format!("{prefix}{first}-{last}")
    }
}

/// Split a quote argument into its path and location. A trailing ` "<text>"`
/// is dropped first (cut at the last ` "` when the argument ends with `"`);
/// then ` p.<n>[-<m>]` as the last word, else the last `:` followed by a line
/// range. Anything else is a bare path.
pub fn split_quote(arg: &str) -> (&str, Option<Location>) {
    let mut s = arg;
    if s.ends_with('"')
        && let Some(i) = s.rfind(" \"")
    {
        s = &s[..i];
    }
    if let Some((path, last)) = s.rsplit_once(' ')
        && last.starts_with("p.")
        && let Some(loc) = parse_location(last)
    {
        return (path, Some(loc));
    }
    if let Some((path, last)) = s.rsplit_once(':')
        && !path.is_empty()
        && let Some(loc @ Location::Lines { .. }) = parse_location(last)
    {
        return (path, Some(loc));
    }
    (s, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations_parse_and_format_in_the_quote_form() {
        assert_eq!(
            parse_location("12"),
            Some(Location::Lines {
                first: 12,
                last: 12
            })
        );
        assert_eq!(
            parse_location("12-20"),
            Some(Location::Lines {
                first: 12,
                last: 20
            })
        );
        assert_eq!(
            parse_location("p.3"),
            Some(Location::Pages { first: 3, last: 3 })
        );
        assert_eq!(
            parse_location("p.3-5"),
            Some(Location::Pages { first: 3, last: 5 })
        );
        for bad in ["0", "20-12", "x", "p.0", "12-", "-3", "", "p.", "1-2-3"] {
            assert_eq!(parse_location(bad), None, "{bad:?}");
        }
        for s in ["12", "12-20", "p.3", "p.3-5"] {
            assert_eq!(format_location(parse_location(s).unwrap()), s);
        }
    }

    #[test]
    fn a_quote_splits_into_its_path_and_location() {
        assert_eq!(
            split_quote("docs/plan.md:12"),
            (
                "docs/plan.md",
                Some(Location::Lines {
                    first: 12,
                    last: 12
                })
            )
        );
        assert_eq!(
            split_quote(r#"docs/plan.md:12-20 "text with: colon and p.3""#),
            (
                "docs/plan.md",
                Some(Location::Lines {
                    first: 12,
                    last: 20
                })
            )
        );
        assert_eq!(
            split_quote(r#"paper.pdf p.3 "…""#),
            ("paper.pdf", Some(Location::Pages { first: 3, last: 3 }))
        );
        assert_eq!(
            split_quote("paper.pdf p.3-4"),
            ("paper.pdf", Some(Location::Pages { first: 3, last: 4 }))
        );
        assert_eq!(split_quote(r"C:\work\a.md"), (r"C:\work\a.md", None));
        assert_eq!(
            split_quote(r"C:\work\a.md:12"),
            (
                r"C:\work\a.md",
                Some(Location::Lines {
                    first: 12,
                    last: 12
                })
            )
        );
        assert_eq!(
            split_quote("/mnt/c/a.md:3"),
            ("/mnt/c/a.md", Some(Location::Lines { first: 3, last: 3 }))
        );
        assert_eq!(split_quote("a.md"), ("a.md", None));
        assert_eq!(split_quote(r#"a.md "quoted only""#), ("a.md", None));
        assert_eq!(split_quote("notes:final.md"), ("notes:final.md", None));
    }
}
