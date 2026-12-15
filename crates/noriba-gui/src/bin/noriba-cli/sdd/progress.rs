//! `sdd plan` / `sdd progress`: the progress list of an SDD run (#382).
//!
//! The rows live in `<dir>/progress-list.tsv`, one `<label>\t<state>\t<url>\t<reason>`
//! line each, and every change sends the whole list to `noriba-cli list set
//! --display-only` (rendering rules: `references/progress-list.md` of the skill).
//! The text of a label comes from the plan or from the controller, never from
//! a worker's output, and is checked with the rules `list set` applies before
//! anything is stored.

use noriba_viewer::list::{ListError, ListOpen, MAX_LABEL_CHARS, MAX_ROWS, RowError, check_text};

use crate::args::SddState;
use crate::demo::cli_ops::{CliRunner, failure_text};
use crate::list_input::url_open;
use crate::sdd::state::SddDir;

/// The rows live here, inside `--dir`: `<label>\t<state>\t<url>\t<reason>`.
pub(super) const FILE: &str = "progress-list.tsv";

/// The heading of the list is cut to this many characters (`list set --title`).
const TITLE_CHARS: usize = 60;

/// The two rows every plan ends with.
const FIXED_LABELS: [&str; 2] = ["Final whole-branch review", "Finish"];

/// `(exit code, stderr text)`: 0 done, 1 a failure, 2 refused input.
pub(super) type Report = (u8, String);

/// One row as stored. `url` and `reason` are empty when there is none.
struct Row {
    label: String,
    state: SddState,
    url: String,
    reason: String,
}

fn state_word(state: &SddState) -> String {
    match state {
        SddState::Todo => "todo".to_string(),
        SddState::Work(stage) => format!("work:{stage}"),
        SddState::Done => "done".to_string(),
        SddState::Stopped => "stopped".to_string(),
    }
}

fn parse_state_word(word: &str) -> Option<SddState> {
    match word {
        "todo" => Some(SddState::Todo),
        "done" => Some(SddState::Done),
        "stopped" => Some(SddState::Stopped),
        _ => word
            .strip_prefix("work:")
            .map(|stage| SddState::Work(stage.to_string())),
    }
}

fn to_tsv(rows: &[Row]) -> String {
    rows.iter()
        .map(|r| {
            format!(
                "{}\t{}\t{}\t{}\n",
                r.label,
                state_word(&r.state),
                r.url,
                r.reason
            )
        })
        .collect()
}

fn from_tsv(text: &str) -> Result<Vec<Row>, String> {
    let corrupt = |n: usize| format!("{FILE} line {n} is not a progress row");
    let mut rows = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let mut cols = line.split('\t');
        let (Some(label), Some(state)) = (cols.next(), cols.next()) else {
            return Err(corrupt(i + 1));
        };
        let state = parse_state_word(state).ok_or_else(|| corrupt(i + 1))?;
        rows.push(Row {
            label: label.to_string(),
            state,
            url: cols.next().unwrap_or("").to_string(),
            reason: cols.next().unwrap_or("").to_string(),
        });
    }
    Ok(rows)
}

/// The label as drawn: the mark, then the text of the row.
fn row_label(r: &Row) -> String {
    match &r.state {
        SddState::Todo => format!("⬜ {}", r.label),
        SddState::Work(stage) => format!("🔄 {} — {stage}", r.label),
        SddState::Done => format!("✅ {}", r.label),
        SddState::Stopped if r.reason.is_empty() => format!("⛔ {} — stopped", r.label),
        SddState::Stopped => format!("⛔ {} — stopped: {}", r.label, r.reason),
    }
}

/// Every row, one per line: a done row with a URL is `<label><TAB><url>`,
/// every other row has no tab. Refuses a row `list set` would refuse the
/// whole list for, so nothing bad is stored.
fn render(rows: &[Row]) -> Result<String, String> {
    if rows.len() > MAX_ROWS {
        return Err(ListError::TooManyRows(rows.len()).to_string());
    }
    let mut out = String::new();
    for (i, r) in rows.iter().enumerate() {
        let label = row_label(r);
        check_text(&label, MAX_LABEL_CHARS)
            .map_err(|e| format!("row {}: {}", i + 1, RowError::Label(e)))?;
        out.push_str(&label);
        if r.state == SddState::Done && !r.url.is_empty() {
            out.push('\t');
            out.push_str(&r.url);
        }
        out.push('\n');
    }
    Ok(out)
}

fn title_of(dir: &SddDir) -> String {
    let name = dir
        .path()
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("SDD {name}")
        .trim_end()
        .chars()
        .take(TITLE_CHARS)
        .collect()
}

/// Send the rows to the sidebar. A failure is only a note: the rows are
/// stored, and the list is a courtesy.
fn show(r: &dyn CliRunner, dir: &SddDir, sub: &str, rows: &str) -> String {
    let args: Vec<String> = [
        "list",
        "set",
        "--display-only",
        "--title",
        &title_of(dir),
        "-",
    ]
    .map(str::to_string)
    .to_vec();
    let o = r.run(&args, Some(rows));
    if o.code == 0 {
        String::new()
    } else {
        format!(
            "noriba-cli: sdd {sub}: list set failed ({}); the rows are stored, the sidebar list is not updated\n",
            failure_text(&o)
        )
    }
}

fn refused(sub: &str, why: impl std::fmt::Display) -> Report {
    (2, format!("noriba-cli: sdd {sub}: {why}\n"))
}

fn failed(sub: &str, why: impl std::fmt::Display) -> Report {
    (1, format!("noriba-cli: sdd {sub}: {why}\n"))
}

/// `sdd plan`: one task label per non-empty line of `stdin` (tabs removed),
/// then the two fixed rows; replaces the stored list and shows it.
pub(super) fn plan(r: &dyn CliRunner, dir: &SddDir, stdin: &str) -> Report {
    let mut rows: Vec<Row> = stdin
        .lines()
        .map(|l| l.replace('\t', "").trim().to_string())
        .filter(|l| !l.is_empty())
        .map(|label| Row {
            label,
            state: SddState::Todo,
            url: String::new(),
            reason: String::new(),
        })
        .collect();
    if rows.is_empty() {
        return refused("plan", "no task label on stdin (one per line)");
    }
    rows.extend(FIXED_LABELS.map(|label| Row {
        label: label.to_string(),
        state: SddState::Todo,
        url: String::new(),
        reason: String::new(),
    }));
    let drawn = match render(&rows) {
        Ok(d) => d,
        Err(why) => return refused("plan", why),
    };
    let _lock = match dir.lock() {
        Ok(l) => l,
        Err(e) => return failed("plan", format!("cannot lock the folder: {e}")),
    };
    if let Err(e) = dir.replace(FILE, &to_tsv(&rows)) {
        return failed("plan", format!("cannot write {FILE}: {e}"));
    }
    (0, show(r, dir, "plan", &drawn))
}

/// `sdd progress`: row `n` (1-based) gets `state`; a done row may carry `url`,
/// a stopped row a `reason`. Read, change and write run under the lock.
pub(super) fn progress(
    r: &dyn CliRunner,
    dir: &SddDir,
    n: usize,
    state: &SddState,
    url: Option<&str>,
    reason: Option<&str>,
) -> Report {
    let sub = "progress";
    if url.is_some() && *state != SddState::Done {
        return refused(sub, "a URL goes only with the state done");
    }
    if reason.is_some() && *state != SddState::Stopped {
        return refused(sub, "a reason goes only with the state stopped");
    }
    // The URL is stored as noriba will hold it, after the same gate `list set` applies.
    let url = match url.map(|u| (u, url_open(u))) {
        None => String::new(),
        Some((_, Some(ListOpen::Url { url }))) => url,
        Some(_) => return refused(sub, "the URL is not a web address noriba can open"),
    };
    // An absent reason is fine; one that is given must be text a row can show.
    if let Some(Err(e)) = reason.map(|text| check_text(text, MAX_LABEL_CHARS)) {
        return refused(sub, format!("--reason: {}", RowError::Label(e)));
    }
    let reason = reason.unwrap_or("");
    let _lock = match dir.lock() {
        Ok(l) => l,
        Err(e) => return failed(sub, format!("cannot lock the folder: {e}")),
    };
    let text = match dir.read(FILE) {
        Ok(Some(t)) => t,
        Ok(None) => return failed(sub, "no progress list in this folder: run sdd plan first"),
        Err(e) => return failed(sub, format!("cannot read {FILE}: {e}")),
    };
    let mut rows = match from_tsv(&text) {
        Ok(rows) => rows,
        Err(why) => return failed(sub, why),
    };
    if n == 0 || n > rows.len() {
        return refused(
            sub,
            format!(
                "row {n} does not exist: the list has {} rows (1 to {})",
                rows.len(),
                rows.len()
            ),
        );
    }
    let row = &mut rows[n - 1];
    row.state = state.clone();
    row.url = url;
    row.reason = reason.to_string();
    let drawn = match render(&rows) {
        Ok(d) => d,
        Err(why) => return refused(sub, why),
    };
    if let Err(e) = dir.replace(FILE, &to_tsv(&rows)) {
        return failed(sub, format!("cannot write {FILE}: {e}"));
    }
    (0, show(r, dir, sub, &drawn))
}

#[cfg(test)]
#[path = "progress_tests.rs"]
mod tests;
