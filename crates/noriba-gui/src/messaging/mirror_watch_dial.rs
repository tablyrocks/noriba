//! How the mirror watcher dials one candidate (spec 5.2 "出す順番", 5.7 "送る側").
//!
//! One `Dial` from `WatchTargets` becomes one reconnect: the plan is fixed before anything is dialled (up to
//! four ticket copies, the newest used first, from `ProjectGuard::offer_plan`, then one bare try), and every
//! connection of it shares one connect-to-`Hello` deadline. A ticket the peer refuses (type 0x03, which is not
//! authenticated and adds nothing) moves on to the next ticket; any other end of a ticketed attempt stops the
//! plan at this address. The bare try after the tickets takes its own send lease (none: no connection, the
//! address waits its backoff) and respects an attempt stop unless the shared hourly retry is granted. Each
//! connection goes through `dial_lan` (scope and route check), registers with the epoch's `Registry` before
//! its first read or write, and every handshake end is settled through `ProjectGuard::on_initiator_end` with
//! the epoch captured when the dial started.

use std::io::ErrorKind;
use std::net::SocketAddrV4;
use std::time::Instant;

use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::handshake::{
    Endpoints, HandshakeError, HandshakeFailure, InstanceId, Kind, OfferPlan, SendLease, Session,
    initiate,
};
use noriba_messaging::net::DeadlineStream;
use noriba_messaging::route::{DialError, dial_lan};

use super::mirror_watch_client::{Connected, run_session};
use super::{ClientCtx, lock};
use crate::messaging::registry::RegistrationGuard;
use crate::messaging::watch_targets::Dial;

/// How one dial ended, for the watcher's bookkeeping of the address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DialEnd {
    /// Connected but no msg2 came: the address waits 5 s, doubling to 10 min.
    Silent,
    /// The address is this very instance: it waits like a silent one.
    SelfPeer,
    /// Could not connect, or the peer closed where msg2 should come: the `BACKOFF` ladder.
    Unreachable,
    /// The peer answered something that is no mirror peer of this passcode (or refused every offer and no bare
    /// try was possible): the `BACKOFF` ladder; the guard holds the attempt stop or the address backoff.
    Rejected,
    /// The credential epoch or the watcher ended: nothing is recorded.
    Cancelled,
    /// A second connection to an instance that already has one: closed and remembered, nothing to wait for.
    AlreadyConnected,
    /// A session that ran and ended.
    Over,
}

/// Tells a silent connect from an unreachable one from a peer that is none of ours.
pub(super) fn classify_failure(f: &HandshakeFailure) -> DialEnd {
    match f.error {
        HandshakeError::Io(ErrorKind::TimedOut | ErrorKind::WouldBlock) => DialEnd::Silent,
        HandshakeError::Io(_) => DialEnd::Unreachable,
        HandshakeError::SelfPeer => DialEnd::SelfPeer,
        _ => DialEnd::Rejected,
    }
}

/// One connection's plan, decided before it is dialled.
struct Step {
    plan: OfferPlan,
    expect: Option<InstanceId>,
    /// The try uses the shared hourly retry of a stopped address (reported to `on_initiator_end`).
    hourly: bool,
}

enum Attempt {
    /// The peer refused the ticket offered: the next plan.
    Refused,
    Ended(DialEnd),
    Connected(Box<Connected>, RegistrationGuard),
}

/// The bare try: the lease taken at selection for a bare dial, otherwise (after the tickets) its own, within an
/// attempt stop only when the hourly retry is granted.
fn bare_step(
    ctx: &ClientCtx,
    addr: SocketAddrV4,
    selected: &mut Option<Box<dyn SendLease>>,
    selected_hourly: bool,
) -> Result<Step, DialEnd> {
    if let Some(lease) = selected.take() {
        return Ok(Step {
            plan: OfferPlan::Bare(lease),
            expect: None,
            hourly: selected_hourly,
        });
    }
    let guard = &ctx.parts.guard;
    // Lease first, then the hourly right, so a refused right never costs the lease (nor the reverse).
    let Some(lease) = guard.try_send_lease() else {
        return Err(DialEnd::Rejected);
    };
    let paused = guard.address_paused(addr).is_some();
    if paused && !guard.take_hourly_retry(addr) {
        drop(lease);
        return Err(DialEnd::Rejected);
    }
    // The watcher expects no instance on a bare try: a peer that restarted at this address is learned.
    Ok(Step {
        plan: OfferPlan::Bare(lease),
        expect: None,
        hourly: paused,
    })
}

fn attempt(
    ctx: &ClientCtx,
    addr: SocketAddrV4,
    epoch: u64,
    deadline: Instant,
    step: Step,
) -> Attempt {
    let Step {
        plan,
        expect,
        hourly,
    } = step;
    let guard = &ctx.parts.guard;
    // A refusal of the route or the scope opens no connection: no slot is used, no attempt stopped.
    let stream = match dial_lan(addr, ctx.listen_port, &*ctx.parts.net, deadline) {
        Ok((stream, _)) => stream,
        Err(DialError::Route(why)) => {
            guard.record_route_refusal(epoch, addr, why);
            return Attempt::Ended(DialEnd::Unreachable);
        }
        Err(_) => return Attempt::Ended(DialEnd::Unreachable),
    };
    // Before the first read or write, so a cutover reaches this transport.
    let Ok(reg) = ctx.parts.registry.register(&stream) else {
        return Attempt::Ended(DialEnd::Cancelled);
    };
    // The endpoints come from the very socket the handshake runs on, the dialling side's view.
    let Ok(ends) = Endpoints::of_initiator(&stream) else {
        return Attempt::Ended(DialEnd::Unreachable);
    };
    let mut stream = DeadlineStream::new(stream, deadline);
    let session: Session = match initiate(
        &mut stream,
        ends,
        &ctx.key,
        CI_LAN,
        Kind::Mirror,
        ctx.own_instance,
        expect,
        plan,
        guard,
    ) {
        Ok(s) => s,
        Err(f) => {
            if guard.on_initiator_end(epoch, addr, Err(f), hourly) {
                (ctx.shared.wake)();
            }
            return if f.error == HandshakeError::Rejected {
                Attempt::Refused
            } else {
                Attempt::Ended(classify_failure(&f))
            };
        }
    };
    // A full CPace: the source backoff and the attempt stops the peer's addresses held are lifted.
    if guard.on_initiator_end(epoch, addr, Ok(()), hourly) {
        (ctx.shared.wake)();
    }
    guard.on_peer_proved(epoch, session.peer_instance);
    lock(&ctx.targets).on_proved(addr);
    let mark = reg.mark();
    Attempt::Connected(
        Box::new(Connected {
            stream: stream.into_inner(),
            session,
            mark,
        }),
        reg,
    )
}

/// One reconnect to `dial.addr`: the plan, the connections, the session that results.
pub(super) fn run_dial(ctx: ClientCtx, mut dial: Dial) {
    let addr = dial.addr;
    let epoch = ctx.parts.guard.epoch();
    let deadline = Instant::now() + ctx.timings.connect_budget;
    let expected = dial.instance;
    // The plan is fixed here: a ticket that expires or is evicted while the dial runs still goes out.
    let mut tickets = expected
        .map(|peer| ctx.parts.guard.offer_plan(&peer))
        .unwrap_or_default()
        .into_iter();
    let mut selected = dial.lease.take();
    let selected_hourly = dial.hourly_retry;
    let mut bare_tried = false;
    let end = loop {
        if ctx.flags.raised() {
            break DialEnd::Cancelled;
        }
        let step = if let Some((ticket, counter)) = tickets.next() {
            Step {
                plan: OfferPlan::Ticketed { ticket, counter },
                expect: expected,
                hourly: false,
            }
        } else if bare_tried {
            // Every offer was refused and the bare try ended without a session.
            break DialEnd::Rejected;
        } else {
            bare_tried = true;
            match bare_step(&ctx, addr, &mut selected, selected_hourly) {
                Ok(step) => step,
                Err(end) => break end,
            }
        };
        match attempt(&ctx, addr, epoch, deadline, step) {
            Attempt::Refused => {}
            Attempt::Ended(end) => break end,
            Attempt::Connected(connected, _registration) => {
                // The registration lives until the session is over.
                break run_session(&ctx, *connected, dial, addr, epoch, deadline);
            }
        }
    };
    let now = Instant::now();
    match end {
        DialEnd::Silent | DialEnd::SelfPeer => lock(&ctx.targets).on_silent(addr, now),
        DialEnd::Unreachable | DialEnd::Rejected => lock(&ctx.targets).on_unreachable(addr, now),
        DialEnd::Cancelled | DialEnd::AlreadyConnected | DialEnd::Over => {}
    }
}
