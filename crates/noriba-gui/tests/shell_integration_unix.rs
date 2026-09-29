//! v0.5.0-mac.5a: shell integration against the real macOS shells
//! (`/bin/zsh` 5.9, `/bin/bash` 3.2). Task 2 covers the script building
//! blocks (percent-encoding, the ZDOTDIR shim); Task 3 appends end-to-end
//! PTY sessions built from `login_shell_pty_spec`.
//!
//! Every child runs with a cleared environment (`env_clear` / `env -i`)
//! and a temporary HOME, so the developer's own dotfiles, ZDOTDIR or
//! PROMPT_COMMAND can never leak in.
#![cfg(target_os = "macos")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use noriba_gui::shell_integration::write_hook_files_to;

/// Mixed path: space, '%', ';', ':' and 2 Japanese characters.
const TRICKY_PATH: &str = "/tmp/dir with space/日本/100%/a;b:c";
const TRICKY_ENCODED: &str = "/tmp/dir%20with%20space/%E6%97%A5%E6%9C%AC/100%25/a%3Bb%3Ac";

struct Hooks {
    _tmp: tempfile::TempDir,
    home: PathBuf,
    hook: PathBuf,
}

/// Hook files materialised under a path with a space in it (the real
/// macOS location is `~/Library/Application Support/...`).
fn hooks() -> Hooks {
    let tmp = tempfile::TempDir::new().expect("tempdir");
    let home = tmp.path().join("home");
    fs::create_dir_all(&home).unwrap();
    let hook = tmp
        .path()
        .join("Application Support")
        .join("noriba")
        .join("shell-integration");
    write_hook_files_to(&hook).expect("write hook files");
    Hooks {
        _tmp: tmp,
        home,
        hook,
    }
}

fn run(cmd: &mut Command) -> String {
    let out = cmd.output().expect("spawn shell");
    assert!(
        out.status.success(),
        "shell failed: {:?}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf-8 stdout")
}

fn bash_urlencode(h: &Hooks, input: &str) -> String {
    run(Command::new("/bin/bash")
        .env_clear()
        .env("HOME", &h.home)
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "en_US.UTF-8")
        .arg("-c")
        .arg(r#". "$1"; _noriba_urlencode "$2"; printf '%s' "$_noriba_url""#)
        .arg("noriba-test")
        .arg(h.hook.join("bash-rcfile.sh"))
        .arg(input))
}

fn zsh_urlencode(h: &Hooks, input: &str) -> String {
    run(Command::new("/bin/zsh")
        .env_clear()
        .env("HOME", &h.home)
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "en_US.UTF-8")
        .arg("-f")
        .arg("-c")
        .arg(r#"source "$1"; _noriba_urlencode "$2"; print -rn -- "$REPLY""#)
        .arg("noriba-test")
        .arg(h.hook.join("noriba-integration.zsh"))
        .arg(input))
}

#[test]
fn bash_urlencode_escapes_space_percent_and_utf8_bytes() {
    let h = hooks();
    assert_eq!(bash_urlencode(&h, TRICKY_PATH), TRICKY_ENCODED);
}

#[test]
fn zsh_urlencode_escapes_space_percent_and_utf8_bytes() {
    let h = hooks();
    assert_eq!(zsh_urlencode(&h, TRICKY_PATH), TRICKY_ENCODED);
}

#[test]
fn urlencode_leaves_safe_paths_untouched() {
    let h = hooks();
    let safe = "/Users/foo/plain-dir_1.2~/x";
    assert_eq!(bash_urlencode(&h, safe), safe);
    assert_eq!(zsh_urlencode(&h, safe), safe);
}

/// What the hooks emit decodes back to the original path in noriba's
/// own OSC 7 parser (spec §1-6 end to end).
#[test]
fn encoded_osc7_round_trips_through_the_terminal_parser() {
    let h = hooks();
    for encoded in [
        bash_urlencode(&h, TRICKY_PATH),
        zsh_urlencode(&h, TRICKY_PATH),
    ] {
        let mut t = noriba_terminal::Terminal::new(80, 24);
        t.feed(format!("\x1b]7;file://host{encoded}\x1b\\").as_bytes());
        assert_eq!(t.cwd(), Some(TRICKY_PATH));
    }
}

fn zsh_with_shim(h: &Hooks, user_zdotdir: Option<&Path>, interactive: bool) -> String {
    let mut cmd = Command::new("/bin/zsh");
    cmd.env_clear()
        .env("HOME", &h.home)
        .env("PATH", "/usr/bin:/bin")
        .env("ZDOTDIR", h.hook.join("zdotdir"));
    if let Some(z) = user_zdotdir {
        cmd.env("NORIBA_USER_ZDOTDIR", z);
    }
    if interactive {
        cmd.arg("-i");
    }
    cmd.arg("-c").arg(
        r#"print -r -- "ZD=[${ZDOTDIR-unset}] NU=[${NORIBA_USER_ZDOTDIR-unset}] HOOKS=[${+functions[_noriba_precmd]}]""#,
    );
    run(&mut cmd)
}

/// spec §1-3 steps 1-4 for a non-interactive zsh: ZDOTDIR is unset again,
/// the user's ~/.zshenv runs, and no hooks are loaded.
#[test]
fn zsh_shim_restores_zdotdir_and_skips_hooks_when_non_interactive() {
    let h = hooks();
    fs::write(h.home.join(".zshenv"), "echo HOME_ZSHENV\n").unwrap();
    let out = zsh_with_shim(&h, None, false);
    assert!(out.contains("HOME_ZSHENV"), "{out:?}");
    assert!(out.contains("ZD=[unset] NU=[unset] HOOKS=[0]"), "{out:?}");
}

#[test]
fn zsh_shim_loads_hooks_for_interactive_shells() {
    let h = hooks();
    let out = zsh_with_shim(&h, None, true);
    assert!(out.contains("ZD=[unset] NU=[unset] HOOKS=[1]"), "{out:?}");
}

/// When noriba inherited a ZDOTDIR, the shim restores exactly that value
/// and reads the user's .zshenv from it (not from $HOME).
#[test]
fn zsh_shim_restores_the_users_own_zdotdir() {
    let h = hooks();
    let zdot = h.home.join("zdot");
    fs::create_dir_all(&zdot).unwrap();
    fs::write(zdot.join(".zshenv"), "echo ZDOT_ZSHENV\n").unwrap();
    fs::write(h.home.join(".zshenv"), "echo DECOY_HOME_ZSHENV\n").unwrap();
    let out = zsh_with_shim(&h, Some(&zdot), false);
    assert!(out.contains("ZDOT_ZSHENV"), "{out:?}");
    assert!(!out.contains("DECOY_HOME_ZSHENV"), "{out:?}");
    assert!(
        out.contains(&format!("ZD=[{}] NU=[unset]", zdot.display())),
        "{out:?}"
    );
}

// --- bash 3.2 end to end: rcfile driven through a real interactive bash ---

/// Run `/bin/bash --rcfile <hook> -i` with `input` on stdin (bash is
/// interactive because of `-i`, so readline echo, PROMPT_COMMAND and the
/// DEBUG trap all run) and a temporary HOME whose `.bashrc` is `user_rc`.
/// Returns stdout + stderr (the prompt goes to stderr). Killed at a
/// deadline so a wedged shell fails the test instead of hanging it.
fn run_bash_session(h: &Hooks, user_rc: &str, input: &str) -> String {
    use std::io::{Read, Write};
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    fs::write(h.home.join(".bashrc"), user_rc).unwrap();
    let mut child = Command::new("/bin/bash")
        .env_clear()
        .env("HOME", &h.home)
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "en_US.UTF-8")
        .arg("--rcfile")
        .arg(h.hook.join("bash-rcfile.sh"))
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn bash");
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let mut out = child.stdout.take().unwrap();
    let mut err = child.stderr.take().unwrap();
    let t_out = std::thread::spawn(move || {
        let mut v = Vec::new();
        out.read_to_end(&mut v).ok();
        v
    });
    let t_err = std::thread::spawn(move || {
        let mut v = Vec::new();
        err.read_to_end(&mut v).ok();
        v
    });
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        if Instant::now() > deadline {
            child.kill().ok();
            child.wait().ok();
            panic!("bash session did not finish within 20s");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut all = t_out.join().unwrap();
    all.extend(t_err.join().unwrap());
    String::from_utf8_lossy(&all).into_owned()
}

/// Under `shopt -s extdebug` a non-zero status from the DEBUG trap makes
/// bash skip the command; every path of the noriba hook must return 0.
#[test]
fn bash_debug_trap_never_skips_commands_under_extdebug() {
    let h = hooks();
    let out = run_bash_session(
        &h,
        "shopt -s extdebug\n",
        "echo AAA; echo BBB\necho CCC\nexit\necho AFTER_EXIT\n",
    );
    assert!(out.contains("AAA\nBBB"), "{out:?}");
    assert!(out.contains("CCC\n"), "{out:?}");
    assert!(
        !out.contains("AFTER_EXIT\n"),
        "exit must still exit: {out:?}"
    );
}

/// The user's own PROMPT_COMMAND runs after noriba's first entry and must
/// still see the finished command's exit status.
#[test]
fn bash_user_prompt_command_sees_the_real_exit_status() {
    let h = hooks();
    let out = run_bash_session(
        &h,
        "PROMPT_COMMAND='echo \"USERPC_STATUS=$?\"'\n",
        "false\ntrue\n",
    );
    assert!(out.contains("USERPC_STATUS=1\n"), "{out:?}");
    assert!(out.contains("USERPC_STATUS=0\n"), "{out:?}");
    let one = out.find("USERPC_STATUS=1").unwrap();
    let zero = out.rfind("USERPC_STATUS=0").unwrap();
    assert!(
        one < zero,
        "false's status must come before true's: {out:?}"
    );
}

fn count(hay: &str, needle: &str) -> usize {
    hay.matches(needle).count()
}

/// Exactly one 133;C and one 133;D per command line, none for an empty
/// Enter, with the right exit codes, even with a user PROMPT_COMMAND that
/// ends in ';'.
#[test]
fn bash_emits_one_c_and_d_per_command_and_none_for_empty_enter() {
    let h = hooks();
    for user_rc in ["", "PROMPT_COMMAND='history -a;'\n"] {
        let out = run_bash_session(&h, user_rc, "echo one\n\ntrue\nfalse\n");
        assert_eq!(count(&out, "\x1b]133;C\x1b\\"), 3, "{user_rc:?}: {out:?}");
        assert_eq!(count(&out, "\x1b]133;D;"), 3, "{user_rc:?}: {out:?}");
        let d0 = count(&out, "\x1b]133;D;0\x1b\\");
        let d1 = count(&out, "\x1b]133;D;1\x1b\\");
        assert_eq!((d0, d1), (2, 1), "{user_rc:?}: {out:?}");
        assert_eq!(count(&out, "133;E;cmd=_noriba"), 0, "{user_rc:?}: {out:?}");
    }
}
