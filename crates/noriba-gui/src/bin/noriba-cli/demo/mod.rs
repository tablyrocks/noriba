//! `noriba-cli demo`: the SDD terminal-flow rehearsal (#370).
//!
//! Child modules: `paste_reader` (the state machine that turns the bytes a
//! terminal program reads into delivered messages), `raw_input` (raw console
//! mode with bracketed paste on), `inbox` (the reader thread) and `probe`
//! (a temporary receive-only loop, removed in Task 8).
//!
//! Until Task 8 wires the real command, only debug builds (and tests) use the
//! reader, so release builds leave these modules out instead of carrying
//! dead code.

#[cfg(any(test, debug_assertions))]
pub(crate) mod inbox;
#[cfg(any(test, debug_assertions))]
pub(crate) mod paste_reader;
#[cfg(debug_assertions)]
pub(crate) mod probe;
#[cfg(debug_assertions)]
pub(crate) mod raw_input;
