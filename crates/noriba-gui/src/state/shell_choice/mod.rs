//! Moved out of `app.rs` in P3 Task 1 so `state::project::TerminalSpec`
//! can reference `ShellChoice` without `noriba-gui`'s library surface
//! depending on the bin-only `app` module.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use noriba_config::{Config, ShellKind};
use noriba_pty::PtySpec;

use crate::widget_id::NewTerminalShell;

mod login_shell;
pub mod picker;
mod windows_args;

pub use login_shell::{LoginShellFamily, login_shell_family, login_shell_pty_spec};
pub use picker::{
    NewTerminalPlan, PickerShellEntry, ProfilePickerEntry, available_picker_shells,
    new_terminal_plan, new_terminal_plan_with_profiles, profile_picker_entries,
};
pub use windows_args::{PS_UTF8_CONSOLE, powershell_agent_args, powershell_args};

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

    /// The picker-level kind of this shell (what `last_spawned_shell`
    /// records): the distro name is dropped, see `from_new_shell`.
    pub fn to_new_shell(&self) -> NewTerminalShell {
        match self {
            ShellChoice::PowerShell5 => NewTerminalShell::Ps5,
            ShellChoice::PowerShell7 => NewTerminalShell::Ps7,
            ShellChoice::Wsl { .. } => NewTerminalShell::Wsl,
            ShellChoice::LoginShell => NewTerminalShell::LoginShell,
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
    /// `-Command` and ignores `hook_dir`. `lang` (v0.5.0-mac.6) is the `LANG`
    /// for a login shell (`App::lang`); PowerShell and WSL ignore it.
    pub fn to_pty_spec(
        &self,
        cols: u16,
        rows: u16,
        restore_cwd: Option<&Path>,
        integration_enabled: bool,
        hook_dir: Option<&Path>,
        lang: Option<&str>,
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
                    lang,
                ),
                ShellInit::None,
            ),
        }
    }
}

#[cfg(test)]
mod tests;
