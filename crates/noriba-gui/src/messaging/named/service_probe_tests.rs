//! Tests of the tagless probe and of the two layers of state it makes (#375, spec 5.3 / 5.5, v7): the PC layer
//! (does the PC's lookup responder answer) and the per-tag layer (does a project of that tag run there). The service
//! runs for real behind in-memory seams, as in `service_tests`; a hand-driven endpoint plays the peer.

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use noriba_messaging::lookup::{Answer, Kind, Probe, ProbeAnswer, Query, Tag, kind_of};
use noriba_messaging::route::{IfaceV4, NetView};

use super::service_tests::{
    A_IP, A_LISTENER, B_IP, FakeView, PORT, TAG, config, endpoint, fast, holds_for, recv_query, sa,
    wait_for,
};
use super::test_net::{FakeBind, FakeResolver, Net, Packet};
use super::{Intervals, LookupNameState, NamedHub, NamedPeers, NamedSeams, TagLookup};

const OTHER_TAG: Tag = [9u8; 32];
const B_PORT: u16 = 42000;

/// A service for `b.example` at `B_IP` with the given own tags (possibly none), seen through `view`.
struct Pc {
    hub: Arc<NamedHub>,
    peers: NamedPeers,
}

fn pc_with(net: &Arc<Net>, view: Arc<dyn NetView>, tags: &[Tag], intervals: Intervals) -> Pc {
    let hub = NamedHub::disabled();
    let own = tags.to_vec();
    let served = tags.to_vec();
    let seams = NamedSeams {
        resolver: FakeResolver::with(&[("b.example", B_IP)]),
        net: view,
        bind: Arc::new(FakeBind::new(net, A_IP, 0)),
        own_tags: Arc::new(move || own.clone()),
        port_of: Arc::new(move |t| served.contains(t).then_some(A_LISTENER)),
    };
    let peers = NamedPeers::start_with_intervals(
        hub.clone(),
        config(&["b.example"], PORT),
        seams,
        intervals,
    );
    Pc { hub, peers }
}

fn pc(net: &Arc<Net>, tags: &[Tag]) -> Pc {
    let view = Arc::new(FakeView {
        own: A_IP,
        prefix: 32,
    });
    pc_with(net, view, tags, fast())
}

fn pc_state(p: &Pc) -> Option<LookupNameState> {
    p.hub.states().0.first().map(|n| n.lookup.clone())
}

fn tag_state(p: &Pc, tag: &Tag) -> Option<TagLookup> {
    let states = p.hub.states().0;
    states
        .first()?
        .tags
        .iter()
        .find(|(t, _)| t == tag)
        .map(|(_, l)| *l)
}

/// Plays the peer at `B_IP`: answers every probe when `probes` is set, answers the queries of `tags` with its
/// listener port and stays silent on any other, until `done` holds (at most 5 s).
fn serve_until(
    net: &Arc<Net>,
    rx: &Receiver<Packet>,
    probes: bool,
    tags: &[Tag],
    mut done: impl FnMut() -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done() {
        assert!(Instant::now() < deadline, "timed out serving");
        let Ok((data, from)) = rx.recv_timeout(Duration::from_millis(10)) else {
            continue;
        };
        let reply = match kind_of(&data) {
            Some(Kind::Probe) if probes => {
                Probe::decode(&data).map(|p| ProbeAnswer { nonce: p.nonce }.encode().to_vec())
            }
            Some(Kind::Query) => Query::decode(&data)
                .filter(|q| tags.contains(&q.tag))
                .map(|q| {
                    Answer {
                        nonce: q.nonce,
                        tag: q.tag,
                        port: B_PORT,
                    }
                    .encode()
                    .to_vec()
                }),
            _ => None,
        };
        if let Some(reply) = reply {
            net.deliver(sa(B_IP, PORT), from, &reply);
        }
    }
}

/// The next probe that arrives within 5 s; queries before it are skipped.
fn recv_probe(rx: &Receiver<Packet>) -> Option<(Probe, SocketAddrV4)> {
    let until = Instant::now() + Duration::from_secs(5);
    loop {
        let wait = until.saturating_duration_since(Instant::now());
        let (data, from) = rx.recv_timeout(wait).ok()?;
        if let Some(p) = Probe::decode(&data) {
            return Some((p, from));
        }
    }
}

/// The 2026-12-14 bug: with no project (so no tag) nothing was ever sent and the row stayed "Looking up…".
#[test]
fn with_no_own_tags_a_probe_is_sent_and_its_answer_makes_the_pc_reachable() {
    let net = Net::new();
    let e = endpoint(&net, sa(B_IP, PORT));
    let a = pc(&net, &[]);
    let (probe, from) = recv_probe(&e).expect("a probe, though this PC has no tag");
    assert_eq!(pc_state(&a), Some(LookupNameState::Probing));
    net.deliver(
        sa(B_IP, PORT),
        from,
        &ProbeAnswer { nonce: probe.nonce }.encode(),
    );
    wait_for("Reachable", || {
        pc_state(&a) == Some(LookupNameState::Reachable)
    });
    // No tag means no query ever goes out.
    holds_for(150, "no query is sent", || {
        std::iter::from_fn(|| e.try_recv().ok()).all(|(d, _)| kind_of(&d) != Some(Kind::Query))
    });
    assert!(a.hub.states().0[0].tags.is_empty());
}

#[test]
fn two_probes_in_a_row_without_an_answer_make_the_pc_no_answer() {
    let net = Net::new();
    let e = endpoint(&net, sa(B_IP, PORT));
    let a = pc(&net, &[]);
    recv_probe(&e).expect("the first probe");
    assert_eq!(
        pc_state(&a),
        Some(LookupNameState::Probing),
        "one is not two"
    );
    // Ask again at once instead of waiting out the 2 s back-off.
    a.peers.reconfigure(config(&["b.example"], PORT));
    recv_probe(&e).expect("the second probe");
    wait_for("NoAnswer", || {
        pc_state(&a) == Some(LookupNameState::NoAnswer)
    });
}

#[test]
fn a_reachable_pc_that_goes_silent_is_no_answer_after_two_missed_probes() {
    let net = Net::new();
    let e = endpoint(&net, sa(B_IP, PORT));
    let a = pc(&net, &[]);
    serve_until(&net, &e, true, &[], || {
        pc_state(&a) == Some(LookupNameState::Reachable)
    });
    // From now on the peer says nothing; each reconfigure probes at once.
    for _ in 0..2 {
        a.peers.reconfigure(config(&["b.example"], PORT));
        recv_probe(&e).expect("a probe");
    }
    wait_for("the stale Reachable ages out", || {
        pc_state(&a) == Some(LookupNameState::NoAnswer)
    });
}

/// The probe is answered under the same rules as a query: from the scope only, and with no tag needed.
#[test]
fn a_probe_from_outside_the_scope_is_unanswered_and_one_from_a_named_pc_is_answered_with_no_tag() {
    let net = Net::new();
    let e = endpoint(&net, sa(B_IP, PORT));
    let stranger = Ipv4Addr::new(100, 99, 0, 9);
    let s_end = endpoint(&net, sa(stranger, PORT));
    let _a = pc(&net, &[]);
    // A's first probe shows that its socket is bound.
    recv_probe(&e).expect("a probe");
    let probe = Probe { nonce: [5; 8] }.encode();
    net.deliver(sa(stranger, PORT), sa(A_IP, PORT), &probe);
    assert!(
        s_end.recv_timeout(Duration::from_millis(300)).is_err(),
        "out of scope: silence"
    );
    net.deliver(sa(B_IP, PORT), sa(A_IP, PORT), &probe);
    let answer = loop {
        let (data, _) = e.recv_timeout(Duration::from_secs(5)).expect("an answer");
        if let Some(a) = ProbeAnswer::decode(&data) {
            break a;
        }
    };
    assert_eq!(answer.nonce, [5; 8]);
}

#[test]
fn no_probe_is_sent_where_the_route_check_fails() {
    let net = Net::new();
    let e = endpoint(&net, sa(B_IP, PORT));
    let view = Arc::new(FakeView {
        own: Ipv4Addr::new(192, 168, 1, 5),
        prefix: 24,
    });
    let a = pc_with(&net, view, &[], fast());
    wait_for("NoTunnel", || {
        pc_state(&a) == Some(LookupNameState::NoTunnel)
    });
    holds_for(250, "nothing leaves", || e.try_recv().is_err());
}

/// A host with a `/32` tunnel interface and a Wi-Fi one whose default route flips: `up` sends through the tunnel.
struct FlipView {
    up: AtomicBool,
}

const WIFI: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 5);

impl NetView for FlipView {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        Ok(vec![
            IfaceV4 {
                ip: A_IP,
                prefix: 32,
            },
            IfaceV4 {
                ip: WIFI,
                prefix: 24,
            },
        ])
    }

    fn source_for(&self, _dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        Ok(if self.up.load(Ordering::SeqCst) {
            A_IP
        } else {
            WIFI
        })
    }
}

/// Like a query, a probe is judged against the route right before it is sent, not only when the targets are rebuilt.
#[test]
fn a_tunnel_that_drops_between_two_turns_stops_the_next_probe() {
    let net = Net::new();
    let e = endpoint(&net, sa(B_IP, PORT));
    let view = Arc::new(FlipView {
        up: AtomicBool::new(true),
    });
    let slow = Intervals {
        re_resolve: Duration::from_secs(60),
        target_refresh: Duration::from_secs(10),
        ..fast()
    };
    let a = pc_with(&net, view.clone(), &[], slow);
    recv_probe(&e).expect("the first probe goes through the tunnel");
    std::thread::sleep(Duration::from_millis(200));
    while e.try_recv().is_ok() {}
    view.up.store(false, Ordering::SeqCst);
    a.hub.session_lost(sa(B_IP, 5000));
    wait_for("the lost queue is drained", || a.hub.pending_lost() == 0);
    holds_for(300, "no probe leaves once the tunnel is gone", || {
        e.try_recv().is_err()
    });
}

#[test]
fn a_reachable_pc_that_ignores_one_tag_is_not_there_for_that_tag_only() {
    let net = Net::new();
    let e = endpoint(&net, sa(B_IP, PORT));
    let a = pc(&net, &[TAG, OTHER_TAG]);
    // The peer answers probes and the query of TAG, never that of OTHER_TAG.
    serve_until(&net, &e, true, &[TAG], || {
        pc_state(&a) == Some(LookupNameState::Reachable)
            && tag_state(&a, &TAG) == Some(TagLookup::Answered)
    });
    assert_eq!(
        tag_state(&a, &OTHER_TAG),
        Some(TagLookup::Pending),
        "one unanswered query is not yet 'not there'"
    );
    // A second ask at once instead of waiting out the back-off.
    a.peers.reconfigure(config(&["b.example"], PORT));
    serve_until(&net, &e, true, &[TAG], || {
        tag_state(&a, &OTHER_TAG) == Some(TagLookup::NotThere)
    });
    assert_eq!(tag_state(&a, &TAG), Some(TagLookup::Answered));
    assert_eq!(pc_state(&a), Some(LookupNameState::Reachable));
}

/// "Not there" needs a PC that answers probes: a silent PC says nothing about any project.
#[test]
fn a_pc_that_does_not_answer_probes_is_never_not_there() {
    let net = Net::new();
    let e = endpoint(&net, sa(B_IP, PORT));
    let a = pc(&net, &[TAG, OTHER_TAG]);
    for _ in 0..2 {
        a.peers.reconfigure(config(&["b.example"], PORT));
        // Answers TAG, ignores OTHER_TAG and every probe, for 30 polls of 10 ms, long enough for two probes to pass.
        let mut polls = 0;
        serve_until(&net, &e, false, &[TAG], || {
            polls += 1;
            polls > 30
        });
    }
    wait_for("NoAnswer", || {
        pc_state(&a) == Some(LookupNameState::NoAnswer)
    });
    assert_eq!(tag_state(&a, &OTHER_TAG), Some(TagLookup::Pending));
}

/// Review round 3, F1: the queries that went unanswered while the PC was silent say nothing about its projects, so
/// the probe that finds it again must not leave every tag "not there" (the guide's advice would be wrong then).
#[test]
fn a_pc_that_comes_back_is_not_there_for_no_tag_and_is_asked_again_at_once() {
    let net = Net::new();
    let e = endpoint(&net, sa(B_IP, PORT));
    let a = pc(&net, &[TAG]);
    serve_until(&net, &e, true, &[], || {
        pc_state(&a) == Some(LookupNameState::Reachable)
    });
    // The peer goes silent for more than two rounds of probes and queries.
    for _ in 0..3 {
        a.peers.reconfigure(config(&["b.example"], PORT));
        recv_probe(&e).expect("a probe");
        recv_query(&e).expect("a query, paced after the probe");
    }
    wait_for("NoAnswer", || {
        pc_state(&a) == Some(LookupNameState::NoAnswer)
    });
    // It comes back. The round's probe and its query (paced 50 ms later) both go unanswered first, so the query
    // is counted as a miss; then the probe is answered late.
    a.peers.reconfigure(config(&["b.example"], PORT));
    let (probe, from) = recv_probe(&e).expect("a probe");
    recv_query(&e).expect("a query, paced after the probe");
    net.deliver(
        sa(B_IP, PORT),
        from,
        &ProbeAnswer { nonce: probe.nonce }.encode(),
    );
    wait_for("Reachable", || {
        pc_state(&a) == Some(LookupNameState::Reachable)
    });
    assert_eq!(
        tag_state(&a, &TAG),
        Some(TagLookup::Pending),
        "misses from before the PC answered do not count"
    );
    // The poke asks again at once: after a plain miss the next ask would wait out the 2 s back-off.
    let until = Instant::now() + Duration::from_secs(1);
    let mut asked = false;
    while Instant::now() < until && !asked {
        if let Ok((data, _)) = e.recv_timeout(Duration::from_millis(10)) {
            asked = Query::decode(&data).is_some_and(|q| q.tag == TAG);
        }
    }
    assert!(asked, "the tag is asked again within 1 s of the answer");
    holds_for(100, "never NotThere after one fresh miss", || {
        tag_state(&a, &TAG) != Some(TagLookup::NotThere)
    });
}
