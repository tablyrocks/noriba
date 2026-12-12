//! Tests of what a plan of destinations comes to (spec 5.3 outcomes, 5.4 `msg send` failures and ambiguity,
//! Task 23c): `Unknown` stops a single-target plan, `--all` goes on and reports each, a `NotSent` moves on
//! without a fresh deadline, a too-large message stops every plan, and a failed send changes no live directory
//! entry or mirror. Loopback only, ephemeral ports; the pauses between outcomes are at least a second.

use std::net::{SocketAddrV4, TcpListener};
use std::sync::Arc;
use std::time::{Duration, Instant};

use noriba_messaging::crypto::MasterKey;
use noriba_messaging::handshake::{HandshakeError, HandshakeFailure, InstanceId, Stage};
use noriba_messaging::net::{NotSentReason, SendOutcome};
use noriba_messaging::protocol::MessagePayload;

use super::super::send_report::{PlanReport, SendFailure, SendReport, hhmm, local_hhmm};
use super::fake::*;
use super::{Destination, SendKit, deliver_plan, deliver_plan_within};
use crate::messaging::directory::DirectoryRow;
use crate::messaging::guard::FakeClock;

const BUDGET: Duration = Duration::from_secs(10);
/// The per-destination deadline of `run`: far past `CONNECT_TIMEOUT`, so a handshake on a loaded machine (many
/// test threads, Argon2id derivations) never runs out of it. A test that needs a destination to time out stalls
/// its peer past this.
const DEST_DEADLINE: Duration = Duration::from_secs(4);

/// A kit whose first send that reaches the body waits, bounded at 5 s, until `broken` has reset that connection,
/// so the first write of the frame meets the reset whatever the load.
fn slow_kit(broken: &FakePeer) -> SendKit {
    let resets = broken.reset_count();
    let first = std::sync::atomic::AtomicBool::new(true);
    kit().after_handshake(move || {
        if first.swap(false, std::sync::atomic::Ordering::SeqCst) {
            wait_until("the reset", Duration::from_secs(5), || resets() >= 1);
        }
    })
}

fn plan(dests: &[&Destination], content: &str) -> Vec<(Destination, MessagePayload)> {
    dests
        .iter()
        .map(|d| ((*d).clone(), payload(content)))
        .collect()
}

fn run(kit: &SendKit, dests: &[&Destination], all: bool) -> PlanReport {
    deliver_plan_within(
        &plan(dests, "x"),
        &kit.env(&key(), OWN, 1),
        BUDGET,
        all,
        DEST_DEADLINE,
    )
}

fn outcomes(report: &PlanReport) -> Vec<SendOutcome> {
    report.attempts.iter().map(|a| a.outcome).collect()
}

fn resetting(instance: InstanceId) -> FakePeer {
    fake_peer(instance, Mode::ResetAfterHandshake, key(), Duration::ZERO)
}

fn closing(instance: InstanceId) -> FakePeer {
    fake_peer(instance, Mode::CloseAtOnce, key(), Duration::ZERO)
}

/// A bare `BadTag` at `addr`: the attempt stop of that address is set.
fn bare_bad_tag(guard: &crate::messaging::guard::ProjectGuard, addr: SocketAddrV4) {
    let f = HandshakeFailure {
        error: HandshakeError::BadTag,
        ticketed: false,
        stage: Stage::AfterMsg1,
        tags_verified: false,
    };
    guard.on_initiator_end(guard.epoch(), addr, Err(f), false);
    assert!(guard.address_paused(addr).is_some(), "the stop is set");
}

fn other_key() -> MasterKey {
    static KEY: std::sync::OnceLock<MasterKey> = std::sync::OnceLock::new();
    KEY.get_or_init(|| MasterKey::derive("p", "another passcode"))
        .clone()
}

const THIRD: InstanceId = [0xC3; 16];

// ---- the outcome is carried through a plan ----

#[test]
fn an_uncertain_delivery_stops_a_single_target_plan_and_the_next_peer_gets_nothing() {
    let a = resetting(PEER);
    let b = fake(THIRD);
    let k = slow_kit(&a);
    // A record of the address from an earlier failed send: the frame that may have left proves the address.
    k.targets()
        .lock()
        .unwrap()
        .on_silent(a.addr(), Instant::now());
    let report = run(&k, &[&a.dest(true), &b.dest(true)], false);
    assert_eq!(outcomes(&report), vec![SendOutcome::Unknown]);
    assert!(
        !is_silent(&k, a.addr()),
        "an Unknown send clears the record"
    );
    assert_eq!(report.written(), 0);
    assert_eq!(report.uncertain().len(), 1);
    assert!(b.conns().is_empty(), "the next peer is not even dialled");
    assert!(b.bodies().is_empty());
}

#[test]
fn all_goes_on_after_an_uncertain_delivery_and_reports_each_target() {
    let a = resetting(PEER);
    let b = fake(THIRD);
    let k = slow_kit(&a);
    let report = run(&k, &[&a.dest(true), &b.dest(true)], true);
    assert_eq!(
        outcomes(&report),
        vec![SendOutcome::Unknown, SendOutcome::Written]
    );
    assert_eq!(report.written(), 1);
    assert_eq!(report.uncertain().len(), 1);
    wait_until(
        "the other destination got it",
        Duration::from_secs(3),
        || b.bodies().len() == 1,
    );
    assert_eq!(a.conns().len(), 1, "the uncertain one is not sent again");
}

#[test]
fn all_goes_on_after_a_not_sent_and_a_single_target_moves_on_to_the_next_candidate() {
    let a = closing(PEER);
    let b = fake(THIRD);
    let k = kit();
    let all = run(&k, &[&a.dest(true), &b.dest(true)], true);
    assert!(matches!(all.attempts[0].outcome, SendOutcome::NotSent(_)));
    assert_eq!(all.attempts[1].outcome, SendOutcome::Written);
    assert_eq!(all.written(), 1);
    // Without --all a NotSent is not the end either: the next candidate is tried.
    let c = fake([0xC4; 16]);
    let single = run(&kit(), &[&a.dest(true), &c.dest(true)], false);
    assert!(matches!(
        single.attempts[0].outcome,
        SendOutcome::NotSent(_)
    ));
    assert_eq!(single.attempts[1].outcome, SendOutcome::Written);
}

#[test]
fn a_not_sent_moves_on_without_extending_the_first_deadline() {
    // Two peers that never answer, then a healthy one, within 3 s: the first takes its CONNECT_TIMEOUT (1.5 s),
    // the second the 1.5 s that are left, and the third is never dialled. A NotSent that extended the first
    // deadline would leave budget for the third, so what pins the rule is the third not being dialled and the
    // two attempts; the time bound only has to hold under load (a correct run ends at 3 s, so 4.5 s leaves 1.5 s).
    let stall = Duration::from_secs(5);
    let a = fake_peer(PEER, Mode::Normal, key(), stall);
    let b = fake_peer(THIRD, Mode::Normal, key(), stall);
    let c = fake([0xC4; 16]);
    let k = kit();
    // The key derivation (Argon2id) is not part of the timed plan.
    let sender_key = key();
    let env = k.env(&sender_key, OWN, 1);
    let plan = plan(&[&a.dest(true), &b.dest(true), &c.dest(true)], "x");
    let started = Instant::now();
    let report = deliver_plan(&plan, &env, Duration::from_secs(3), false);
    let took = started.elapsed();
    assert_eq!(report.attempts.len(), 2, "{:?}", outcomes(&report));
    assert!(
        report
            .attempts
            .iter()
            .all(|t| matches!(t.outcome, SendOutcome::NotSent(_)))
    );
    assert!(
        took < Duration::from_millis(4500),
        "the budget of the plan was not stretched, took {took:?}"
    );
    assert!(c.conns().is_empty(), "no budget left for the third");
}

#[test]
fn a_too_large_message_stops_every_plan_before_a_connection_is_made() {
    let a = fake(PEER);
    let b = fake(THIRD);
    let mut big = payload("");
    big.content = "x".repeat(300 * 1024);
    let k = kit();
    for all in [false, true] {
        let report = deliver_plan(
            &[(a.dest(true), big.clone()), (b.dest(true), big.clone())],
            &k.env(&key(), OWN, 1),
            BUDGET,
            all,
        );
        assert_eq!(
            outcomes(&report),
            vec![SendOutcome::NotSent(NotSentReason::TooLarge)],
            "all = {all}"
        );
    }
    assert!(a.conns().is_empty() && b.conns().is_empty());
}

// ---- a failed send changes no entry and no mirror (5.4) ----

/// A directory row for `peer` (instance `instance`) at `addr` with one terminal; the destination built from it.
fn live_row(k: &SendKit, instance: InstanceId, addr: SocketAddrV4) -> Destination {
    let dir = k.directory();
    let session = dir.claim(instance, addr, "row-host").unwrap();
    assert!(dir.set_terminals(instance, session, vec![([7; 16], "dev".into())]));
    let row = dir.snapshot().remove(0);
    destination_of(&row)
}

fn destination_of(row: &DirectoryRow) -> Destination {
    Destination {
        instance: row.instance,
        terminal: row.terminals[0].0,
        role: row.terminals[0].1.clone(),
        host: row.host.clone(),
        addr: row.addr,
        live: row.live,
        session: row.session,
    }
}

/// An address a connect fails at once on both OSes: port 0 is never connectable (`EADDRNOTAVAIL`). A closed
/// loopback port is not used because Windows retries the SYN and refuses only after about 2 s, which is longer
/// than `CONNECT_TIMEOUT` (so it would be a timeout there) and leaves no headroom for a wall-time bound.
fn closed_addr() -> SocketAddrV4 {
    SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, 0)
}

#[test]
fn a_wrong_peer_at_a_live_entry_changes_nothing() {
    let impostor = fake(PEER);
    let k = kit();
    // The row says instance THIRD is at the address, but PEER answers there.
    let dest = live_row(&k, THIRD, impostor.addr());
    let before = k.directory().generation();
    let report = run(&k, &[&dest], false);
    assert_eq!(
        outcomes(&report),
        vec![SendOutcome::NotSent(NotSentReason::Handshake(
            HandshakeError::WrongPeer
        ))]
    );
    let rows = k.directory().snapshot();
    assert_eq!(rows.len(), 1, "a live entry is never removed by a send");
    assert!(rows[0].live);
    assert_eq!(k.directory().generation(), before, "nothing changed at all");
}

#[test]
fn a_wrong_peer_at_a_stale_entry_removes_that_entry_and_only_for_its_own_data() {
    let impostor = fake(PEER);
    let k = kit();
    let dest = live_row(&k, THIRD, impostor.addr());
    let session = dest.session;
    k.directory()
        .end(THIRD, k.directory().snapshot()[0].session);
    let mut stale = destination_of(&k.directory().snapshot()[0]);
    assert!(!stale.live, "the entry went stale");
    // Data of another generation is not touched by a result about this row's data.
    let other_generation = Destination {
        session: session + 1000,
        ..stale.clone()
    };
    run(&k, &[&other_generation], false);
    assert_eq!(
        k.directory().snapshot().len(),
        1,
        "another generation: kept"
    );
    // The data the row shows: removed at once.
    stale.session = k.directory().snapshot()[0].session;
    run(&k, &[&stale], false);
    assert!(
        k.directory().snapshot().is_empty(),
        "the stale entry is gone"
    );
}

#[test]
fn a_bad_tag_and_an_io_end_leave_live_entries_and_live_mirrors_alone() {
    let wrong_passcode = fake_peer(PEER, Mode::Normal, other_key(), Duration::ZERO);
    let hung_up = closing(THIRD);
    let k = kit();
    let d1 = live_row(&k, PEER, wrong_passcode.addr());
    // A live mirror connection of the project, registered like a watcher's.
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mirror = std::net::TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let reg = k.registry().register(&mirror).unwrap();
    let before = k.directory().generation();
    let bad = run(&k, &[&d1], false);
    assert_eq!(
        outcomes(&bad),
        vec![SendOutcome::NotSent(NotSentReason::Handshake(
            HandshakeError::BadTag
        ))]
    );
    let d2 = Destination {
        addr: hung_up.addr(),
        instance: THIRD,
        ..d1.clone()
    };
    let io = run(&k, &[&d2], false);
    assert!(matches!(
        outcomes(&io)[0],
        SendOutcome::NotSent(NotSentReason::Handshake(
            HandshakeError::Io(_) | HandshakeError::Refused
        ))
    ));
    assert!(
        k.registry().current(reg.mark()),
        "the mirror is still current"
    );
    mirror.set_nonblocking(true).unwrap();
    let mut buf = [0u8; 1];
    let err = std::io::Read::read(&mut &mirror, &mut buf).unwrap_err();
    assert_eq!(
        err.kind(),
        std::io::ErrorKind::WouldBlock,
        "still open: {err}"
    );
    let rows = k.directory().snapshot();
    assert!(rows.len() == 1 && rows[0].live, "the live entry stays");
    assert_eq!(k.directory().generation(), before);
}

fn is_unreachable(k: &SendKit, addr: SocketAddrV4) -> bool {
    k.targets()
        .lock()
        .unwrap()
        .is_unreachable(addr, Instant::now())
}

fn is_silent(k: &SendKit, addr: SocketAddrV4) -> bool {
    k.targets().lock().unwrap().is_silent(addr, Instant::now())
}

#[test]
fn a_tcp_connect_failure_leaves_an_unreachable_record_for_the_watcher_and_nothing_in_the_guard() {
    // Spec 5.4 ~280: a send's `Io` records the address's state (5.7 ~373: `Io` uses the connection backoff,
    // `mirror_watch::BACKOFF`, which is the watcher's `WatchTargets` state). The guard adds nothing for `Io`
    // (5.7 ~349 gives the lease back), and the send does not wait the backoff out.
    let addr = closed_addr();
    let k = kit();
    let before = k.guard().budgets();
    let started = Instant::now();
    let outcome = run(&k, &[&Destination::at(addr, PEER)], false);
    assert_eq!(
        outcomes(&outcome),
        vec![SendOutcome::NotSent(NotSentReason::Connect)]
    );
    assert!(
        started.elapsed() < crate::messaging::mirror_watch::BACKOFF[0],
        "the send does not wait out the backoff it just recorded"
    );
    assert!(
        is_unreachable(&k, addr),
        "the watcher will back off this address"
    );
    assert!(!is_silent(&k, addr));
    assert!(k.guard().address_backoff(addr).is_none());
    assert!(k.guard().address_paused(addr).is_none());
    assert_eq!(k.guard().budgets(), before, "the budget is untouched");
}

#[test]
fn an_eof_before_msg2_is_unreachable_and_a_silent_peer_is_silent_for_the_watcher() {
    let eof = closing(PEER);
    let k = kit();
    run(&k, &[&eof.dest(true)], false);
    assert!(is_unreachable(&k, eof.addr()));
    let silent = fake_peer(THIRD, Mode::Normal, key(), DEST_DEADLINE * 2);
    run(&k, &[&silent.dest(true)], false);
    assert!(is_silent(&k, silent.addr()), "a connect that got no msg2");
    assert!(!is_unreachable(&k, silent.addr()));
}

#[test]
fn a_route_refusal_records_nothing_at_the_address() {
    let peer = fake(PEER);
    let k = SendKit::with_net(
        crate::messaging::guard::ProjectGuard::new(Arc::new(crate::messaging::guard::SystemClock)),
        Arc::new(LeakyNet),
    );
    let outcome = run(&k, &[&peer.dest(true)], false);
    assert!(matches!(
        outcomes(&outcome)[0],
        SendOutcome::NotSent(NotSentReason::Route(_))
    ));
    assert!(!is_unreachable(&k, peer.addr()) && !is_silent(&k, peer.addr()));
}

#[test]
fn an_io_end_of_an_older_credential_epoch_is_not_recorded() {
    let silent = fake_peer(PEER, Mode::Normal, key(), DEST_DEADLINE * 2);
    let k = kit();
    let guard = k.guard().clone();
    // The epoch ends once the peer has accepted the connection, so the dial is in flight when it does.
    let accepted = silent.connection_count();
    let advancer = std::thread::spawn(move || {
        wait_until("the connection", Duration::from_secs(3), || accepted() >= 1);
        guard.advance_epoch();
    });
    let report = run(&k, &[&silent.dest(true)], false);
    advancer.join().unwrap();
    assert_eq!(
        outcomes(&report),
        vec![SendOutcome::NotSent(NotSentReason::Handshake(
            HandshakeError::Io(std::io::ErrorKind::TimedOut)
        ))],
        "a silent peer: the end that would be recorded in the epoch it started in"
    );
    assert!(
        !is_silent(&k, silent.addr()) && !is_unreachable(&k, silent.addr()),
        "{:?}",
        outcomes(&report)
    );
}

#[test]
fn a_live_rows_bare_try_leaves_the_shared_hourly_right_untouched() {
    let clock = Arc::new(FakeClock::new());
    let peer = fake(PEER);
    let k = kit_on(clock.clone());
    bare_bad_tag(k.guard(), peer.addr());
    // The hourly right is due before the send, so a try that took it would be seen at once.
    clock.advance(Duration::from_secs(3601));
    let outcome = run(&k, &[&peer.dest(true)], false);
    assert_eq!(outcomes(&outcome), vec![SendOutcome::Written]);
    assert!(
        k.guard().take_hourly_retry(peer.addr()),
        "the live try did not use the hourly right"
    );
}

// ---- a paused address (5.3) ----

#[test]
fn a_paused_address_yields_not_sent_and_its_resume_time_as_hh_mm() {
    let peer = fake(PEER);
    let k = kit();
    bare_bad_tag(k.guard(), peer.addr());
    let report = run(&k, &[&peer.dest(false)], false);
    assert_eq!(
        outcomes(&report),
        vec![SendOutcome::NotSent(NotSentReason::Paused)]
    );
    let resume = k.guard().address_paused(peer.addr()).unwrap();
    let text = SendFailure::NotDelivered {
        paused_until: Some(resume),
    }
    .to_string();
    assert_eq!(
        text,
        format!(
            "failed to send message: address paused after an authentication failure; retrying after {}",
            local_hhmm(resume)
        )
    );
    let shape = text.rsplit(' ').next().unwrap();
    assert!(
        shape.len() == 5
            && shape.as_bytes()[2] == b':'
            && shape
                .bytes()
                .enumerate()
                .all(|(i, b)| i == 2 || b.is_ascii_digit()),
        "{text}"
    );
}

#[test]
fn hh_mm_is_two_digits_each() {
    assert_eq!(hhmm(0), "00:00");
    assert_eq!(hhmm(13 * 3600 + 5 * 60 + 59), "13:05");
    assert_eq!(hhmm(-60), "23:59");
}

// ---- the words of the answer ----

#[test]
fn the_cli_texts_are_the_exact_strings_of_the_spec() {
    assert_eq!(
        SendFailure::Uncertain { host: "mac".into() }.to_string(),
        "delivery uncertain: the connection to mac broke while the message was being sent; it may or may not have arrived"
    );
    let mixed = SendReport {
        written: 2,
        uncertain: 1,
        uncertain_hosts: vec!["mac".into()],
    };
    assert_eq!(
        mixed.text(),
        "Message delivered to 2 terminal(s); delivery uncertain for 1 terminal(s) (mac)"
    );
    let plain = SendReport {
        written: 1,
        uncertain: 0,
        uncertain_hosts: Vec::new(),
    };
    assert_eq!(plain.text(), "Message delivered to 1 terminal(s)");
    assert_eq!(
        SendFailure::NotDelivered { paused_until: None }.to_string(),
        "failed to send message: failed to deliver message to target terminals"
    );
    assert_eq!(
        SendFailure::NoDestination.to_string(),
        "failed to send message: no matching destination terminals found"
    );
}

// ---- a proven address is cleared, a plan records an address once (Task 23c round 2, I1) ----

#[test]
fn a_send_that_gets_through_clears_the_watchers_record_of_the_address() {
    // The first connection stalls (silent record); the next one is answered once the stall is over and the send is written.
    let peer = fake_peer(PEER, Mode::Normal, key(), DEST_DEADLINE * 2);
    let k = kit();
    run(&k, &[&peer.dest(true)], false);
    assert!(is_silent(&k, peer.addr()), "the failed send is recorded");
    let outcome = run(&k, &[&peer.dest(true)], false);
    assert_eq!(outcomes(&outcome), vec![SendOutcome::Written]);
    assert!(
        !is_silent(&k, peer.addr()) && !is_unreachable(&k, peer.addr()),
        "a proven address is no longer backed off for the watcher"
    );
}

#[test]
fn several_terminals_at_one_dead_address_are_one_failure() {
    let addr = closed_addr();
    let k = kit();
    let (a, b, c) = (
        Destination::at(addr, PEER),
        Destination::at(addr, PEER),
        Destination::at(addr, PEER),
    );
    run(&k, &[&a, &b, &c], true);
    assert_eq!(
        k.targets().lock().unwrap().unreachable_failures(addr),
        1,
        "one record per address per plan"
    );
}

#[test]
fn a_proof_at_an_address_in_the_same_plan_wins_over_an_earlier_failure() {
    // Two terminals of one peer: the first connection stalls (silent), the second is answered and written.
    let peer = fake_peer(PEER, Mode::Normal, key(), DEST_DEADLINE * 2);
    let k = kit();
    let report = run(&k, &[&peer.dest(true), &peer.dest(true)], false);
    assert_eq!(
        outcomes(&report),
        vec![
            SendOutcome::NotSent(NotSentReason::Handshake(HandshakeError::Io(
                std::io::ErrorKind::TimedOut
            ))),
            SendOutcome::Written
        ]
    );
    assert!(
        !is_silent(&k, peer.addr()) && !is_unreachable(&k, peer.addr()),
        "the proof clears what the first terminal's failure recorded"
    );
}

#[test]
fn a_cutover_records_nothing_and_clears_nothing() {
    // `NotSent(Cutover)` can end before any handshake, so it proves nothing: a record already there stays.
    let peer = fake(PEER);
    let base = kit();
    let registry = base.registry().clone();
    let k = base.after_handshake(move || registry.cutover());
    k.targets()
        .lock()
        .unwrap()
        .on_silent(peer.addr(), Instant::now());
    let report = run(&k, &[&peer.dest(true)], false);
    assert_eq!(
        outcomes(&report),
        vec![SendOutcome::NotSent(NotSentReason::Cutover)]
    );
    assert!(is_silent(&k, peer.addr()), "a cutover is not a proof");
}

// ---- Task 25: the summary line and the per-destination results ----

#[test]
fn the_all_summary_names_several_uncertain_hosts_with_comma_space() {
    let two = SendReport {
        written: 1,
        uncertain: 2,
        uncertain_hosts: vec!["mac".into(), "linux".into()],
    };
    assert_eq!(
        two.text(),
        "Message delivered to 1 terminal(s); delivery uncertain for 2 terminal(s) (mac, linux)"
    );
}

#[test]
fn the_per_destination_results_carry_the_state_and_the_reasons() {
    use noriba_messaging::route::RouteError;
    use noriba_viewer::protocol::{TargetOutcome, TargetState};
    let at = |host: &str| {
        let mut d = Destination::at(closed_addr(), PEER);
        d.host = host.into();
        d
    };
    let attempt = |host: &str, outcome| super::super::send_report::Attempt {
        dest: at(host),
        outcome,
    };
    let resume = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(100 * 86_400);
    let report = PlanReport {
        attempts: vec![
            attempt("a", SendOutcome::Written),
            attempt("b", SendOutcome::Unknown),
            attempt("c", SendOutcome::NotSent(NotSentReason::Paused)),
            attempt(
                "d",
                SendOutcome::NotSent(NotSentReason::Route(RouteError::LeavesLan)),
            ),
            attempt(
                "e",
                SendOutcome::NotSent(NotSentReason::Route(RouteError::InterfacesUnavailable)),
            ),
            attempt("f", SendOutcome::NotSent(NotSentReason::Connect)),
        ],
    };
    let t = |host: &str, state, reason: Option<&str>| TargetOutcome {
        host: host.into(),
        state,
        reason: reason.map(str::to_string),
    };
    assert_eq!(
        report.targets(|_| Some(resume)),
        vec![
            t("a", TargetState::Written, None),
            t("b", TargetState::Uncertain, None),
            t(
                "c",
                TargetState::NotSent,
                Some(&format!(
                    "address paused after an authentication failure; retrying after {}",
                    local_hhmm(resume)
                )),
            ),
            t("d", TargetState::NotSent, Some("route leaves the LAN")),
            t(
                "e",
                TargetState::NotSent,
                Some("network interface list unavailable")
            ),
            t("f", TargetState::NotSent, None),
        ]
    );
    // A pause that has gone from the guard by the time the answer is made has no time to name.
    assert_eq!(report.targets(|_| None)[2].reason, None);
}
