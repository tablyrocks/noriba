pub mod app_state;
mod app_state_nav;
mod app_state_previews;
mod app_state_remote;
pub mod ids;
pub mod login_shell;
pub mod modal;
mod notice;
pub mod persist;
pub mod project;
pub mod remote;
pub mod remote_input;
pub mod run_kind;
pub mod session_status;
pub mod shell_choice;
pub mod window_state;
pub use session_status::{CommandRecord, CompletionToast, ExitInfo, RunBy, SessionStatus};
#[cfg(target_os = "windows")]
pub mod window_snapshot;
