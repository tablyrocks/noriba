//! The process-wide state of named peers (#375): what the resolver, the lookup thread, the watchers, `msg send`
//! and the Network tab share. See `hub`; the threads that fill it are in `service` and `lookup_thread`.

mod datagram;
mod hub;
#[cfg(test)]
mod hub_tests;
mod lookup_thread;
mod service;
#[cfg(test)]
mod service_tests;
#[cfg(any(test, feature = "test-support"))]
pub mod test_net;

pub use datagram::{Bind, Datagram, UdpBind, UdpDatagram};
pub use hub::{LookupNameState, NameStatus, NamedHub, PortState};
pub use service::{Intervals, NamedConfig, NamedPeers, NamedSeams, OwnTags, PortOf};
