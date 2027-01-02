//! #479: what a watcher's writer sends of the fit the UI wants, and in which order.

use super::fake::*;
use super::*;
use noriba_messaging::mirror::InputKey;

const WAIT: Duration = Duration::from_secs(5);
const TERMINAL: TerminalUuid = [7; 16];

fn peer() -> PeerKey {
    PeerKey { instance: PEER }
}

fn target() -> Option<FitTarget> {
    Some(FitTarget {
        terminal: TERMINAL,
        cols: 160,
        lines: 45,
    })
}

fn fit_of(operated: bool) -> MirrorFrame {
    MirrorFrame::Fit {
        target: target(),
        operated,
    }
}

fn wants() -> MirrorFrame {
    MirrorFrame::Wants {
        terminals: vec![TERMINAL],
    }
}

fn enter() -> InputAction {
    InputAction::Key(InputKey::Enter)
}

fn publisher(version: &str) -> (Fake, Rig) {
    let f = fake(PEER);
    *lock(&f.app_version) = version.into();
    (f, rig())
}

/// The frames the publisher read on its `n`th connection.
fn frames(f: &Fake, n: usize) -> Vec<MirrorFrame> {
    f.conns()
        .get(n)
        .map(|c| c.frames.clone())
        .unwrap_or_default()
}

fn connected(f: &Fake, r: &Rig) {
    r.see("a", f.port);
    wait_until("the session", WAIT, || has_hello_of(&r.inbox, PEER));
}

fn fits(frames: &[MirrorFrame]) -> Vec<MirrorFrame> {
    let mut fits = frames.to_vec();
    fits.retain(|f| matches!(f, MirrorFrame::Fit { .. }));
    fits
}

/// Queues an input and waits for the publisher to read it: every `Fit` due before it has been read then.
fn barrier(f: &Fake, r: &Rig) {
    assert!(r._watcher.send_remote_input(&peer(), 1, TERMINAL, enter()));
    wait_until("the input", WAIT, || {
        frames(f, 0)
            .iter()
            .any(|f| matches!(f, MirrorFrame::Input { .. }))
    });
}

#[test]
fn wants_then_fit_then_input() {
    let (f, r) = publisher("1.2.0");
    connected(&f, &r);
    r._watcher.test_hold_input_writers(true);
    r._watcher.set_wants(&peer(), vec![TERMINAL]);
    r._watcher.set_fit(&peer(), target(), true);
    assert!(r._watcher.send_remote_input(&peer(), 1, TERMINAL, enter()));
    r._watcher.test_hold_input_writers(false);
    wait_until("three frames", WAIT, || frames(&f, 0).len() >= 3);
    let input = MirrorFrame::Input {
        seq: 1,
        terminal: TERMINAL,
        action: enter(),
    };
    assert_eq!(frames(&f, 0), vec![wants(), fit_of(true), input]);
}

#[test]
fn a_fit_set_after_the_writer_took_an_input_still_goes_first() {
    let shared = test_shared();
    let conn = shared.outbox.open(&peer(), true, true, true);
    let input = QueuedInput {
        seq: 1,
        terminal: TERMINAL,
        action: enter(),
    };
    assert!(shared.outbox.send(&peer(), input));
    let mut sent = Sent::default();
    assert!(conn.pop().is_some(), "the writer holds the input");
    lock(&shared.desired).insert(peer(), vec![TERMINAL]);
    shared.set_fit(&peer(), target(), true);
    let mut next = || setup_frame(&shared, &peer(), &conn, &mut sent);
    assert_eq!(next(), Some(wants()));
    assert_eq!(next(), Some(fit_of(true)));
    assert_eq!(next(), None);
}

#[test]
fn a_reconnect_sends_the_target_again_as_not_operated() {
    let (f, r) = publisher("1.2.0");
    connected(&f, &r);
    r._watcher.set_fit(&peer(), target(), true);
    wait_until("the fit", WAIT, || !frames(&f, 0).is_empty());
    assert_eq!(fits(&frames(&f, 0)), vec![fit_of(true)]);
    f.close_gate.store(true, Ordering::Relaxed);
    wait_until("the end of the session", WAIT, || f.conns()[0].eof);
    f.close_gate.store(false, Ordering::Relaxed);
    // A ticket the fake does not know may be offered first: the next connection that handshakes counts.
    let again = || {
        let later = f.conns().into_iter().skip(1).find(|c| c.ok);
        fits(&later.map(|c| c.frames).unwrap_or_default())
    };
    wait_until("the fit again", WAIT, || !again().is_empty());
    assert_eq!(again(), vec![fit_of(false)]);
}

#[test]
fn an_operated_fit_set_while_disconnected_goes_out_operated() {
    let (f, r) = publisher("1.2.0");
    r._watcher.set_fit(&peer(), target(), true);
    // A later change that no person made does not take the person's away.
    r._watcher.set_fit(&peer(), target(), false);
    connected(&f, &r);
    wait_until("the fit", WAIT, || !fits(&frames(&f, 0)).is_empty());
    assert_eq!(fits(&frames(&f, 0)), vec![fit_of(true)]);
}

#[test]
fn after_settle_fit_it_goes_out_as_not_operated() {
    let (f, r) = publisher("1.2.0");
    r._watcher.set_fit(&peer(), target(), true);
    r._watcher.settle_fit(&peer());
    connected(&f, &r);
    wait_until("the fit", WAIT, || !fits(&frames(&f, 0)).is_empty());
    assert_eq!(fits(&frames(&f, 0)), vec![fit_of(false)]);
}

#[test]
fn a_peer_at_1_1_0_gets_no_fit() {
    let (f, r) = publisher("1.1.0");
    r._watcher.set_fit(&peer(), target(), true);
    connected(&f, &r);
    barrier(&f, &r);
    assert_eq!(fits(&frames(&f, 0)), Vec::new());
}

#[test]
fn a_new_connection_without_a_target_sends_no_fit() {
    let (f, r) = publisher("1.2.0");
    r._watcher.set_fit(&peer(), target(), true);
    r._watcher.set_fit(&peer(), None, false);
    connected(&f, &r);
    barrier(&f, &r);
    assert_eq!(fits(&frames(&f, 0)), Vec::new());
    // A target this connection has sent is released on it.
    r._watcher.set_fit(&peer(), target(), false);
    wait_until("the fit", WAIT, || !fits(&frames(&f, 0)).is_empty());
    r._watcher.set_fit(&peer(), None, false);
    wait_until("the release", WAIT, || fits(&frames(&f, 0)).len() == 2);
}
