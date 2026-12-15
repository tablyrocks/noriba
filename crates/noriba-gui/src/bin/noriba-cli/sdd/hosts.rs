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

/// Group the rows of a `msg list` table (`format_peer_table`: ID, ROLE, HOST,
/// PORT; a `*` in front of HOST marks a shadowed row; footers follow a blank
/// line) by (HOST, PORT), leaving out the row of `own_tid`.
pub(super) fn group_hosts(list_output: &str, own_tid: &str) -> Result<Vec<HostGroup>, String> {
    let own = normalise_tid(own_tid);
    let mut saw_self = false;
    let mut groups: Vec<HostGroup> = Vec::new();
    // The table ends at the first blank line; the footers after it are text.
    for line in list_output.lines().take_while(|l| !l.trim().is_empty()) {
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
        if own.as_deref() == Some(tid.as_str()) {
            saw_self = true;
            continue;
        }
        let host = host.strip_prefix('*').unwrap_or(host);
        match groups.iter_mut().find(|g| g.host == host && g.port == port) {
            Some(g) => g.members.push((tid, role.to_string())),
            None => groups.push(HostGroup {
                host: host.to_string(),
                port: port.to_string(),
                members: vec![(tid, role.to_string())],
            }),
        }
    }
    if saw_self {
        Ok(groups)
    } else {
        Err("sdd hosts: this terminal has not joined messaging".to_string())
    }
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
