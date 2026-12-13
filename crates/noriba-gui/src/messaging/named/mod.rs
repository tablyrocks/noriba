//! The process-wide state of named peers (#375): what the resolver, the lookup thread, the watchers, `msg send`
//! and the Network tab share. See `hub`.

mod hub;
#[cfg(test)]
mod hub_tests;

pub use hub::{LookupNameState, NameStatus, NamedHub, PortState};
