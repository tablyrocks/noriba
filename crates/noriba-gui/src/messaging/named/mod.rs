//! The process-wide state of named peers (#375): what the resolver, the lookup thread, the watchers, `msg send`
//! and the Network tab share. See `hub`; the threads that fill it are in `service` and `lookup_thread`.

mod datagram;
mod hub;
#[cfg(test)]
mod hub_tests;
mod lookup_thread;
mod service;
#[cfg(test)]
mod service_probe_tests;
#[cfg(test)]
mod service_restart_tests;
#[cfg(test)]
mod service_tests;
#[cfg(any(test, feature = "test-support"))]
pub mod test_net;

pub use datagram::{Bind, Datagram, UdpBind, UdpDatagram};
pub use hub::{LookupNameState, NameStatus, NamedHub, PortState, TagLookup};
pub use service::{Intervals, NamedConfig, NamedPeers, NamedSeams, OwnTags, PortOf};

/// Resolves nothing and binds nothing: what the headless test apps run the service on, so a named peer in a
/// test's settings reaches neither DNS nor a real socket.
struct InertSeam;

impl noriba_messaging::named::Resolver for InertSeam {
    fn resolve_v4(&self, _name: &str) -> std::io::Result<Vec<std::net::Ipv4Addr>> {
        Err(std::io::Error::from(std::io::ErrorKind::NotFound))
    }
}

impl Bind for InertSeam {
    fn bind(&self, _port: u16) -> std::io::Result<std::sync::Arc<dyn Datagram>> {
        Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
    }
}

impl noriba_messaging::route::NetView for InertSeam {
    fn interfaces(&self) -> std::io::Result<Vec<noriba_messaging::route::IfaceV4>> {
        Ok(Vec::new())
    }

    fn source_for(&self, _dest: std::net::SocketAddrV4) -> std::io::Result<std::net::Ipv4Addr> {
        Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
    }
}

/// Seams for the headless test apps (see [`InertSeam`]): nothing real is read, resolved or bound.
pub fn inert_seams() -> NamedSeams {
    use std::sync::Arc;

    NamedSeams {
        resolver: Arc::new(InertSeam),
        net: Arc::new(InertSeam),
        bind: Arc::new(InertSeam),
        own_tags: Arc::new(Vec::new),
        port_of: Arc::new(|_| None),
    }
}

/// The seams of the running app: the system resolver and interface table, the real UDP bind, and the
/// project listeners the lookup answers for.
pub fn production_seams() -> NamedSeams {
    use std::sync::Arc;

    NamedSeams {
        resolver: Arc::new(noriba_messaging::named::SystemResolver),
        net: Arc::new(noriba_messaging::route::SystemNetView),
        bind: Arc::new(UdpBind),
        own_tags: Arc::new(noriba_messaging::route::own_listener_tags),
        port_of: Arc::new(noriba_messaging::route::listener_for_tag),
    }
}
