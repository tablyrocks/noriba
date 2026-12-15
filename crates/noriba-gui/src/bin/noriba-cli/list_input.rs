//! #298: the rows piped to `list set`, one per line as `<label><TAB><target>`.
//! A target is a web URL or a file with an optional `:<line>`; a file is made
//! absolute here, like `view open`. A line without a tab is its own label and
//! finds its target inside itself: the whole line when it is a URL or an
//! existing file, else the first URL or existing file the terminal's link
//! detector finds in it, else a row that opens nothing (`open: None`).

use std::ffi::{OsStr, OsString};
use std::path::Path;

use noriba_terminal::{LinkTarget, find_links};
use noriba_viewer::link::link_path_shape_ok;
use noriba_viewer::list::{
    ListError, ListOpen, ListRow, MAX_LABEL_CHARS, MAX_ROWS, RowError, check_open, check_row,
    check_text,
};
use noriba_viewer::location::{Location, split_quote};
// The CLI must not use the `noriba_gui` library (it would link AppKit /
// WebKit into a console tool); the GUI calls this same gate function.
use noriba_viewer::web::{WebUrl, validate_link_web};

use crate::paths::resolve_path;
use crate::web::{is_url_arg, reason};

/// A URL row's target, as noriba stores it (normalized).
fn url_of(url: &WebUrl) -> ListOpen {
    ListOpen::Url {
        url: url.as_str().to_string(),
    }
}

/// The gate noriba applies when it opens a list URL (the same function the
/// GUI uses), so the CLI never builds a row the GUI would refuse the whole
/// list for.
fn gated_url(text: &str) -> Option<ListOpen> {
    // The stored form must also pass the row check (a percent-encoded
    // serialization can outgrow the parser's cap), so a candidate is never
    // accepted here and then refused for the whole list later.
    validate_link_web(text)
        .map(|url| url_of(&url))
        .filter(|open| check_open(open).is_ok())
}

/// The line a `<path>[:<line>]` carries: `Some(None)` for none, `Some(Some(n))`
/// for one line, `None` for a range or a page (not accepted in a list).
fn single_line(at: Option<Location>) -> Option<Option<u32>> {
    match at {
        None => Some(None),
        Some(Location::Lines { first, last }) if first == last => Some(Some(first)),
        Some(_) => None,
    }
}

fn open_of(target: &str, cwd: &Path, distro: Option<&str>) -> Result<ListOpen, String> {
    if is_url_arg(OsStr::new(target)) {
        // The parser first, for its specific reason; then the GUI's gate.
        return match WebUrl::parse(target) {
            Ok(_) => gated_url(target).ok_or_else(|| "the URL cannot be opened".to_string()),
            Err(e) => Err(reason(&e).to_string()),
        };
    }
    let (path, at) = split_quote(target);
    let Some(line) = single_line(at) else {
        return Err("only <file> or <file>:<line> is accepted (no range or page)".into());
    };
    Ok(ListOpen::File {
        path: resolve_path(&OsString::from(path), cwd, distro),
        line,
    })
}

/// `s` starts with a WSL UNC prefix (`\\wsl.localhost\` or `\\wsl$\`, either
/// separator, ASCII case-insensitive). The link rule lets these through for
/// a clicked link, but `list set` checks existence on piped text with no
/// click: on a host without WSL such a name goes to the SMB client (an NTLM
/// leak to a LAN spoofer), so the list is stricter than links here. Kept
/// private because only this no-click check needs it.
fn is_wsl_unc(s: &str) -> bool {
    let n = s.replace('/', "\\").to_ascii_lowercase();
    n.starts_with(r"\\wsl.localhost\") || n.starts_with(r"\\wsl$\")
}

/// A file row for `text` (a path as written, with the line that followed it)
/// when it names an existing file. The text as written and the resolved path
/// must both pass the link shape rule before `is_file` is asked, so no UNC,
/// device or automounter path is ever touched; a candidate that fails any
/// check is skipped, not an error.
fn file_open(
    text: &str,
    line: Option<u32>,
    cwd: &Path,
    distro: Option<&str>,
    is_file: &dyn Fn(&Path) -> bool,
) -> Option<ListOpen> {
    if !link_path_shape_ok(text) {
        return None;
    }
    let path = resolve_path(&OsString::from(text), cwd, distro);
    if !link_path_shape_ok(&path.to_string_lossy()) {
        return None;
    }
    if distro.is_none()
        && !is_wsl_unc(&cwd.to_string_lossy())
        && (is_wsl_unc(text) || is_wsl_unc(&path.to_string_lossy()))
    {
        return None;
    }
    let open = ListOpen::File { path, line };
    // The path part of the row check (absolute, no hidden character, length).
    check_open(&open).ok()?;
    let ListOpen::File { path, .. } = &open else {
        return None;
    };
    is_file(path).then_some(open)
}

/// A URL row for `text` when it is a web address noriba can open (also the
/// check `sdd progress` applies to a `--url` before it stores one).
pub(crate) fn url_open(text: &str) -> Option<ListOpen> {
    gated_url(text)
}

/// The target of a line without a tab, and the text its insert button types:
/// the whole line as a URL, the whole line as an existing file (`<path>` or
/// `<path>:<line>`), the first URL or existing file in the line, or nothing.
fn find_target(
    line: &str,
    cwd: &Path,
    distro: Option<&str>,
    is_file: &dyn Fn(&Path) -> bool,
) -> (Option<ListOpen>, String) {
    if is_url_arg(OsStr::new(line))
        && let Some(open) = url_open(line)
    {
        return (Some(open), line.to_string());
    }
    let (path, at) = split_quote(line);
    if let Some(n) = single_line(at)
        && let Some(open) = file_open(path, n, cwd, distro, is_file)
    {
        return (Some(open), line.to_string());
    }
    for (_, found) in find_links(line) {
        match found {
            LinkTarget::Url(text) => {
                if let Some(open) = url_open(&text) {
                    return (Some(open), text);
                }
            }
            LinkTarget::Path { text, line: n } => {
                if let Some(open) = file_open(&text, n, cwd, distro, is_file) {
                    let insert = match n {
                        Some(n) => format!("{text}:{n}"),
                        None => text,
                    };
                    return (Some(open), insert);
                }
            }
        }
    }
    (None, line.to_string())
}

/// Rows from the text piped to `list set`. `is_file` tells whether a path is
/// an existing file; it is asked only for a line without a tab of a normal
/// list (#318: a `display_only` list never looks for a target in such a line,
/// it only keeps the target a tab gives). `Err` is the stderr text without the
/// `noriba-cli list set: ` prefix and the newline.
pub(crate) fn parse_rows(
    text: &str,
    cwd: &Path,
    distro: Option<&str>,
    is_file: &dyn Fn(&Path) -> bool,
    display_only: bool,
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
        let (label, insert, open) = match (parts.next(), parts.next()) {
            (None, _) => {
                // The label is checked before the scan, so the scan and the
                // number of existence checks per line are bounded.
                check_text(first, MAX_LABEL_CHARS)
                    .map_err(|e| format!("line {n}: {}", RowError::Label(e)))?;
                let (open, insert) = if display_only {
                    (None, first.to_string())
                } else {
                    find_target(first, cwd, distro, is_file)
                };
                (first, insert, open)
            }
            (Some(target), None) => {
                let target = target.trim();
                if first.is_empty() {
                    return Err(format!("line {n}: the label is empty"));
                }
                if target.is_empty() {
                    return Err(format!("line {n}: the target is empty"));
                }
                let open = open_of(target, cwd, distro).map_err(|e| format!("line {n}: {e}"))?;
                (first, target.to_string(), Some(open))
            }
            (Some(_), Some(_)) => {
                return Err(format!(
                    "line {n}: more than one tab (expected <label><TAB><target>)"
                ));
            }
        };
        let row = ListRow {
            label: label.to_string(),
            insert,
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
    use std::cell::RefCell;
    use std::path::PathBuf;

    fn cwd() -> &'static Path {
        if cfg!(windows) {
            Path::new(r"C:\w\proj")
        } else {
            Path::new("/w/proj")
        }
    }

    /// No file exists: a line without a tab finds no target.
    fn none(_: &Path) -> bool {
        false
    }

    fn rows(text: &str) -> Vec<ListRow> {
        parse_rows(text, cwd(), None, &|p| p.starts_with(cwd()), false).unwrap()
    }

    /// Rows when exactly the files named (relative to `cwd`) exist, and every
    /// path `is_file` was asked about.
    fn rows_with(text: &str, files: &[&str]) -> (Vec<ListRow>, Vec<PathBuf>) {
        let asked = RefCell::new(Vec::new());
        let existing: Vec<PathBuf> = files.iter().map(|f| cwd().join(f)).collect();
        let got = parse_rows(
            text,
            cwd(),
            None,
            &|p| {
                asked.borrow_mut().push(p.to_path_buf());
                existing.iter().any(|e| e == p)
            },
            false,
        )
        .unwrap();
        (got, asked.into_inner())
    }

    fn file_of(row: &ListRow) -> (&Path, Option<u32>) {
        match &row.open {
            Some(ListOpen::File { path, line }) => (path, *line),
            other => panic!("not a file row: {other:?}"),
        }
    }

    #[test]
    fn a_line_without_a_tab_is_its_own_label_and_its_file_is_the_target() {
        let (got, _) = rows_with("docs/a.md\n", &["docs/a.md"]);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].label, "docs/a.md");
        assert_eq!(got[0].insert, "docs/a.md");
        assert_eq!(
            got[0].open,
            Some(ListOpen::File {
                path: cwd().join("docs").join("a.md"),
                line: None
            })
        );
    }

    #[test]
    fn a_tab_splits_the_label_from_the_target_and_a_url_is_normalized() {
        let got = rows("#12 Fix the bug\tHTTPS://Example.com/i/12\r\n");
        assert_eq!(got[0].label, "#12 Fix the bug");
        assert_eq!(got[0].insert, "HTTPS://Example.com/i/12");
        assert_eq!(
            got[0].open,
            Some(ListOpen::Url {
                url: "https://example.com/i/12".into()
            })
        );
    }

    #[test]
    fn a_line_number_is_kept_for_the_viewer_and_in_the_inserted_text() {
        let got = rows("main\tsrc/main.rs:42\n");
        assert_eq!(got[0].insert, "src/main.rs:42");
        assert_eq!(
            got[0].open,
            Some(ListOpen::File {
                path: cwd().join("src").join("main.rs"),
                line: Some(42)
            })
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
            parse_rows(&text, cwd(), None, &none, false)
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
            parse_rows(&text, cwd(), None, &none, false).unwrap_err(),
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
        let e = |text: &str| parse_rows(text, cwd(), None, &none, false).unwrap_err();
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
        let e = |text: &str| parse_rows(text, cwd(), None, &none, false).unwrap_err();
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

    // --- #298 Task 10: a line without a tab finds its target inside itself.

    const PS_ROW: &str = "-a---          2026/11/30    14:28           1234 README.md";

    #[test]
    fn a_name_that_is_not_a_file_is_a_row_without_a_target() {
        let (got, _) = rows_with("README.md\n", &[]);
        assert_eq!(got[0].open, None);
        assert_eq!(got[0].insert, "README.md");
        let (got, _) = rows_with("README.md\n", &["README.md"]);
        assert_eq!(file_of(&got[0]).0, cwd().join("README.md"));
        assert_eq!(got[0].insert, "README.md");
    }

    #[test]
    fn a_name_with_no_extension_is_found_by_the_whole_line_rule() {
        let (got, _) = rows_with("LICENSE\n", &["LICENSE"]);
        assert_eq!(file_of(&got[0]).0, cwd().join("LICENSE"));
        assert_eq!(got[0].insert, "LICENSE");
    }

    #[test]
    fn a_powershell_listing_row_finds_its_file_and_skips_the_date() {
        let (got, asked) = rows_with(PS_ROW, &["README.md"]);
        assert_eq!(got[0].label, PS_ROW.trim());
        assert_eq!(file_of(&got[0]), (cwd().join("README.md").as_path(), None));
        assert_eq!(got[0].insert, "README.md");
        // The date came first, was asked about and refused.
        let date = cwd().join("2026").join("11").join("30");
        assert!(asked.contains(&date), "{asked:?}");
    }

    #[test]
    fn a_header_and_a_dashes_line_open_nothing() {
        let (got, _) = rows_with(
            "Mode                 LastWriteTime         Length Name\n\
             ----                 -------------         ------ ----\n",
            &["README.md"],
        );
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|r| r.open.is_none()));
        assert_eq!(got[1].insert, got[1].label);
    }

    #[test]
    fn a_directory_row_opens_nothing() {
        let (got, _) = rows_with(
            "d----          2026/11/10    14:28                docs\n",
            &["README.md"],
        );
        assert_eq!(got[0].open, None);
    }

    #[test]
    fn a_grep_row_keeps_its_line_number_in_the_target_and_the_insert() {
        let (got, _) = rows_with("src/a.rs:12:  fn foo()\n", &["src/a.rs"]);
        assert_eq!(
            file_of(&got[0]),
            (cwd().join("src").join("a.rs").as_path(), Some(12))
        );
        assert_eq!(got[0].insert, "src/a.rs:12");
        assert_eq!(got[0].label, "src/a.rs:12:  fn foo()");
    }

    #[test]
    fn a_url_inside_prose_is_the_target() {
        let (got, _) = rows_with("see https://example.com/i/12 for details\n", &[]);
        assert_eq!(
            got[0].open,
            Some(ListOpen::Url {
                url: "https://example.com/i/12".into()
            })
        );
        assert_eq!(got[0].insert, "https://example.com/i/12");
    }

    #[test]
    fn a_whole_line_url_is_the_target_as_written() {
        let (got, asked) = rows_with("HTTPS://Example.com/i/12\n", &[]);
        assert_eq!(
            got[0].open,
            Some(ListOpen::Url {
                url: "https://example.com/i/12".into()
            })
        );
        assert_eq!(got[0].insert, "HTTPS://Example.com/i/12");
        assert!(asked.is_empty());
    }

    #[test]
    fn a_url_noriba_refuses_is_skipped_for_a_file_after_it() {
        let (got, _) = rows_with("https://u:p@example.com/ then docs/a.md\n", &["docs/a.md"]);
        assert_eq!(file_of(&got[0]).0, cwd().join("docs").join("a.md"));
        assert_eq!(got[0].insert, "docs/a.md");
    }

    /// The security test: a UNC candidate is never handed to `is_file`.
    #[test]
    fn a_unc_path_is_never_touched() {
        for text in [
            r"\\evil\share\a.md",
            r"see \\evil\share\a.md now",
            "//evil/share/a.md",
            "look at //evil/share/a.md:3 please",
        ] {
            let asked = RefCell::new(Vec::new());
            let got = parse_rows(
                text,
                cwd(),
                None,
                &|p| {
                    asked.borrow_mut().push(p.to_path_buf());
                    true
                },
                false,
            )
            .unwrap();
            let asked = asked.into_inner();
            // Only a path under the cwd (a plain local name) may be asked
            // about; the UNC candidate itself never is.
            assert!(
                asked
                    .iter()
                    .all(|p| p.starts_with(cwd()) && link_path_shape_ok(&p.to_string_lossy())),
                "{text:?}: {asked:?}"
            );
            if let Some(ListOpen::File { path, .. }) = &got[0].open {
                assert!(
                    path.starts_with(cwd()) && link_path_shape_ok(&path.to_string_lossy()),
                    "{text:?}: {path:?}"
                );
            }
        }
        let (got, _) = rows_with(r"\\evil\share\a.md", &[]);
        assert_eq!(got[0].open, None);
    }

    /// The scan path of the security test: the fake says yes only to a path
    /// outside the cwd, so the whole-line probe (a local name) fails and the
    /// link scan runs; the UNC candidate it finds must never be asked about.
    #[test]
    fn a_unc_path_inside_a_longer_line_is_never_touched_by_the_scan() {
        for text in [
            r"see \\evil\share\a.md now",
            "look at //evil/share/a.md:3 please",
        ] {
            let asked = RefCell::new(Vec::new());
            let got = parse_rows(
                text,
                cwd(),
                None,
                &|p| {
                    asked.borrow_mut().push(p.to_path_buf());
                    !p.starts_with(cwd())
                },
                false,
            )
            .unwrap();
            let asked = asked.into_inner();
            assert_eq!(got[0].open, None, "{text:?}");
            assert_eq!(got[0].insert, text, "{text:?}");
            assert!(
                asked.iter().all(|p| p.starts_with(cwd())),
                "{text:?}: {asked:?}"
            );
        }
    }

    fn is_wsl_prefixed(p: &Path) -> bool {
        let s = p.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
        s.starts_with(r"\\wsl.localhost\") || s.starts_with(r"\\wsl$\")
    }

    /// Security (S3): outside WSL a WSL UNC name is never handed to `is_file`
    /// (on a host without WSL it would go to the SMB client).
    #[test]
    fn a_wsl_unc_path_is_never_touched_outside_wsl() {
        for text in [
            r"\\wsl$\x\a.md",
            r"\\wsl.localhost\x\a.md",
            r"see \\wsl.localhost\x\a.md now",
            "x //wsl$/x/a.md y",
        ] {
            // Everything exists: only the new gate can keep the row closed.
            let asked = RefCell::new(Vec::new());
            let _ = parse_rows(
                text,
                cwd(),
                None,
                &|p| {
                    asked.borrow_mut().push(p.to_path_buf());
                    true
                },
                false,
            )
            .unwrap();
            let asked = asked.into_inner();
            assert!(
                asked.iter().all(|p| !is_wsl_prefixed(p)),
                "{text:?}: {asked:?}"
            );
            // Only a path outside the cwd exists: the whole-line probe (a
            // local name) fails, so a WSL candidate would be the only hit.
            let got = parse_rows(text, cwd(), None, &|p| !p.starts_with(cwd()), false).unwrap();
            assert_eq!(got[0].open, None, "{text:?}");
        }
        let got = parse_rows(r"\\wsl$\x\a.md", cwd(), None, &|_| true, false).unwrap();
        assert_eq!(got[0].open, None);
    }

    /// A WSL cwd or a WSL CLI proves the WSL file provider is present.
    #[test]
    fn a_name_is_a_file_row_when_the_cli_runs_in_wsl_or_from_a_wsl_cwd() {
        // A WSL UNC cwd is an absolute path only on Windows; elsewhere it is a relative name.
        if cfg!(windows) {
            let wsl_cwd = Path::new(r"\\wsl.localhost\Ubuntu\home\u");
            let got = parse_rows("a.md\n", wsl_cwd, None, &|_| true, false).unwrap();
            assert!(matches!(got[0].open, Some(ListOpen::File { .. })));
        }
        let got = parse_rows("a.md\n", cwd(), Some("Ubuntu"), &|_| true, false).unwrap();
        assert!(matches!(got[0].open, Some(ListOpen::File { .. })));
    }

    // --- #298 I1: the CLI holds a URL target to the gate the GUI applies.

    #[test]
    fn a_url_the_gui_gate_refuses_is_skipped_on_a_line_without_a_tab() {
        let (got, _) = rows_with(
            "see https://example.com/a|b then docs/a.md\n",
            &["docs/a.md"],
        );
        assert_eq!(file_of(&got[0]).0, cwd().join("docs").join("a.md"));
        assert!(WebUrl::parse("https://example.com/a|b").is_ok());
        let (got, _) = rows_with("https://example.com/a|b\n", &[]);
        assert_eq!(got[0].open, None);
        assert_eq!(got[0].insert, "https://example.com/a|b");
        // An origin too long for the confirmation head is skipped too.
        let host = format!("{0}.{0}.{0}", "a".repeat(40));
        let long = format!("https://{host}.com/x");
        assert!(WebUrl::parse(&long).is_ok());
        assert!(validate_link_web(&long).is_none());
        let (got, _) = rows_with(&format!("{long}\n"), &[]);
        assert_eq!(got[0].open, None);
    }

    #[test]
    fn a_url_the_gui_gate_refuses_is_an_error_on_a_line_with_a_tab() {
        assert!(WebUrl::parse("https://example.com/a|b").is_ok());
        let text = "x\thttps://example.com/a|b\n";
        let e = parse_rows(text, cwd(), None, &none, false).unwrap_err();
        assert_eq!(e, "line 1: the URL cannot be opened");
        let got = rows("x\thttps://example.com/ok\n");
        assert_eq!(
            got[0].open,
            Some(ListOpen::Url {
                url: "https://example.com/ok".into()
            })
        );
    }

    /// I2: 170 four-byte characters pass the gate as written but their
    /// percent-encoded form is over the parser's cap, so the row check would
    /// refuse the whole list: the candidate is skipped instead.
    #[test]
    fn a_url_whose_stored_form_is_too_long_is_skipped_or_refused() {
        let url = format!("https://a.b/{}", "\u{1F600}".repeat(170));
        assert!(WebUrl::parse(&url).is_ok());
        let (got, _) = rows_with(&format!("{url}\n"), &[]);
        assert_eq!(got[0].open, None);
        let (got, _) = rows_with(&format!("see {url} a.md\n"), &["a.md"]);
        assert_eq!(file_of(&got[0]).0, cwd().join("a.md"));
        let text = format!("x\t{url}\n");
        let e = parse_rows(&text, cwd(), None, &none, false).unwrap_err();
        assert_eq!(e, "line 1: the URL cannot be opened");
    }

    #[test]
    fn a_line_without_a_tab_is_still_refused_for_its_label() {
        let e = |text: &str| parse_rows(text, cwd(), None, &|_| true, false).unwrap_err();
        assert_eq!(
            e("ok\nbad\x1bline\n"),
            "line 2: the label has a hidden or control character"
        );
        assert_eq!(
            e("a\u{202e}b\n"),
            "line 1: the label has a hidden or control character"
        );
    }

    #[test]
    fn a_line_with_a_tab_makes_no_existence_check() {
        let asked = RefCell::new(0);
        let got = parse_rows(
            "missing\tno/such.md\n",
            cwd(),
            None,
            &|_| {
                *asked.borrow_mut() += 1;
                false
            },
            false,
        )
        .unwrap();
        assert_eq!(file_of(&got[0]).0, cwd().join("no").join("such.md"));
        assert_eq!(asked.into_inner(), 0);
    }

    #[test]
    fn a_too_long_line_is_refused_before_any_scan() {
        let asked = RefCell::new(0);
        let long = format!("{}\n", "a/b.md ".repeat(40));
        let e = parse_rows(
            &long,
            cwd(),
            None,
            &|_| {
                *asked.borrow_mut() += 1;
                true
            },
            false,
        )
        .unwrap_err();
        assert_eq!(e, "line 1: the label is too long (200 characters at most)");
        assert_eq!(asked.into_inner(), 0);
    }

    // --- #318: a display-only list never looks for a target in a plain line.

    #[test]
    fn display_only_never_looks_for_a_target_in_a_line_without_a_tab() {
        let asked = RefCell::new(Vec::new());
        let got = parse_rows(
            "Task 3: edit src/app.rs\nhttps://example.com/\n",
            cwd(),
            None,
            &|p| {
                asked.borrow_mut().push(p.to_path_buf());
                true
            },
            true,
        )
        .unwrap();
        assert_eq!(got.len(), 2);
        for row in &got {
            assert_eq!(row.open, None);
            assert_eq!(row.insert, row.label);
        }
        assert!(asked.into_inner().is_empty());
    }

    #[test]
    fn display_only_keeps_a_tab_rows_target() {
        let got = parse_rows("Task 1 \u{2705}\treport.md\n", cwd(), None, &none, true).unwrap();
        assert_eq!(got[0].label, "Task 1 \u{2705}");
        assert_eq!(
            got[0].open,
            Some(ListOpen::File {
                path: cwd().join("report.md"),
                line: None
            })
        );
    }

    #[test]
    fn display_only_still_checks_the_label_first() {
        let long = format!("{}\n", "x".repeat(201));
        let e = parse_rows(&long, cwd(), None, &|_| true, true).unwrap_err();
        assert_eq!(e, "line 1: the label is too long (200 characters at most)");
    }
}
