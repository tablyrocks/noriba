use super::super::*;

// The `$PROFILE` script is where users configure their custom prompt
// (oh-my-posh, starship, hand-written `function prompt`), PSReadLine
// options, and imported modules like posh-git / Terminal-Icons. Windows
// Terminal launches pwsh without `-NoProfile`, so all of that is applied
// for the user's session. noriba must match, or those customisations
// silently vanish and the shell falls back to the plain `PS C:\path>`
// prompt — the exact symptom that motivated this test.
#[test]
fn powershell_args_does_not_include_noprofile() {
    let args = powershell_args(true);
    assert!(
        !args.iter().any(|a| a == "-NoProfile"),
        "powershell_args must load $PROFILE so user-defined prompts and modules apply; \
         got {:?}",
        args
    );
}

// Even with `$PROFILE` loaded, UTF-8 must still be forced on both console
// encodings so `noriba_input::encode` bytes round-trip Japanese / other
// non-ASCII characters without going through CP932. `-Command` executes
// AFTER any profile scripts, so this assignment overrides whatever the
// user's profile might have set for `[Console]::*Encoding`.
#[test]
fn powershell_args_still_forces_utf8_encoding() {
    let args = powershell_args(true);
    let has_command_flag = args.iter().any(|a| a == "-Command");
    let has_utf8_expr = args.iter().any(|a| {
        a.to_string_lossy()
            .contains("[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8")
    });
    assert!(has_command_flag, "expected -Command flag; got {:?}", args);
    assert!(
        has_utf8_expr,
        "expected UTF-8 encoding assignment in args; got {:?}",
        args
    );
}

// `-NoExit` keeps the interactive prompt alive after `-Command` runs.
// Without it, the shell would execute the UTF-8 assignment and exit
// immediately, closing the terminal.
#[test]
fn powershell_args_keeps_shell_interactive_via_noexit() {
    let args = powershell_args(true);
    assert!(
        args.iter().any(|a| a == "-NoExit"),
        "powershell_args must include -NoExit so the shell stays interactive; got {:?}",
        args
    );
}

// OSC 7 injection: prompt override must be additive to respect $PROFILE
// (spike Section 5.3, findings Section 6 pitfall).
#[test]
fn powershell_args_includes_osc_7_additive_prompt_wrap() {
    let args = powershell_args(true);
    let combined: String = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    // Snapshot marker of the user's post-$PROFILE prompt.
    assert!(
        combined.contains("$Function:prompt"),
        "expected additive prompt wrap referencing $Function:prompt; got {combined:?}"
    );
    // OSC 7 escape sequence -- [char]27 produces ESC, followed by ]7;file://...
    assert!(
        combined.contains("[char]27") && combined.contains("]7;file://"),
        "expected OSC 7 escape emission in prompt; got {combined:?}"
    );
    // Host acquired via Dns.GetHostName().
    assert!(
        combined.contains("System.Net.Dns"),
        "expected host acquired via System.Net.Dns; got {combined:?}"
    );
    // Path acquired via Get-Location.
    assert!(
        combined.contains("Get-Location"),
        "expected path acquired via Get-Location; got {combined:?}"
    );
}

#[test]
fn powershell_args_includes_cwd_title_sync() {
    let args = powershell_args(true);
    let combined: String = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        combined.contains("_noribaLastPath")
            && combined.contains("WindowTitle")
            && combined.contains("Split-Path"),
        "expected prompt to sync WindowTitle on directory change; got {combined:?}"
    );
}

// UTF-8 encoding assignment must survive since Task 4 is an additive extension.
#[test]
fn powershell_args_still_sets_utf8_after_prompt_injection() {
    let args = powershell_args(true);
    let combined: String = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        combined
            .contains("[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8"),
        "UTF-8 encoding assignment must survive the prompt injection; got {combined:?}"
    );
}
