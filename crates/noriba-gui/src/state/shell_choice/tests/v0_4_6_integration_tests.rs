use super::super::*;
use crate::shell_integration::{BASH_RCFILE, PS_INTEGRATION, ZSH_INTEGRATION};

// --- PS_INTEGRATION content ---
#[test]
fn ps_integration_emits_all_osc_133_subtypes() {
    assert!(PS_INTEGRATION.contains("133;A"), "prompt start missing");
    assert!(PS_INTEGRATION.contains("133;B"), "prompt end missing");
    assert!(PS_INTEGRATION.contains("133;C"), "command exec missing");
    assert!(PS_INTEGRATION.contains("133;D"), "command finish missing");
    assert!(
        PS_INTEGRATION.contains("133;E"),
        "command line hint missing"
    );
}

#[test]
fn ps_integration_still_emits_osc_7() {
    // v0.3.2 cwd tracking must continue to work when integration is on.
    assert!(PS_INTEGRATION.contains("7;file://"), "OSC 7 emit missing");
    assert!(
        PS_INTEGRATION.contains("System.Net.Dns"),
        "hostname source missing"
    );
    assert!(
        PS_INTEGRATION.contains("Get-Location"),
        "path source missing"
    );
}

#[test]
fn ps_integration_uses_additive_prompt_wrap() {
    assert!(
        PS_INTEGRATION.contains("$Function:prompt"),
        "must snapshot user's prompt (respect $PROFILE)"
    );
    assert!(
        PS_INTEGRATION.contains("_noriba"),
        "must namespace globals with _noriba prefix"
    );
}

#[test]
fn ps_integration_guards_psreadline_binding_in_try_catch() {
    assert!(
        PS_INTEGRATION.contains("try") && PS_INTEGRATION.contains("catch"),
        "PSReadLine Enter binding must be in try/catch for degraded mode"
    );
    assert!(
        PS_INTEGRATION.contains("Set-PSReadLineKeyHandler"),
        "must install PSReadLine Enter handler"
    );
}

// --- BASH_RCFILE / ZSH_INTEGRATION content (v0.5.0-mac.5a layout) ---
#[test]
fn bash_rcfile_installs_hooks() {
    assert!(BASH_RCFILE.contains("PROMPT_COMMAND"));
    assert!(BASH_RCFILE.contains("trap") && BASH_RCFILE.contains("DEBUG"));
}

#[test]
fn zsh_integration_installs_hooks() {
    assert!(ZSH_INTEGRATION.contains("add-zsh-hook precmd"));
    assert!(ZSH_INTEGRATION.contains("add-zsh-hook preexec"));
}

#[test]
fn bash_rcfile_emits_all_osc_133_subtypes() {
    for sub in ["133;A", "133;B", "133;C", "133;D", "133;E"] {
        assert!(BASH_RCFILE.contains(sub), "{sub} missing");
    }
}

#[test]
fn zsh_integration_emits_all_osc_133_subtypes() {
    for sub in ["133;A", "133;B", "133;C", "133;D", "133;E"] {
        assert!(ZSH_INTEGRATION.contains(sub), "{sub} missing");
    }
}

#[test]
fn bash_rcfile_still_emits_osc_7_for_cwd() {
    assert!(BASH_RCFILE.contains("7;file://"));
}

#[test]
fn zsh_integration_still_emits_osc_7_for_cwd() {
    assert!(ZSH_INTEGRATION.contains("7;file://"));
}

#[test]
fn rcfiles_ps1_install_is_idempotent() {
    for src in [BASH_RCFILE, ZSH_INTEGRATION] {
        assert!(
            src.contains("133;A") && src.contains("case ") && src.contains("*'133;A'*"),
            "PS1 install must guard duplicates via case pattern; got {src:?}"
        );
    }
}

// --- to_pty_spec signature and behaviour ---
#[test]
fn powershell_to_pty_spec_with_integration_disabled_only_sets_utf8() {
    let (spec, init) = ShellChoice::PowerShell5.to_pty_spec(80, 24, None, false, None, None);
    let combined: String = spec
        .args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        combined.contains("[Text.Encoding]::UTF8"),
        "UTF-8 must still be set"
    );
    assert!(
        !combined.contains("133;A"),
        "OSC 133 must NOT be injected when disabled"
    );
    assert!(
        !combined.contains("_noriba"),
        "hook namespace must not appear when disabled"
    );
    assert!(matches!(init, ShellInit::None));
}

#[test]
fn powershell_to_pty_spec_with_integration_enabled_includes_full_hook() {
    let (spec, _) = ShellChoice::PowerShell5.to_pty_spec(80, 24, None, true, None, None);
    let combined: String = spec
        .args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(combined.contains("133;A"), "prompt start must be injected");
    assert!(
        combined.contains("_noriba"),
        "hook namespace must be present"
    );
}

#[test]
fn wsl_to_pty_spec_with_integration_disabled_uses_login_shell_launch() {
    let (spec, init) =
        ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, None, false, None, None);
    assert!(matches!(init, ShellInit::None));
    assert!(
        spec.args.iter().all(|a| a != "--exec"),
        "disabled integration must launch the login shell directly; got {:?}",
        spec.args
    );
}
