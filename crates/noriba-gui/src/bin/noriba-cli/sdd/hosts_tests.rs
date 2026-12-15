use super::*;
use crate::demo::cli_ops::CliOutput;
use crate::demo::test_support::FakeRunner;

const SELF_ID: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";
const B1: &str = "6f61aa13-6783-47a2-a813-9cf1a7d5fc47";
const B2: &str = "0e8c1f52-2f4a-4c55-9a3e-7b1d4c9a2e10";
const C1: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";

/// One row laid out as `format_peer_table` does (messaging/list_view.rs):
/// ID 36, ROLE 15, HOST 15, PORT 6, each padded and joined by one space.
fn row(id: &str, role: &str, host: &str, port: u16) -> String {
    format!("{id:<36} {role:<15} {host:<15} {port:<6}")
}

fn table(rows: &[String]) -> String {
    let mut lines = vec![
        format!("{:<36} {:<15} {:<15} {:<6}", "ID", "ROLE", "HOST", "PORT"),
        "-".repeat(36 + 1 + 15 + 1 + 15 + 1 + 6),
    ];
    lines.extend(rows.iter().cloned());
    lines.join("\n")
}

fn m(tid: &str, role: &str) -> (String, String) {
    (tid.to_string(), role.to_string())
}

#[test]
fn self_is_left_out_and_the_rest_group_by_host_and_port() {
    let text = table(&[
        row(SELF_ID, "controller", "DANDY", 41100),
        row(B1, "impl", "AKICHI", 41100),
        row(B2, "reviewer", "AKICHI", 41100),
        row(C1, "impl", "mac-mini", 41100),
    ]);
    let groups = group_hosts(&text, SELF_ID).unwrap();
    assert_eq!(
        groups,
        vec![
            HostGroup {
                host: "AKICHI".into(),
                port: "41100".into(),
                members: vec![m(B1, "impl"), m(B2, "reviewer")],
            },
            HostGroup {
                host: "mac-mini".into(),
                port: "41100".into(),
                members: vec![m(C1, "impl")],
            },
        ]
    );
}

#[test]
fn the_same_host_on_two_ports_is_two_groups() {
    let text = table(&[
        row(SELF_ID, "controller", "DANDY", 41100),
        row(B1, "impl", "AKICHI", 41100),
        row(B2, "impl", "AKICHI", 41101),
    ]);
    let groups = group_hosts(&text, SELF_ID).unwrap();
    assert_eq!(groups.len(), 2);
    assert_eq!(
        (groups[0].host.as_str(), groups[0].port.as_str()),
        ("AKICHI", "41100")
    );
    assert_eq!(
        (groups[1].host.as_str(), groups[1].port.as_str()),
        ("AKICHI", "41101")
    );
}

#[test]
fn a_shadowed_star_is_dropped_from_the_host() {
    let text = table(&[
        row(SELF_ID, "controller", "DANDY", 41100),
        row(B1, "impl", "*AKICHI", 41100),
        row(B2, "impl", "AKICHI", 41100),
    ]);
    let groups = group_hosts(&text, SELF_ID).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].host, "AKICHI");
    assert_eq!(groups[0].members.len(), 2);
}

#[test]
fn footers_after_the_blank_line_are_ignored() {
    let mut text = table(&[
        row(SELF_ID, "controller", "DANDY", 41100),
        row(B1, "impl", "*AKICHI", 41100),
    ]);
    text.push_str("\n\n* the terminal shares an ID with a terminal of this noriba; it cannot be addressed by ID, send by role\n2 unauthenticated candidate(s) (attempt stop 0, budget wait 0, connecting 2)\n");
    let groups = group_hosts(&text, SELF_ID).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].members, vec![m(B1, "impl")]);
}

#[test]
fn an_uppercase_or_simple_own_id_still_matches() {
    let text = table(&[
        row(SELF_ID, "controller", "DANDY", 41100),
        row(B1, "impl", "AKICHI", 41100),
    ]);
    let simple = SELF_ID.replace('-', "").to_uppercase();
    assert_eq!(group_hosts(&text, &simple).unwrap().len(), 1);
}

#[test]
fn no_own_row_is_an_error() {
    let text = table(&[row(B1, "impl", "AKICHI", 41100)]);
    assert_eq!(
        group_hosts(&text, SELF_ID),
        Err("sdd hosts: this terminal has not joined messaging".to_string())
    );
}

#[test]
fn only_self_listed_gives_no_groups() {
    let text = table(&[row(SELF_ID, "controller", "DANDY", 41100)]);
    assert_eq!(group_hosts(&text, SELF_ID), Ok(vec![]));
}

#[test]
fn rendering_names_each_host_and_says_when_none_is_listed() {
    let text = table(&[
        row(SELF_ID, "controller", "DANDY", 41100),
        row(B1, "impl", "AKICHI", 41100),
    ]);
    let shown = render_hosts(&group_hosts(&text, SELF_ID).unwrap());
    assert!(shown.contains("AKICHI:41100"), "{shown}");
    assert!(shown.contains(B1) && shown.contains("impl"), "{shown}");
    assert_eq!(
        render_hosts(&[]),
        "no other host is listed (a host still connecting is not listed yet)\n"
    );
}

#[test]
fn the_command_runs_msg_list_only() {
    let text = table(&[
        row(SELF_ID, "controller", "DANDY", 41100),
        row(B1, "impl", "AKICHI", 41100),
    ]);
    let r = FakeRunner::new(vec![(
        vec!["msg".to_string(), "list".to_string()],
        None,
        CliOutput {
            code: 0,
            stdout: text,
            stderr: String::new(),
        },
    )]);
    let (code, stdout, stderr) = hosts_report(&r, SELF_ID);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("AKICHI:41100"), "{stdout}");
}

#[test]
fn a_failed_list_gives_its_stderr_and_exit_1() {
    let r = FakeRunner::new(vec![(
        vec!["msg".to_string(), "list".to_string()],
        None,
        CliOutput {
            code: 1,
            stdout: String::new(),
            stderr: "messaging is not set up\n".to_string(),
        },
    )]);
    let (code, stdout, stderr) = hosts_report(&r, SELF_ID);
    assert_eq!(code, 1);
    assert!(stdout.is_empty());
    assert!(stderr.contains("messaging is not set up"), "{stderr}");
}

#[test]
fn a_missing_own_row_is_exit_1_with_the_join_hint() {
    let text = table(&[row(B1, "impl", "AKICHI", 41100)]);
    let r = FakeRunner::new(vec![(
        vec!["msg".to_string(), "list".to_string()],
        None,
        CliOutput {
            code: 0,
            stdout: text,
            stderr: String::new(),
        },
    )]);
    let (code, _, stderr) = hosts_report(&r, SELF_ID);
    assert_eq!(code, 1);
    assert!(stderr.contains("has not joined messaging"), "{stderr}");
}

const LOCAL2: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

#[test]
fn other_terminals_of_this_noriba_are_self_wherever_they_sit() {
    // The own row comes last: no reliance on local rows coming first.
    let text = table(&[
        row(LOCAL2, "worker-1", "DANDY", 41100),
        row(B1, "impl", "AKICHI", 41100),
        row(SELF_ID, "controller", "DANDY", 41100),
    ]);
    let groups = group_hosts(&text, SELF_ID).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].host, "AKICHI");
    let only_local = table(&[
        row(SELF_ID, "controller", "DANDY", 41100),
        row(LOCAL2, "worker-1", "DANDY", 41100),
    ]);
    let groups = group_hosts(&only_local, SELF_ID).unwrap();
    assert_eq!(groups, vec![]);
    assert_eq!(
        render_hosts(&groups),
        "no other host is listed (a host still connecting is not listed yet)\n"
    );
}

#[test]
fn the_same_host_on_another_port_is_a_normal_peer() {
    let text = table(&[
        row(SELF_ID, "controller", "DANDY", 41100),
        row(LOCAL2, "worker-1", "DANDY", 41100),
        row(B1, "impl", "DANDY", 41101),
    ]);
    let groups = group_hosts(&text, SELF_ID).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(
        (groups[0].host.as_str(), groups[0].port.as_str()),
        ("DANDY", "41101")
    );
    assert_eq!(groups[0].members, vec![m(B1, "impl")]);
}

#[test]
fn a_starred_row_with_the_own_id_is_a_remote_terminal_not_self() {
    let text = table(&[
        row(SELF_ID, "controller", "DANDY", 41100),
        row(SELF_ID, "impostor", "*AKICHI", 41100),
    ]);
    let groups = group_hosts(&text, SELF_ID).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].host, "AKICHI");
    assert_eq!(groups[0].members, vec![m(SELF_ID, "impostor")]);
    // Found first, the starred row must not set the own (HOST, PORT) either.
    let starred_first = table(&[
        row(SELF_ID, "impostor", "*AKICHI", 41100),
        row(SELF_ID, "controller", "DANDY", 41100),
        row(B1, "impl", "DANDY", 41100),
    ]);
    let groups = group_hosts(&starred_first, SELF_ID).unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].host, "AKICHI");
    // With only a starred row there is no own row.
    let only_starred = table(&[row(SELF_ID, "impostor", "*AKICHI", 41100)]);
    assert!(group_hosts(&only_starred, SELF_ID).is_err());
}
