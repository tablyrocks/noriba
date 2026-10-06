//! Login-shell family detection and the macOS / unix login-shell `PtySpec`.

use std::ffi::{OsStr, OsString};
use std::path::Path;

use noriba_pty::PtySpec;

/// Login-shell families noriba integrates with (v0.5.0-mac.5a spec §1-5),
/// decided by the shell's file name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginShellFamily {
    Zsh,
    Bash,
    /// fish, nushell, dash, … — launched plainly with `-l`.
    Other,
}

/// Name-based only: the exact file name `zsh` / `bash` (any directory,
/// symlinks not followed, no version suffix such as `zsh-5.9`, no `-zsh`
/// argv[0] form). Anything else is `Other`, whose plain `-l` launch is
/// always safe.
pub fn login_shell_family(shell: &Path) -> LoginShellFamily {
    match shell.file_name().and_then(|n| n.to_str()) {
        Some("zsh") => LoginShellFamily::Zsh,
        Some("bash") => LoginShellFamily::Bash,
        _ => LoginShellFamily::Other,
    }
}

/// Pure core of `ShellChoice::LoginShell`'s `to_pty_spec` (v0.5.0-mac.5a
/// spec §1-3 / §1-4 / §1-5): `shell` is the resolved login shell and
/// `user_zdotdir` noriba's own `ZDOTDIR` (both injected so tests and the
/// macOS integration test need no live environment).
///
/// - zsh + integration + hook dir: `-l` with `ZDOTDIR=<hook>/zdotdir` and,
///   when noriba itself has a ZDOTDIR, `NORIBA_USER_ZDOTDIR=<it>`. The
///   shim restores it before any user file runs.
/// - bash + integration + hook dir: `--rcfile <hook>/bash-rcfile.sh -i`
///   with `NORIBA_BASH_LOGIN=1` (a login bash ignores `--rcfile`, so the
///   rcfile replays the login sequence).
/// - anything else: plain `-l`.
///
/// - `lang` (v0.5.0-mac.6, spec §2): when `Some`, `LANG` is added on every branch.
///
/// Every branch sets `TERM=xterm-256color`, `TERM_PROGRAM=noriba` and `TERM_PROGRAM_VERSION`.
#[allow(clippy::too_many_arguments)]
pub fn login_shell_pty_spec(
    shell: &Path,
    cols: u16,
    rows: u16,
    restore_cwd: Option<&Path>,
    integration_enabled: bool,
    hook_dir: Option<&Path>,
    user_zdotdir: Option<&OsStr>,
    lang: Option<&str>,
) -> PtySpec {
    let mut env = vec![
        // Children otherwise inherit whatever TERM launched noriba (unset
        // from Finder, `xterm-ghostty` from Ghostty, ...). Advertise the
        // terminfo entry whose capabilities noriba-terminal implements.
        ("TERM".to_string(), "xterm-256color".to_string()),
        ("TERM_PROGRAM".to_string(), "noriba".to_string()),
        (
            "TERM_PROGRAM_VERSION".to_string(),
            env!("CARGO_PKG_VERSION").to_string(),
        ),
    ];
    if let Some(lang) = lang {
        env.push(("LANG".to_string(), lang.to_string()));
    }
    let mut args: Vec<OsString> = vec!["-l".into()];
    if let Some(hook) = hook_dir.filter(|_| integration_enabled) {
        match login_shell_family(shell) {
            LoginShellFamily::Zsh => {
                // `PtySpec.env` is UTF-8. A hook dir or user ZDOTDIR that is
                // not cannot be passed through (dropping the user's ZDOTDIR
                // would make zsh read the wrong startup files), so those
                // cases keep the plain launch. Outer `None` = unusable.
                let zdotdir = hook.join("zdotdir").into_os_string().into_string().ok();
                let user = match user_zdotdir {
                    None => Some(None),
                    Some(u) => u.to_str().map(Some),
                };
                if let (Some(zdotdir), Some(user)) = (zdotdir, user) {
                    env.push(("ZDOTDIR".to_string(), zdotdir));
                    if let Some(user) = user {
                        env.push(("NORIBA_USER_ZDOTDIR".to_string(), user.to_string()));
                    }
                }
            }
            LoginShellFamily::Bash => {
                args = vec![
                    "--rcfile".into(),
                    hook.join("bash-rcfile.sh").into_os_string(),
                    "-i".into(),
                ];
                env.push(("NORIBA_BASH_LOGIN".to_string(), "1".to_string()));
            }
            LoginShellFamily::Other => {}
        }
    }
    PtySpec {
        exe: shell.to_path_buf(),
        args,
        cols,
        rows,
        cwd: restore_cwd.map(Path::to_path_buf),
        env,
    }
}
