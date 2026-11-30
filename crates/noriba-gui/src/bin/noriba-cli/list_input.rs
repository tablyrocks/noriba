//! #298: the rows piped to `list set`, one per line as `<label><TAB><target>`
//! (a line without a tab is both). A target is a web URL or a file with an
//! optional `:<line>`; a file is made absolute here, like `view open`.

use std::ffi::{OsStr, OsString};
use std::path::Path;

use noriba_viewer::list::{ListError, ListOpen, ListRow, MAX_ROWS, check_row};
use noriba_viewer::location::{Location, split_quote};
use noriba_viewer::web::WebUrl;

use crate::paths::resolve_path;
use crate::web::{is_url_arg, reason};

fn open_of(target: &str, cwd: &Path, distro: Option<&str>) -> Result<ListOpen, String> {
    if is_url_arg(OsStr::new(target)) {
        return match WebUrl::parse(target) {
            Ok(url) => Ok(ListOpen::Url {
                url: url.as_str().to_string(),
            }),
            Err(e) => Err(reason(&e).to_string()),
        };
    }
    let (path, at) = split_quote(target);
    let line = match at {
        None => None,
        Some(Location::Lines { first, last }) if first == last => Some(first),
        Some(_) => {
            return Err("only <file> or <file>:<line> is accepted (no range or page)".into());
        }
    };
    Ok(ListOpen::File {
        path: resolve_path(&OsString::from(path), cwd, distro),
        line,
    })
}

/// Rows from the text piped to `list set`. `Err` is the stderr text
/// without the `noriba-cli list set: ` prefix and the newline.
pub(crate) fn parse_rows(
    text: &str,
    cwd: &Path,
    distro: Option<&str>,
) -> Result<Vec<ListRow>, String> {
    let mut rows = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((i, raw)) = lines.next() {
        let n = i + 1;
        if raw.trim().is_empty() {
            continue;
        }
        if rows.len() == MAX_ROWS {
            // One row too many: refuse without building the rest. They are
            // only counted, so the message is the one `validate` gives.
            let rest = lines.filter(|(_, l)| !l.trim().is_empty()).count();
            return Err(ListError::TooManyRows(MAX_ROWS + 1 + rest).to_string());
        }
        let mut parts = raw.split('\t');
        let first = parts.next().unwrap_or("").trim();
        let (label, target) = match (parts.next(), parts.next()) {
            (None, _) => (first, first),
            (Some(target), None) => (first, target.trim()),
            (Some(_), Some(_)) => {
                return Err(format!(
                    "line {n}: more than one tab (expected <label><TAB><target>)"
                ));
            }
        };
        if label.is_empty() {
            return Err(format!("line {n}: the label is empty"));
        }
        if target.is_empty() {
            return Err(format!("line {n}: the target is empty"));
        }
        let open = open_of(target, cwd, distro).map_err(|e| format!("line {n}: {e}"))?;
        let row = ListRow {
            label: label.to_string(),
            insert: target.to_string(),
            open,
        };
        // The same per-row check `validate` makes, here where the input line
        // is known (`validate` counts rows, not lines).
        check_row(&row).map_err(|e| format!("line {n}: {e}"))?;
        rows.push(row);
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cwd() -> &'static Path {
        if cfg!(windows) {
            Path::new(r"C:\w\proj")
        } else {
            Path::new("/w/proj")
        }
    }

    fn rows(text: &str) -> Vec<ListRow> {
        parse_rows(text, cwd(), None).unwrap()
    }

    #[test]
    fn a_line_without_a_tab_is_both_the_label_and_the_target() {
        let got = rows("docs/a.md\n");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].label, "docs/a.md");
        assert_eq!(got[0].insert, "docs/a.md");
        assert_eq!(
            got[0].open,
            ListOpen::File {
                path: cwd().join("docs").join("a.md"),
                line: None
            }
        );
    }

    #[test]
    fn a_tab_splits_the_label_from_the_target_and_a_url_is_normalized() {
        let got = rows("#12 Fix the bug\tHTTPS://Example.com/i/12\r\n");
        assert_eq!(got[0].label, "#12 Fix the bug");
        assert_eq!(got[0].insert, "HTTPS://Example.com/i/12");
        assert_eq!(
            got[0].open,
            ListOpen::Url {
                url: "https://example.com/i/12".into()
            }
        );
    }

    #[test]
    fn a_line_number_is_kept_for_the_viewer_and_in_the_inserted_text() {
        let got = rows("main\tsrc/main.rs:42\n");
        assert_eq!(got[0].insert, "src/main.rs:42");
        assert_eq!(
            got[0].open,
            ListOpen::File {
                path: cwd().join("src").join("main.rs"),
                line: Some(42)
            }
        );
    }

    #[test]
    fn blank_lines_are_skipped_and_edges_are_trimmed() {
        let got = rows("\n  a.md  \n\n \t \n  b \t b.md \n");
        assert_eq!(got.len(), 2);
        assert_eq!(
            (got[0].label.as_str(), got[0].insert.as_str()),
            ("a.md", "a.md")
        );
        assert_eq!(
            (got[1].label.as_str(), got[1].insert.as_str()),
            ("b", "b.md")
        );
        assert!(rows("").is_empty());
        assert!(rows("\n\n").is_empty());
    }

    #[test]
    fn rows_past_the_cap_are_counted_not_built() {
        let count = |n: usize| {
            let text: String = (0..n).map(|i| format!("f{i}.md\n")).collect();
            parse_rows(&text, cwd(), None)
        };
        assert_eq!(count(MAX_ROWS).unwrap().len(), MAX_ROWS);
        assert_eq!(
            count(MAX_ROWS + 1).unwrap_err(),
            "too many rows (201; 200 at most)"
        );
        // Blank lines are not rows, and a line past the cap is never parsed.
        let mut text: String = (0..MAX_ROWS).map(|i| format!("f{i}.md\n")).collect();
        text.push_str("\n  \na\tb\tc\nlast.md\n");
        assert_eq!(
            parse_rows(&text, cwd(), None).unwrap_err(),
            "too many rows (202; 200 at most)"
        );
        let started = std::time::Instant::now();
        assert_eq!(
            count(100_000).unwrap_err(),
            "too many rows (100000; 200 at most)"
        );
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn errors_name_the_input_line() {
        let e = |text: &str| parse_rows(text, cwd(), None).unwrap_err();
        assert_eq!(
            e("a\tb\tc\n"),
            "line 1: more than one tab (expected <label><TAB><target>)"
        );
        assert_eq!(e("ok.md\n\tb.md\n"), "line 2: the label is empty");
        assert_eq!(e("a\t\n"), "line 1: the target is empty");
        assert_eq!(
            e("x\tsrc/a.rs:3-9\n"),
            "line 1: only <file> or <file>:<line> is accepted (no range or page)"
        );
        assert_eq!(
            e("\n\nx\thttps://u:p@example.com/\n"),
            "line 3: the URL has userinfo (user:password@), which is not allowed"
        );
    }

    #[test]
    fn a_row_error_names_the_input_line_not_the_row_index() {
        let e = |text: &str| parse_rows(text, cwd(), None).unwrap_err();
        assert_eq!(
            e("\n\nok\x1bx\n"),
            "line 3: the label has a hidden or control character"
        );
        assert_eq!(
            e("a.md\nreport\tdocs/x\u{202e}cod.xlsx\n"),
            "line 2: the target has a hidden or control character"
        );
        assert_eq!(
            e("a.md\n\nb\tdocs/\u{202e}b.md:7\n"),
            "line 3: the target has a hidden or control character"
        );
        let long = format!("{}\n", "x".repeat(201));
        assert_eq!(
            e(&format!("\n{long}")),
            "line 2: the label is too long (200 characters at most)"
        );
    }
}
