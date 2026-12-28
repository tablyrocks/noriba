//! Shell integration hook scripts embedded at build time (v0.4.6;
//! v0.5.0-mac.5a layout).
//!
//! OSC 7 (cwd tracking, v0.3.2) and OSC 133 (session status, v0.4.6)
//! share the same prompt hook in each shell, so both live in a single
//! script per shell family.
//!
//! PowerShell gets its script inline through `-Command`. The bash / zsh
//! scripts are materialised on disk at App startup under
//! `<data_local_dir>/noriba/shell-integration/`:
//! `%LOCALAPPDATA%\noriba\shell-integration\` on Windows (for WSL), and
//! `~/Library/Application Support/noriba/shell-integration/` on macOS.
//!
//! ```text
//! shell-integration/
//!   bash-rcfile.sh          bash --rcfile target (WSL; macOS with NORIBA_BASH_LOGIN=1)
//!   noriba-integration.zsh  zsh hooks, sourced by the shim below
//!   zdotdir/.zshenv         ZDOTDIR shim: restores the user's ZDOTDIR, then
//!                           sources the user's .zshenv and the hooks
//! ```
//!
//! zsh is started with `ZDOTDIR=<shell-integration>/zdotdir` (kitty /
//! Ghostty style), so the user's own startup order (.zshenv → .zprofile →
//! .zshrc → .zlogin) is untouched. None of this ever types into the
//! interactive prompt, so nothing reaches the shell history. The pre-mac.5a
//! `%LOCALAPPDATA%\noriba\wsl-hook\` directory is no longer written; a
//! leftover copy is harmless and deliberately not deleted.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const PS_INTEGRATION: &str = include_str!("./powershell.ps1");
pub const BASH_RCFILE: &str = include_str!("./bash-rcfile.sh");
pub const ZSH_INTEGRATION: &str = include_str!("./noriba-integration.zsh");
pub const ZDOTDIR_ZSHENV: &str = include_str!("./zdotdir/.zshenv");
/// WSL's `noriba-cli` command (a POSIX sh script), installed as
/// `<hook>/bin/noriba-cli` and put on PATH by [`wsl_sh_c_wrapper`].
pub const WSL_NORIBA_CLI: &str = include_str!("./bin/noriba-cli");

/// Pure resolver for the hook directory: `<base>/noriba/shell-integration`.
/// `None` when the platform directory is unknown, so callers skip
/// installing hooks instead of panicking.
pub fn hook_dir_from(base: Option<PathBuf>) -> Option<PathBuf> {
    Some(base?.join("noriba").join("shell-integration"))
}

/// `<data_local_dir>/noriba/shell-integration` — `%LOCALAPPDATA%` on
/// Windows (FOLDERID_LocalAppData), `~/Library/Application Support` on
/// macOS, or the dev profile's `local` folder (`noriba_config::paths::data_local_dir`).
pub fn hook_dir() -> Option<PathBuf> {
    hook_dir_from(noriba_config::paths::data_local_dir())
}

/// Translate a Windows path to its WSL2 `/mnt/<drive>/...` equivalent.
///
/// Returns `None` for UNC paths (`\\wsl$\Ubuntu\...`, `\\server\share\...`)
/// and paths whose drive is not a single ASCII letter — those cannot be
/// represented under the default `/mnt` mount scheme, and the caller should
/// treat that as a fatal precondition failure rather than a fallback.
///
/// Drive letter is lowercased to match WSL2's default `automount` layout.
/// Backslashes are converted to forward slashes; existing forward slashes
/// (mixed-form Rust `Path` display) survive unchanged.
pub fn wsl_path_from_win(p: &Path) -> Option<String> {
    let s = p.to_str()?;
    let (drive, rest) = s.split_once(':')?;
    let mut chars = drive.chars();
    let letter = chars.next()?;
    if chars.next().is_some() || !letter.is_ascii_alphabetic() {
        return None;
    }
    let letter = letter.to_ascii_lowercase();
    let rest = rest.trim_start_matches(['\\', '/']).replace('\\', "/");
    Some(format!("/mnt/{letter}/{rest}"))
}

/// Write `content` to `path` only when the file's current bytes differ
/// (or the file does not exist). Creates the parent directory as needed.
/// Idempotent: repeat calls with identical `content` neither rewrite the
/// file nor bump its mtime.
fn write_if_changed(path: &Path, content: &[u8]) -> io::Result<()> {
    if let Ok(existing) = fs::read(path)
        && existing == content
    {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

/// Delete `path` if it exists; a missing file is not an error.
fn remove_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Materialise the bash rcfile, the zsh hooks and the zsh ZDOTDIR shim
/// under [`hook_dir`]. Idempotent — safe to call on every App startup.
///
/// Returns `Ok(())` on success or when `hook_dir()` is `None` (no data
/// dir — the caller can decide to log and continue). I/O errors during
/// write are surfaced.
pub fn write_hook_files() -> io::Result<()> {
    let Some(dir) = hook_dir() else {
        return Ok(());
    };
    write_hook_files_to(&dir)
}

/// Same as [`write_hook_files`] but writes under a caller-supplied
/// directory. Exposed for tests that must not touch the real data dir.
///
/// The embedded scripts are normalised to LF line endings before writing
/// (defence in depth against a `git config core.autocrlf=true` checkout
/// or an editor that saved CRLF into the source file), because bash/zsh
/// treat `\r` inside quoted strings as an ordinary character and the
/// OSC hooks would emit malformed escape sequences. The zsh hooks are
/// written before the shim that sources them. A stale v0.4.6
/// `zdotdir/.zshrc` (a noriba artefact) is deleted.
pub fn write_hook_files_to(dir: &Path) -> io::Result<()> {
    let lf = |s: &str| s.replace("\r\n", "\n");
    write_if_changed(&dir.join("bash-rcfile.sh"), lf(BASH_RCFILE).as_bytes())?;
    write_if_changed(
        &dir.join("noriba-integration.zsh"),
        lf(ZSH_INTEGRATION).as_bytes(),
    )?;
    let zdotdir = dir.join("zdotdir");
    write_if_changed(&zdotdir.join(".zshenv"), lf(ZDOTDIR_ZSHENV).as_bytes())?;
    remove_if_exists(&zdotdir.join(".zshrc"))?;
    let cli = dir.join("bin").join("noriba-cli");
    write_if_changed(&cli, lf(WSL_NORIBA_CLI).as_bytes())?;
    // WSL sees /mnt/<drive> files as executable already; a unix host (the
    // macOS tests run the script) needs the bit.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&cli, fs::Permissions::from_mode(0o755))?;
    }
    Ok(())
}

/// Startup entry point shared by both OSes: when integration is on,
/// write the hook files under [`hook_dir`] and return that directory for
/// `App.hook_dir`. `None` (integration off, no data dir, or a write
/// failure, which is logged) makes every spawn fall back to the plain
/// launch instead of failing startup.
pub fn install_hook_files(integration_enabled: bool) -> Option<PathBuf> {
    install_hook_files_at(integration_enabled, hook_dir())
}

/// `dir` only when the hook files a launch needs are still on disk. The
/// files are written once at startup; if the directory is deleted while
/// noriba runs, a spawn pointing `ZDOTDIR` / `--rcfile` at it would give a
/// bare shell (no user startup files, no PATH), so callers fall back to the
/// plain login launch instead.
pub fn hook_dir_if_complete(dir: Option<&Path>) -> Option<&Path> {
    dir.filter(|d| d.join("zdotdir/.zshenv").is_file() && d.join("bash-rcfile.sh").is_file())
}

/// [`install_hook_files`] against an explicit directory (tests).
pub fn install_hook_files_at(integration_enabled: bool, dir: Option<PathBuf>) -> Option<PathBuf> {
    if !integration_enabled {
        return None;
    }
    let dir = dir?;
    match write_hook_files_to(&dir) {
        Ok(()) => Some(dir),
        Err(e) => {
            tracing::warn!(
                target: "noriba",
                dir = %dir.display(),
                "shell integration hook file write failed; launching shells without integration: {e:?}"
            );
            None
        }
    }
}

/// Build the `sh -c` wrapper body used as the argument after
/// `wsl.exe --exec sh -c ...`. The wrapper probes the caller's login
/// shell and dispatches to `bash --rcfile <hook>` or `zsh` under
/// `ZDOTDIR=<hook>`; for shells we do not integrate with (fish,
/// nushell, dash, …) it prints a one-line warning to stderr and execs
/// the login shell interactively.
///
/// It first appends `<hook>/bin` (the `noriba-cli` script) to the end of
/// `PATH`, so every shell it execs, and the agents those shells start,
/// can run `noriba-cli`.
///
/// The zsh arm points `ZDOTDIR` at noriba's `.zshenv` shim, forwarding any
/// ZDOTDIR the distro environment already has as `NORIBA_USER_ZDOTDIR`.
/// The shim restores it and sources the user's `.zshenv` (which the
/// pre-mac.5a `.zshrc`-only hook never read), then zsh reads `.zshrc` as
/// usual.
///
/// `hook_dir` is a **Windows** path; this function converts it to the
/// WSL `/mnt/<drive>/...` form internally via [`wsl_path_from_win`].
/// Returns `None` when the path cannot be represented (UNC, no drive
/// letter, etc.) — the caller must then fall back to the no-integration
/// launch path.
///
/// Both hook paths are wrapped in single quotes; Windows usernames can
/// contain spaces but not single quotes (Win32 account name rules),
/// so no additional escaping is required.
pub fn wsl_sh_c_wrapper(hook_dir: &Path) -> Option<String> {
    let (path_export, dispatch) = wsl_wrapper_parts(hook_dir)?;
    Some(format!("{path_export}{dispatch}"))
}

/// The [`wsl_sh_c_wrapper`] body for a tab that runs `command_line` (an
/// already quoted POSIX command, `noriba-cli terminal open -- <cmd>`): the
/// PATH export comes first so the command can run `noriba-cli`; then,
/// unless `close_on_exit`, the wrapper's own dispatch replaces the exited
/// command with the integrated interactive shell (OSC 133 / OSC 7 hooks).
/// `None` exactly when [`wsl_sh_c_wrapper`] is `None`.
pub fn wsl_sh_c_command_wrapper(
    hook_dir: &Path,
    command_line: &str,
    close_on_exit: bool,
) -> Option<String> {
    let (path_export, dispatch) = wsl_wrapper_parts(hook_dir)?;
    Some(if close_on_exit {
        format!("{path_export}{command_line}")
    } else {
        format!("{path_export}( {command_line} ) || true; {dispatch}")
    })
}

/// The two halves of [`wsl_sh_c_wrapper`]: the PATH export (ending in
/// `"; "`) and the login-shell dispatch.
fn wsl_wrapper_parts(hook_dir: &Path) -> Option<(String, String)> {
    let wsl_hook_dir = wsl_path_from_win(hook_dir)?;
    let bash_path = format!("{wsl_hook_dir}/bash-rcfile.sh");
    let zdotdir_path = format!("{wsl_hook_dir}/zdotdir");
    // `noriba-cli` as a real command for every shell and the agents they
    // start (non-interactive shells read no hooks), last on PATH.
    let bin_path = format!("{wsl_hook_dir}/bin");
    let path_export = format!("export PATH=\"$PATH\":'{bin_path}'; ");
    Some((
        path_export,
        format!(
            "SHELL_PATH=\"${{SHELL:-$(getent passwd \"$USER\" 2>/dev/null | cut -d: -f7)}}\"; \
         case \"$SHELL_PATH\" in \
         */bash) exec bash --rcfile '{bash_path}' -i ;; \
         */zsh) [ -n \"${{ZDOTDIR+x}}\" ] && export NORIBA_USER_ZDOTDIR=\"$ZDOTDIR\"; export ZDOTDIR='{zdotdir_path}'; exec zsh -i ;; \
         *) printf 'noriba: shell integration not supported for %s; running plain shell\\n' \"${{SHELL_PATH##*/}}\" >&2; exec \"${{SHELL_PATH:-/bin/sh}}\" -i ;; \
         esac"
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    // --- wsl_path_from_win ---

    #[test]
    fn wsl_path_from_win_translates_windows_drive_letter() {
        assert_eq!(
            wsl_path_from_win(Path::new(r"C:\Users\foo")).as_deref(),
            Some("/mnt/c/Users/foo")
        );
    }

    #[test]
    fn wsl_path_from_win_lowercases_drive_letter() {
        assert_eq!(
            wsl_path_from_win(Path::new(r"D:\Foo Bar\baz")).as_deref(),
            Some("/mnt/d/Foo Bar/baz")
        );
    }

    #[test]
    fn wsl_path_from_win_handles_drive_root() {
        assert_eq!(
            wsl_path_from_win(Path::new(r"C:\")).as_deref(),
            Some("/mnt/c/")
        );
    }

    #[test]
    fn wsl_path_from_win_rejects_unc_wsl_dollar() {
        assert_eq!(
            wsl_path_from_win(Path::new(r"\\wsl$\Ubuntu\home\user")),
            None
        );
    }

    #[test]
    fn wsl_path_from_win_rejects_unc_server_share() {
        assert_eq!(wsl_path_from_win(Path::new(r"\\server\share\dir")), None);
    }

    #[test]
    fn wsl_path_from_win_rejects_relative_path() {
        assert_eq!(wsl_path_from_win(Path::new("relative/path")), None);
    }

    #[test]
    fn wsl_path_from_win_rejects_multi_char_drive() {
        // `CC:\foo` — two-char "drive" is not a real Windows path shape,
        // but the guard rejects it explicitly rather than silently
        // producing `/mnt/cc/foo`.
        assert_eq!(wsl_path_from_win(Path::new(r"CC:\foo")), None);
    }

    #[test]
    fn wsl_path_from_win_rejects_non_ascii_drive() {
        // Cyrillic capital ES — same shape as C but different codepoint.
        assert_eq!(wsl_path_from_win(Path::new("С:\\foo")), None);
    }

    #[test]
    fn hook_dir_if_complete_requires_the_written_files() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert_eq!(hook_dir_if_complete(None), None);
        assert_eq!(hook_dir_if_complete(Some(tmp.path())), None, "empty dir");
        write_hook_files_to(tmp.path()).unwrap();
        assert_eq!(hook_dir_if_complete(Some(tmp.path())), Some(tmp.path()));
        std::fs::remove_file(tmp.path().join("zdotdir/.zshenv")).unwrap();
        assert_eq!(hook_dir_if_complete(Some(tmp.path())), None, "shim gone");
    }

    // --- hook_dir ---

    #[test]
    fn hook_dir_from_joins_noriba_shell_integration() {
        let base = PathBuf::from("base");
        assert_eq!(
            hook_dir_from(Some(base.clone())),
            Some(base.join("noriba").join("shell-integration"))
        );
    }

    #[test]
    #[cfg(target_os = "windows")]
    fn hook_dir_from_matches_the_localappdata_layout() {
        assert_eq!(
            hook_dir_from(Some(PathBuf::from(r"C:\Users\test\AppData\Local"))),
            Some(PathBuf::from(
                r"C:\Users\test\AppData\Local\noriba\shell-integration"
            ))
        );
    }

    #[test]
    fn hook_dir_from_none_when_base_unknown() {
        assert_eq!(hook_dir_from(None), None);
    }

    /// spec §1-2: macOS hooks live next to settings / workspace under
    /// `~/Library/Application Support/noriba/`.
    #[cfg(target_os = "macos")]
    #[test]
    fn hook_dir_is_under_application_support_on_macos() {
        let dir = hook_dir().expect("macOS always has a data_local_dir");
        assert!(
            dir.ends_with("Library/Application Support/noriba/shell-integration"),
            "got {dir:?}"
        );
    }

    // --- wsl_sh_c_wrapper ---

    #[test]
    fn wsl_sh_c_wrapper_contains_bash_and_zsh_arms() {
        let dir = Path::new(r"C:\Users\yoichiro\AppData\Local\noriba\shell-integration");
        let w = wsl_sh_c_wrapper(dir).expect("wrapper must translate the path");
        assert!(w.contains("case \"$SHELL_PATH\""));
        assert!(w.contains("*/bash)"));
        assert!(w.contains("*/zsh)"));
        assert!(w.contains(
            "--rcfile '/mnt/c/Users/yoichiro/AppData/Local/noriba/shell-integration/bash-rcfile.sh'"
        ));
        assert!(w.contains(
            "ZDOTDIR='/mnt/c/Users/yoichiro/AppData/Local/noriba/shell-integration/zdotdir'"
        ));
        assert!(w.contains("shell integration not supported"));
        assert!(w.contains(">&2"));
    }

    /// `terminal open -- <cmd>` on WSL: the command runs after the PATH
    /// export and, unless the tab closes on exit, before the very dispatch
    /// a plain launch uses.
    #[test]
    fn wsl_sh_c_command_wrapper_wraps_the_command_in_the_plain_wrapper() {
        let dir = Path::new(r"C:\Users\yoichiro\AppData\Local\noriba\shell-integration");
        let plain = wsl_sh_c_wrapper(dir).unwrap();
        let export = "export PATH=\"$PATH\":'/mnt/c/Users/yoichiro/AppData/Local/noriba/shell-integration/bin'; ";
        let dispatch = plain
            .strip_prefix(export)
            .expect("plain wrapper starts with the export");
        assert_eq!(
            wsl_sh_c_command_wrapper(dir, "'make' 'it'", false).unwrap(),
            format!("{export}( 'make' 'it' ) || true; {dispatch}")
        );
        assert_eq!(
            wsl_sh_c_command_wrapper(dir, "'make'", true).unwrap(),
            format!("{export}'make'")
        );
        assert!(wsl_sh_c_command_wrapper(Path::new(r"\\wsl$\Ubuntu\hook"), "'x'", false).is_none());
    }

    #[test]
    fn wsl_sh_c_wrapper_returns_none_for_unc_path() {
        assert!(wsl_sh_c_wrapper(Path::new(r"\\wsl$\Ubuntu\hook")).is_none());
    }

    #[test]
    fn wsl_sh_c_wrapper_uses_shell_env_before_getent() {
        let dir = Path::new(r"C:\hook");
        let w = wsl_sh_c_wrapper(dir).unwrap();
        assert!(w.contains("${SHELL:-$(getent passwd"));
    }

    // --- BASH_RCFILE content ---

    fn pos(src: &str, needle: &str) -> usize {
        src.find(needle)
            .unwrap_or_else(|| panic!("expected {needle:?} in script"))
    }

    /// WSL's `noriba-cli` is a real executable on PATH, not a shell
    /// function: agents (Claude Code, Codex, ...) run commands in
    /// non-interactive shells that never read the hooks. The script runs
    /// the exe noriba passes in NORIBA_CLI (WSL `appendWindowsPath=false`
    /// hides the Windows PATH), else `noriba-cli.exe` on PATH, and passes
    /// the distro name.
    #[test]
    fn the_wsl_noriba_cli_script_prefers_noriba_cli_then_the_exe_on_path() {
        let s = WSL_NORIBA_CLI;
        assert!(s.starts_with("#!/bin/sh\n"), "{s}");
        assert!(pos(s, "$NORIBA_CLI") < pos(s, "command -v noriba-cli.exe"));
        assert!(s.contains("WSL_DISTRO_NAME"), "{s}");
        for hook in [BASH_RCFILE, ZSH_INTEGRATION] {
            assert!(!hook.contains("noriba-cli()"), "no shell function any more");
        }
    }

    /// #442: a terminal stdin is replaced by /dev/null (WSL would wait for
    /// an answer to its cursor position query otherwise), the exe is told
    /// through NORIBA_CLI_STDIN_TTY, and a `-` argument keeps the terminal.
    #[test]
    fn the_wsl_noriba_cli_script_replaces_a_terminal_stdin() {
        let s = WSL_NORIBA_CLI;
        let test = pos(s, "[ -t 0 ]");
        let redirected = pos(s, "</dev/null");
        assert!(test < redirected, "{s}");
        assert!(pos(s, "\"$arg\" = \"-\"") < redirected, "{s}");
        let line = s[..redirected].rsplit('\n').next().unwrap();
        assert!(line.contains("NORIBA_CLI_STDIN_TTY=1"), "{line}");
        assert!(
            line.contains("WSL_DISTRO_NAME:NORIBA_CLI_STDIN_TTY"),
            "{line}"
        );
        assert!(line.contains("\"$exe\" \"$@\""), "{line}");
        // The other path still runs the exe with the caller's stdin.
        assert!(s[redirected..].contains(" \"$exe\" \"$@\"\n"), "{s}");
    }

    /// #444: the script keeps the exe's exit code, and on a failure probes whether a Windows program can start
    /// at all before it prints the sandbox hint, the same line the exe prints.
    #[test]
    fn the_wsl_noriba_cli_script_prints_the_sandbox_hint_only_after_a_failed_probe() {
        let s = WSL_NORIBA_CLI;
        assert!(!s.contains("exec "), "the script must outlive the exe: {s}");
        let code = pos(s, "code=$?");
        let probe = pos(s, "\"$exe\" --version >/dev/null 2>&1 </dev/null");
        let hint = pos(s, noriba_viewer::protocol::SANDBOX_HINT);
        assert!(code < probe && probe < hint, "{s}");
        let line = s[..probe].rsplit('\n').next().unwrap();
        assert!(line.contains("[ \"$code\" -ne 0 ]"), "{line}");
        assert!(s.trim_end().ends_with("exit \"$code\""), "{s}");
    }

    /// The wrapper appends the script's folder at the END of PATH, so a
    /// user's own `noriba-cli` earlier on PATH still wins (spec R8), and
    /// every shell it execs (and their children) inherits it.
    #[test]
    fn wsl_sh_c_wrapper_appends_the_cli_folder_to_path() {
        let dir = Path::new(r"C:\Users\yoichiro\AppData\Local\noriba\shell-integration");
        let w = wsl_sh_c_wrapper(dir).unwrap();
        assert!(
            w.starts_with(
                "export PATH=\"$PATH\":'/mnt/c/Users/yoichiro/AppData/Local/noriba/shell-integration/bin'; "
            ),
            "{w}"
        );
    }

    #[test]
    fn bash_rcfile_sources_user_bashrc_before_installing_hooks() {
        // The `. "$HOME/.bashrc"` call must come before the OSC 133 A/B
        // PS1 wrap so a user's PS1 tweaks are preserved and only then
        // wrapped with the FTCS marks.
        let src = BASH_RCFILE;
        assert!(pos(src, ". \"$HOME/.bashrc\"") < pos(src, "133;A"));
    }

    /// spec §1-4: NORIBA_BASH_LOGIN=1 replays bash's login order —
    /// /etc/profile, then the first readable of ~/.bash_profile,
    /// ~/.bash_login, ~/.profile — and never ~/.bashrc directly.
    #[test]
    fn bash_rcfile_login_branch_replays_bash_login_order() {
        let src = BASH_RCFILE;
        let branch = pos(src, "if [ \"$NORIBA_BASH_LOGIN\" = 1 ]; then");
        let unset = pos(src, "unset NORIBA_BASH_LOGIN");
        let etc = pos(src, ". /etc/profile");
        let profile = pos(src, ". \"$HOME/.bash_profile\"");
        let login = pos(src, ". \"$HOME/.bash_login\"");
        let dot_profile = pos(src, ". \"$HOME/.profile\"");
        let bashrc = pos(src, ". \"$HOME/.bashrc\"");
        assert!(branch < unset && unset < etc && etc < profile);
        assert!(profile < login && login < dot_profile && dot_profile < bashrc);
        assert!(
            src.contains("elif [ -r \"$HOME/.bash_login\" ]")
                && src.contains("elif [ -r \"$HOME/.profile\" ]"),
            "only the first existing login file may be sourced"
        );
    }

    #[test]
    fn bash_rcfile_installs_osc7_and_osc133_hooks() {
        let src = BASH_RCFILE;
        assert!(src.contains(r"\e]7;file://"), "OSC 7 emit missing");
        assert!(src.contains(r"\e]133;E"), "OSC 133 E emit missing");
        assert!(src.contains(r"\e]133;C"), "OSC 133 C emit missing");
        assert!(src.contains(r"\e]133;D"), "OSC 133 D emit missing");
        assert!(
            src.contains("PROMPT_COMMAND"),
            "PROMPT_COMMAND install missing"
        );
        assert!(
            src.contains("trap '_noriba_bash_preexec' DEBUG"),
            "DEBUG trap missing"
        );
    }

    /// The DEBUG trap must ignore PROMPT_COMMAND's own entries (the
    /// v0.4.6 script emitted a spurious C / D pair on every prompt).
    #[test]
    fn bash_rcfile_debug_trap_only_counts_the_first_command_after_a_prompt() {
        let src = BASH_RCFILE;
        assert!(src.contains("_noriba_bash_prompt_ready()"));
        assert!(src.contains("[ -n \"$_noriba_at_prompt\" ] || return 0"));
        assert!(src.contains("[ -n \"$COMP_LINE\" ] && return 0"));
        assert!(src.contains("_noriba_bash_precmd*) return 0 ;;"));
        // precmd first, prompt_ready last, newline-separated.
        assert!(src.contains("PROMPT_COMMAND=\"_noriba_bash_precmd${PROMPT_COMMAND:+\n$PROMPT_COMMAND}\n_noriba_bash_prompt_ready\""));
    }

    // --- ZDOTDIR_ZSHENV (shim) content ---

    /// spec §1-3: remember the hook dir, restore the user's ZDOTDIR, and
    /// only then source the user's .zshenv; hooks load for interactive
    /// shells only.
    #[test]
    fn zshenv_shim_restores_zdotdir_before_sourcing_user_zshenv() {
        let src = ZDOTDIR_ZSHENV;
        let remember = pos(src, "_noriba_dir=\"${ZDOTDIR:h}\"");
        let user = pos(src, "export ZDOTDIR=\"$NORIBA_USER_ZDOTDIR\"");
        let unset_user = pos(src, "unset NORIBA_USER_ZDOTDIR");
        let unset = pos(src, "unset ZDOTDIR");
        let source = pos(src, "source \"${ZDOTDIR:-$HOME}/.zshenv\"");
        assert!(remember < user && user < unset_user && unset_user < unset);
        assert!(unset < source);
        let interactive = pos(src, "[[ -o interactive");
        assert!(source < interactive);
        assert!(src.contains("\"$_noriba_dir/noriba-integration.zsh\""));
    }

    // --- ZSH_INTEGRATION content ---

    #[test]
    fn zsh_integration_installs_osc7_and_osc133_hooks() {
        let src = ZSH_INTEGRATION;
        assert!(src.contains(r"\e]7;file://"), "OSC 7 emit missing");
        assert!(src.contains(r"\e]133;E"), "OSC 133 E emit missing");
        assert!(src.contains(r"\e]133;C"), "OSC 133 C emit missing");
        assert!(src.contains(r"\e]133;D"), "OSC 133 D emit missing");
        assert!(src.contains("add-zsh-hook preexec _noriba_preexec"));
    }

    /// Drafter note in the plan: `_noriba_precmd` first, the PS1 marker
    /// kept last, and a zle line-init fallback for the first prompt.
    #[test]
    fn zsh_integration_keeps_the_ps1_marker_hook_last() {
        let src = ZSH_INTEGRATION;
        let first = pos(src, "add-zsh-hook precmd _noriba_precmd\n");
        let mark = pos(src, "add-zsh-hook precmd _noriba_precmd_mark\n");
        assert!(first < mark);
        assert!(src.contains(
            "precmd_functions=(${precmd_functions:#_noriba_precmd_mark} _noriba_precmd_mark)"
        ));
        assert!(src.contains("add-zle-hook-widget line-init _noriba_line_init"));
    }

    // --- spec §1-6: OSC 7 percent-encode ---

    #[test]
    fn both_shells_percent_encode_osc7_bytewise() {
        for src in [BASH_RCFILE, ZSH_INTEGRATION] {
            assert!(src.contains("_noriba_urlencode \"$PWD\""));
            assert!(
                src.contains("local LC_ALL=C"),
                "byte-wise loop needs LC_ALL=C"
            );
            assert!(src.contains("[A-Za-z0-9/._~-]"));
            assert!(src.contains("'%%%02X'"), "upper-case %XX");
        }
    }

    // --- issue #93: $HOME announced via OSC 133 P ---

    #[test]
    fn both_shells_emit_home_property_once() {
        for src in [BASH_RCFILE, ZSH_INTEGRATION] {
            assert!(
                src.contains(r"\e]133;P;home="),
                "OSC 133 P home emit missing"
            );
            assert!(src.contains("_noriba_saw_home"), "home must be sent once");
            assert!(src.contains("_noriba_urlencode \"$HOME\""));
        }
    }

    // --- write_hook_files_to ---
    //
    // Tested through `write_hook_files_to(dir)` rather than the top-level
    // `write_hook_files()` so no test touches the real data dir.

    fn unique_tempdir(tag: &str) -> PathBuf {
        // Nanosecond timestamp keeps parallel test threads on distinct
        // paths even when std::process::id() is identical.
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("noriba-{tag}-{stamp}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn hook_files(dir: &Path) -> [PathBuf; 3] {
        [
            dir.join("bash-rcfile.sh"),
            dir.join("noriba-integration.zsh"),
            dir.join("zdotdir").join(".zshenv"),
        ]
    }

    #[test]
    fn write_hook_files_writes_all_three_scripts() {
        let tmp = unique_tempdir("hook-write");
        write_hook_files_to(&tmp).expect("write");
        let [bash, zsh, zshenv] = hook_files(&tmp);
        assert_eq!(
            fs::read_to_string(bash).unwrap(),
            BASH_RCFILE.replace("\r\n", "\n")
        );
        assert_eq!(
            fs::read_to_string(zsh).unwrap(),
            ZSH_INTEGRATION.replace("\r\n", "\n")
        );
        assert_eq!(
            fs::read_to_string(zshenv).unwrap(),
            ZDOTDIR_ZSHENV.replace("\r\n", "\n")
        );
        assert_eq!(
            fs::read_to_string(tmp.join("bin").join("noriba-cli")).unwrap(),
            WSL_NORIBA_CLI.replace("\r\n", "\n")
        );
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn install_hook_files_at_leaves_a_legacy_wsl_hook_dir_alone() {
        let base = unique_tempdir("hook-legacy");
        // The pre-mac.5a location sits next to the new one under `noriba/`.
        let legacy = base.join("noriba").join("wsl-hook");
        fs::create_dir_all(legacy.join("zdotdir")).unwrap();
        fs::write(
            legacy.join("bash-rcfile.sh"),
            b"old bash
",
        )
        .unwrap();
        fs::write(
            legacy.join("zdotdir").join(".zshrc"),
            b"old zsh
",
        )
        .unwrap();

        let dir = install_hook_files_at(true, hook_dir_from(Some(base.clone())))
            .expect("hook files are written");
        assert!(dir.join("zdotdir").join(".zshenv").is_file());

        assert_eq!(
            fs::read(legacy.join("bash-rcfile.sh")).unwrap(),
            b"old bash
"
        );
        assert_eq!(
            fs::read(legacy.join("zdotdir").join(".zshrc")).unwrap(),
            b"old zsh
"
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn write_hook_files_is_idempotent() {
        let tmp = unique_tempdir("hook-idempotent");
        write_hook_files_to(&tmp).expect("first write");
        let mtimes1: Vec<_> = hook_files(&tmp)
            .iter()
            .map(|p| fs::metadata(p).unwrap().modified().unwrap())
            .collect();

        std::thread::sleep(std::time::Duration::from_millis(50));
        write_hook_files_to(&tmp).expect("second write");
        let mtimes2: Vec<_> = hook_files(&tmp)
            .iter()
            .map(|p| fs::metadata(p).unwrap().modified().unwrap())
            .collect();
        assert_eq!(
            mtimes1, mtimes2,
            "idempotent call must not rewrite the files"
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn write_hook_files_restores_after_manual_edit() {
        let tmp = unique_tempdir("hook-restore");
        write_hook_files_to(&tmp).expect("initial write");
        let [bash, zsh, _] = hook_files(&tmp);
        fs::write(&bash, b"tampered\n").unwrap();
        fs::write(&zsh, b"tampered\n").unwrap();

        write_hook_files_to(&tmp).expect("re-write");
        assert!(
            fs::read_to_string(&bash)
                .unwrap()
                .contains("_noriba_bash_precmd")
        );
        assert!(fs::read_to_string(&zsh).unwrap().contains("_noriba_precmd"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn write_hook_files_normalises_crlf() {
        // Even if the source came out as CRLF (autocrlf checkout), the
        // materialised files must be LF-only so bash/zsh don't get \r
        // inside quoted OSC escape sequences.
        let tmp = unique_tempdir("hook-crlf");
        write_hook_files_to(&tmp).expect("write");
        for path in hook_files(&tmp) {
            let bytes = fs::read(&path).unwrap();
            assert!(!bytes.contains(&b'\r'), "{path:?} must not contain CR");
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    /// spec §1-2: the v0.4.6 `zdotdir/.zshrc` is a noriba artefact; the
    /// writer deletes it so a stale copy can never shadow the shim design.
    #[test]
    fn write_hook_files_deletes_stale_zdotdir_zshrc() {
        let tmp = unique_tempdir("hook-stale-zshrc");
        let stale = tmp.join("zdotdir").join(".zshrc");
        fs::create_dir_all(stale.parent().unwrap()).unwrap();
        fs::write(&stale, b"# old noriba hook\n").unwrap();

        write_hook_files_to(&tmp).expect("write");
        assert!(!stale.exists(), "stale zdotdir/.zshrc must be removed");
        // And a second run (nothing to delete) still succeeds.
        write_hook_files_to(&tmp).expect("write again");

        let _ = fs::remove_dir_all(&tmp);
    }

    // --- install_hook_files_at ---

    #[test]
    fn install_hook_files_at_returns_the_dir_after_writing() {
        let tmp = unique_tempdir("hook-install");
        assert_eq!(
            install_hook_files_at(true, Some(tmp.clone())),
            Some(tmp.clone())
        );
        assert!(tmp.join("zdotdir").join(".zshenv").exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn install_hook_files_at_writes_nothing_when_integration_is_off() {
        let tmp = unique_tempdir("hook-install-off");
        let dir = tmp.join("hooks");
        assert_eq!(install_hook_files_at(false, Some(dir.clone())), None);
        assert!(!dir.exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn install_hook_files_at_is_none_without_a_data_dir() {
        assert_eq!(install_hook_files_at(true, None), None);
    }

    /// A write failure degrades to "no integration" instead of failing boot.
    #[test]
    fn install_hook_files_at_is_none_when_the_write_fails() {
        let tmp = unique_tempdir("hook-install-fail");
        let file = tmp.join("not-a-dir");
        fs::write(&file, b"x").unwrap();
        assert_eq!(install_hook_files_at(true, Some(file.join("hooks"))), None);
        let _ = fs::remove_dir_all(&tmp);
    }

    /// spec §1-3: WSL zsh forwards the user's ZDOTDIR to the shim.
    #[test]
    fn wsl_sh_c_wrapper_forwards_the_users_zdotdir_to_the_shim() {
        let dir = Path::new(r"C:\Users\yoichiro\AppData\Local\noriba\shell-integration");
        let w = wsl_sh_c_wrapper(dir).unwrap();
        assert!(
            w.contains(
                "*/zsh) [ -n \"${ZDOTDIR+x}\" ] && export NORIBA_USER_ZDOTDIR=\"$ZDOTDIR\"; \
                 export ZDOTDIR='/mnt/c/Users/yoichiro/AppData/Local/noriba/shell-integration/zdotdir'; \
                 exec zsh -i ;;"
            ),
            "{w}"
        );
    }
}
