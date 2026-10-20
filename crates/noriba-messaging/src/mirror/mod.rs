//! Remote terminal mirroring: long-lived stream framing (and, in later tasks, the wire
//! messages and row encoding).

pub mod frame;

pub use frame::*;
