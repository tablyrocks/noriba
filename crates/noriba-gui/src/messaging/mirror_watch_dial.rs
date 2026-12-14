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
//! the epoch captured when the dial started. The connection itself (`dial_step::run_step`) and the bare try's
//! lease and hourly right (`dial_step::bare_step`) are shared with `msg send`.

use std::io::ErrorKind;
use std::net::SocketAddrV4;
use std::time::Instant;

use noriba_messaging::handshake::{HandshakeError, HandshakeFailure, Kind, OfferPlan, SendLease};
use noriba_messaging::route::DialError;

use super::mirror_watch_client::{Connected, run_session};
use super::{ClientCtx, lock};
use crate::messaging::dial_step::{BareDenied, DialEnv, Open, Step, StepFail, bare_step, run_step};
use crate::messaging::link_outcomes::OutcomeKind;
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

enum Attempt {
    /// The peer refused the ticket offered: the next plan.
    Refused,
    Ended(DialEnd),
    Connected(Box<Connected>, RegistrationGuard),
}

/// The bare try: the lease taken at selection for a bare dial, otherwise (after the tickets) its own, within an
/// attempt stop only when the hourly retry is granted. The watcher expects no instance on a bare try: a peer
/// that restarted at this address is learned.
fn bare(
    ctx: &ClientCtx,
    addr: SocketAddrV4,
    selected: &mut Option<Box<dyn SendLease>>,
    selected_hourly: bool,
    last: &mut Option<Last>,
) -> Result<Step, DialEnd> {
    bare_step(
        &ctx.parts.guard,
        addr,
        selected,
        selected_hourly,
        None,
        false,
    )
    .map_err(|denied| {
        // Kept before the denial is folded into `Rejected`.
        *last = Some(Last::Denial(match denied {
            BareDenied::NoBudget => OutcomeKind::NoBudget,
            BareDenied::Paused => OutcomeKind::Paused,
        }));
        DialEnd::Rejected
    })
}

/// What the dial last learned, written to the project's outcome table once when the dial ends: one reconnect
/// counts as at most one failure, however many ticket offers and connections it made. A ticket refusal
/// (type 0x03, not authenticated, adds nothing) is never kept.
#[derive(Clone, Copy)]
enum Last {
    /// A real handshake or dial result.
    Result(OutcomeKind),
    /// The bare try was not made (no budget, or an attempt stop).
    Denial(OutcomeKind),
}

fn attempt(
    ctx: &ClientCtx,
    addr: SocketAddrV4,
    epoch: u64,
    deadline: Instant,
    step: Step,
    last: &mut Option<Last>,
) -> Attempt {
    // The scope snapshot lives as long as the dial; a later change of the scope applies to the next one.
    let named = ctx.parts.named.scope();
    let env = DialEnv {
        guard: &ctx.parts.guard,
        registry: &ctx.parts.registry,
        net: &*ctx.parts.net,
        key: &ctx.key,
        own_instance: ctx.own_instance,
        listen_port: ctx.listen_port,
        kind: Kind::Mirror,
        named: &named,
        #[cfg(feature = "test-support")]
        connector: ctx.parts.connector.clone(),
    };
    match run_step(&env, addr, epoch, deadline, step, &|| (ctx.shared.wake)()) {
        Ok(Open {
            stream,
            session,
            reg,
        }) => {
            // A full handshake is the dial's final outcome: it resets the count at once.
            ctx.parts
                .outcomes
                .record(epoch, addr, OutcomeKind::Proved, Instant::now());
            lock(&ctx.targets).on_proved(addr);
            // An address a lookup answer named proves its name's instance (#375, spec 5.5).
            if let Some(name) = ctx.parts.named.name_for(addr, &ctx.tag) {
                ctx.parts.named.record_proved(&name, session.peer_instance);
            }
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
        Err(StepFail::Cancelled) => Attempt::Ended(DialEnd::Cancelled),
        Err(StepFail::Dial(e)) => {
            *last = Some(Last::Result(match e {
                DialError::Route(why) => OutcomeKind::RouteRefused(why),
                DialError::Io(_) => OutcomeKind::Unreachable,
                DialError::Scope(_) => OutcomeKind::Other,
            }));
            Attempt::Ended(DialEnd::Unreachable)
        }
        Err(StepFail::Endpoints(e)) => {
            *last = Some(Last::Result(
                OutcomeKind::of_handshake_error(e).unwrap_or(OutcomeKind::Other),
            ));
            Attempt::Ended(DialEnd::Unreachable)
        }
        Err(StepFail::Handshake(f)) => {
            if f.error == HandshakeError::Rejected {
                // Recorded nowhere: nothing authenticated was learned.
                return Attempt::Refused;
            }
            if let Some(kind) = OutcomeKind::of_handshake_error(f.error) {
                *last = Some(Last::Result(kind));
            }
            Attempt::Ended(classify_failure(&f))
        }
    }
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
    let mut last = None;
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
            match bare(&ctx, addr, &mut selected, selected_hourly, &mut last) {
                Ok(step) => step,
                Err(end) => break end,
            }
        };
        match attempt(&ctx, addr, epoch, deadline, step, &mut last) {
            Attempt::Refused => {}
            Attempt::Ended(end) => break end,
            Attempt::Connected(connected, _registration) => {
                // The registration lives until the session is over.
                break run_session(&ctx, *connected, dial, addr, epoch, deadline);
            }
        }
    };
    let now = Instant::now();
    let changed = match last {
        Some(Last::Result(kind)) => ctx.parts.outcomes.record(epoch, addr, kind, now),
        Some(Last::Denial(kind)) => ctx.parts.outcomes.record_denial(epoch, addr, kind, now),
        None => false,
    };
    if changed {
        // The project's "Other PCs" list reads the table: tell the UI once, after the write.
        (ctx.shared.wake)();
    }
    match end {
        DialEnd::Silent | DialEnd::SelfPeer => lock(&ctx.targets).on_silent(addr, now),
        DialEnd::Unreachable | DialEnd::Rejected => lock(&ctx.targets).on_unreachable(addr, now),
        DialEnd::Cancelled | DialEnd::AlreadyConnected | DialEnd::Over => {}
    }
}
