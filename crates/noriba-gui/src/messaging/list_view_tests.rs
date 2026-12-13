//! `msg list` rows and text: the source of the rows, the `*` mark, the footers (spec 5.4 "一覧と宛先").

use super::*;
use crate::messaging::directory::Directory;
use crate::messaging::guard::FakeClock;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::Arc;

fn uuid(n: u8) -> TerminalUuid {
    [n; 16]
}

fn id(n: u8) -> String {
    uuid::Uuid::from_bytes(uuid(n)).to_string()
}

fn addr(host: u8, port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, host), port)
}

fn directory() -> (Directory, Arc<FakeClock>) {
    let clock = Arc::new(FakeClock::new());
    (Directory::new(clock.clone()), clock)
}

/// A `Usable` entry of instance `n` with `terminals`.
fn usable(d: &Directory, n: u8, host: &str, port: u16, terminals: Vec<(TerminalUuid, String)>) {
    let session = d.claim([n; 16], addr(n, port), host).unwrap();
    assert!(d.set_terminals([n; 16], session, terminals));
}

fn rows(local: &[(TerminalUuid, String)], d: &Directory, filter: Option<&str>) -> Vec<ListRow> {
    list_rows(local, "HERE", 4000, &d.snapshot(), filter)
}

fn summary(total: usize) -> CandidateSummary {
    CandidateSummary {
        total,
        attempt_stop: 1,
        budget_wait: 2,
        connecting: 3,
    }
}

#[test]
fn the_rows_are_the_local_terminals_then_the_usable_and_stale_entries() {
    let (d, _clock) = directory();
    usable(&d, 2, "LIVE", 4002, vec![(uuid(0x21), "worker".into())]);
    usable(&d, 3, "OLD", 4003, vec![(uuid(0x31), "manager".into())]);
    d.end([3; 16], 2); // session 2 is the second claim: the entry goes Stale
    // A Connecting entry with no list yet is never a row.
    d.claim([4; 16], addr(4, 4004), "NEW").unwrap();

    let got = rows(&[(uuid(0x11), "dev".into())], &d, None);
    let shown: Vec<(&str, &str, u16)> = got
        .iter()
        .map(|r| (r.host.as_str(), r.role.as_str(), r.port))
        .collect();
    assert_eq!(
        shown,
        vec![
            ("HERE", "dev", 4000),
            ("LIVE", "worker", 4002),
            ("OLD", "manager", 4003)
        ],
        "local first, then live and stale remote rows; PORT is the row's address port"
    );
    assert_eq!(got[1].id, id(0x21));
}

#[test]
fn a_stale_row_is_listed_and_a_connecting_claim_without_data_is_not() {
    let (d, _clock) = directory();
    usable(&d, 3, "OLD", 4003, vec![(uuid(0x31), "manager".into())]);
    d.end([3; 16], 1);
    let session = d.claim([5; 16], addr(5, 4005), "CONN").unwrap();
    let _ = session;
    let got = rows(&[], &d, None);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].host, "OLD");
}

#[test]
fn the_role_filter_is_case_insensitive_and_an_empty_stored_role_never_matches() {
    let (d, _clock) = directory();
    usable(
        &d,
        2,
        "LIVE",
        4002,
        vec![(uuid(0x21), "Worker".into()), (uuid(0x22), String::new())],
    );
    let got = rows(&[(uuid(0x11), "worker".into())], &d, Some("WORKER"));
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got.iter().all(|r| r.role.eq_ignore_ascii_case("worker")));
    assert!(
        rows(&[], &d, Some("?")).is_empty(),
        "the `?` placeholder is a display value, not a role"
    );
    assert_eq!(
        rows(&[], &d, None).len(),
        2,
        "unfiltered keeps the empty role"
    );
}

#[test]
fn an_empty_stored_role_prints_as_a_question_mark_in_a_fourth_column() {
    let (d, _clock) = directory();
    usable(&d, 2, "LIVE", 4002, vec![(uuid(0x21), String::new())]);
    let got = rows(&[], &d, None);
    assert_eq!(got[0].role, "", "the stored value stays empty");
    let table = format_peer_table(&got);
    let line = table.lines().nth(2).expect("a data row");
    let cells: Vec<&str> = line.split_whitespace().collect();
    assert_eq!(
        cells,
        vec![id(0x21).as_str(), "?", "LIVE", "4002"],
        "{line}"
    );
}

#[test]
fn the_columns_and_widths_are_the_old_ones() {
    let (d, _clock) = directory();
    usable(&d, 2, "LIVE", 4002, vec![(uuid(0x21), "worker".into())]);
    let table = format_peer_table(&rows(&[], &d, None));
    let lines: Vec<&str> = table.lines().collect();
    assert_eq!(
        lines[0],
        format!("{:<36} {:<15} {:<15} {:<6}", "ID", "ROLE", "HOST", "PORT")
    );
    assert_eq!(lines[1], "-".repeat(36 + 1 + 15 + 1 + 15 + 1 + 6));
    assert_eq!(
        lines[2],
        format!(
            "{:<36} {:<15} {:<15} {:<6}",
            id(0x21),
            "worker",
            "LIVE",
            4002
        )
    );
}

#[test]
fn a_remote_row_sharing_a_local_uuid_gets_a_star_before_host_and_one_footer_line() {
    let (d, _clock) = directory();
    usable(
        &d,
        2,
        "LIVE",
        4002,
        vec![(uuid(0x11), "dev".into()), (uuid(0x21), "worker".into())],
    );
    let got = rows(&[(uuid(0x11), "dev".into())], &d, None);
    assert_eq!(got.len(), 3);
    assert!(!got[0].shadowed, "the local row itself carries no star");
    assert!(got[1].shadowed && !got[2].shadowed, "{got:?}");

    let text = format_list(&got, &CandidateSummary::default());
    let lines: Vec<&str> = text.lines().collect();
    let starred = lines.iter().find(|l| l.contains("*LIVE")).expect("starred");
    let plain = lines.iter().find(|l| l.contains(&id(0x21))).unwrap();
    assert!(
        starred.starts_with(&format!("{} ", id(0x11))),
        "ID column is the UUID: {starred}"
    );
    assert_eq!(
        starred.find("*LIVE"),
        plain.find("LIVE"),
        "the mark sits where HOST starts, so no column moves"
    );
    assert_eq!(
        lines.iter().filter(|l| l.starts_with('*')).count(),
        1,
        "exactly one footer line explains the mark: {text}"
    );
    let footer = lines.iter().find(|l| l.starts_with('*')).unwrap();
    assert_eq!(
        *footer,
        "* the terminal shares an ID with a terminal of this noriba; it cannot be addressed by ID, send by role"
    );
}

#[test]
fn without_a_shadowed_row_there_is_no_star_footer() {
    let (d, _clock) = directory();
    usable(&d, 2, "LIVE", 4002, vec![(uuid(0x21), "worker".into())]);
    let text = format_list(
        &rows(&[(uuid(0x11), "dev".into())], &d, None),
        &CandidateSummary::default(),
    );
    assert!(!text.contains('*'), "{text}");
}

#[test]
fn the_candidates_footer_is_a_separate_line_after_a_blank_line() {
    let (d, _clock) = directory();
    usable(&d, 2, "LIVE", 4002, vec![(uuid(0x21), "worker".into())]);
    let got = rows(&[], &d, None);
    let table = format_peer_table(&got);
    let text = format_list(&got, &summary(7));
    assert!(text.starts_with(&table), "the table is untouched: {text}");
    assert_eq!(
        &text[table.len()..],
        "\n\n7 unauthenticated candidate(s) (attempt stop 1, budget wait 2, connecting 3)"
    );
}

#[test]
fn the_candidate_count_is_capped_at_100_plus() {
    let got: Vec<ListRow> = Vec::new();
    let at = |n: usize| format_list(&got, &summary(n));
    assert!(
        at(100).contains("\n100 unauthenticated candidate(s)"),
        "{}",
        at(100)
    );
    assert!(
        at(101).contains("\n100+ unauthenticated candidate(s)"),
        "{}",
        at(101)
    );
    assert!(
        at(5000).contains("\n100+ unauthenticated candidate(s)"),
        "{}",
        at(5000)
    );
}

#[test]
fn no_candidates_means_no_footer() {
    let text = format_list(&[], &CandidateSummary::default());
    assert_eq!(text.lines().count(), 2, "header and rule only: {text}");
}

#[test]
fn the_cells_are_cleaned_of_control_characters() {
    let hostile = ListRow {
        id: id(1),
        role: "wor\x1b]0;owned\x07ker".into(),
        host: "mac\u{9b}31m".into(),
        port: 1,
        shadowed: false,
    };
    let table = format_peer_table(&[hostile]);
    assert!(
        !table
            .chars()
            .any(|c| c != '\n' && (c.is_control() || ('\u{80}'..='\u{9f}').contains(&c))),
        "{table:?}"
    );
    assert!(table.contains("wor]0;ownedker"), "{table}");
}
