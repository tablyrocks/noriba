//! v0.4.6: shell integration event types produced by the OSC 133 parser.
//!
//! Consumed downstream in `noriba-gui`'s `App::sync_shell_integration_events`
//! via `Terminal::take_shell_events()`.

/// Events emitted by an OSC 133 (FinalTerm) subtype.
///
/// - `PromptStart` (A): the shell is about to draw its prompt; UI hint only,
///   no session-state transition.
/// - `PromptEnd` (B): prompt draw complete, shell is awaiting input →
///   `SessionStatus::Idle`.
/// - `CommandExec` (C): user pressed Enter, shell began executing →
///   `SessionStatus::Running`. `command` carries the command line captured
///   from a preceding OSC 133 ; E (side channel in `Terminal`).
/// - `CommandFinish` (D): command completed, shell will emit a fresh
///   prompt next → `SessionStatus::Finished`. `exit_code` is `Some(n)` when
///   the shell included it (`OSC 133 ; D ; <n>`), `None` when the payload
///   was bare `OSC 133 ; D`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellIntegrationEvent {
    PromptStart,
    PromptEnd,
    CommandExec { command: Option<String> },
    CommandFinish { exit_code: Option<i32> },
}
