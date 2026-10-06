use super::super::*;
use std::ffi::OsStr;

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
    let spec = login_shell_pty_spec(
        Path::new("/bin/zsh"),
        80,
        24,
        None,
        true,
        Some(&h),
        None,
        None,
    );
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
        None,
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
        None,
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
    let spec = login_shell_pty_spec(
        Path::new("/bin/bash"),
        80,
        24,
        None,
        true,
        Some(&h),
        None,
        None,
    );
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
        None,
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
            let spec =
                login_shell_pty_spec(Path::new(shell), 80, 24, None, enabled, dir, None, None);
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
        let spec = login_shell_pty_spec(
            Path::new(shell),
            80,
            24,
            Some(cwd),
            true,
            Some(&h),
            None,
            None,
        );
        assert_eq!(spec.cwd.as_deref(), Some(cwd), "{shell}");
        assert_eq!((spec.cols, spec.rows), (80, 24));
    }
}

/// The WSL arm reads the injected hook dir, never `hook_dir()` itself:
/// a failed startup write (`None`) must mean the plain launch.
#[test]
fn wsl_uses_only_the_injected_hook_dir() {
    let wsl = ShellChoice::Wsl { distribution: None };
    let (spec, _) = wsl.to_pty_spec(80, 24, None, true, None, None);
    assert!(spec.args.iter().all(|a| a != "--exec"), "{:?}", spec.args);

    let (spec, _) = wsl.to_pty_spec(80, 24, None, true, Some(Path::new(r"C:\hook")), None);
    let wrapper = spec.args.last().unwrap().to_string_lossy().into_owned();
    assert!(
        wrapper.contains("ZDOTDIR='/mnt/c/hook/zdotdir'"),
        "{wrapper}"
    );
}
