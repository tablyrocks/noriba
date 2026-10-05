//! v0.4.23: "which terminal is waiting for input" (spec §2). Pure Rust:
//! the title table, the per-session tracker and the jump order. `App`
//! feeds them from Phase A (`app/attention.rs`).

pub mod classify;

pub use classify::{TitleClass, classify_title};
pub mod tracker;
pub use tracker::{Attention, AttentionChange, AttentionSource, AttentionTracker, Observation};
pub mod jump;
pub use jump::next_waiting;
