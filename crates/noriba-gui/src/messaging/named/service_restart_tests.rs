//! Tests of how the named-peer service finds a peer again after that peer restarted noriba (#375, spec 5.3).

use noriba_messaging::lookup::Answer;

use super::LookupNameState;
use super::service_tests::{
    A_IP, A_LISTENER, B_IP, PORT, TAG, endpoint, lookup_of, recv_query, sa, side, wait_for,
};
use super::test_net::{FakeResolver, Net};

/// The peer restarts noriba: the session to its old port ends, the first ask finds nobody, and the peer comes back
/// on a new listener port. The ask that session loss triggered must not be scheduled as "connected" (300 s): the
/// new port is learned on the short back-off.
#[test]
fn a_peer_that_restarts_is_found_on_its_new_port_by_the_short_back_off() {
    let net = Net::new();
    let e = endpoint(&net, sa(B_IP, PORT));
    let a = side(
        &net,
        A_IP,
        A_LISTENER,
        &["b.example"],
        FakeResolver::with(&[("b.example", B_IP)]),
    );
    let (asked, _) = recv_query(&e).expect("the first query");
    let answer = |nonce, port| {
        Answer {
            nonce,
            tag: TAG,
            port,
        }
        .encode()
    };
    net.deliver(sa(B_IP, PORT), sa(A_IP, PORT), &answer(asked.nonce, 5555));
    wait_for("answered", || {
        lookup_of(&a) == Some(LookupNameState::Answered)
    });
    assert_eq!(a.hub.answers_for(&TAG).1[0].0, sa(B_IP, 5555));

    // The session to the old port ends; B is down, so the poked ask goes unanswered.
    a.hub.session_lost(sa(B_IP, 5555));
    assert!(recv_query(&e).is_some(), "the ask on session loss");

    // B is back on a new port. The next ask comes on the short back-off (2 s), long before the 300 s of a
    // connected peer; recv_query waits 5 s, and the answer is published at once.
    let (again, _) = recv_query(&e).expect("the next ask comes on the short back-off");
    net.deliver(sa(B_IP, PORT), sa(A_IP, PORT), &answer(again.nonce, 6666));
    wait_for("the new port is published", || {
        a.hub
            .answers_for(&TAG)
            .1
            .iter()
            .any(|(addr, _)| *addr == sa(B_IP, 6666))
    });
}
