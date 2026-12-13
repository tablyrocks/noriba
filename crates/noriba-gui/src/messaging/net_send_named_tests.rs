//! `msg send` to a directory row of a named peer (#375, spec 5.4): the row's IP is in the hub's scope, the
//! dial is a `Named` one with the same scope the watcher uses. No real `100.x` connection is opened: the test
//! connector maps the tunnel address to the fake peer on loopback and reports the tunnel's own IP.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use noriba_messaging::named::NamedScope;
use noriba_messaging::net::{NotSentReason, SendOutcome};
use noriba_messaging::route::{Connector, IfaceV4, NetView, RouteError, ScopeRefusal};

use super::fake::*;
use super::{Destination, SendKit, send_to};
use crate::messaging::guard::{ProjectGuard, SystemClock};
use crate::messaging::named::NamedHub;

const WAIT: Duration = Duration::from_secs(30);
const NAMED_IP: Ipv4Addr = Ipv4Addr::new(100, 120, 19, 84);
const TUNNEL_IP: Ipv4Addr = Ipv4Addr::new(100, 68, 250, 16);

/// A PC whose only adapter is a Tailscale-like tunnel (`prefix` 32) that routes everything. Like the real
/// tables, it has no route to 127.x here: the loopback dial hints of a peer can never win the race.
struct TunnelNet {
    prefix: u8,
}

impl NetView for TunnelNet {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        Ok(vec![IfaceV4 {
            ip: TUNNEL_IP,
            prefix: self.prefix,
        }])
    }

    fn source_for(&self, dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        if dest.ip().is_loopback() {
            return Err(io::Error::other("no route to loopback"));
        }
        Ok(TUNNEL_IP)
    }
}

/// Maps `NAMED_IP:p` to `127.0.0.1:p` and reports the tunnel IP as the local one.
fn mapped() -> Arc<Connector> {
    Arc::new(|dest: SocketAddrV4, timeout: Duration| {
        assert_eq!(*dest.ip(), NAMED_IP, "only the named IP is ever connected");
        let real = SocketAddr::from((Ipv4Addr::LOCALHOST, dest.port()));
        Ok((TcpStream::connect_timeout(&real, timeout)?, TUNNEL_IP))
    })
}

fn named_dest(peer: &FakePeer) -> Destination {
    Destination {
        addr: SocketAddrV4::new(NAMED_IP, peer.port),
        ..peer.dest(true)
    }
}

fn kit_with(prefix: u8, scope: NamedScope) -> SendKit {
    let guard = ProjectGuard::new(Arc::new(SystemClock));
    guard.set_own_instance(OWN);
    let hub = NamedHub::disabled();
    hub.set_scope(scope);
    SendKit::with_net(guard, Arc::new(TunnelNet { prefix }))
        .with_named(hub)
        .with_connector(mapped())
}

fn send(kit: &SendKit, dest: &Destination) -> SendOutcome {
    send_to(dest, &kit.env(&key(), OWN, 1), &payload("hi"), WAIT)
}

#[test]
fn a_row_in_the_hubs_scope_is_dialled_as_named_over_a_32_tunnel() {
    let peer = fake(PEER);
    let k = kit_with(32, NamedScope::new([NAMED_IP]));
    assert_eq!(send(&k, &named_dest(&peer)), SendOutcome::Written);
    wait_until("the body", WAIT, || peer.bodies().len() == 1);
    assert_eq!(peer.bodies()[0].content, "hi");
}

#[test]
fn the_same_row_with_an_empty_scope_is_outside_the_own_subnets() {
    let peer = fake(PEER);
    let k = kit_with(32, NamedScope::default());
    assert_eq!(
        send(&k, &named_dest(&peer)),
        SendOutcome::NotSent(NotSentReason::Scope(ScopeRefusal::OutsideOwnSubnets))
    );
    assert!(peer.conns().is_empty(), "no connection was opened");
}

#[test]
fn a_scope_that_lacks_the_rows_ip_does_not_admit_it() {
    let peer = fake(PEER);
    let k = kit_with(32, NamedScope::new([Ipv4Addr::new(100, 120, 19, 85)]));
    assert_eq!(
        send(&k, &named_dest(&peer)),
        SendOutcome::NotSent(NotSentReason::Scope(ScopeRefusal::OutsideOwnSubnets))
    );
    assert!(peer.conns().is_empty(), "no connection was opened");
}

#[test]
fn a_source_that_is_not_a_32_tunnel_leaves_the_tunnel() {
    let peer = fake(PEER);
    let k = kit_with(24, NamedScope::new([NAMED_IP]));
    assert_eq!(
        send(&k, &named_dest(&peer)),
        SendOutcome::NotSent(NotSentReason::Route(RouteError::LeavesTunnel))
    );
    assert!(peer.conns().is_empty(), "no connection was opened");
    assert_eq!(
        k.guard().status().route_refusals,
        vec![(named_dest(&peer).addr, RouteError::LeavesTunnel)]
    );
}
