use super::*;
use crate::messaging::named::LookupNameState;
use noriba_messaging::named::NameState;
use std::net::Ipv4Addr;
use std::time::Instant;

const TAG: Tag = [7; 32];

fn addr(d: u8) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(100, 120, 19, d), 41000)
}

fn lan_addr(d: u8) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, d), 41000)
}

fn named(name: &str, lookup: LookupNameState, tag: Option<TagLookup>) -> NameStatus {
    NameStatus {
        name: name.into(),
        state: NameState::Resolved(vec![*addr(1).ip()]),
        lookup,
        tags: tag.map(|t| (TAG, t)).into_iter().collect(),
    }
}

fn reachable(name: &str, tag: TagLookup) -> NameStatus {
    named(name, LookupNameState::Reachable, Some(tag))
}

fn outcome(kind: OutcomeKind, verdict: Option<OutcomeKind>, failures: u32) -> LinkOutcome {
    LinkOutcome {
        kind,
        verdict,
        at: Instant::now(),
        verdict_at: Instant::now(),
        proved_at: None,
        failures_in_a_row: failures,
    }
}

fn row(instance: u8, host: &str, live: bool) -> DirectoryRow {
    DirectoryRow {
        instance: [instance; 16],
        session: 1,
        live,
        host: host.into(),
        addr: addr(instance),
        terminals: Vec::new(),
    }
}

#[derive(Default)]
struct World {
    named: Vec<NameStatus>,
    proved: HashMap<String, HashSet<InstanceId>>,
    answers: Vec<(SocketAddrV4, String)>,
    directory: Vec<DirectoryRow>,
    lan: Vec<LanPeer>,
    outcomes: Vec<(SocketAddrV4, LinkOutcome)>,
}

impl World {
    fn rows(&self) -> Vec<PeerLinkRow> {
        peer_links(&PeerLinkInputs {
            tag: &TAG,
            named: &self.named,
            proved: &self.proved,
            answers: &self.answers,
            directory: &self.directory,
            lan: &self.lan,
            outcomes: &self.outcomes,
        })
    }

    fn only(&self) -> PeerLinkRow {
        let mut rows = self.rows();
        assert_eq!(rows.len(), 1, "{rows:?}");
        rows.remove(0)
    }
}

fn answered_world(
    name: &str,
    kind: OutcomeKind,
    verdict: Option<OutcomeKind>,
    failures: u32,
) -> World {
    World {
        named: vec![reachable(name, TagLookup::Answered)],
        answers: vec![(addr(1), name.into())],
        outcomes: vec![(addr(1), outcome(kind, verdict, failures))],
        ..World::default()
    }
}

#[test]
fn a_named_pc_that_is_not_reachable_passes_its_pc_state_through() {
    for (lookup, want) in [
        (LookupNameState::NoAnswer, NamedRowState::NoAnswer),
        (LookupNameState::NoTunnel, NamedRowState::NoTunnel),
        (LookupNameState::Probing, NamedRowState::Probing),
    ] {
        let w = World {
            named: vec![named("home", lookup, Some(TagLookup::Pending))],
            ..World::default()
        };
        assert_eq!(w.only().state, PeerLink::Pc(want));
    }
    let not_found = World {
        named: vec![NameStatus {
            name: "gone".into(),
            state: NameState::NotFound,
            lookup: LookupNameState::Pending,
            tags: Vec::new(),
        }],
        ..World::default()
    };
    assert_eq!(
        not_found.only().state,
        PeerLink::Pc(NamedRowState::NotFound)
    );
}

#[test]
fn this_pc_is_left_out_of_the_list() {
    let w = World {
        named: vec![NameStatus {
            name: "me".into(),
            state: NameState::ThisPc,
            lookup: LookupNameState::Pending,
            tags: Vec::new(),
        }],
        ..World::default()
    };
    assert!(w.rows().is_empty());
}

#[test]
fn a_reachable_pc_whose_tag_is_not_there_says_so() {
    let w = World {
        named: vec![reachable("home", TagLookup::NotThere)],
        ..World::default()
    };
    assert_eq!(w.only().state, PeerLink::NotThere);
}

#[test]
fn a_bad_tag_at_an_answered_address_is_a_passcode_mismatch() {
    let w = answered_world("home", OutcomeKind::BadTag, Some(OutcomeKind::BadTag), 1);
    let r = w.only();
    assert_eq!(r.state, PeerLink::PasscodeMismatch);
    assert_eq!((r.label.as_str(), r.found_via), ("home", FoundVia::Name));
}

#[test]
fn a_bad_tag_verdict_survives_a_pause_or_a_missing_budget() {
    for denial in [OutcomeKind::Paused, OutcomeKind::NoBudget] {
        let w = answered_world("home", denial, Some(OutcomeKind::BadTag), 2);
        assert_eq!(w.only().state, PeerLink::PasscodeMismatch, "{denial:?}");
    }
}

#[test]
fn the_reason_of_a_cannot_connect_follows_the_last_event() {
    let cases = [
        (OutcomeKind::NoBudget, None, "waiting after too many tries"),
        (OutcomeKind::Paused, None, "waiting after too many tries"),
        (
            OutcomeKind::Silent,
            Some(OutcomeKind::Silent),
            "no response",
        ),
        (
            OutcomeKind::Unreachable,
            Some(OutcomeKind::Unreachable),
            "no response",
        ),
        (
            OutcomeKind::RouteRefused(RouteError::LeavesTunnel),
            Some(OutcomeKind::RouteRefused(RouteError::LeavesTunnel)),
            "route leaves the tunnel",
        ),
        (OutcomeKind::Refused, Some(OutcomeKind::Refused), "refused"),
    ];
    for (kind, verdict, reason) in cases {
        let w = answered_world("home", kind, verdict, 1);
        assert_eq!(w.only().state, PeerLink::CannotConnect(reason), "{kind:?}");
    }
}

#[test]
fn an_answered_address_without_an_outcome_is_connecting() {
    let w = World {
        named: vec![reachable("home", TagLookup::Answered)],
        answers: vec![(addr(1), "home".into())],
        ..World::default()
    };
    assert_eq!(w.only().state, PeerLink::Connecting);
    let proved_only = answered_world("home", OutcomeKind::Proved, Some(OutcomeKind::Proved), 0);
    assert_eq!(proved_only.only().state, PeerLink::Connecting);
}

#[test]
fn a_proved_live_instance_is_connected() {
    let mut w = answered_world("home", OutcomeKind::BadTag, Some(OutcomeKind::BadTag), 3);
    w.proved.insert("home".into(), HashSet::from([[5; 16]]));
    w.directory = vec![row(5, "home-pc", true)];
    assert_eq!(
        w.only().state,
        PeerLink::Connected,
        "the roster beats an old outcome"
    );
    w.directory = vec![row(5, "home-pc", false)];
    assert_eq!(
        w.only().state,
        PeerLink::PasscodeMismatch,
        "a stale row is not a connection"
    );
}

#[test]
fn a_lan_pc_is_listed_by_its_host_and_connected_by_the_directory() {
    let mut w = World {
        lan: vec![LanPeer {
            host: "penkichi".into(),
            addrs: vec![lan_addr(4)],
        }],
        ..World::default()
    };
    let r = w.only();
    assert_eq!(
        (r.label.as_str(), r.found_via, r.state),
        ("penkichi", FoundVia::Lan, PeerLink::Connecting)
    );
    w.outcomes = vec![(
        lan_addr(4),
        outcome(OutcomeKind::Silent, Some(OutcomeKind::Silent), 1),
    )];
    assert_eq!(w.only().state, PeerLink::CannotConnect("no response"));
    w.directory = vec![row(9, "PENKICHI", true)];
    assert_eq!(w.only().state, PeerLink::Connected);
}

#[test]
fn a_named_row_and_a_lan_row_stay_two_until_a_handshake_proves_them_one() {
    let mut w = World {
        named: vec![reachable("penkichi.tail.ts.net", TagLookup::Answered)],
        answers: vec![(addr(1), "penkichi.tail.ts.net".into())],
        lan: vec![LanPeer {
            host: "penkichi".into(),
            addrs: vec![lan_addr(4)],
        }],
        ..World::default()
    };
    let rows = w.rows();
    assert_eq!(
        rows.len(),
        2,
        "before the handshake they cannot be told apart"
    );
    assert_eq!(rows[0].found_via, FoundVia::Name);
    assert_eq!(rows[1].found_via, FoundVia::Lan);
    w.proved
        .insert("penkichi.tail.ts.net".into(), HashSet::from([[5; 16]]));
    w.directory = vec![row(5, "penkichi", true)];
    let r = w.only();
    assert_eq!(r.found_via, FoundVia::Both);
    assert_eq!(
        r.label, "penkichi.tail.ts.net",
        "the configured name labels the merged row"
    );
    assert_eq!(r.state, PeerLink::Connected);
}

#[test]
fn named_pcs_keep_settings_order_and_lan_pcs_follow_sorted_by_host() {
    let w = World {
        named: vec![
            reachable("zz.ts.net", TagLookup::NotThere),
            reachable("aa.ts.net", TagLookup::NotThere),
        ],
        lan: vec![
            LanPeer {
                host: "mmm".into(),
                addrs: vec![lan_addr(2)],
            },
            LanPeer {
                host: "bbb".into(),
                addrs: vec![lan_addr(3)],
            },
        ],
        ..World::default()
    };
    let labels: Vec<String> = w.rows().into_iter().map(|r| r.label).collect();
    assert_eq!(labels, ["zz.ts.net", "aa.ts.net", "bbb", "mmm"]);
}

fn rows_of(state: PeerLink, failures: u32) -> Vec<PeerLinkRow> {
    vec![PeerLinkRow {
        label: "x".into(),
        found_via: FoundVia::Name,
        state,
        failures_in_a_row: failures,
    }]
}

/// Review round 3, N2: a live, proved directory row is authenticated evidence; a lost UDP answer is only a hint.
#[test]
fn a_live_proved_instance_beats_the_udp_hints() {
    for status in [
        reachable("home", TagLookup::NotThere),
        named("home", LookupNameState::NoAnswer, Some(TagLookup::Pending)),
    ] {
        let mut w = World {
            named: vec![status],
            ..World::default()
        };
        w.proved.insert("home".into(), HashSet::from([[5; 16]]));
        w.directory = vec![row(5, "home-pc", true)];
        assert_eq!(w.only().state, PeerLink::Connected);
    }
}

#[test]
fn a_not_there_tag_without_a_live_proved_instance_still_says_so() {
    let mut w = World {
        named: vec![reachable("home", TagLookup::NotThere)],
        ..World::default()
    };
    w.proved.insert("home".into(), HashSet::from([[5; 16]]));
    w.directory = vec![row(5, "home-pc", false)];
    assert_eq!(w.only().state, PeerLink::NotThere);
}

/// Review round 3, N1 / R1: a passcode failure at one address does not outlive a newer proof at another address of
/// the same PC, however many bare denials come after (the verdict's time counts, not the last event's).
#[test]
fn a_bad_tag_older_than_a_proof_at_another_address_is_not_a_mismatch() {
    use crate::messaging::link_outcomes::LinkOutcomes;
    let t0 = Instant::now();
    let at = |s: u64| t0 + std::time::Duration::from_secs(s);
    let table = LinkOutcomes::new();
    table.record(0, addr(1), OutcomeKind::BadTag, at(0));
    table.record(0, addr(2), OutcomeKind::Proved, at(1));
    table.record_denial(0, addr(1), OutcomeKind::Paused, at(2));
    let world = |table: &LinkOutcomes| World {
        named: vec![reachable("home", TagLookup::Answered)],
        answers: vec![(addr(1), "home".into()), (addr(2), "home".into())],
        outcomes: table.snapshot(),
        ..World::default()
    };
    // The denial at A is the newest event, yet the verdict there is older than the proof at B.
    let rows = world(&table).rows();
    assert_ne!(rows[0].state, PeerLink::PasscodeMismatch);
    assert!(!needs_attention(&rows));
    // A later denial at B changes neither verdict.
    table.record_denial(0, addr(2), OutcomeKind::NoBudget, at(3));
    let rows = world(&table).rows();
    assert_ne!(rows[0].state, PeerLink::PasscodeMismatch);
    assert!(!needs_attention(&rows));
    // A real failure at the proving address (the other PC went offline) is shown as itself, not as the stale BadTag.
    let offline = LinkOutcomes::new();
    offline.record(0, addr(1), OutcomeKind::BadTag, at(0));
    offline.record(0, addr(2), OutcomeKind::Proved, at(1));
    offline.record_denial(0, addr(1), OutcomeKind::Paused, at(2));
    offline.record(0, addr(2), OutcomeKind::Silent, at(3));
    let rows = world(&offline).rows();
    assert_eq!(rows[0].state, PeerLink::CannotConnect("no response"));
    assert!(!needs_attention(&rows));
    // A BadTag at the same instant as the proof is not set aside (only an older one is).
    let tie = LinkOutcomes::new();
    tie.record(0, addr(1), OutcomeKind::BadTag, at(1));
    tie.record(0, addr(2), OutcomeKind::Proved, at(1));
    assert_eq!(world(&tie).rows()[0].state, PeerLink::PasscodeMismatch);
    // A BadTag newer than the proof still is a mismatch.
    table.record(0, addr(1), OutcomeKind::BadTag, at(4));
    assert_eq!(world(&table).rows()[0].state, PeerLink::PasscodeMismatch);
}

#[test]
fn a_newer_proof_at_one_address_outranks_an_older_failure_at_another() {
    let now = Instant::now();
    let old = LinkOutcome {
        kind: OutcomeKind::Silent,
        verdict: Some(OutcomeKind::Silent),
        at: now,
        verdict_at: now,
        proved_at: None,
        failures_in_a_row: 2,
    };
    let newer = LinkOutcome {
        kind: OutcomeKind::Proved,
        verdict: Some(OutcomeKind::Proved),
        at: now + std::time::Duration::from_secs(5),
        verdict_at: now + std::time::Duration::from_secs(5),
        proved_at: Some(now + std::time::Duration::from_secs(5)),
        failures_in_a_row: 0,
    };
    let w = World {
        named: vec![reachable("home", TagLookup::Answered)],
        answers: vec![(addr(1), "home".into()), (addr(2), "home".into())],
        outcomes: vec![(addr(2), old), (addr(1), newer)],
        ..World::default()
    };
    let rows = w.rows();
    assert_eq!(rows[0].state, PeerLink::Connecting);
    assert!(!needs_attention(&rows));
}

#[test]
fn lan_records_that_differ_only_in_case_are_one_pc() {
    let tag_hex = noriba_messaging::crypto::project_tag("proj");
    let tag = noriba_messaging::lookup::tag_bytes(&tag_hex).unwrap();
    let rec = |host: &str, d: u8| noriba_messaging::discovery::DiscoveredPeer {
        instance_name: host.into(),
        project_tag: tag_hex.clone(),
        terminal_id: String::new(),
        role: String::new(),
        host: host.into(),
        desc: None,
        port: 4000,
        addresses: vec![std::net::IpAddr::V4(Ipv4Addr::new(192, 168, 1, d))],
    };
    let got = crate::messaging::lan_peers::lan_peers_of(
        &[rec("Penkichi", 1), rec("penkichi", 2)],
        &tag,
        "me",
        &[],
        &[],
    );
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].host, "Penkichi", "the first spelling labels it");
    assert_eq!(got[0].addrs.len(), 2);
}

#[test]
fn the_mark_needs_a_mismatch_or_two_failures_in_a_row() {
    assert!(needs_attention(&rows_of(PeerLink::PasscodeMismatch, 1)));
    assert!(!needs_attention(&rows_of(
        PeerLink::CannotConnect("no response"),
        1
    )));
    assert!(needs_attention(&rows_of(
        PeerLink::CannotConnect("no response"),
        2
    )));
    assert!(!needs_attention(&rows_of(PeerLink::NotThere, 9)));
    assert!(!needs_attention(&rows_of(PeerLink::Connecting, 9)));
    assert!(!needs_attention(&rows_of(PeerLink::Connected, 0)));
    assert!(!needs_attention(&rows_of(
        PeerLink::Pc(NamedRowState::NoAnswer),
        9
    )));
    assert!(!needs_attention(&[]));
}

#[test]
fn one_failure_at_the_answered_address_gives_no_mark_and_two_do() {
    let one = answered_world("home", OutcomeKind::Silent, Some(OutcomeKind::Silent), 1);
    assert!(!needs_attention(&one.rows()));
    let two = answered_world("home", OutcomeKind::Silent, Some(OutcomeKind::Silent), 2);
    assert!(needs_attention(&two.rows()));
}

#[test]
fn the_gatherer_reads_the_projects_own_snapshots() {
    let net = ProjectNet::new();
    let hub = NamedHub::disabled();
    assert!(gather_peer_links(&net, &hub, "proj").is_empty());
    assert!(net.lan_peers.set(
        0,
        vec![LanPeer {
            host: "penkichi".into(),
            addrs: vec![lan_addr(4)]
        }]
    ));
    net.outcomes
        .record(0, lan_addr(4), OutcomeKind::BadTag, Instant::now());
    let rows = gather_peer_links(&net, &hub, "proj");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].state, PeerLink::PasscodeMismatch);
}

#[test]
fn attention_count_counts_the_pcs_behind_the_mark_and_the_note_reads_singular_and_plural() {
    let mut rows = rows_of(PeerLink::PasscodeMismatch, 0);
    rows.extend(rows_of(PeerLink::CannotConnect("Timed out"), 2));
    rows.extend(rows_of(PeerLink::CannotConnect("Timed out"), 1));
    rows.extend(rows_of(PeerLink::NotThere, 0));
    assert_eq!(attention_count(&rows), 2);
    assert_eq!(attention_tooltip_note(0), None);
    assert_eq!(
        attention_tooltip_note(1).as_deref(),
        Some("1 PC can't connect — open the project to see why")
    );
    assert_eq!(
        attention_tooltip_note(3).as_deref(),
        Some("3 PCs can't connect — open the project to see why")
    );
}
