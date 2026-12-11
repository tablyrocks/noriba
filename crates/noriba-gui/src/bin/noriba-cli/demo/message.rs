//! The messages of the rehearsal (#370): the `demo:` line a controller puts
//! at the end of a request, the status lines the fake agents answer with, and
//! the helpers that read a delivered message.

use noriba_messaging::header::{SenderHeader, parse_sender_header};

/// Start of the machine-readable line that ends a request.
const DEMO_PREFIX: &str = "demo: ";

/// Last line of every request, after the lines that say what to do.
// Used by the controller from Task 11; test-only until then.
#[cfg(test)]
const REPLY_LINE: &str = "Reply to the controller with a Status line when done.";

/// A request the controller sends; `round` counts from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DemoRequest {
    Task { task: String },
    Fix { task: String, round: u32 },
    Review { task: String, round: u32 },
}

/// Human-readable lines, then a trailing `demo: kind=<task|fix|review> task=<id>[ round=<n>]` line.
// Used by the controller from Task 11; test-only until then.
#[cfg(test)]
pub(crate) fn render_request(req: &DemoRequest) -> String {
    // The parser reads one short token per field, so a task or round that does
    // not fit would produce a line nobody can parse.
    match req {
        DemoRequest::Task { task }
        | DemoRequest::Fix { task, .. }
        | DemoRequest::Review { task, .. } => debug_assert!(
            is_valid_task(task),
            "a task is 1-64 characters of [A-Za-z0-9._-]: {task:?}"
        ),
    }
    if let DemoRequest::Fix { round, .. } | DemoRequest::Review { round, .. } = req {
        debug_assert!(*round >= 1, "a round counts from 1");
    }
    match req {
        DemoRequest::Task { task } => format!(
            "Task {task}: add a greeting to the sample module and report back.\n\
             {REPLY_LINE}\n\
             {DEMO_PREFIX}kind=task task={task}"
        ),
        DemoRequest::Fix { task, round } => format!(
            "Fix {task} round {round}: the reviewer asked for changes; apply them and report back.\n\
             {REPLY_LINE}\n\
             {DEMO_PREFIX}kind=fix task={task} round={round}"
        ),
        DemoRequest::Review { task, round } => format!(
            "Review {task} round {round}: check the change against the brief.\n\
             {REPLY_LINE}\n\
             {DEMO_PREFIX}kind=review task={task} round={round}"
        ),
    }
}

/// Reads the LAST line that starts with `demo: `; None when absent or malformed.
pub(crate) fn parse_request(body: &str) -> Option<DemoRequest> {
    let line = body
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix(DEMO_PREFIX))?;
    let (mut kind, mut task, mut round) = (None, None, None);
    for field in line.split(' ') {
        let (key, value) = field.split_once('=')?;
        match key {
            "kind" => kind = Some(value),
            "task" => task = Some(value),
            "round" => round = Some(value),
            _ => {}
        }
    }
    let task = task?;
    if !is_valid_task(task) {
        return None;
    }
    let task = task.to_string();
    match kind? {
        "task" => Some(DemoRequest::Task { task }),
        "fix" => Some(DemoRequest::Fix {
            task,
            round: parse_round(round?)?,
        }),
        "review" => Some(DemoRequest::Review {
            task,
            round: parse_round(round?)?,
        }),
        _ => None,
    }
}

/// A task is 1 to 64 characters of `[A-Za-z0-9._-]`, so a reply that carries
/// it back never holds a control character, a space or an oversized value.
fn is_valid_task(task: &str) -> bool {
    (1..=64).contains(&task.len())
        && task
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// A positive integer written with digits only (no sign, no spaces).
fn parse_round(value: &str) -> Option<u32> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok().filter(|round| *round > 0)
}

/// `Status: READY_FOR_REVIEW - <task> (attempt <n>)`
pub(crate) fn ready_status(task: &str, attempt: u32) -> String {
    format!("Status: READY_FOR_REVIEW - {task} (attempt {attempt})")
}

/// Round 1: `Status: CHANGES_REQUESTED - <task> (Spec, Round 1)`; any other
/// round: `Status: PASS - <task> (Spec)`.
pub(crate) fn review_status(task: &str, round: u32) -> String {
    if round == 1 {
        format!("Status: CHANGES_REQUESTED - {task} (Spec, Round 1)")
    } else {
        format!("Status: PASS - {task} (Spec)")
    }
}

/// Splits a delivered message (`InputEvent::Message` text) into its parsed
/// header and the body after the first `\n`.
pub(crate) fn split_delivery(text: &str) -> Option<(SenderHeader, &str)> {
    let (first, body) = text.split_once('\n').unwrap_or((text, ""));
    Some((parse_sender_header(first)?, body))
}

/// Display-safe text: removes every control and hidden format character
/// except `\n` (C0, DEL, C1 including U+009B, and the bidi controls,
/// zero-width and tag characters of `is_hidden_format_char`, #42), keeps at
/// most `max_lines` lines of at most `max_cols` characters each, and appends
/// `…` to a line or to the text where it cut.
pub(crate) fn display_safe(text: &str, max_lines: usize, max_cols: usize) -> String {
    let clean: String = text
        .chars()
        .filter(|c| {
            *c == '\n' || !(c.is_control() || noriba_viewer::link::is_hidden_format_char(*c))
        })
        .collect();
    let mut lines = clean.lines();
    let kept: Vec<String> = lines
        .by_ref()
        .take(max_lines)
        .map(|line| match line.char_indices().nth(max_cols) {
            Some((cut, _)) => format!("{}…", &line[..cut]),
            None => line.to_string(),
        })
        .collect();
    let mut out = kept.join("\n");
    if lines.next().is_some() {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests;
