//! One connection of an offer plan, shared by the mirror watcher and `msg send` (spec 5.2 "出す順番", 5.4 route
//! check, 5.7 sender side).
//!
//! A step is one TCP connection with one decided offer (a ticket copy and its counter, or a bare try on a send
//! lease, with the instance it expects). It goes through `dial_lan` (scope and route check; a route refusal
//! reaches `ProjectGuard::record_route_refusal` and opens no connection), registers with the epoch's `Registry`
//! before its first read or write, runs `initiate` on the very socket (the endpoints come from it) and settles
//! the end through `ProjectGuard::on_initiator_end` with the epoch captured when the dial started. After a full
//! CPace with a known instance it calls `on_peer_proved`. What the caller does with the session (a mirror
//! `Hello`, a message body) and how it classifies a failure is its own.

use std::net::SocketAddrV4;
#[cfg(feature = "test-support")]
use std::sync::Arc;
use std::time::Instant;

use noriba_messaging::cpace::CI_LAN;
use noriba_messaging::crypto::MasterKey;
use noriba_messaging::handshake::{
    Endpoints, HandshakeError, HandshakeFailure, InstanceId, Kind, OfferPlan, SendLease, Session,
    initiate,
};
use noriba_messaging::named::NamedScope;
use noriba_messaging::net::DeadlineStream;
#[cfg(feature = "test-support")]
use noriba_messaging::route::{Connector, dial_lan_via};
use noriba_messaging::route::{DialError, NetView, dial_lan};

use crate::messaging::guard::ProjectGuard;
use crate::messaging::registry::{RegistrationGuard, Registry};

/// What a dial needs besides the address: the project's state, the epoch's registry and who we are.
pub(crate) struct DialEnv<'a> {
    pub guard: &'a ProjectGuard,
    pub registry: &'a Registry,
    pub net: &'a dyn NetView,
    pub key: &'a MasterKey,
    pub own_instance: InstanceId,
    /// Our own listener port: a dial never targets it.
    pub listen_port: u16,
    pub kind: Kind,
    /// The resolved named peers: an address of it outside the own subnets is dialled through a /32 tunnel only.
    pub named: &'a NamedScope,
    /// The connect step of a test: maps a tunnel address to a loopback listener. `None` connects for real.
    #[cfg(feature = "test-support")]
    pub connector: Option<Arc<Connector>>,
}

/// One connection's plan, decided before it is dialled.
pub(crate) struct Step {
    pub plan: OfferPlan,
    pub expect: Option<InstanceId>,
    /// The try uses the shared hourly retry of a stopped address (reported to `on_initiator_end`).
    pub hourly: bool,
}

/// Why a step produced no session. The guard has already been told (a route refusal, a handshake end).
pub(crate) enum StepFail {
    /// Refused by the scope or the route check, or the TCP connect failed.
    Dial(DialError),
    /// The credential epoch was cut over: the registry took no new transport.
    Cancelled,
    /// The endpoints of the socket could not be read.
    Endpoints(HandshakeError),
    /// The handshake ended in this failure (already settled through `on_initiator_end`).
    Handshake(HandshakeFailure),
}

/// An authenticated connection: the stream (with the step's deadline), what the handshake handed back and the
/// registration, which lives as long as the caller keeps it.
pub(crate) struct Open {
    pub stream: DeadlineStream,
    pub session: Session,
    pub reg: RegistrationGuard,
}

/// The scope-and-route-checked connect: the test connector when the env has one, else the real one.
fn dial(
    env: &DialEnv<'_>,
    addr: SocketAddrV4,
    deadline: Instant,
) -> Result<(std::net::TcpStream, noriba_messaging::route::DialTarget), DialError> {
    #[cfg(feature = "test-support")]
    if let Some(connect) = &env.connector {
        return dial_lan_via(
            addr,
            env.listen_port,
            env.net,
            env.named,
            deadline,
            connect.as_ref(),
        );
    }
    dial_lan(addr, env.listen_port, env.net, env.named, deadline)
}

/// Dials `addr` and handshakes. `notice` runs when an end made a mismatch notice due (the caller wakes the UI).
pub(crate) fn run_step(
    env: &DialEnv<'_>,
    addr: SocketAddrV4,
    epoch: u64,
    deadline: Instant,
    step: Step,
    notice: &dyn Fn(),
) -> Result<Open, StepFail> {
    let Step {
        plan,
        expect,
        hourly,
    } = step;
    let guard = env.guard;
    // A refusal of the route or the scope opens no connection: no slot is used, no attempt stopped.
    let dialled = dial(env, addr, deadline);
    let stream = match dialled {
        Ok((stream, _)) => stream,
        Err(DialError::Route(why)) => {
            guard.record_route_refusal(epoch, addr, why);
            return Err(StepFail::Dial(DialError::Route(why)));
        }
        Err(e) => return Err(StepFail::Dial(e)),
    };
    // Before the first read or write, so a cutover reaches this transport.
    let Ok(reg) = env.registry.register(&stream) else {
        return Err(StepFail::Cancelled);
    };
    // The endpoints come from the very socket the handshake runs on, the dialling side's view.
    let ends = Endpoints::of_initiator(&stream).map_err(StepFail::Endpoints)?;
    let mut stream = DeadlineStream::new(stream, deadline);
    let session = match initiate(
        &mut stream,
        ends,
        env.key,
        CI_LAN,
        env.kind,
        env.own_instance,
        expect,
        plan,
        guard,
    ) {
        Ok(s) => s,
        Err(f) => {
            if guard.on_initiator_end(epoch, addr, Err(f), hourly) {
                notice();
            }
            return Err(StepFail::Handshake(f));
        }
    };
    // A full CPace: the source backoff and the attempt stops the peer's addresses held are lifted.
    if guard.on_initiator_end(epoch, addr, Ok(()), hourly) {
        notice();
    }
    guard.on_peer_proved(epoch, session.peer_instance);
    Ok(Open {
        stream,
        session,
        reg,
    })
}

/// Why a bare try could not be made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BareDenied {
    /// No send budget could be held.
    NoBudget,
    /// The address has an attempt stop and its hourly retry is not ours.
    Paused,
}

/// The bare try: the lease taken at selection for a bare dial, otherwise (after the tickets) its own, within an
/// attempt stop only when the hourly retry is granted (`ignore_stop`: a live directory entry tries whatever the
/// stop says, spec 5.4, and then it is no hourly retry).
pub(crate) fn bare_step(
    guard: &ProjectGuard,
    addr: SocketAddrV4,
    selected: &mut Option<Box<dyn SendLease>>,
    selected_hourly: bool,
    expect: Option<InstanceId>,
    ignore_stop: bool,
) -> Result<Step, BareDenied> {
    if let Some(lease) = selected.take() {
        // A selected hourly retry takes its right now, when the dial is about to connect.
        if selected_hourly && !guard.take_hourly_retry(addr) {
            drop(lease);
            return Err(BareDenied::Paused);
        }
        return Ok(Step {
            plan: OfferPlan::Bare(lease),
            expect,
            hourly: selected_hourly,
        });
    }
    // Lease first, then the hourly right, so a refused right never costs the lease (nor the reverse).
    let Some(lease) = guard.try_send_lease() else {
        return Err(BareDenied::NoBudget);
    };
    let paused = !ignore_stop && guard.address_paused(addr).is_some();
    if paused && !guard.take_hourly_retry(addr) {
        drop(lease);
        return Err(BareDenied::Paused);
    }
    Ok(Step {
        plan: OfferPlan::Bare(lease),
        expect,
        hourly: paused,
    })
}
