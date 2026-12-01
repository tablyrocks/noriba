//! Pure-Rust core of the v0.5.0 file viewer: Markdown to HTML, quote
//! formatting, path resolution, IPC / page messages and the page shell.
//! No windows-rs, no objc2, no other noriba crate.

pub mod code;
pub mod find;
pub mod link;
pub mod list;
pub mod location;
pub mod markdown;
pub mod protocol;
pub mod quote;
pub mod resolve;
pub mod shell;
pub mod web;
// Test fixtures shared by the GUI test binaries (doc(hidden)).
pub mod test_pdf;
