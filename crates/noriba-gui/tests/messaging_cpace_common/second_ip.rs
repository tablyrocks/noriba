//! Another IP of this PC than 127.0.0.1 (shared by the relay and ticket test files, which both need a source
//! address of their own for a peer on the path or a flood).

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4, TcpStream};

use noriba_messaging::route::{NetView, SystemNetView};

/// Another IP of this PC than 127.0.0.1: 127.0.0.2 on Windows, on macOS the host's own non-loopback IPv4.
/// `None` (the test logs and returns) when there is none: such a peer would share the initiator's IP, and
/// the receiver's per-IP backoff would then also hit the initiator's direct retry.
pub fn other_local_ip() -> Option<Ipv4Addr> {
    if cfg!(windows) {
        return Some(Ipv4Addr::new(127, 0, 0, 2));
    }
    let found = SystemNetView
        .interfaces()
        .ok()
        .and_then(|all| all.into_iter().map(|i| i.ip).find(|ip| !ip.is_loopback()));
    if found.is_none() {
        eprintln!(
            "no non-loopback IPv4 address on this host: a test peer with an IP of its own is not run"
        );
    }
    found
}

/// A TCP connection to `target`, from `source` (another IP of this PC) when given.
pub fn connect_from(target: SocketAddrV4, source: Option<Ipv4Addr>) -> io::Result<TcpStream> {
    let socket = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None)?;
    if let Some(ip) = source {
        socket.bind(&SocketAddrV4::new(ip, 0).into())?;
    }
    socket.connect(&target.into())?;
    Ok(socket.into())
}
