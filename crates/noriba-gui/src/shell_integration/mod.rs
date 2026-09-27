//! v0.4.6: shell integration hook scripts embedded at build time.
//!
//! OSC 7 (cwd tracking, v0.3.2) and OSC 133 (session status, v0.4.6)
//! share the same prompt hook in each shell, so both live in a single
//! script per shell family.
//!
//! WSL side uses the rcfile / ZDOTDIR delivery path (2026-09-23 revision):
//! the two scripts below are materialised under
//! `%LOCALAPPDATA%\noriba\wsl-hook\` at App startup, then referenced from
//! a `wsl.exe --exec sh -c '<wrapper>'` launcher that dispatches to
//! `bash --rcfile ...` or `zsh` with `ZDOTDIR=...` based on the login
//! shell probe. This replaces v0.4.6's initial post-spawn `SendBytes`
//! flow so the installer never enters the shell's history and never
//! echoes at the prompt.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const PS_INTEGRATION: &str = include_str!("./powershell.ps1");
pub const BASH_RCFILE: &str = include_str!("./bash-rcfile.sh");
pub const ZDOTDIR_ZSHRC: &str = include_str!("./zdotdir/.zshrc");

/// Pure resolver for the WSL rcfile hook directory:
/// `<base>\noriba\wsl-hook\`. `None` when the platform directory is
/// unknown, so callers skip installing hooks instead of panicking.
pub fn wsl_hook_dir_from(base: Option<PathBuf>) -> Option<PathBuf> {
    Some(base?.join("noriba").join("wsl-hook"))
}

/// `%LOCALAPPDATA%\noriba\wsl-hook\` (FOLDERID_LocalAppData). Only
/// meaningful on Windows (WSL); on other targets it resolves but is never
/// used because `ShellChoice::Wsl` is unavailable there.
pub fn wsl_hook_dir() -> Option<PathBuf> {
    wsl_hook_dir_from(dirs::data_local_dir())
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

/// Materialise the WSL bash rcfile and zsh ZDOTDIR `.zshrc` under
/// [`wsl_hook_dir`]. Idempotent — safe to call on every App startup.
///
/// The embedded scripts are normalised to LF line endings before writing
/// (defence in depth against a `git config core.autocrlf=true` checkout
/// or an editor that saved CRLF into the source file), because bash/zsh
/// treat `\r` inside quoted strings as an ordinary character and the
/// OSC hooks would emit malformed escape sequences.
///
/// Returns `Ok(())` on success or when `wsl_hook_dir()` is `None` (no
/// `LOCALAPPDATA` — the caller can decide to log and continue). I/O
/// errors during write are surfaced.
pub fn write_wsl_hook_files() -> io::Result<()> {
    let Some(dir) = wsl_hook_dir() else {
        return Ok(());
    };
    write_wsl_hook_files_to(&dir)
}

/// Same as [`write_wsl_hook_files`] but writes under a caller-supplied
/// directory. Exposed for tests that must not rely on the process-wide
/// `LOCALAPPDATA` env var (parallel tests would race on it).
pub fn write_wsl_hook_files_to(dir: &Path) -> io::Result<()> {
    let bash = BASH_RCFILE.replace("\r\n", "\n");
    let zsh = ZDOTDIR_ZSHRC.replace("\r\n", "\n");
    write_if_changed(&dir.join("bash-rcfile.sh"), bash.as_bytes())?;
    write_if_changed(&dir.join("zdotdir").join(".zshrc"), zsh.as_bytes())?;
    Ok(())
}

/// Build the `sh -c` wrapper body used as the argument after
/// `wsl.exe --exec sh -c ...`. The wrapper probes the caller's login
/// shell and dispatches to `bash --rcfile <hook>` or `zsh` under
/// `ZDOTDIR=<hook>`; for shells we do not integrate with (fish,
/// nushell, dash, …) it prints a one-line warning to stderr and execs
/// the login shell interactively.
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
    let wsl_hook_dir = wsl_path_from_win(hook_dir)?;
    let bash_path = format!("{wsl_hook_dir}/bash-rcfile.sh");
    let zdotdir_path = format!("{wsl_hook_dir}/zdotdir");
    Some(format!(
        "SHELL_PATH=\"${{SHELL:-$(getent passwd \"$USER\" 2>/dev/null | cut -d: -f7)}}\"; \
         case \"$SHELL_PATH\" in \
         */bash) exec bash --rcfile '{bash_path}' -i ;; \
         */zsh) export ZDOTDIR='{zdotdir_path}'; exec zsh -i ;; \
         *) printf 'noriba: shell integration not supported for %s; running plain shell\\n' \"${{SHELL_PATH##*/}}\" >&2; exec \"${{SHELL_PATH:-/bin/sh}}\" -i ;; \
         esac"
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

    // --- wsl_hook_dir ---

    #[test]
    #[cfg(target_os = "windows")]
    fn wsl_hook_dir_from_joins_noriba_wsl_hook() {
        assert_eq!(
            wsl_hook_dir_from(Some(PathBuf::from(r"C:\Users\test\AppData\Local"))),
            Some(PathBuf::from(
                r"C:\Users\test\AppData\Local\noriba\wsl-hook"
            ))
        );
    }

    #[test]
    fn wsl_hook_dir_from_none_when_base_unknown() {
        assert_eq!(wsl_hook_dir_from(None), None);
    }

    /// Review Focus #1: the hook files must land where v0.4.11 wrote them.
    #[cfg(target_os = "windows")]
    #[test]
    fn dirs_data_local_dir_matches_localappdata_env() {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            assert_eq!(dirs::data_local_dir(), Some(PathBuf::from(local)));
        }
    }

    // --- wsl_sh_c_wrapper ---

    #[test]
    fn wsl_sh_c_wrapper_contains_bash_and_zsh_arms() {
        let dir = Path::new(r"C:\Users\yoichiro\AppData\Local\noriba\wsl-hook");
        let w = wsl_sh_c_wrapper(dir).expect("wrapper must translate the path");
        assert!(w.contains("case \"$SHELL_PATH\""));
        assert!(w.contains("*/bash)"));
        assert!(w.contains("*/zsh)"));
        assert!(w.contains(
            "--rcfile '/mnt/c/Users/yoichiro/AppData/Local/noriba/wsl-hook/bash-rcfile.sh'"
        ));
        assert!(
            w.contains("ZDOTDIR='/mnt/c/Users/yoichiro/AppData/Local/noriba/wsl-hook/zdotdir'")
        );
        assert!(w.contains("shell integration not supported"));
        assert!(w.contains(">&2"));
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

    // --- BASH_RCFILE / ZDOTDIR_ZSHRC content sanity ---

    #[test]
    fn bash_rcfile_sources_user_bashrc_before_installing_hooks() {
        // The `. "$HOME/.bashrc"` call must come before the OSC 133 A/B
        // PS1 wrap so a user's PS1 tweaks are preserved and only then
        // wrapped with the FTCS marks.
        let src = BASH_RCFILE;
        let src_pos = src
            .find(". \"$HOME/.bashrc\"")
            .expect("must source ~/.bashrc");
        let ps1_pos = src
            .find("133;A")
            .expect("must install OSC 133 A prompt mark");
        assert!(
            src_pos < ps1_pos,
            "sourcing ~/.bashrc must precede PS1 wrap; got src={src_pos} ps1={ps1_pos}"
        );
    }

    #[test]
    fn zdotdir_zshrc_resets_zdotdir_before_sourcing_user_zshrc() {
        // ZDOTDIR must be restored to $HOME BEFORE ~/.zshrc runs so
        // oh-my-zsh's `$ZSH` (typically `$ZDOTDIR/.oh-my-zsh`) resolves
        // to the user's real installation, not noriba's hook dir.
        let src = ZDOTDIR_ZSHRC;
        let reset = src
            .find("export ZDOTDIR=\"$HOME\"")
            .expect("must restore ZDOTDIR");
        let source = src
            .find("source \"$HOME/.zshrc\"")
            .expect("must source ~/.zshrc");
        assert!(
            reset < source,
            "ZDOTDIR reset must precede sourcing ~/.zshrc; got reset={reset} source={source}"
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

    #[test]
    fn zdotdir_zshrc_installs_osc7_and_osc133_hooks() {
        let src = ZDOTDIR_ZSHRC;
        assert!(src.contains(r"\e]7;file://"), "OSC 7 emit missing");
        assert!(src.contains(r"\e]133;E"), "OSC 133 E emit missing");
        assert!(src.contains(r"\e]133;C"), "OSC 133 C emit missing");
        assert!(src.contains(r"\e]133;D"), "OSC 133 D emit missing");
        assert!(
            src.contains("precmd_functions") || src.contains("add-zsh-hook precmd"),
            "precmd hook install missing"
        );
        assert!(
            src.contains("preexec_functions") || src.contains("add-zsh-hook preexec"),
            "preexec hook install missing"
        );
    }

    // --- write_wsl_hook_files_to idempotency ---
    //
    // We test through `write_wsl_hook_files_to(dir)` rather than the
    // top-level `write_wsl_hook_files()` so parallel tests don't race
    // on the process-wide `LOCALAPPDATA` env var.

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

    #[test]
    fn write_wsl_hook_files_is_idempotent() {
        let tmp = unique_tempdir("wsl-hook-idempotent");
        write_wsl_hook_files_to(&tmp).expect("first write");
        let bash_path = tmp.join("bash-rcfile.sh");
        let zsh_path = tmp.join("zdotdir").join(".zshrc");
        assert!(bash_path.exists());
        assert!(zsh_path.exists());
        let mtime1 = fs::metadata(&bash_path).unwrap().modified().unwrap();

        std::thread::sleep(std::time::Duration::from_millis(50));
        write_wsl_hook_files_to(&tmp).expect("second write");
        let mtime2 = fs::metadata(&bash_path).unwrap().modified().unwrap();
        assert_eq!(mtime1, mtime2, "idempotent call must not rewrite the file");

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn write_wsl_hook_files_restores_after_manual_edit() {
        let tmp = unique_tempdir("wsl-hook-restore");
        write_wsl_hook_files_to(&tmp).expect("initial write");
        let bash_path = tmp.join("bash-rcfile.sh");
        fs::write(&bash_path, b"tampered\n").unwrap();

        write_wsl_hook_files_to(&tmp).expect("re-write");
        let content = fs::read_to_string(&bash_path).unwrap();
        assert!(content.contains("_noriba_bash_precmd"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn write_wsl_hook_files_normalises_crlf() {
        // Even if the source came out as CRLF (autocrlf checkout), the
        // materialised file must be LF-only so bash/zsh don't get \r
        // inside quoted OSC escape sequences.
        let tmp = unique_tempdir("wsl-hook-crlf");
        write_wsl_hook_files_to(&tmp).expect("write");
        let bash = fs::read(tmp.join("bash-rcfile.sh")).unwrap();
        assert!(!bash.contains(&b'\r'), "bash rcfile must not contain CR");
        let zsh = fs::read(tmp.join("zdotdir").join(".zshrc")).unwrap();
        assert!(!zsh.contains(&b'\r'), "zdotdir zshrc must not contain CR");
        let _ = fs::remove_dir_all(&tmp);
    }
}
