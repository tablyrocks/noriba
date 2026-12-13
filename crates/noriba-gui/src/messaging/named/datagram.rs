//! The UDP seam of the lookup thread (#375): a trait for one bound datagram socket, one for binding it, and the
//! real socket. Tests plug an in-memory pair in instead, so no unit test binds a real port.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};

/// One bound datagram socket. Both calls are made from the lookup thread only.
pub trait Datagram: Send + Sync {
    fn send_to(&self, buf: &[u8], to: SocketAddrV4) -> io::Result<()>;
    /// The next datagram and its IPv4 source, or `None` when `timeout` passed (or the datagram had to be dropped:
    /// longer than `buf`, or reported as a reset by the OS). A source that is not IPv4 is never returned.
    fn recv_from(
        &self,
        buf: &mut [u8],
        timeout: Duration,
    ) -> io::Result<Option<(usize, SocketAddrV4)>>;
}

/// Binds the lookup port. A fake in the tests.
pub trait Bind: Send + Sync {
    fn bind(&self, port: u16) -> io::Result<Arc<dyn Datagram>>;
}

/// The real UDP socket. It is bound without `SO_REUSEADDR` / `SO_REUSEPORT` on every OS, and on Windows with
/// `SO_EXCLUSIVEADDRUSE`, so no other process can share or steal the lookup port.
pub struct UdpDatagram(UdpSocket);

impl UdpDatagram {
    /// Binds `addr` (production: `0.0.0.0:<lookup_port>`; a smoke test uses `127.0.0.1:0`).
    pub fn bind_to(addr: SocketAddrV4) -> io::Result<Self> {
        let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        // Before bind: the option does nothing on a socket that is already bound.
        #[cfg(windows)]
        set_exclusive_addr_use(&socket)?;
        socket.bind(&SocketAddr::V4(addr).into())?;
        Ok(Self(socket.into()))
    }

    /// The port the socket is bound to (what `bind_to` resolved a port of 0 to).
    pub fn local_port(&self) -> io::Result<u16> {
        Ok(self.0.local_addr()?.port())
    }
}

#[cfg(windows)]
fn set_exclusive_addr_use(socket: &Socket) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    use windows::Win32::Networking::WinSock::{
        SO_EXCLUSIVEADDRUSE, SOCKET, SOCKET_ERROR, SOL_SOCKET, WSAGetLastError, setsockopt,
    };
    let on: u32 = 1;
    let raw = SOCKET(socket.as_raw_socket() as usize);
    // SAFETY: `raw` is the live socket owned by `socket`, and the option value is a 4-byte integer, which is what
    // `SO_EXCLUSIVEADDRUSE` takes; the call only reads the slice.
    let rc = unsafe {
        setsockopt(
            raw,
            SOL_SOCKET,
            SO_EXCLUSIVEADDRUSE,
            Some(&on.to_ne_bytes()),
        )
    };
    if rc == SOCKET_ERROR {
        // SAFETY: reads the calling thread's last Winsock error, with no other precondition.
        return Err(io::Error::from_raw_os_error(unsafe { WSAGetLastError() }.0));
    }
    Ok(())
}

/// Errors that mean "this datagram is gone, nothing is wrong with the socket".
fn is_dropped_datagram(e: &io::Error) -> bool {
    // WSAEMSGSIZE: Windows reports a datagram longer than the buffer as an error instead of truncating it.
    #[cfg(windows)]
    if e.raw_os_error() == Some(windows::Win32::Networking::WinSock::WSAEMSGSIZE.0) {
        return true;
    }
    // ConnectionReset: Windows reports an ICMP port-unreachable for an earlier send as a failed receive.
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::ConnectionReset
    )
}

impl Datagram for UdpDatagram {
    fn send_to(&self, buf: &[u8], to: SocketAddrV4) -> io::Result<()> {
        self.0.send_to(buf, to).map(|_| ())
    }

    fn recv_from(
        &self,
        buf: &mut [u8],
        timeout: Duration,
    ) -> io::Result<Option<(usize, SocketAddrV4)>> {
        // A zero timeout means "wait forever" to the OS, so the floor is 1 ms.
        self.0
            .set_read_timeout(Some(timeout.max(Duration::from_millis(1))))?;
        match self.0.recv_from(buf) {
            Ok((n, SocketAddr::V4(src))) => Ok(Some((n, src))),
            Ok(_) => Ok(None),
            Err(e) if is_dropped_datagram(&e) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// Binds the real lookup socket on every interface.
pub struct UdpBind;

impl Bind for UdpBind {
    fn bind(&self, port: u16) -> io::Result<Arc<dyn Datagram>> {
        Ok(Arc::new(UdpDatagram::bind_to(SocketAddrV4::new(
            Ipv4Addr::UNSPECIFIED,
            port,
        ))?))
    }
}
