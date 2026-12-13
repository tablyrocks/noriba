//! LAN address scope, the longest-prefix route check and LAN dialling.
//!
//! Every dial of the `CI_LAN` handshake (the mirror watcher and `msg send`) goes through
//! [`dial_lan`]: the candidate must be a unicast address of one of our own subnets, the OS must
//! route it out of the interface that owns the longest matching prefix (checked with a UDP
//! `connect`, which sends no packet), and the TCP socket must really leave from that source.
//! A route that leaves the LAN (a VPN tunnel) would end in an endpoint-binding `BadTag` that
//! looks like tampering, so it is refused before any TCP connection is opened.
//!
//! One exception to "an own subnet": an address in the [`NamedScope`] (the resolved IPs of the configured
//! named peers) is routed by [`named_route`] before the generic rules, in this order. A non-unicast address and
//! an own-PC address are decided as always. Otherwise, if [`tunnel_source`] passes (the OS picks, as the source
//! for the destination, the address of an own non-loopback `/32` interface, which is what a Tailscale-like
//! adapter is), the target is [`DialTarget::Named`], whatever the own subnets say. If it does not pass and the
//! address is in the carrier-grade NAT range `100.64.0.0/10`, it is refused (`LeavesTunnel`), even when an own
//! Wi-Fi prefix holds it: with the tunnel down the default route would carry a name's traffic to whoever else
//! holds that `100.x` there. Any other named address inside an own subnet is a `Lan` target under the usual
//! longest-prefix rules, and one outside every own subnet is refused (`LeavesTunnel`). An address that is not
//! in the scope is never touched by this and keeps the rules above.
//!
//! Known limit (N1): an adapter whose own prefix equals, or is more specific than, the LAN's
//! (a VPN `/24` over the same `/24`) ties with, or beats, the LAN in the longest-prefix rule, so
//! the check accepts its route. Such a route is out of LAN scope, like NAT; the endpoint binding
//! of the handshake is the backstop, not this check.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::named::NamedScope;

/// One IPv4 address of this PC with the prefix length of its subnet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IfaceV4 {
    pub ip: Ipv4Addr,
    pub prefix: u8,
}

/// What the route check needs from the OS; a fake in the tests.
pub trait NetView: Send + Sync {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>>;
    /// Source IP the OS would use for `dest` (UDP connect, no packet sent).
    fn source_for(&self, dest: SocketAddrV4) -> io::Result<Ipv4Addr>;
}

/// The real interface table (`if-addrs`) and a connected, never-written UDP socket.
pub struct SystemNetView;

/// Prefix length of a netmask, or `None` when its ones are not contiguous from the top.
fn prefix_of(mask: Ipv4Addr) -> Option<u8> {
    let bits = u32::from(mask);
    let ones = bits.leading_ones();
    // A contiguous mask is `ones` ones followed by zeros only.
    let expected = if ones == 0 {
        0
    } else {
        u32::MAX << (32 - ones)
    };
    (bits == expected).then_some(ones as u8)
}

impl NetView for SystemNetView {
    fn interfaces(&self) -> io::Result<Vec<IfaceV4>> {
        let mut out = Vec::new();
        for entry in if_addrs::get_if_addrs()? {
            let if_addrs::IfAddr::V4(v4) = entry.addr else {
                continue;
            };
            // A non-contiguous netmask has no prefix length and no meaningful subnet: such an
            // entry is left out, so nothing is ever reached through it.
            match prefix_of(v4.netmask) {
                Some(prefix) => out.push(IfaceV4 { ip: v4.ip, prefix }),
                None => tracing::debug!("skipping an interface with a non-contiguous netmask"),
            }
        }
        Ok(out)
    }

    fn source_for(&self, dest: SocketAddrV4) -> io::Result<Ipv4Addr> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
        // `connect` on UDP only selects a route; no packet is sent.
        socket.connect(dest)?;
        match socket.local_addr()? {
            SocketAddr::V4(a) if !a.ip().is_unspecified() => Ok(*a.ip()),
            _ => Err(io::Error::other("no IPv4 source address for the route")),
        }
    }
}

/// Every IP address of this PC's interfaces, IPv4 and IPv6 (the interface table, `if-addrs`): what an mDNS
/// record names when its peer runs on this very PC (spec 5.4 "つなぐアドレスの範囲"). Empty when the table
/// cannot be read.
pub fn own_ip_addrs() -> std::collections::HashSet<std::net::IpAddr> {
    if_addrs::get_if_addrs()
        .map(|all| all.into_iter().map(|e| e.ip()).collect())
        .unwrap_or_default()
}

/// Where a candidate is dialled: another PC of the LAN, or a noriba on this PC (reached through
/// `127.0.0.1`, whatever address the candidate named).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialTarget {
    Lan(SocketAddrV4),
    /// Always `127.0.0.1:port`.
    OwnPc(SocketAddrV4),
    /// An address of the [`NamedScope`] whose route leaves from a `/32` tunnel source ([`tunnel_source`]),
    /// whatever the own subnets say (see [`named_route`]).
    Named(SocketAddrV4),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeRefusal {
    /// Multicast, broadcast (limited or a subnet's), or `0.0.0.0`.
    NotUnicast,
    OutsideOwnSubnets,
    /// This noriba's own listener.
    OwnListener,
}

fn mask_of(prefix: u8) -> u32 {
    match prefix {
        0 => 0,
        p => u32::MAX << (32 - u32::from(p.min(32))),
    }
}

fn subnet_contains(iface: &IfaceV4, ip: Ipv4Addr) -> bool {
    let mask = mask_of(iface.prefix);
    u32::from(iface.ip) & mask == u32::from(ip) & mask
}

/// Interfaces that define a LAN subnet. Loopback is the own-PC case, and a `/0` entry would
/// swallow every address.
fn lan_ifaces(ifaces: &[IfaceV4]) -> impl Iterator<Item = &IfaceV4> {
    ifaces
        .iter()
        .filter(|i| !i.ip.is_loopback() && !i.ip.is_unspecified() && i.prefix > 0)
}

/// A subnet's broadcast or network address is not a host. /31 and /32 subnets have neither.
fn is_subnet_edge(ip: Ipv4Addr, ifaces: &[IfaceV4]) -> bool {
    lan_ifaces(ifaces).any(|i| {
        let mask = mask_of(i.prefix);
        let bits = u32::from(ip);
        i.prefix <= 30 && subnet_contains(i, ip) && (bits | mask == u32::MAX || bits & !mask == 0)
    })
}

enum Scope {
    Lan,
    OwnPc,
}

fn scope_of(ip: Ipv4Addr, ifaces: &[IfaceV4]) -> Result<Scope, ScopeRefusal> {
    // 0.0.0.0/8 is "this network", never a peer.
    if ip.octets()[0] == 0 || ip.is_multicast() || ip.is_broadcast() || is_subnet_edge(ip, ifaces) {
        return Err(ScopeRefusal::NotUnicast);
    }
    if ip.is_loopback() || ifaces.iter().any(|i| i.ip == ip) {
        return Ok(Scope::OwnPc);
    }
    if lan_ifaces(ifaces).any(|i| subnet_contains(i, ip)) {
        return Ok(Scope::Lan);
    }
    Err(ScopeRefusal::OutsideOwnSubnets)
}

/// The listeners of this process, one entry per registration: the port, the project it serves and a sequence
/// number (registration order). A port can only be bound once at a time, but a hand-over may register the next
/// before the old one is gone.
static OWN_LISTENERS: Mutex<Vec<(u16, String, u64)>> = Mutex::new(Vec::new());

/// Source of the registration sequence numbers; only ever increases, so a larger one is a newer registration.
static NEXT_LISTENER_SEQ: AtomicU64 = AtomicU64::new(0);

/// A listener of this process in the process-wide set; it leaves the set when this drops.
#[derive(Debug)]
pub struct OwnListenerPort(u16, String, u64);

/// Registers `port`, the listener of `project`, as one of this process's: `resolve_dial` refuses, for a host
/// of another project of the process, the port of every such listener on the own PC (a forged record could
/// make it dial one). Hosts of one project are not refused among themselves: a process never has two
/// (project names are unique), so such a host is a peer like any other. The same process-wide set also answers
/// `listener_for_tag` and `own_listener_tags`, the lookup responder's tag -> port map (the newest registration of
/// a project wins).
pub fn register_own_listener(port: u16, project: &str) -> OwnListenerPort {
    let seq = NEXT_LISTENER_SEQ.fetch_add(1, Ordering::Relaxed);
    OWN_LISTENERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((port, project.to_string(), seq));
    OwnListenerPort(port, project.to_string(), seq)
}

impl Drop for OwnListenerPort {
    fn drop(&mut self) {
        let mut all = OWN_LISTENERS.lock().unwrap_or_else(PoisonError::into_inner);
        // Port, project and sequence number: exactly this registration, not a twin of a hand-over.
        if let Some(i) = all
            .iter()
            .position(|e| e.0 == self.0 && e.1 == self.1 && e.2 == self.2)
        {
            all.swap_remove(i);
        }
    }
}

/// The port of this process's listener for the project whose `crypto::project_tag` is `tag`. During a hand-over
/// two registrations of one project exist; the newest (highest sequence number) answers, whatever order the
/// set holds them in. `None` when no listener serves that tag.
pub fn listener_for_tag(tag: &crate::lookup::Tag) -> Option<u16> {
    let all = OWN_LISTENERS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut best: Option<(u64, u16)> = None;
    for (port, project, seq) in all.iter() {
        let Some(own) = crate::lookup::tag_bytes(&crate::crypto::project_tag(project)) else {
            continue;
        };
        if tags_equal(&own, tag) && best.is_none_or(|(s, _)| *seq > s) {
            best = Some((*seq, *port));
        }
    }
    best.map(|(_, port)| port)
}

/// The distinct tags of this process's listeners (a project registered twice during a hand-over appears once):
/// what the asker asks a named peer for.
pub fn own_listener_tags() -> Vec<crate::lookup::Tag> {
    let all = OWN_LISTENERS.lock().unwrap_or_else(PoisonError::into_inner);
    let mut tags: Vec<crate::lookup::Tag> = Vec::new();
    for (_, project, _) in all.iter() {
        if let Some(t) = crate::lookup::tag_bytes(&crate::crypto::project_tag(project))
            && !tags.contains(&t)
        {
            tags.push(t);
        }
    }
    tags
}

/// Compares two tags without returning at the first difference. The tag is public (it is in the mDNS TXT
/// record), but the comparison stays data-independent anyway; `subtle` is not a dependency.
fn tags_equal(a: &crate::lookup::Tag, b: &crate::lookup::Tag) -> bool {
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Whether `port` is a listener of this process that serves another project than the host listening on
/// `own_listen_port` does. `false` when `own_listen_port` is not registered (a caller with no host here).
pub fn is_other_project_listener(own_listen_port: u16, port: u16) -> bool {
    let all = OWN_LISTENERS.lock().unwrap_or_else(PoisonError::into_inner);
    let Some((_, mine, _)) = all.iter().find(|e| e.0 == own_listen_port) else {
        return false;
    };
    all.iter().any(|e| e.0 == port && e.1 != *mine)
}

/// `ip` is in the carrier-grade NAT range `100.64.0.0/10`, which Tailscale uses and which an ISP or a café Wi-Fi
/// can hand to strangers.
fn in_cgnat(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    o[0] == 100 && (o[1] & 0xC0) == 0x40
}

/// The route of a candidate whose IP is in `named` (spec v3 5.4), or `None` when it is not: then the generic
/// `resolve_dial` decides, as it always did. `None` also for a non-unicast or own-PC address, which keep their
/// usual results (`NotUnicast`, `OwnPc` / `OwnListener`). Otherwise, in this order: `Named` when `tunnel_source`
/// passes, whatever the own subnets say; `LeavesTunnel` when the IP is in `100.64.0.0/10` (never `Lan`, even
/// inside an own subnet); `Lan` when an own subnet holds it (`check_route` then applies the usual longest-prefix
/// rule); `LeavesTunnel` otherwise. A caller that only needs to know whether a name's IP can be reached sends
/// when this is `Some(Ok(Named | Lan))`.
pub fn named_route(
    candidate: SocketAddrV4,
    ifaces: &[IfaceV4],
    view: &dyn NetView,
    named: &NamedScope,
) -> Option<Result<DialTarget, RouteError>> {
    let ip = *candidate.ip();
    if !named.contains(ip) {
        return None;
    }
    let scope = match scope_of(ip, ifaces) {
        Err(ScopeRefusal::NotUnicast) | Ok(Scope::OwnPc) => return None,
        other => other,
    };
    if tunnel_source(candidate, ifaces, view).is_ok() {
        return Some(Ok(DialTarget::Named(candidate)));
    }
    Some(match scope {
        Ok(Scope::Lan) if !in_cgnat(ip) => Ok(DialTarget::Lan(candidate)),
        _ => Err(RouteError::LeavesTunnel),
    })
}

/// Classifies a candidate: a unicast address of an own subnet is a LAN target (a 169.254/16
/// address only when an interface has one too, which falls out of the subnet test); an own IP or
/// a loopback address is the own PC, dialled through `127.0.0.1`, unless it names the own
/// listener port or the listener port of another project's host of this process
/// (`register_own_listener`).
pub fn resolve_dial(
    candidate: SocketAddrV4,
    own_listen_port: u16,
    ifaces: &[IfaceV4],
) -> Result<DialTarget, ScopeRefusal> {
    match scope_of(*candidate.ip(), ifaces)? {
        Scope::Lan => Ok(DialTarget::Lan(candidate)),
        Scope::OwnPc
            if candidate.port() == own_listen_port
                || is_other_project_listener(own_listen_port, candidate.port()) =>
        {
            Err(ScopeRefusal::OwnListener)
        }
        Scope::OwnPc => Ok(DialTarget::OwnPc(SocketAddrV4::new(
            Ipv4Addr::LOCALHOST,
            candidate.port(),
        ))),
    }
}

/// True when `ip` is a unicast address in the dial range: a host of an own subnet, or the own PC
/// (an own IP or 127.0.0.0/8, dialled through `127.0.0.1`). A dial hint is kept only then. The
/// own listener port is not judged here; `resolve_dial` still refuses it at dial time. A named IP is not in
/// this scope: a dial hint stays an own-subnet address.
pub fn in_dial_scope(ip: Ipv4Addr, ifaces: &[IfaceV4]) -> bool {
    scope_of(ip, ifaces).is_ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteError {
    /// The OS would send the traffic out of an interface that is not the LAN's (a VPN tunnel).
    LeavesLan,
    /// The interface table could not be read.
    InterfacesUnavailable,
    /// The connected socket's local address is not the source the route check predicted.
    SourceChanged,
    /// A named peer's route does not leave from a `/32` tunnel interface (the tunnel is down, or the default
    /// route would carry the traffic).
    LeavesTunnel,
}

/// The source of a `Named` dial: what the OS would use for `dest` must be the address of an own interface with a
/// `/32` prefix that is neither loopback nor unspecified (a point-to-point tunnel address). Any error, and any
/// other source (the LAN's, a loopback one, one on no interface, a wide `100.64.0.0/10` Wi-Fi address), is
/// `LeavesTunnel`. When `dest` is in `100.64.0.0/10` (Tailscale's range), the `/32` source must be in that range
/// too: with Tailscale down, another `/32` adapter (WARP, PPP, a full-tunnel VPN) would otherwise carry the traffic
/// to a stranger who holds the same `100.x` there.
pub fn tunnel_source(
    dest: SocketAddrV4,
    ifaces: &[IfaceV4],
    view: &dyn NetView,
) -> Result<Ipv4Addr, RouteError> {
    let src = view
        .source_for(dest)
        .map_err(|_| RouteError::LeavesTunnel)?;
    if in_cgnat(*dest.ip()) && !in_cgnat(src) {
        return Err(RouteError::LeavesTunnel);
    }
    ifaces
        .iter()
        .any(|i| i.prefix == 32 && i.ip == src && !i.ip.is_loopback() && !i.ip.is_unspecified())
        .then_some(src)
        .ok_or(RouteError::LeavesTunnel)
}

/// Longest-prefix rule (ties allowed); `OwnPc` must use loopback; `Named` must use a `/32` tunnel source
/// ([`tunnel_source`]). Returns the expected source.
///
/// The source must belong to an own interface that contains the destination with the longest
/// prefix among all that contain it. A tunnel adapter with a wide prefix over the LAN loses to
/// the LAN's longer one; an equal or longer tunnel prefix is the documented N1 limit.
pub fn check_route(
    target: DialTarget,
    ifaces: &[IfaceV4],
    view: &dyn NetView,
) -> Result<Ipv4Addr, RouteError> {
    match target {
        DialTarget::OwnPc(dest) => {
            let src = view.source_for(dest).map_err(|_| RouteError::LeavesLan)?;
            src.is_loopback()
                .then_some(src)
                .ok_or(RouteError::LeavesLan)
        }
        DialTarget::Named(dest) => tunnel_source(dest, ifaces, view),
        DialTarget::Lan(dest) => {
            let longest = lan_ifaces(ifaces)
                .filter(|i| subnet_contains(i, *dest.ip()))
                .map(|i| i.prefix)
                .max()
                .ok_or(RouteError::LeavesLan)?;
            let src = view.source_for(dest).map_err(|_| RouteError::LeavesLan)?;
            lan_ifaces(ifaces)
                .any(|i| i.prefix == longest && subnet_contains(i, *dest.ip()) && i.ip == src)
                .then_some(src)
                .ok_or(RouteError::LeavesLan)
        }
    }
}

#[derive(Debug)]
pub enum DialError {
    Scope(ScopeRefusal),
    Route(RouteError),
    Io(io::Error),
}

/// The connect step: the stream and the local IP the source check compares with the predicted source. The
/// production connector reports the stream's real local address (an unreadable or non-IPv4 one is reported as
/// `0.0.0.0`, which never matches, so it ends in `SourceChanged`); a test seam may report another.
pub type Connector =
    dyn Fn(SocketAddrV4, Duration) -> io::Result<(TcpStream, Ipv4Addr)> + Send + Sync;

/// The connect step of `dial_with`, which tests replace with a closure that need not be `Send` or `Sync`.
type ConnectFn<'a> = &'a dyn Fn(SocketAddrV4, Duration) -> io::Result<(TcpStream, Ipv4Addr)>;

pub(crate) fn dial_with(
    candidate: SocketAddrV4,
    own_listen_port: u16,
    view: &dyn NetView,
    named: &NamedScope,
    deadline: Instant,
    connect: ConnectFn<'_>,
) -> Result<(TcpStream, DialTarget), DialError> {
    let ifaces = view
        .interfaces()
        .map_err(|_| DialError::Route(RouteError::InterfacesUnavailable))?;
    let target = match named_route(candidate, &ifaces, view, named) {
        Some(Ok(target)) => target,
        Some(Err(why)) => return Err(DialError::Route(why)),
        None => resolve_dial(candidate, own_listen_port, &ifaces).map_err(DialError::Scope)?,
    };
    let expected = check_route(target, &ifaces, view).map_err(DialError::Route)?;
    let addr = match target {
        DialTarget::Lan(a) | DialTarget::OwnPc(a) | DialTarget::Named(a) => a,
    };
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err(DialError::Io(io::Error::new(
            io::ErrorKind::TimedOut,
            "dial deadline passed before connecting",
        )));
    }
    let (stream, local) = connect(addr, remaining).map_err(DialError::Io)?;
    if local != expected {
        // N3: abort a route-mismatch connection with an RST (SO_LINGER 0), so the responder's
        // pre-msg1 slot is released at once and nothing lingers on our side. `std` has no
        // stable `set_linger`.
        let _ = socket2::SockRef::from(&stream).set_linger(Some(Duration::ZERO));
        drop(stream);
        return Err(DialError::Route(RouteError::SourceChanged));
    }
    Ok((stream, target))
}

/// The real connect: the stream and its local IPv4 address (`0.0.0.0` when that cannot be read, so the source
/// check fails closed).
fn connect_system(addr: SocketAddrV4, timeout: Duration) -> io::Result<(TcpStream, Ipv4Addr)> {
    let stream = TcpStream::connect_timeout(&addr.into(), timeout)?;
    let local = match stream.local_addr() {
        Ok(SocketAddr::V4(local)) => *local.ip(),
        _ => Ipv4Addr::UNSPECIFIED,
    };
    Ok((stream, local))
}

/// Reads the interfaces now, resolves, checks the route, connects within `deadline`, then
/// requires `local_addr == expected source` (else RST via SO_LINGER 0 and `Route(SourceChanged)`).
/// No refusal opens a TCP connection. `named` is the scope of the resolved named peers (empty: none).
pub fn dial_lan(
    candidate: SocketAddrV4,
    own_listen_port: u16,
    view: &dyn NetView,
    named: &NamedScope,
    deadline: Instant,
) -> Result<(TcpStream, DialTarget), DialError> {
    dial_with(
        candidate,
        own_listen_port,
        view,
        named,
        deadline,
        &connect_system,
    )
}

/// `dial_lan` with the connect step replaced by `connect`: scope, route check and source check are unchanged.
/// Tests of a named dial map the tunnel address to a loopback listener through it, so they never open a real
/// `100.x` connection.
#[cfg(any(test, feature = "test-support"))]
pub fn dial_lan_via(
    candidate: SocketAddrV4,
    own_listen_port: u16,
    view: &dyn NetView,
    named: &NamedScope,
    deadline: Instant,
    connect: &Connector,
) -> Result<(TcpStream, DialTarget), DialError> {
    dial_with(candidate, own_listen_port, view, named, deadline, connect)
}

#[cfg(test)]
#[path = "route_tests.rs"]
mod tests;
