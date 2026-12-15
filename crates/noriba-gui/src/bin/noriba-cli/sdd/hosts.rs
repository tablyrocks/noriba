//! `sdd hosts`: the other hosts this terminal can see, grouped (#382).
//!
//! It runs `msg list` and sends nothing to any host. Rows of `msg list` that
//! are stale look like live ones, so the output is a hint, not proof.

use std::process::ExitCode;

use crate::demo::cli_ops::{CliRunner, failure_text};
use crate::demo::tid::normalise_tid;

/// The terminals one (host, port) answers with, in list order.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct HostGroup {
    pub(super) host: String,
    pub(super) port: String,
    /// `(tid, role)`.
    pub(super) members: Vec<(String, String)>,
}

/// One parsed table row.
struct Row {
    tid: String,
    role: String,
    host: String,
    port: String,
    /// `*` in front of HOST: a remote terminal whose ID is also one of this
    /// noriba's, so it is never "this terminal".
    shadowed: bool,
}

/// Group the rows of a `msg list` table (`format_peer_table`: ID, ROLE, HOST,
/// PORT; a `*` in front of HOST marks a shadowed row; footers follow a blank
/// line) by (HOST, PORT). The unstarred row of `own_tid` gives this noriba's
/// (HOST, PORT); every row at it is this noriba and is left out, wherever it
/// sits in the list. A row with the same host on another port is a normal peer.
pub(super) fn group_hosts(list_output: &str, own_tid: &str) -> Result<Vec<HostGroup>, String> {
    let own = normalise_tid(own_tid);
    let mut rows: Vec<Row> = Vec::new();
    // The table ends at the first blank line; the footers after it are text.
    for line in list_output.lines().take_while(|l| !l.trim().is_empty()) {
        // The four columns are whitespace-free by construction (validated roles,
        // OS host names, a port number), so splitting on whitespace is exact.
        let mut cols = line.split_whitespace();
        let (Some(id), Some(role), Some(host), Some(port)) =
            (cols.next(), cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        // The header and the rule under it have no UUID in the first column.
        let Some(tid) = normalise_tid(id) else {
            continue;
        };
        rows.push(Row {
            tid,
            role: role.to_string(),
            shadowed: host.starts_with('*'),
            host: host.strip_prefix('*').unwrap_or(host).to_string(),
            port: port.to_string(),
        });
    }
    let own_at = rows
        .iter()
        .find(|r| !r.shadowed && own.as_deref() == Some(r.tid.as_str()))
        .map(|r| (r.host.clone(), r.port.clone()))
        .ok_or_else(|| "sdd hosts: this terminal has not joined messaging".to_string())?;
    let mut groups: Vec<HostGroup> = Vec::new();
    for r in rows {
        if (r.host.as_str(), r.port.as_str()) == (own_at.0.as_str(), own_at.1.as_str()) {
            continue;
        }
        let member = (r.tid, r.role);
        match groups
            .iter_mut()
            .find(|g| g.host == r.host && g.port == r.port)
        {
            Some(g) => g.members.push(member),
            None => groups.push(HostGroup {
                host: r.host,
                port: r.port,
                members: vec![member],
            }),
        }
    }
    Ok(groups)
}

/// One block per host; a line saying so when there is none.
pub(super) fn render_hosts(groups: &[HostGroup]) -> String {
    if groups.is_empty() {
        return "no other host is listed (a host still connecting is not listed yet)\n".to_string();
    }
    let mut out = String::new();
    for g in groups {
        out.push_str(&format!("{}:{}\n", g.host, g.port));
        for (tid, role) in &g.members {
            out.push_str(&format!("  {tid}  {role}\n"));
        }
    }
    out
}

/// `(exit code, stdout text, stderr text)` of `sdd hosts`.
fn hosts_report(r: &dyn CliRunner, own_tid: &str) -> (u8, String, String) {
    let o = r.run(&["msg".to_string(), "list".to_string()], None);
    if o.code != 0 {
        return (1, String::new(), format!("{}\n", failure_text(&o)));
    }
    match group_hosts(&o.stdout, own_tid) {
        Ok(groups) => (0, render_hosts(&groups), String::new()),
        Err(e) => (1, String::new(), format!("{e}\n")),
    }
}

pub(super) fn run(r: &dyn CliRunner, own_tid: &str) -> ExitCode {
    let (code, stdout, stderr) = hosts_report(r, own_tid);
    print!("{stdout}");
    eprint!("{stderr}");
    ExitCode::from(code)
}

#[cfg(test)]
#[path = "hosts_tests.rs"]
mod tests;
