//! PowerShell launch arguments shared by PS 5 and PS 7.

use std::ffi::OsString;

/// Argument set shared by PowerShell 5 and 7 launches. Deliberately does
/// NOT include `-NoProfile`: users configure their custom prompts
/// (oh-my-posh, starship, hand-written `function prompt`), PSReadLine
/// options, and imported modules (posh-git, Terminal-Icons, ...) in
/// `$PROFILE`, and Windows Terminal loads those by default — noriba must
/// match, or those customisations silently vanish.
///
/// `[Console]::InputEncoding` / `OutputEncoding` are forced to UTF-8 so
/// the bytes `noriba_input::encode` emits (UTF-8) round-trip Japanese and
/// other non-ASCII input without going through CP932. PowerShell runs
/// `$PROFILE` first and then `-Command`, so this assignment overrides
/// whatever the user's profile set for the console encodings even when
/// the profile is loaded.
///
/// When `integration_enabled` is `false`, only the UTF-8 assignment runs —
/// no OSC 7 / OSC 133 hook is installed.
pub fn powershell_args(integration_enabled: bool) -> Vec<OsString> {
    let ps_script = if integration_enabled {
        crate::shell_integration::PS_INTEGRATION
    } else {
        ""
    };
    // -Command payload: UTF-8 encoding + optional integration script,
    // statement-separated (same pattern v0.3.2 used). The script must NOT
    // be wrapped in `& { ... }` — that scriptblock creates a child scope,
    // so `function prompt { ... }` defined inside it is discarded when the
    // block returns and never overrides the interactive host's prompt.
    let command = format!(
        "[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8; {ps_script}"
    );
    vec![
        "-NoLogo".into(),
        "-NoExit".into(),
        "-Command".into(),
        command.into(),
    ]
}
