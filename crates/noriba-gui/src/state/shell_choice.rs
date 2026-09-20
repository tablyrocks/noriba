//! Moved out of `app.rs` in P3 Task 1 so `state::project::TerminalSpec`
//! can reference `ShellChoice` without `noriba-gui`'s library surface
//! depending on the bin-only `app` module.

use std::ffi::OsString;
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
    // Future ShellChoice variants (SSH / cmd / fish / nu) will hook OSC 7
    // through the same mechanism as the existing three: PowerShell adds
    // the injection to its `-Command` string, cmd.exe would use
    // `/K "prompt $E]7;file://%COMPUTERNAME%$P$E\$P$G"` (spike §5.3), and
    // WSL uses the post-spawn ShellInit::SendBytes flow introduced in
    // Task 6. See docs/superpowers/spikes/2026-09-15-cwd-detection.md.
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

/// Shell-agnostic OSC 7 hook installer for WSL. Reads `$BASH_VERSION` /
/// `$ZSH_VERSION` at runtime and installs the right prompt callback.
/// fish / nu aren't detected here — those distros' users see no cwd
/// tracking until v0.4.0 (spec §9).
///
/// Trailing `clear` wipes the visible echo of this installer command
/// (WSL sends it as post-spawn stdin, which readline echoes back onto
/// the screen). Trade-off: WSL's login MOTD (dad joke) is also cleared
/// on every terminal creation.
///
/// Terminated by a bare `\r` (CR), not `\r\n`: POSIX ttys treat CR as
/// the Enter key, and a trailing LF is read as an extra keystroke that
/// fires an empty command and an extra prompt redraw.
const WSL_OSC7_INSTALLER: &str = "\
if [ -n \"$BASH_VERSION\" ]; then \
  _noriba_osc7() { \
    printf '\\e]7;file://%s%s\\e\\\\' \"$HOSTNAME\" \"$PWD\"; \
    if [ \"$PWD\" != \"$_noriba_last_pwd\" ]; then \
      _noriba_last_pwd=\"$PWD\"; \
      _b=\"${PWD##*/}\"; \
      printf '\\e]0;%s\\a' \"${_b:-/}\"; \
    fi; \
  }; \
  case \":$PROMPT_COMMAND:\" in *:_noriba_osc7:*) ;; \
    *) PROMPT_COMMAND=\"_noriba_osc7${PROMPT_COMMAND:+;$PROMPT_COMMAND}\" ;; \
  esac; \
elif [ -n \"$ZSH_VERSION\" ]; then \
  _noriba_osc7() { \
    printf '\\e]7;file://%s%s\\e\\\\' \"$HOST\" \"$PWD\"; \
    if [ \"$PWD\" != \"$_noriba_last_pwd\" ]; then \
      _noriba_last_pwd=\"$PWD\"; \
      _b=\"${PWD##*/}\"; \
      printf '\\e]0;%s\\a' \"${_b:-/}\"; \
    fi; \
  }; \
  autoload -Uz add-zsh-hook 2>/dev/null && add-zsh-hook precmd _noriba_osc7 \
    || precmd_functions+=(_noriba_osc7); \
fi; clear\r";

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
    }
}

impl ShellChoice {
    pub fn from_config(config: &Config) -> Self {
        match config.shell.kind {
            ShellKind::PowerShell5 => ShellChoice::PowerShell5,
            ShellKind::PowerShell7 => ShellChoice::PowerShell7,
            ShellKind::Wsl => ShellChoice::Wsl {
                distribution: config.shell.distribution.clone(),
            },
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
        }
    }

    /// True iff this shell runs inside a WSL distribution. Used by the
    /// v0.3.5 file-drop path to decide whether Windows paths need
    /// translating to `/mnt/<drive>/...` before being sent as input.
    pub fn is_wsl(&self) -> bool {
        matches!(self, ShellChoice::Wsl { .. })
    }

    pub fn to_pty_spec(
        &self,
        cols: u16,
        rows: u16,
        restore_cwd: Option<&Path>,
    ) -> (PtySpec, ShellInit) {
        match self {
            ShellChoice::PowerShell5 => (
                PtySpec {
                    exe: PathBuf::from("powershell.exe"),
                    args: powershell_args(),
                    cols,
                    rows,
                    cwd: restore_cwd.map(Path::to_path_buf),
                },
                ShellInit::None,
            ),
            ShellChoice::PowerShell7 => (
                PtySpec {
                    exe: PathBuf::from("pwsh.exe"),
                    args: powershell_args(),
                    cols,
                    rows,
                    cwd: restore_cwd.map(Path::to_path_buf),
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
                // WSL distros default to UTF-8 locales, so no extra
                // initialisation is needed on that side. The OSC 7 hook is
                // installed separately, via post-spawn ShellInit::SendBytes.
                // `PtySpec.cwd` stays `None` here — it would set the Win32
                // wsl.exe launcher's cwd, not the shell's cwd inside the
                // distro; `--cd` above is the only way to set that.
                (
                    PtySpec {
                        exe: PathBuf::from("wsl.exe"),
                        args,
                        cols,
                        rows,
                        cwd: None,
                    },
                    ShellInit::SendBytes(WSL_OSC7_INSTALLER.as_bytes().to_vec()),
                )
            }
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
pub fn powershell_args() -> Vec<OsString> {
    // Command string executed AFTER $PROFILE. `;` chains three actions:
    //   1. Force UTF-8 on both console encodings (unchanged from v0.3.1).
    //   2. Snapshot whatever `prompt` function the user's $PROFILE ended
    //      up with (oh-my-posh, starship, hand-written function, ...).
    //   3. Wrap it: new `prompt` emits an OSC 7 sequence right before
    //      calling the user's snapshot and returns whatever it returned.
    //
    // OSC 7 payload: `ESC ] 7 ; file://<host><path> ESC \`
    // - host  = [System.Net.Dns]::GetHostName() (lowercased on Windows)
    // - path  = (Get-Location).Path (raw Windows separators; noriba's
    //           OSC 7 parser preserves them verbatim)
    // - [char]27 supplies the raw ESC through the argv boundary without
    //   smuggling literal ESC bytes.
    let command = concat!(
        "[Console]::InputEncoding=[Console]::OutputEncoding=[Text.Encoding]::UTF8; ",
        "$global:_noribaLastPath = ''; ",
        "$noribaOldPrompt = $Function:prompt; ",
        "function prompt { ",
        "$p = (Get-Location).Path; ",
        "$h = [System.Net.Dns]::GetHostName(); ",
        "[Console]::Out.Write(\"$([char]27)]7;file://$h$p$([char]27)\\\"); ",
        "if ($p -ne $global:_noribaLastPath) { ",
        "$global:_noribaLastPath = $p; ",
        "$Host.UI.RawUI.WindowTitle = (Split-Path $p -Leaf); ",
        "} ",
        "& $noribaOldPrompt ",
        "}",
    );
    vec![
        "-NoLogo".into(),
        "-NoExit".into(),
        "-Command".into(),
        command.into(),
    ]
}

#[cfg(test)]
mod wsl_init_bytes_tests {
    use super::*;

    #[test]
    fn powershell_variants_produce_no_init_bytes() {
        let (_, init5) = ShellChoice::PowerShell5.to_pty_spec(80, 24, None);
        let (_, init7) = ShellChoice::PowerShell7.to_pty_spec(80, 24, None);
        assert!(matches!(init5, ShellInit::None));
        assert!(matches!(init7, ShellInit::None));
    }

    #[test]
    fn wsl_variant_produces_shell_agnostic_osc7_init() {
        let (_, init) = ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, None);
        let ShellInit::SendBytes(bytes) = init else {
            panic!("expected SendBytes for WSL");
        };
        let s = std::str::from_utf8(&bytes).unwrap();
        // Both shell hooks must be present so the wrapper works on both bash and zsh.
        assert!(
            s.contains("$BASH_VERSION") && s.contains("PROMPT_COMMAND"),
            "expected bash-specific PROMPT_COMMAND branch; got {s:?}"
        );
        assert!(
            s.contains("$ZSH_VERSION") && s.contains("precmd_functions"),
            "expected zsh-specific precmd_functions branch; got {s:?}"
        );
        assert!(
            s.contains("\\e]7;file://"),
            "expected OSC 7 escape sequence in the printf; got {s:?}"
        );
        // Bare CR (Enter key on a POSIX tty) so the shell executes the
        // installer exactly once. A trailing LF would fire a second
        // empty-command Enter and print a duplicate prompt.
        assert!(s.ends_with('\r'), "expected trailing CR; got {s:?}");
        assert!(
            !s.ends_with("\r\n") && !s.contains('\n'),
            "installer must not carry any LF; got {s:?}"
        );
        // Trailing `clear` hides the readline echo of the installer.
        assert!(
            s.contains("; clear"),
            "expected trailing `clear` command; got {s:?}"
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
        let (spec, _) = ShellChoice::PowerShell5.to_pty_spec(80, 24, Some(cwd));
        assert_eq!(spec.cwd.as_deref(), Some(cwd));
    }

    #[test]
    fn wsl_carries_restore_cwd_as_dashcd_argv_not_ptyspec_cwd() {
        let cwd = Path::new("/home/yoichiro/projects/noriba");
        let (spec, _) = ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, Some(cwd));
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
        let cwd = Path::new("/tmp");
        let (spec, _) = ShellChoice::Wsl {
            distribution: Some("Ubuntu".into()),
        }
        .to_pty_spec(80, 24, Some(cwd));
        let args: Vec<String> = spec
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(&args[..], &["--cd", "/tmp", "-d", "Ubuntu"]);
    }

    #[test]
    fn no_restore_cwd_leaves_ptyspec_and_args_unchanged() {
        let (ps, _) = ShellChoice::PowerShell5.to_pty_spec(80, 24, None);
        assert!(ps.cwd.is_none());
        let (wsl, _) = ShellChoice::Wsl { distribution: None }.to_pty_spec(80, 24, None);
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
        let args = powershell_args();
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
        let args = powershell_args();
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
        let args = powershell_args();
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
        let args = powershell_args();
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
        let args = powershell_args();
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
        let args = powershell_args();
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
