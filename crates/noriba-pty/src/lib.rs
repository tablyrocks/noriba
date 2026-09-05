//! Pseudo-terminal (PTY) abstraction.
//! Provides a trait-based interface with an in-memory FakePty for tests
//! and a WindowsPty backed by ConPTY on Windows.

mod fake;
mod traits;

pub use fake::FakePty;
pub use traits::{Pty, PtyError};
