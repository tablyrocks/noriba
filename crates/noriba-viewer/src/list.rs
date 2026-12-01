//! #298: the rows of a terminal's sidebar list. `noriba-cli list set` builds
//! them and noriba checks them again with the same code, so a request that
//! did not come from the CLI is held to the same limits.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::link::has_hidden_format_char;
use crate::web::WebUrl;

/// Most rows of one list.
pub const MAX_ROWS: usize = 200;
/// Most characters of a row's label.
pub const MAX_LABEL_CHARS: usize = 200;
/// Most characters of the list's title.
pub const MAX_TITLE_CHARS: usize = 60;
/// Most characters of the text a row's button inserts.
pub const MAX_INSERT_CHARS: usize = 2048;
/// Most characters of a file row's absolute path (the working directory
/// included).
pub const MAX_PATH_CHARS: usize = 4096;

/// One row: what is shown, what the button types, and what a click opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListRow {
    pub label: String,
    /// What the insert button types: the target as the feeder wrote it; for a
    /// line without a tab, the whole line or the candidate found in it.
    pub insert: String,
    /// What a click opens. `None` is a row that opens nothing (a line of
    /// plain text whose target could not be found); its insert button still
    /// works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<ListOpen>,
}

/// What a click on a row opens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum ListOpen {
    /// An absolute path, and the line to show when one was given.
    File {
        path: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<u32>,
    },
    Url {
        url: String,
    },
}

/// Why one text was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextError {
    Empty,
    /// Longer than this many characters.
    TooLong(usize),
    /// A control character or a hidden format character (bidi and the like).
    Hidden,
}

/// Why a list was refused. Row numbers are 1-based. No variant carries the
/// content: a label, path or URL may hold a secret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListError {
    TooManyRows(usize),
    Title(TextError),
    Label(usize, TextError),
    Target(usize, TextError),
    RelativePath(usize),
    /// A file path with a hidden or control character, not valid Unicode, or
    /// too long. Never carries the path.
    Path(usize, TextError),
    Url(usize),
}

fn text_reason(what: &str, e: TextError) -> String {
    match e {
        TextError::Empty => format!("the {what} is empty"),
        TextError::TooLong(max) => format!("the {what} is too long ({max} characters at most)"),
        TextError::Hidden => format!("the {what} has a hidden or control character"),
    }
}

/// Why one row was refused, without saying which row: a caller that knows
/// where the row came from (an input line, an index) adds that itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowError {
    Label(TextError),
    Target(TextError),
    RelativePath,
    /// A file path with a hidden or control character, not valid Unicode, or
    /// too long. Never carries the path.
    Path(TextError),
    Url,
}

impl RowError {
    /// The same refusal as a `ListError` for row `row` (1-based).
    pub fn at(self, row: usize) -> ListError {
        match self {
            RowError::Label(e) => ListError::Label(row, e),
            RowError::Target(e) => ListError::Target(row, e),
            RowError::RelativePath => ListError::RelativePath(row),
            RowError::Path(e) => ListError::Path(row, e),
            RowError::Url => ListError::Url(row),
        }
    }
}

impl fmt::Display for RowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            RowError::Label(e) => f.write_str(&text_reason("label", e)),
            RowError::Target(e) => f.write_str(&text_reason("target", e)),
            RowError::RelativePath => f.write_str("the file path is not absolute"),
            RowError::Path(e) => f.write_str(&text_reason("file path", e)),
            RowError::Url => f.write_str("the URL is not a web address noriba can open"),
        }
    }
}

impl fmt::Display for ListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut row = |row: usize, e: RowError| write!(f, "row {row}: {e}");
        match *self {
            ListError::TooManyRows(n) => write!(f, "too many rows ({n}; {MAX_ROWS} at most)"),
            ListError::Title(e) => f.write_str(&text_reason("title", e)),
            ListError::Label(n, e) => row(n, RowError::Label(e)),
            ListError::Target(n, e) => row(n, RowError::Target(e)),
            ListError::RelativePath(n) => row(n, RowError::RelativePath),
            ListError::Path(n, e) => row(n, RowError::Path(e)),
            ListError::Url(n) => row(n, RowError::Url),
        }
    }
}

/// A text shown in the sidebar or typed into a terminal: not blank, at most
/// `max_chars` characters, and free of control characters (TAB, CR and LF
/// included: a row is one line) and hidden format characters.
pub fn check_text(text: &str, max_chars: usize) -> Result<(), TextError> {
    if text.trim().is_empty() {
        return Err(TextError::Empty);
    }
    if text.chars().count() > max_chars {
        return Err(TextError::TooLong(max_chars));
    }
    if text.chars().any(char::is_control) || has_hidden_format_char(text) {
        return Err(TextError::Hidden);
    }
    Ok(())
}

/// A file row's path is what a click opens and what a notice or a
/// confirmation shows, so it is held to the rule `check_text` applies, minus
/// the blank check (an absolute path is never blank). A path that is not valid
/// Unicode cannot be shown faithfully and counts as hidden.
fn check_path(path: &Path) -> Result<(), TextError> {
    let text = path.to_str().ok_or(TextError::Hidden)?;
    if text.chars().count() > MAX_PATH_CHARS {
        return Err(TextError::TooLong(MAX_PATH_CHARS));
    }
    if text.chars().any(char::is_control) || has_hidden_format_char(text) {
        return Err(TextError::Hidden);
    }
    Ok(())
}

/// Check one row: the label, the inserted text, then what a click opens.
pub fn check_row(row: &ListRow) -> Result<(), RowError> {
    check_text(&row.label, MAX_LABEL_CHARS).map_err(RowError::Label)?;
    check_text(&row.insert, MAX_INSERT_CHARS).map_err(RowError::Target)?;
    match &row.open {
        None => Ok(()),
        Some(open) => check_open(open),
    }
}

/// Check what a click opens: a file path is absolute and clean, a URL is one
/// noriba can open.
pub fn check_open(open: &ListOpen) -> Result<(), RowError> {
    match open {
        ListOpen::File { path, .. } => {
            if !path.is_absolute() {
                return Err(RowError::RelativePath);
            }
            check_path(path).map_err(RowError::Path)
        }
        ListOpen::Url { url } => WebUrl::parse(url).map(|_| ()).map_err(|_| RowError::Url),
    }
}

/// Check a whole list. Nothing is trimmed or repaired: a list is taken as
/// it is or refused as a whole.
pub fn validate(title: Option<&str>, rows: &[ListRow]) -> Result<(), ListError> {
    if rows.len() > MAX_ROWS {
        return Err(ListError::TooManyRows(rows.len()));
    }
    if let Some(title) = title {
        check_text(title, MAX_TITLE_CHARS).map_err(ListError::Title)?;
    }
    for (i, row) in rows.iter().enumerate() {
        check_row(row).map_err(|e| e.at(i + 1))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn abs(name: &str) -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(format!(r"C:\w\{name}"))
        } else {
            PathBuf::from(format!("/w/{name}"))
        }
    }

    fn file_row(label: &str) -> ListRow {
        ListRow {
            label: label.into(),
            insert: "docs/a.md".into(),
            open: Some(ListOpen::File {
                path: abs("a.md"),
                line: None,
            }),
        }
    }

    #[test]
    fn a_plain_list_passes() {
        let rows = vec![
            file_row("a.md"),
            ListRow {
                label: "#12 Fix the bug".into(),
                insert: "https://example.com/i/12".into(),
                open: Some(ListOpen::Url {
                    url: "https://example.com/i/12".into(),
                }),
            },
        ];
        assert_eq!(validate(Some("Open issues"), &rows), Ok(()));
        assert_eq!(validate(None, &[]), Ok(()));
    }

    #[test]
    fn text_is_refused_when_empty_too_long_or_hidden() {
        assert_eq!(check_text("", 5), Err(TextError::Empty));
        assert_eq!(check_text("   ", 5), Err(TextError::Empty));
        assert_eq!(check_text("abcdef", 5), Err(TextError::TooLong(5)));
        assert_eq!(check_text("日本語の題", 5), Ok(()));
        for bad in [
            "a\x1bb",
            "a\nb",
            "a\rb",
            "a\tb",
            "a\x7fb",
            "a\u{9b}b",
            "a\u{202e}b",
        ] {
            assert_eq!(check_text(bad, 50), Err(TextError::Hidden), "{bad:?}");
        }
    }

    #[test]
    fn each_limit_names_the_row_and_changes_nothing_else() {
        let many: Vec<ListRow> = (0..=MAX_ROWS).map(|_| file_row("x")).collect();
        assert_eq!(
            validate(None, &many),
            Err(ListError::TooManyRows(MAX_ROWS + 1))
        );
        let long = "x".repeat(MAX_LABEL_CHARS + 1);
        assert_eq!(
            validate(None, &[file_row("ok"), file_row(&long)]),
            Err(ListError::Label(2, TextError::TooLong(MAX_LABEL_CHARS)))
        );
        let mut row = file_row("ok");
        row.insert = "a\x1b[201~b".into();
        assert_eq!(
            validate(None, &[row]),
            Err(ListError::Target(1, TextError::Hidden))
        );
        assert_eq!(
            validate(Some(&"t".repeat(MAX_TITLE_CHARS + 1)), &[]),
            Err(ListError::Title(TextError::TooLong(MAX_TITLE_CHARS)))
        );
    }

    #[test]
    fn a_relative_path_and_a_bad_url_are_refused() {
        let mut row = file_row("ok");
        row.open = Some(ListOpen::File {
            path: PathBuf::from("docs/a.md"),
            line: None,
        });
        assert_eq!(validate(None, &[row]), Err(ListError::RelativePath(1)));
        for url in [
            "ftp://example.com/",
            "javascript:alert(1)",
            "https://u:p@example.com/",
            "",
        ] {
            let row = ListRow {
                label: "x".into(),
                insert: "x".into(),
                open: Some(ListOpen::Url { url: url.into() }),
            };
            assert_eq!(validate(None, &[row]), Err(ListError::Url(1)), "{url:?}");
        }
    }

    fn path_row(path: PathBuf) -> ListRow {
        let mut row = file_row("ok");
        row.open = Some(ListOpen::File { path, line: None });
        row
    }

    #[test]
    fn a_file_path_with_a_hidden_character_or_too_long_is_refused() {
        for name in ["x\u{202e}cod.xlsx", "x\x1by", "x\ny", "x\ry", "x\u{9b}y"] {
            assert_eq!(
                validate(None, &[path_row(abs(name))]),
                Err(ListError::Path(1, TextError::Hidden)),
                "{name:?}"
            );
        }
        let long = abs(&"x".repeat(MAX_PATH_CHARS));
        assert_eq!(
            validate(None, &[file_row("ok"), path_row(long)]),
            Err(ListError::Path(2, TextError::TooLong(MAX_PATH_CHARS)))
        );
        // A clean path, even a long one, passes.
        let edge = abs("日本語.md");
        assert_eq!(validate(None, &[path_row(edge)]), Ok(()));
        let fits = abs(&"x".repeat(MAX_PATH_CHARS - abs("").to_string_lossy().chars().count()));
        assert_eq!(validate(None, &[path_row(fits)]), Ok(()));
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_unicode_is_refused() {
        use std::os::unix::ffi::OsStringExt;
        let raw = std::ffi::OsString::from_vec(b"/w/\xff.md".to_vec());
        assert_eq!(
            validate(None, &[path_row(PathBuf::from(raw))]),
            Err(ListError::Path(1, TextError::Hidden))
        );
    }

    #[test]
    fn a_path_message_never_echoes_the_path() {
        assert_eq!(
            ListError::Path(2, TextError::Hidden).to_string(),
            "row 2: the file path has a hidden or control character"
        );
        assert_eq!(
            ListError::Path(1, TextError::TooLong(MAX_PATH_CHARS)).to_string(),
            "row 1: the file path is too long (4096 characters at most)"
        );
        let text = validate(None, &[path_row(abs("zq\u{202e}secret"))])
            .unwrap_err()
            .to_string();
        assert!(!text.contains("secret") && !text.contains("zq"), "{text}");
    }

    #[test]
    fn messages_are_one_based_and_never_echo_the_content() {
        let text = ListError::Label(3, TextError::TooLong(200)).to_string();
        assert_eq!(
            text,
            "row 3: the label is too long (200 characters at most)"
        );
        assert_eq!(
            ListError::Target(1, TextError::Hidden).to_string(),
            "row 1: the target has a hidden or control character"
        );
        assert_eq!(
            ListError::TooManyRows(201).to_string(),
            "too many rows (201; 200 at most)"
        );
        assert_eq!(
            ListError::RelativePath(2).to_string(),
            "row 2: the file path is not absolute"
        );
        assert_eq!(
            ListError::Url(2).to_string(),
            "row 2: the URL is not a web address noriba can open"
        );
        assert_eq!(
            ListError::Title(TextError::Empty).to_string(),
            "the title is empty"
        );
    }

    #[test]
    fn a_row_round_trips_through_json() {
        let row = ListRow {
            label: "a".into(),
            insert: "a.md:3".into(),
            open: Some(ListOpen::File {
                path: abs("a.md"),
                line: Some(3),
            }),
        };
        let json = serde_json::to_string(&row).unwrap();
        assert!(json.contains(r#""kind":"file""#), "{json}");
        assert_eq!(serde_json::from_str::<ListRow>(&json).unwrap(), row);
        let no_line = serde_json::to_string(&file_row("a")).unwrap();
        assert!(!no_line.contains("line"), "{no_line}");
    }

    #[test]
    fn check_row_gives_the_reason_without_a_row_prefix() {
        assert_eq!(check_row(&file_row("a.md")), Ok(()));
        let hidden = check_row(&file_row("a\u{1b}b")).unwrap_err();
        assert_eq!(hidden, RowError::Label(TextError::Hidden));
        assert_eq!(
            hidden.to_string(),
            "the label has a hidden or control character"
        );
        // `validate` says the same, with the row index in front.
        assert_eq!(
            validate(None, &[file_row("ok"), file_row("a\u{1b}b")])
                .unwrap_err()
                .to_string(),
            format!("row 2: {hidden}")
        );
        let mut relative = file_row("a");
        relative.open = Some(ListOpen::File {
            path: PathBuf::from("a.md"),
            line: None,
        });
        assert_eq!(
            check_row(&relative).unwrap_err().to_string(),
            "the file path is not absolute"
        );
    }

    #[test]
    fn a_row_without_a_target_is_valid_and_has_no_open_key() {
        let row = ListRow {
            label: "Mode  Name".into(),
            insert: "Mode  Name".into(),
            open: None,
        };
        assert_eq!(validate(None, std::slice::from_ref(&row)), Ok(()));
        let json = serde_json::to_string(&row).unwrap();
        assert!(!json.contains("\"open\""), "{json}");
        assert_eq!(serde_json::from_str::<ListRow>(&json).unwrap(), row);
        // A row without a target is still held to the label and insert limits.
        let mut bad = row;
        bad.label = "a\u{1b}b".into();
        assert_eq!(
            validate(None, &[bad]),
            Err(ListError::Label(1, TextError::Hidden))
        );
    }
}
