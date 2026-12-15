//! The `msg list` answer: which rows it shows and how they are printed (spec 5.4 "一覧と宛先").
//!
//! Rows come from two places only: the terminals joined to the sender's own project host (copied on the UI
//! thread, so the worker never reads UI state) and the `Usable` / `Stale` entries of the authenticated
//! directory. mDNS records never make a row. The table keeps its four columns; everything else is a footer
//! line after a blank line, so a reader of the table is not disturbed.

use noriba_messaging::discovery::txt_value;
use noriba_messaging::mirror::wire::TerminalUuid;

use super::directory::DirectoryRow;
use super::watch_targets::CandidateSummary;

/// One printed row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRow {
    pub id: String,
    /// The stored role; empty prints as `?`.
    pub role: String,
    pub host: String,
    pub port: u16,
    /// A remote row whose terminal UUID is also a terminal of this noriba: printed with `*` before HOST.
    pub shadowed: bool,
}

/// The unauthenticated-candidates count is capped here and printed as `100+` past it.
pub const CANDIDATE_COUNT_CAP: usize = 100;

/// The footer under a table that has a starred row.
const STAR_FOOTER: &str = "* the terminal shares an ID with a terminal of this noriba; it cannot be addressed by ID, send by role";

const ID_WIDTH: usize = 36; // a full UUID

fn uuid_text(id: &TerminalUuid) -> String {
    uuid::Uuid::from_bytes(*id).to_string()
}

/// The rows of `msg list`: the terminals of this noriba first, then the directory's `Usable` and `Stale`
/// entries (the directory snapshot never holds a `Connecting` entry without older data). A remote terminal
/// whose UUID is also one of this noriba's is `shadowed`. `role_filter` matches case-insensitively; a stored
/// role that is empty never matches (it prints as `?`, which is not a role either).
pub fn list_rows(
    local: &[(TerminalUuid, String)],
    local_host: &str,
    local_port: u16,
    directory: &[DirectoryRow],
    role_filter: Option<&str>,
) -> Vec<ListRow> {
    let wanted =
        |role: &str| role_filter.is_none_or(|rf| !role.is_empty() && role.eq_ignore_ascii_case(rf));
    let mut rows: Vec<ListRow> = local
        .iter()
        .filter(|(_, role)| wanted(role))
        .map(|(id, role)| ListRow {
            id: uuid_text(id),
            role: role.clone(),
            host: local_host.to_string(),
            port: local_port,
            shadowed: false,
        })
        .collect();
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    let mut remote: Vec<ListRow> = directory
        .iter()
        .flat_map(|row| {
            row.terminals
                .iter()
                .filter(|(_, role)| wanted(role))
                .map(|(id, role)| ListRow {
                    id: uuid_text(id),
                    role: role.clone(),
                    host: row.host.clone(),
                    port: row.addr.port(),
                    shadowed: local.iter().any(|(l, _)| l == id),
                })
        })
        .collect();
    remote.sort_by(|a, b| (&a.host, &a.id, a.port).cmp(&(&b.host, &b.id, b.port)));
    rows.extend(remote);
    rows
}

/// The `msg list` table. The cells can carry text a peer chose; discovery and the directory already clean
/// them and this cleans them once more (`txt_value`), so no control character ever reaches the operator's
/// terminal through `noriba-cli`. An empty role prints `?` so a reader still sees four columns. A shadowed
/// row has `*` in front of HOST, inside the cell, so no column moves.
/// `noriba-cli sdd hosts` parses this table (ID, ROLE, HOST, PORT; a `*` before HOST), so a layout
/// change must update `sdd/hosts.rs` of the CLI too.
pub fn format_peer_table(rows: &[ListRow]) -> String {
    let mut lines = Vec::with_capacity(rows.len() + 2);
    lines.push(format!(
        "{:<ID_WIDTH$} {:<15} {:<15} {:<6}",
        "ID", "ROLE", "HOST", "PORT"
    ));
    lines.push("-".repeat(ID_WIDTH + 1 + 15 + 1 + 15 + 1 + 6));
    for r in rows {
        let role = txt_value(&r.role);
        let host = txt_value(&r.host);
        lines.push(format!(
            "{:<ID_WIDTH$} {:<15} {:<15} {:<6}",
            txt_value(&r.id),
            if role.is_empty() { "?" } else { role.as_str() },
            if r.shadowed { format!("*{host}") } else { host },
            r.port
        ));
    }
    lines.join("\n")
}

/// The table, then (after a blank line) the footer lines: one for the starred rows, one for the
/// unauthenticated candidates. The footers are separate lines so a program that reads the table is not
/// disturbed; the candidates' TXT content is never printed, only counts.
pub fn format_list(rows: &[ListRow], candidates: &CandidateSummary) -> String {
    let mut out = format_peer_table(rows);
    let mut footers: Vec<String> = Vec::new();
    if rows.iter().any(|r| r.shadowed) {
        footers.push(STAR_FOOTER.to_string());
    }
    if candidates.total > 0 {
        let n = if candidates.total > CANDIDATE_COUNT_CAP {
            format!("{CANDIDATE_COUNT_CAP}+")
        } else {
            candidates.total.to_string()
        };
        footers.push(format!(
            "{n} unauthenticated candidate(s) (attempt stop {}, budget wait {}, connecting {})",
            candidates.attempt_stop, candidates.budget_wait, candidates.connecting
        ));
    }
    if !footers.is_empty() {
        out.push_str("\n\n");
        out.push_str(&footers.join("\n"));
    }
    out
}

#[cfg(test)]
#[path = "list_view_tests.rs"]
mod tests;
