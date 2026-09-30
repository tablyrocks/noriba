//! Moved out of `app.rs` in P3 Task 1 so `state::project::TerminalSpec`
//! can reference `ShellChoice` without `noriba-gui`'s library surface
//! depending on the bin-only `app` module.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use noriba_config::{Config, ShellKind};
use noriba_pty::PtySpec;

use crate::widget_id::NewTerminalShell;

/// Which shell App should spawn on startup. Derived from
/// `Config::shell` — the config supplies the *what*, this enum supplies the
/// *how* (per-shell command line, environment setup).
#[derive(Debug, Clone)]
pub enum ShellChoice {
    /// Windows PowerShell 5.1 via `powershell.exe`.
    PowerShell5,
    /// PowerShell 7 via `pwsh.exe` — resolved through PATH; a missing
    /// `pwsh.exe` surfaces as a `PtyError::Spawn(...)` from the ConPTY
    /// layer rather than a silent fallback.
    PowerShell7,
    Wsl {
        /// `wsl.exe -d <name>`. `None` uses the user's default distribution.
        distribution: Option<String>,
    },
    /// unix login shell (macOS), resolved at spawn time via
    /// `state::login_shell::current_login_shell()`. With shell integration
    /// on, zsh starts through the ZDOTDIR shim and bash through rcfile
    /// login emulation (`login_shell_pty_spec`); other shells, and every
    /// launch without integration, run plainly with `-l`.
    LoginShell,
    // Future ShellChoice variants (SSH / cmd / fish / nu) will hook OSC 7
    // through the same mechanism as the existing three: PowerShell adds
    // the injection to its `-Command` string, cmd.exe would use
    // `/K "prompt $E]7;file://%COMPUTERNAME%$P$E\$P$G"` (spike §5.3), and
    // WSL is launched via `wsl.exe --exec sh -c '<wrapper>'` with the
    // rcfile / ZDOTDIR flow (see the `shell_integration` module doc and
    // docs/superpowers/specs/2026-09-23-noriba-v0.4.6-wsl-rcfile-design.md).
    // `ShellInit::SendBytes` is retained for future non-WSL uses (raw
    // byte injection into shells whose argv cannot reach), e.g. SSH.
}

/// What noriba writes to the pty *after* spawn, on top of whatever the
/// argv already carries. `None` for shells whose OSC 7 hook is installed
/// via argv (PowerShell's `-Command`, cmd's `prompt $E]7;...`). `SendBytes`
/// for shells where argv can't reach — WSL, where the shell inside the
/// distro is determined at runtime, so we send a shell-agnostic wrapper
/// (`$BASH_VERSION` / `$ZSH_VERSION` branching) via `pty.write`.
#[derive(Debug, Clone)]
pub enum ShellInit {
    None,
    SendBytes(Vec<u8>),
}

/// Human-readable display name for the shell kind, always non-empty.
///
/// Used as the last-resort fallback for `TerminalSpec.name` when neither
/// an OSC 0/2 title nor a cwd basename is available (see spec §5.3, §5.4),
/// and as the CloseTerminal modal confirmation-text fallback in place of
/// the previous generic `"shell"` string.
///
/// The match is intentionally exhaustive (no wildcard `_` arm): adding a
/// new `ShellChoice` variant must force a compile error here so the new
/// shell's display name is added consciously rather than defaulted.
pub fn shell_display_name(shell: &ShellChoice) -> String {
    match shell {
        ShellChoice::PowerShell5 => "PowerShell 5".to_string(),
        ShellChoice::PowerShell7 => "PowerShell 7".to_string(),
        ShellChoice::Wsl { distribution: None } => "WSL".to_string(),
        ShellChoice::Wsl {
            distribution: Some(name),
        } => format!("WSL ({name})"),
        ShellChoice::LoginShell => crate::state::login_shell::login_shell_display_name(
            &crate::state::login_shell::current_login_shell(),
        ),
    }
}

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
/// Every branch sets `TERM=xterm-256color`, `TERM_PROGRAM=noriba` and `TERM_PROGRAM_VERSION`.
pub fn login_shell_pty_spec(
    shell: &Path,
    cols: u16,
    rows: u16,
    restore_cwd: Option<&Path>,
    integration_enabled: bool,
    hook_dir: Option<&Path>,
    user_zdotdir: Option<&OsStr>,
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

impl ShellChoice {
    /// Map a config-layer `ShellKind` (+ optional WSL distribution) to a
    /// `ShellChoice`. Single mapping shared by `config.toml` and `--shell`.
    pub fn from_kind(kind: ShellKind, distribution: Option<String>) -> Self {
        match kind {
            ShellKind::PowerShell5 => ShellChoice::PowerShell5,
            ShellKind::PowerShell7 => ShellChoice::PowerShell7,
            ShellKind::Wsl => ShellChoice::Wsl { distribution },
            ShellKind::Login => ShellChoice::LoginShell,
        }
    }

    pub fn from_config(config: &Config) -> Self {
        Self::from_kind(config.shell.kind, config.shell.distribution.clone()).or_platform_default()
    }

    /// Whether this shell can be spawned on the current OS. Enum variants
    /// exist on every target (stable serde, exhaustive matches everywhere);
    /// this is the single place that decides per-platform availability.
    pub fn is_available(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            !matches!(self, ShellChoice::LoginShell)
        }
        #[cfg(not(target_os = "windows"))]
        {
            matches!(self, ShellChoice::LoginShell)
        }
    }

    pub fn platform_default() -> Self {
        Self::from_kind(ShellKind::platform_default(), None)
    }

    /// Replace a shell this OS cannot run with `platform_default()`,
    /// logging a warning. Used for config / persisted values, which may
    /// have been written on another OS.
    pub fn or_platform_default(self) -> Self {
        if self.is_available() {
            self
        } else {
            let fallback = Self::platform_default();
            tracing::warn!(
                requested = %shell_display_name(&self),
                fallback = %shell_display_name(&fallback),
                "shell is not available on this platform; using the platform default"
            );
            fallback
        }
    }

    /// Map a `NewTerminalButton` widget's shell choice (spec §4.2's
    /// `[+ PS5] [+ PS7] [+ WSL]` row) to the full `ShellChoice` used to
    /// build a `PtySpec`. WSL always launches the user's default
    /// distribution — `NewTerminalShell` deliberately carries no distro
    /// name (it must stay `Copy`; see `widget_id.rs`), so per-distro WSL
    /// launches remain a `config.toml` / CLI-only feature reached via
    /// `ShellChoice::from_config`.
    pub fn from_new_shell(shell: NewTerminalShell) -> Self {
        match shell {
            NewTerminalShell::Ps5 => ShellChoice::PowerShell5,
            NewTerminalShell::Ps7 => ShellChoice::PowerShell7,
            NewTerminalShell::Wsl => ShellChoice::Wsl { distribution: None },
            NewTerminalShell::LoginShell => ShellChoice::LoginShell,
        }
    }

    /// True iff this shell runs inside a WSL distribution. Used by the
    /// v0.3.5 file-drop path to decide whether Windows paths need
    /// translating to `/mnt/<drive>/...` before being sent as input.
    pub fn is_wsl(&self) -> bool {
        matches!(self, ShellChoice::Wsl { .. })
    }

    /// Build the launch for this shell. `hook_dir` is the shell-integration
    /// directory whose files were written at startup
    /// (`App::hook_dir`); `None` means the hook files are unavailable and
    /// zsh / bash / WSL fall back to their plain launch even when
    /// `integration_enabled` is true. PowerShell carries its hook inline in
    /// `-Command` and ignores `hook_dir`.
    pub fn to_pty_spec(
        &self,
        cols: u16,
        rows: u16,
        restore_cwd: Option<&Path>,
        integration_enabled: bool,
        hook_dir: Option<&Path>,
    ) -> (PtySpec, ShellInit) {
        match self {
            ShellChoice::PowerShell5 => (
                PtySpec {
                    exe: PathBuf::from("powershell.exe"),
                    args: powershell_args(integration_enabled),
                    cols,
                    rows,
                    cwd: restore_cwd.map(Path::to_path_buf),
                    env: Vec::new(),
                },
                ShellInit::None,
            ),
            ShellChoice::PowerShell7 => (
                PtySpec {
                    exe: PathBuf::from("pwsh.exe"),
                    args: powershell_args(integration_enabled),
                    cols,
                    rows,
                    cwd: restore_cwd.map(Path::to_path_buf),
                    env: Vec::new(),
                },
                ShellInit::None,
            ),
            ShellChoice::Wsl { distribution } => {
                let mut args: Vec<OsString> = Vec::new();
                // `--cd <path>` MUST come first — wsl.exe rejects positional
                // args if a --cd comes after -d in some versions.
                if let Some(p) = restore_cwd {
                    args.push("--cd".into());
                    args.push(p.as_os_str().to_os_string());
                }
                if let Some(d) = distribution {
                    args.push("-d".into());
                    args.push(d.into());
                }
                // v0.4.6 (2026-09-23 revision): when integration is enabled,
                // append `--exec sh -c '<wrapper>'` so the hook is loaded via
                // `bash --rcfile` / `zsh` with `ZDOTDIR=` (see the
                // shell_integration module doc). The wrapper never types
                // into the interactive prompt, so no HISTFILE entry and no
                // readline echo. When integration is disabled, or the
                // wrapper cannot be built (no hook dir was written at
                // startup / UNC hook path), we fall back to the plain login-shell launch so
                // the terminal still comes up.
                //
                // `PtySpec.cwd` stays `None` — it would set the Win32
                // wsl.exe launcher's cwd, not the shell's cwd inside the
                // distro; `--cd` above is the only way to set that.
                if integration_enabled
                    && let Some(hook_dir) = hook_dir
                    && let Some(wrapper) = crate::shell_integration::wsl_sh_c_wrapper(hook_dir)
                {
                    args.push("--exec".into());
                    args.push("sh".into());
                    args.push("-c".into());
                    args.push(wrapper.into());
                }
                (
                    PtySpec {
                        exe: PathBuf::from("wsl.exe"),
                        args,
                        cols,
                        rows,
                        cwd: None,
                        env: Vec::new(),
                    },
                    ShellInit::None,
                )
            }
            ShellChoice::LoginShell => (
                login_shell_pty_spec(
                    &crate::state::login_shell::current_login_shell(),
                    cols,
                    rows,
                    restore_cwd,
                    integration_enabled,
                    hook_dir,
                    std::env::var_os("ZDOTDIR").as_deref(),
                ),
                ShellInit::None,
            ),
        }
    }
}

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

/// Single option presented in the shell picker modal (`Ctrl+Shift+T` or "+").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PickerShellEntry {
    pub shell: NewTerminalShell,
    pub label: &'static str,
    pub mnemonic_digit: u32,
}

/// Available shells for the shell picker modal on Windows.
#[cfg(target_os = "windows")]
pub fn available_picker_shells() -> &'static [PickerShellEntry] {
    const WINDOWS_SHELLS: [PickerShellEntry; 3] = [
        PickerShellEntry {
            shell: NewTerminalShell::Ps5,
            label: "PS 5",
            mnemonic_digit: 0x31,
        },
        PickerShellEntry {
            shell: NewTerminalShell::Ps7,
            label: "PS 7",
            mnemonic_digit: 0x32,
        },
        PickerShellEntry {
            shell: NewTerminalShell::Wsl,
            label: "WSL",
            mnemonic_digit: 0x33,
        },
    ];
    &WINDOWS_SHELLS
}

/// Available shells for the shell picker modal on macOS: the login shell
/// only (noriba never asks for bash vs zsh). Whether a single-entry
/// picker should be skipped entirely is a mac.4 UX decision.
#[cfg(target_os = "macos")]
pub fn available_picker_shells() -> &'static [PickerShellEntry] {
    const MACOS_SHELLS: [PickerShellEntry; 1] = [PickerShellEntry {
        shell: NewTerminalShell::LoginShell,
        label: "Shell",
        // VK_1 == ASCII '1'; macOS key handling is ported in mac.4.
        mnemonic_digit: 0x31,
    }];
    &MACOS_SHELLS
}

/// No picker on other targets (Linux is a Backlog §5.4 non-goal).
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub fn available_picker_shells() -> &'static [PickerShellEntry] {
    &[]
}

/// What a "new terminal" request (Cmd+T / Ctrl+Shift+T / the
/// ProjectHeaderBar "+" button / the Shell ▸ New Terminal menu item)
/// should do. Decided by how many shells the picker would offer, not by
/// the OS (v0.5.0-mac.4 spec §4-3, Q6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewTerminalPlan {
    /// Exactly one candidate: spawn it without asking (macOS login shell).
    SpawnNow(NewTerminalShell),
    /// Several candidates (Windows PS 5 / PS 7 / WSL) — or none on an
    /// unsupported target: open the ShellPicker modal as before.
    OpenPicker,
}

/// Pure decision behind `App::request_new_terminal`. Takes the candidate
/// slice (normally `available_picker_shells()`) so both the one- and the
/// three-candidate cases are testable on either OS.
pub fn new_terminal_plan(shells: &[PickerShellEntry]) -> NewTerminalPlan {
    match shells {
        [only] => NewTerminalPlan::SpawnNow(only.shell),
        _ => NewTerminalPlan::OpenPicker,
    }
}

#[cfg(test)]
mod wsl_init_bytes_tests {
    use super::*;

    #[test]
    fn powershell_variants_produce_no_init_bytes() {
        let (_, init5) = ShellChoice::PowerShell5.to_pty_spec(80, 24, None, true, None);
        let (_, init7) = ShellChoice::PowerShell7.to_pty_spec(80, 24, None, true, None);
        assert!(matches!(init5, ShellInit::None));
        assert!(matches!(init7, ShellInit::None));
    }

    #[test]
    fn wsl_variant_appends_exec_sh_c_wrapper_when_integration_enabled() {
        let hook = Path::new(r"C:\Users\me\AppData\Local\noriba\shell-integration");
        let (spec, init) =
            ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, None, true, Some(hook));
        assert!(
            matches!(init, ShellInit::None),
            "WSL init must be None in rcfile mode"
        );
        let sh_idx = spec
            .args
            .iter()
            .position(|a| a == "--exec")
            .unwrap_or_else(|| {
                panic!("expected --exec sh -c wrapper in argv; got {:?}", spec.args)
            });
        assert_eq!(
            spec.args.get(sh_idx + 1).and_then(|a| a.to_str()),
            Some("sh")
        );
        assert_eq!(
            spec.args.get(sh_idx + 2).and_then(|a| a.to_str()),
            Some("-c")
        );
        let wrapper = spec.args.get(sh_idx + 3).unwrap().to_string_lossy();
        assert!(wrapper.contains("*/bash)"));
        assert!(wrapper.contains("*/zsh)"));
        assert!(wrapper.contains("shell integration not supported"));
    }

    #[test]
    fn wsl_variant_omits_exec_wrapper_when_integration_disabled() {
        let (spec, init) =
            ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, None, false, None);
        assert!(matches!(init, ShellInit::None));
        assert!(
            spec.args.iter().all(|a| a != "--exec"),
            "disabled integration must not add --exec sh -c wrapper; got {:?}",
            spec.args
        );
    }
}

#[cfg(test)]
mod from_new_shell_tests {
    use super::*;

    #[test]
    fn maps_ps5_and_ps7_directly() {
        assert!(matches!(
            ShellChoice::from_new_shell(NewTerminalShell::Ps5),
            ShellChoice::PowerShell5
        ));
        assert!(matches!(
            ShellChoice::from_new_shell(NewTerminalShell::Ps7),
            ShellChoice::PowerShell7
        ));
    }

    #[test]
    fn maps_wsl_to_the_default_distribution() {
        assert!(matches!(
            ShellChoice::from_new_shell(NewTerminalShell::Wsl),
            ShellChoice::Wsl { distribution: None }
        ));
    }
}

#[cfg(test)]
mod restore_cwd_tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn powershell_carries_restore_cwd_into_ptyspec() {
        let cwd = Path::new(r"C:\Users\yoichiro\projects\noriba");
        let (spec, _) = ShellChoice::PowerShell5.to_pty_spec(80, 24, Some(cwd), true, None);
        assert_eq!(spec.cwd.as_deref(), Some(cwd));
    }

    #[test]
    fn wsl_carries_restore_cwd_as_dashcd_argv_not_ptyspec_cwd() {
        let cwd = Path::new("/home/yoichiro/projects/noriba");
        let (spec, _) =
            ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, Some(cwd), true, None);
        assert_eq!(spec.cwd, None, "WSL must not set the Win32 process cwd");
        // Arg list should start with --cd <path> (before any -d <distro>).
        assert_eq!(spec.args.first().and_then(|a| a.to_str()), Some("--cd"));
        assert_eq!(
            spec.args.get(1).and_then(|a| a.to_str()),
            Some("/home/yoichiro/projects/noriba")
        );
    }

    #[test]
    fn wsl_with_distribution_and_restore_cwd_orders_dashcd_first() {
        // integration_enabled=false keeps the argv focused on the ordering
        // guarantee we care about (--cd MUST come before -d). The
        // integration-enabled variant appends `--exec sh -c <wrapper>` at
        // the tail, which is covered by
        // `wsl_variant_appends_exec_sh_c_wrapper_when_integration_enabled`.
        let cwd = Path::new("/tmp");
        let (spec, _) = ShellChoice::Wsl {
            distribution: Some("Ubuntu".into()),
        }
        .to_pty_spec(80, 24, Some(cwd), false, None);
        let args: Vec<String> = spec
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(&args[..], &["--cd", "/tmp", "-d", "Ubuntu"]);
    }

    #[test]
    fn no_restore_cwd_leaves_ptyspec_and_args_unchanged() {
        let (ps, _) = ShellChoice::PowerShell5.to_pty_spec(80, 24, None, true, None);
        assert!(ps.cwd.is_none());
        let (wsl, _) =
            ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, None, false, None);
        assert!(wsl.args.iter().all(|a| a != "--cd"));
    }
}

#[cfg(test)]
mod powershell_args_tests {
    use super::*;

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
            a.to_string_lossy().contains(
                "[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8",
            )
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
            combined.contains(
                "[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8"
            ),
            "UTF-8 encoding assignment must survive the prompt injection; got {combined:?}"
        );
    }
}

#[cfg(test)]
mod is_wsl_tests {
    use super::*;

    #[test]
    fn is_wsl_returns_true_for_wsl_without_distro() {
        assert!(ShellChoice::Wsl { distribution: None }.is_wsl());
    }

    #[test]
    fn is_wsl_returns_true_for_wsl_with_distro() {
        assert!(
            ShellChoice::Wsl {
                distribution: Some("Ubuntu".into()),
            }
            .is_wsl()
        );
    }

    #[test]
    fn is_wsl_returns_false_for_powershell5() {
        assert!(!ShellChoice::PowerShell5.is_wsl());
    }

    #[test]
    fn is_wsl_returns_false_for_powershell7() {
        assert!(!ShellChoice::PowerShell7.is_wsl());
    }
}

#[cfg(test)]
mod shell_display_name_tests {
    use super::*;

    #[test]
    fn powershell5_display_name() {
        assert_eq!(
            shell_display_name(&ShellChoice::PowerShell5),
            "PowerShell 5"
        );
    }

    #[test]
    fn powershell7_display_name() {
        assert_eq!(
            shell_display_name(&ShellChoice::PowerShell7),
            "PowerShell 7"
        );
    }

    #[test]
    fn wsl_without_distribution_display_name() {
        assert_eq!(
            shell_display_name(&ShellChoice::Wsl { distribution: None }),
            "WSL"
        );
    }

    #[test]
    fn wsl_with_ubuntu_display_name() {
        assert_eq!(
            shell_display_name(&ShellChoice::Wsl {
                distribution: Some("Ubuntu".into())
            }),
            "WSL (Ubuntu)"
        );
    }

    #[test]
    fn wsl_with_versioned_distribution_display_name() {
        assert_eq!(
            shell_display_name(&ShellChoice::Wsl {
                distribution: Some("Ubuntu-20.04".into())
            }),
            "WSL (Ubuntu-20.04)"
        );
    }

    #[test]
    fn all_variants_never_return_empty() {
        for shell in [
            ShellChoice::PowerShell5,
            ShellChoice::PowerShell7,
            ShellChoice::Wsl { distribution: None },
            ShellChoice::Wsl {
                distribution: Some("Kali".into()),
            },
        ] {
            let name = shell_display_name(&shell);
            assert!(!name.is_empty(), "empty display name for {shell:?}");
        }
    }
}

#[cfg(test)]
mod v0_4_6_integration_tests {
    use super::*;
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
        let (spec, init) = ShellChoice::PowerShell5.to_pty_spec(80, 24, None, false, None);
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
        let (spec, _) = ShellChoice::PowerShell5.to_pty_spec(80, 24, None, true, None);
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
            ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, None, false, None);
        assert!(matches!(init, ShellInit::None));
        assert!(
            spec.args.iter().all(|a| a != "--exec"),
            "disabled integration must launch the login shell directly; got {:?}",
            spec.args
        );
    }
}

#[cfg(test)]
mod login_shell_spec_tests {
    use super::*;

    #[test]
    fn login_shell_spawns_resolved_shell_with_dash_l_and_restore_cwd() {
        let cwd = PathBuf::from("/Users/test/src");
        let (spec, init) = ShellChoice::LoginShell.to_pty_spec(80, 24, Some(&cwd), true, None);
        assert_eq!(spec.exe, crate::state::login_shell::current_login_shell());
        assert_eq!(spec.args, vec![OsString::from("-l")]);
        assert_eq!(spec.cwd, Some(cwd));
        assert!(matches!(init, ShellInit::None));
        assert_eq!(
            spec.env
                .iter()
                .find(|(k, _)| k == "TERM_PROGRAM")
                .map(|(_, v)| v.as_str()),
            Some("noriba")
        );
    }

    #[test]
    fn from_kind_maps_login_to_login_shell() {
        assert!(matches!(
            ShellChoice::from_kind(ShellKind::Login, None),
            ShellChoice::LoginShell
        ));
    }

    #[test]
    fn login_shell_spec_sets_term_to_xterm_256color_on_every_branch() {
        let hook = PathBuf::from("/tmp/noriba-hook");
        for (shell, integration, hook_dir) in [
            ("/bin/zsh", true, Some(hook.as_path())),
            ("/bin/bash", true, Some(hook.as_path())),
            ("/opt/homebrew/bin/fish", true, Some(hook.as_path())),
            ("/bin/zsh", false, None),
        ] {
            let spec =
                login_shell_pty_spec(Path::new(shell), 80, 24, None, integration, hook_dir, None);
            assert_eq!(
                spec.env
                    .iter()
                    .find(|(k, _)| k == "TERM")
                    .map(|(_, v)| v.as_str()),
                Some("xterm-256color"),
                "{shell} integration={integration}"
            );
        }
    }
}

#[cfg(test)]
mod availability_tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_availability_matrix() {
        assert!(ShellChoice::PowerShell5.is_available());
        assert!(ShellChoice::PowerShell7.is_available());
        assert!(ShellChoice::Wsl { distribution: None }.is_available());
        assert!(!ShellChoice::LoginShell.is_available());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_availability_matrix() {
        assert!(ShellChoice::LoginShell.is_available());
        assert!(!ShellChoice::PowerShell5.is_available());
        assert!(!ShellChoice::PowerShell7.is_available());
        assert!(!ShellChoice::Wsl { distribution: None }.is_available());
    }

    #[test]
    fn platform_default_is_available_and_matches_config_default() {
        let d = ShellChoice::platform_default();
        assert!(d.is_available());
        assert_eq!(
            shell_display_name(&d),
            shell_display_name(&ShellChoice::from_kind(ShellKind::platform_default(), None))
        );
    }

    #[test]
    fn or_platform_default_keeps_available_and_replaces_unavailable() {
        let kept = ShellChoice::platform_default().or_platform_default();
        assert!(kept.is_available());
        #[cfg(target_os = "windows")]
        assert!(matches!(
            ShellChoice::LoginShell.or_platform_default(),
            ShellChoice::PowerShell5
        ));
    }

    /// Review Focus #5: `kind = "login"` in config.toml on Windows.
    #[cfg(target_os = "windows")]
    #[test]
    fn from_config_login_falls_back_on_windows() {
        let mut cfg = Config::default();
        cfg.shell.kind = ShellKind::Login;
        assert!(matches!(
            ShellChoice::from_config(&cfg),
            ShellChoice::PowerShell5
        ));
    }
}

#[cfg(test)]
mod available_picker_shells_tests {
    use super::*;

    #[test]
    #[cfg(target_os = "windows")]
    fn test_available_picker_shells_windows() {
        let shells = available_picker_shells();
        assert_eq!(shells.len(), 3);
        assert_eq!(shells[0].shell, NewTerminalShell::Ps5);
        assert_eq!(shells[0].label, "PS 5");
        assert_eq!(shells[0].mnemonic_digit, 0x31); // VK_1
        assert_eq!(shells[1].shell, NewTerminalShell::Ps7);
        assert_eq!(shells[1].label, "PS 7");
        assert_eq!(shells[1].mnemonic_digit, 0x32); // VK_2
        assert_eq!(shells[2].shell, NewTerminalShell::Wsl);
        assert_eq!(shells[2].label, "WSL");
        assert_eq!(shells[2].mnemonic_digit, 0x33); // VK_3
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn test_available_picker_shells_macos() {
        let shells = available_picker_shells();
        assert_eq!(shells.len(), 1);
        assert_eq!(shells[0].shell, NewTerminalShell::LoginShell);
        assert_eq!(shells[0].label, "Shell");
        assert_eq!(shells[0].mnemonic_digit, 0x31);
    }

    #[test]
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    fn test_available_picker_shells_other() {
        assert!(available_picker_shells().is_empty());
    }

    #[test]
    fn every_picker_entry_is_available() {
        for e in available_picker_shells() {
            assert!(ShellChoice::from_new_shell(e.shell).is_available(), "{e:?}");
        }
    }
}

#[cfg(test)]
mod new_terminal_plan_tests {
    use super::*;

    const LOGIN_ONLY: [PickerShellEntry; 1] = [PickerShellEntry {
        shell: NewTerminalShell::LoginShell,
        label: "Shell",
        mnemonic_digit: 0x31,
    }];

    const WINDOWS_THREE: [PickerShellEntry; 3] = [
        PickerShellEntry {
            shell: NewTerminalShell::Ps5,
            label: "PS 5",
            mnemonic_digit: 0x31,
        },
        PickerShellEntry {
            shell: NewTerminalShell::Ps7,
            label: "PS 7",
            mnemonic_digit: 0x32,
        },
        PickerShellEntry {
            shell: NewTerminalShell::Wsl,
            label: "WSL",
            mnemonic_digit: 0x33,
        },
    ];

    #[test]
    fn single_candidate_spawns_it_immediately() {
        assert_eq!(
            new_terminal_plan(&LOGIN_ONLY),
            NewTerminalPlan::SpawnNow(NewTerminalShell::LoginShell)
        );
    }

    #[test]
    fn three_candidates_open_the_picker() {
        assert_eq!(
            new_terminal_plan(&WINDOWS_THREE),
            NewTerminalPlan::OpenPicker
        );
    }

    #[test]
    fn no_candidates_open_the_picker() {
        // Unsupported targets expose no shells; keep the pre-mac.4 picker
        // behavior rather than inventing a third plan.
        assert_eq!(new_terminal_plan(&[]), NewTerminalPlan::OpenPicker);
    }

    #[test]
    fn current_platform_plan_follows_its_candidate_count() {
        let plan = new_terminal_plan(available_picker_shells());
        #[cfg(target_os = "windows")]
        assert_eq!(plan, NewTerminalPlan::OpenPicker);
        #[cfg(target_os = "macos")]
        assert_eq!(
            plan,
            NewTerminalPlan::SpawnNow(NewTerminalShell::LoginShell)
        );
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        assert_eq!(plan, NewTerminalPlan::OpenPicker);
    }

    /// v0.5.0-mac.5a spec §1-1: the Windows launches keep an empty
    /// `PtySpec.env`, so their behaviour is byte-for-byte unchanged.
    #[test]
    fn powershell_and_wsl_specs_carry_no_env() {
        for shell in [
            ShellChoice::PowerShell5,
            ShellChoice::PowerShell7,
            ShellChoice::Wsl { distribution: None },
        ] {
            for integration in [true, false] {
                let (spec, _) = shell.to_pty_spec(80, 24, None, integration, None);
                assert!(spec.env.is_empty(), "{shell:?} integration={integration}");
            }
        }
    }
}

#[cfg(test)]
mod login_shell_dispatch_tests {
    use super::*;

    /// A hook dir with a space in it, like the real
    /// `~/Library/Application Support/noriba/shell-integration`.
    fn hook() -> PathBuf {
        PathBuf::from("/Users/me/Library/Application Support/noriba/shell-integration")
    }

    fn env_of<'a>(spec: &'a PtySpec, key: &str) -> Option<&'a str> {
        spec.env
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    fn args_of(spec: &PtySpec) -> Vec<String> {
        spec.args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    fn assert_term_program(spec: &PtySpec) {
        assert_eq!(env_of(spec, "TERM_PROGRAM"), Some("noriba"));
        assert_eq!(
            env_of(spec, "TERM_PROGRAM_VERSION"),
            Some(env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn family_is_decided_by_the_file_name() {
        assert_eq!(
            login_shell_family(Path::new("/bin/zsh")),
            LoginShellFamily::Zsh
        );
        assert_eq!(
            login_shell_family(Path::new("/opt/homebrew/bin/bash")),
            LoginShellFamily::Bash
        );
        for other in [
            "/opt/homebrew/bin/fish",
            "/bin/dash",
            "/usr/local/bin/nu",
            "/bin/zsh-5.9",
        ] {
            assert_eq!(
                login_shell_family(Path::new(other)),
                LoginShellFamily::Other,
                "{other}"
            );
        }
    }

    /// Review Focus: the family is decided by the exact file name only —
    /// no `canonicalize`, no prefix / version matching.
    /// - Homebrew / MacPorts / `/usr/local` installs are recognised by name.
    /// - A symlink named `zsh` counts as zsh whatever it points to: the
    ///   name is what `pw_shell` / `$SHELL` says, Homebrew's
    ///   `/opt/homebrew/bin/zsh` is itself a symlink into the Cellar, and
    ///   the pure fn must not touch the filesystem.
    /// - `-zsh` (the argv[0] login-shell convention) never appears in
    ///   `pw_shell` / `$SHELL`; if it did it is not a runnable path, so it
    ///   is `Other` (plain `-l`, and the spawn reports the bad path).
    /// - A versioned binary such as `zsh-5.9` / `bash-5.2` is `Other`: the
    ///   plain `-l` launch is always safe, whereas misclassifying a non-bash
    ///   as bash would hand it `--rcfile`.
    #[test]
    fn family_is_name_based_only() {
        for zsh in [
            "/bin/zsh",
            "/usr/local/bin/zsh",
            "/opt/homebrew/bin/zsh",
            "zsh",
        ] {
            assert_eq!(
                login_shell_family(Path::new(zsh)),
                LoginShellFamily::Zsh,
                "{zsh}"
            );
        }
        for bash in ["/bin/bash", "/opt/homebrew/bin/bash", "/usr/local/bin/bash"] {
            assert_eq!(
                login_shell_family(Path::new(bash)),
                LoginShellFamily::Bash,
                "{bash}"
            );
        }
        for other in [
            "-zsh",
            "/bin/-zsh",
            "zsh-5.9",
            "/usr/local/bin/bash-5.2",
            "/",
            "",
        ] {
            assert_eq!(
                login_shell_family(Path::new(other)),
                LoginShellFamily::Other,
                "{other:?}"
            );
        }
    }

    /// A symlink named `zsh` pointing at bash is still `Zsh` (name-based,
    /// see above); a symlink named `bash` pointing at zsh is `Bash`.
    #[cfg(unix)]
    #[test]
    fn family_does_not_follow_symlinks() {
        let dir = std::env::temp_dir().join(format!(
            "noriba-family-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let zsh = dir.join("zsh");
        let bash = dir.join("bash");
        std::os::unix::fs::symlink("/bin/bash", &zsh).unwrap();
        std::os::unix::fs::symlink("/bin/zsh", &bash).unwrap();
        assert_eq!(login_shell_family(&zsh), LoginShellFamily::Zsh);
        assert_eq!(login_shell_family(&bash), LoginShellFamily::Bash);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// spec §1-3: zsh keeps `-l`; the shim is reached through ZDOTDIR.
    #[test]
    fn zsh_with_integration_gets_the_zdotdir_shim() {
        let h = hook();
        let spec = login_shell_pty_spec(Path::new("/bin/zsh"), 80, 24, None, true, Some(&h), None);
        assert_eq!(spec.exe, PathBuf::from("/bin/zsh"));
        assert_eq!(args_of(&spec), ["-l"]);
        assert_eq!(env_of(&spec, "ZDOTDIR"), h.join("zdotdir").to_str());
        assert_eq!(env_of(&spec, "NORIBA_USER_ZDOTDIR"), None);
        assert_eq!(env_of(&spec, "NORIBA_BASH_LOGIN"), None);
        assert_term_program(&spec);
    }

    #[test]
    fn zsh_forwards_the_users_own_zdotdir() {
        let h = hook();
        let spec = login_shell_pty_spec(
            Path::new("/bin/zsh"),
            80,
            24,
            None,
            true,
            Some(&h),
            Some(OsStr::new("/Users/me/.config/zsh")),
        );
        assert_eq!(env_of(&spec, "ZDOTDIR"), h.join("zdotdir").to_str());
        assert_eq!(
            env_of(&spec, "NORIBA_USER_ZDOTDIR"),
            Some("/Users/me/.config/zsh")
        );
    }

    /// A non-UTF-8 ZDOTDIR cannot travel through `PtySpec.env`; hiding it
    /// would make zsh read the wrong startup files, so launch plainly.
    #[cfg(unix)]
    #[test]
    fn zsh_with_a_non_utf8_user_zdotdir_launches_plainly() {
        use std::os::unix::ffi::OsStrExt;
        let h = hook();
        let spec = login_shell_pty_spec(
            Path::new("/bin/zsh"),
            80,
            24,
            None,
            true,
            Some(&h),
            Some(OsStr::from_bytes(b"/tmp/\xff")),
        );
        assert_eq!(args_of(&spec), ["-l"]);
        assert_eq!(env_of(&spec, "ZDOTDIR"), None);
        assert_term_program(&spec);
    }

    /// spec §1-4: a login bash ignores --rcfile, so bash runs non-login with
    /// the rcfile replaying the login sequence.
    #[test]
    fn bash_with_integration_uses_rcfile_login_emulation() {
        let h = hook();
        let spec = login_shell_pty_spec(Path::new("/bin/bash"), 80, 24, None, true, Some(&h), None);
        assert_eq!(spec.exe, PathBuf::from("/bin/bash"));
        assert_eq!(
            args_of(&spec),
            [
                "--rcfile".to_string(),
                h.join("bash-rcfile.sh").to_string_lossy().into_owned(),
                "-i".to_string(),
            ]
        );
        assert_eq!(env_of(&spec, "NORIBA_BASH_LOGIN"), Some("1"));
        assert_eq!(env_of(&spec, "ZDOTDIR"), None);
        assert_term_program(&spec);
    }

    /// spec §1-5 table, "Other" row: no hook, plain `-l`.
    #[test]
    fn other_shells_launch_plainly_even_with_integration() {
        let h = hook();
        let spec = login_shell_pty_spec(
            Path::new("/opt/homebrew/bin/fish"),
            80,
            24,
            None,
            true,
            Some(&h),
            Some(OsStr::new("/Users/me/.config/zsh")),
        );
        assert_eq!(args_of(&spec), ["-l"]);
        assert_eq!(env_of(&spec, "ZDOTDIR"), None);
        assert_eq!(env_of(&spec, "NORIBA_USER_ZDOTDIR"), None);
        assert_eq!(env_of(&spec, "NORIBA_BASH_LOGIN"), None);
        assert_term_program(&spec);
    }

    /// spec §1-5 table, "fallback" column: integration off or no hook dir.
    #[test]
    fn integration_disabled_or_missing_hook_dir_launches_plainly() {
        let h = hook();
        for (enabled, dir) in [(false, Some(h.as_path())), (true, None)] {
            for shell in ["/bin/zsh", "/bin/bash"] {
                let spec = login_shell_pty_spec(Path::new(shell), 80, 24, None, enabled, dir, None);
                assert_eq!(args_of(&spec), ["-l"], "{shell} enabled={enabled}");
                assert_eq!(env_of(&spec, "ZDOTDIR"), None);
                assert_eq!(env_of(&spec, "NORIBA_BASH_LOGIN"), None);
                assert_term_program(&spec);
            }
        }
    }

    #[test]
    fn restore_cwd_is_carried_for_every_family() {
        let h = hook();
        let cwd = Path::new("/Users/me/src");
        for shell in ["/bin/zsh", "/bin/bash", "/opt/homebrew/bin/fish"] {
            let spec =
                login_shell_pty_spec(Path::new(shell), 80, 24, Some(cwd), true, Some(&h), None);
            assert_eq!(spec.cwd.as_deref(), Some(cwd), "{shell}");
            assert_eq!((spec.cols, spec.rows), (80, 24));
        }
    }

    /// The WSL arm reads the injected hook dir, never `hook_dir()` itself:
    /// a failed startup write (`None`) must mean the plain launch.
    #[test]
    fn wsl_uses_only_the_injected_hook_dir() {
        let wsl = ShellChoice::Wsl { distribution: None };
        let (spec, _) = wsl.to_pty_spec(80, 24, None, true, None);
        assert!(spec.args.iter().all(|a| a != "--exec"), "{:?}", spec.args);

        let (spec, _) = wsl.to_pty_spec(80, 24, None, true, Some(Path::new(r"C:\hook")));
        let wrapper = spec.args.last().unwrap().to_string_lossy().into_owned();
        assert!(
            wrapper.contains("ZDOTDIR='/mnt/c/hook/zdotdir'"),
            "{wrapper}"
        );
    }
}
