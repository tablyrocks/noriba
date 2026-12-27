//! v0.5.0-mac.5a: shell integration against the real macOS shells
//! (`/bin/zsh` 5.9, `/bin/bash` 3.2). Task 2 covers the script building
//! blocks (percent-encoding, the ZDOTDIR shim); Task 3 appends end-to-end
//! PTY sessions built from `login_shell_pty_spec`.
//!
//! Every child runs with a cleared environment (`env_clear` / `env -i`)
//! and a temporary HOME, so the developer's own dotfiles, ZDOTDIR or
//! PROMPT_COMMAND can never leak in.
#![cfg(target_os = "macos")]

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use noriba_gui::shell_integration::{
    write_hook_files_to, wsl_sh_c_command_wrapper, wsl_sh_c_wrapper,
};
use noriba_gui::state::shell_choice::login_shell_pty_spec;
use noriba_pty::{NativePty, Pty, PtyError, PtySpec};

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

// ---- v0.5.0-mac.5a Task 3: end-to-end PTY sessions -----------------------
//
// Each test starts the real /bin/zsh or /bin/bash with exactly the argv +
// env `login_shell_pty_spec` builds, under a real PTY (NativePty), types a
// few lines one prompt at a time, sends `exit`, and inspects the raw bytes.
// Every wait has a deadline, so a broken hook fails fast instead of hanging.

const STEP_TIMEOUT: Duration = Duration::from_secs(20);
const PROMPT_START: &[u8] = b"\x1b]133;A\x1b\\";
const PROMPT_END: &[u8] = b"\x1b]133;B\x1b\\";
const CMD_EXEC: &[u8] = b"\x1b]133;C\x1b\\";
const OSC_7_ENCODED_WORK_DIR: &[u8] = b"/work/dir%20with%20space/%E6%97%A5%E6%9C%AC/100%25\x1b\\";

fn count_bytes(hay: &[u8], needle: &[u8]) -> usize {
    hay.windows(needle.len()).filter(|w| *w == needle).count()
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Start of the `n`-th (1-based) occurrence of `needle`.
fn find_nth(hay: &[u8], needle: &[u8], n: usize) -> Option<usize> {
    hay.windows(needle.len())
        .enumerate()
        .filter(|(_, w)| *w == needle)
        .nth(n - 1)
        .map(|(i, _)| i)
}

/// `$HOME/work/dir with space/日本/100%`, the `cd` target of every session.
fn tricky_work_dir(h: &Hooks) -> PathBuf {
    let work = h
        .home
        .join("work")
        .join("dir with space")
        .join("日本")
        .join("100%");
    fs::create_dir_all(&work).unwrap();
    work
}

/// The only environment the child sees besides `spec.env`.
fn base_env(h: &Hooks, work: &Path) -> Vec<(&'static str, String)> {
    vec![
        ("HOME", h.home.display().to_string()),
        ("PATH", "/usr/bin:/bin:/usr/sbin:/sbin".to_string()),
        ("TERM", "xterm-256color".to_string()),
        ("LANG", "en_US.UTF-8".to_string()),
        (
            "USER",
            std::env::var("USER").unwrap_or_else(|_| "noriba".to_string()),
        ),
        ("BASH_SILENCE_DEPRECATION_WARNING", "1".to_string()),
        ("NORIBA_T_DIR", work.display().to_string()),
    ]
}

/// A shell running under a real PTY with a fully controlled environment.
struct ShellSession {
    pty: NativePty,
    out: Vec<u8>,
}

impl ShellSession {
    /// Spawn `spec` through `/usr/bin/env -i`, so the child sees only
    /// `base` plus `spec.env` — never the developer's HOME / ZDOTDIR /
    /// PROMPT_COMMAND / BASH_ENV.
    fn spawn(spec: PtySpec, base: &[(&str, String)]) -> Self {
        let mut args: Vec<OsString> = vec!["-i".into()];
        for (k, v) in base {
            args.push(format!("{k}={v}").into());
        }
        for (k, v) in &spec.env {
            args.push(format!("{k}={v}").into());
        }
        args.push(spec.exe.into_os_string());
        args.extend(spec.args);
        // Without an explicit cwd portable-pty would start the shell in the
        // developer's real home, so default to the session's temp HOME.
        let cwd = spec.cwd.or_else(|| {
            base.iter()
                .find(|(k, _)| *k == "HOME")
                .map(|(_, v)| PathBuf::from(v))
        });
        let pty = NativePty::spawn(PtySpec {
            exe: "/usr/bin/env".into(),
            args,
            cols: 120,
            rows: 40,
            cwd,
            env: Vec::new(),
        })
        .expect("spawn shell under env -i");
        Self {
            pty,
            out: Vec::new(),
        }
    }

    /// Drain what is readable now; returns true once the PTY reported
    /// `Closed` (reader disconnected and child gone).
    fn pump(&mut self) -> bool {
        let mut buf = [0u8; 8192];
        loop {
            match self.pty.read(&mut buf) {
                Err(PtyError::Closed) => return true,
                Ok(0) => return false,
                Ok(n) => self.out.extend_from_slice(&buf[..n]),
                Err(e) => panic!("read error: {e:?}"),
            }
        }
    }

    fn dump(&self) -> String {
        String::from_utf8_lossy(&self.out).into_owned()
    }

    /// Block until `needle` has appeared at least `n` times.
    fn wait_for(&mut self, needle: &[u8], n: usize, what: &str) {
        let deadline = Instant::now() + STEP_TIMEOUT;
        loop {
            self.pump();
            if count_bytes(&self.out, needle) >= n {
                return;
            }
            assert!(
                Instant::now() < deadline && self.pty.is_alive(),
                "timed out waiting for {what}; output so far:\n{}",
                self.dump()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn send_line(&mut self, line: &str) {
        self.pty
            .write(format!("{line}\r").as_bytes())
            .expect("write to shell");
    }

    /// Wait for the shell to exit and return everything it printed.
    fn finish(mut self) -> Vec<u8> {
        let deadline = Instant::now() + STEP_TIMEOUT;
        // `alive` can flip while the reader thread is still flushing the
        // last bytes, so keep draining until the PTY reports `Closed`.
        while !self.pump() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!self.pty.is_alive(), "shell did not exit:\n{}", self.dump());
        self.out
    }
}

/// The same four lines for every integrated shell, one prompt at a time:
/// cd into the tricky dir, a failing command, an empty Enter, exit.
/// Integrated shells mark each prompt with exactly one 133;B.
fn drive_standard_session(s: &mut ShellSession) {
    s.wait_for(PROMPT_END, 1, "first prompt");
    s.send_line(r#"cd "$NORIBA_T_DIR""#);
    s.wait_for(PROMPT_END, 2, "prompt after cd");
    s.send_line("false");
    s.wait_for(PROMPT_END, 3, "prompt after false");
    s.send_line("");
    s.wait_for(PROMPT_END, 4, "prompt after an empty Enter");
    s.send_line("exit");
}

/// OSC 133 / OSC 7 expectations shared by the zsh and bash sessions.
fn assert_standard_osc(out: &[u8]) {
    let text = String::from_utf8_lossy(out);
    assert!(find(out, PROMPT_START).is_some(), "133;A missing:\n{text}");
    // cd, false, exit — the empty Enter and PROMPT_COMMAND / precmd hooks
    // must not count as commands.
    assert_eq!(
        count_bytes(out, CMD_EXEC),
        3,
        "expected exactly 3 × 133;C:\n{text}"
    );
    assert!(
        find(out, b"\x1b]133;E;cmd=false\x1b\\").is_some(),
        "133;E missing:\n{text}"
    );
    assert!(
        find(out, b"\x1b]133;D;0\x1b\\").is_some(),
        "133;D;0 (cd) missing:\n{text}"
    );
    assert!(
        find(out, b"\x1b]133;D;1\x1b\\").is_some(),
        "133;D;1 (false) missing:\n{text}"
    );
    assert!(
        find(out, b"\x1b]7;file://").is_some(),
        "OSC 7 missing:\n{text}"
    );
    assert!(
        find(out, OSC_7_ENCODED_WORK_DIR).is_some(),
        "OSC 7 must percent-encode space / UTF-8 / '%':\n{text}"
    );
}

fn assert_in_order(out: &[u8], markers: &[&str]) {
    let text = String::from_utf8_lossy(out);
    let positions: Vec<usize> = markers
        .iter()
        .map(|m| find(out, m.as_bytes()).unwrap_or_else(|| panic!("{m} not printed:\n{text}")))
        .collect();
    assert!(
        positions.windows(2).all(|w| w[0] < w[1]),
        "startup files out of order {markers:?} at {positions:?}:\n{text}"
    );
}

/// spec §1-3 / §1-7: every zsh startup file runs in zsh's own order, the
/// shim leaves no trace of ZDOTDIR, and OSC 133 A-E + encoded OSC 7 flow.
#[test]
fn zsh_login_session_reads_every_startup_file_and_emits_osc_133_and_7() {
    let h = hooks();
    let work = tricky_work_dir(&h);
    fs::write(h.home.join(".zshenv"), "echo NORIBA_T:.zshenv\n").unwrap();
    fs::write(h.home.join(".zprofile"), "echo NORIBA_T:.zprofile\n").unwrap();
    fs::write(
        h.home.join(".zshrc"),
        r#"echo NORIBA_T:.zshrc
echo "ZD=[${ZDOTDIR-unset}] NU=[${NORIBA_USER_ZDOTDIR-unset}] TP=[$TERM_PROGRAM]"
"#,
    )
    .unwrap();
    fs::write(h.home.join(".zlogin"), "echo NORIBA_T:.zlogin\n").unwrap();

    let spec = login_shell_pty_spec(
        Path::new("/bin/zsh"),
        120,
        40,
        None,
        true,
        Some(&h.hook),
        None,
        None,
    );
    let mut s = ShellSession::spawn(spec, &base_env(&h, &work));
    drive_standard_session(&mut s);
    let out = s.finish();

    assert_in_order(
        &out,
        &[
            "NORIBA_T:.zshenv",
            "NORIBA_T:.zprofile",
            "NORIBA_T:.zshrc",
            "NORIBA_T:.zlogin",
        ],
    );
    let text = String::from_utf8_lossy(&out);
    assert!(text.contains("ZD=[unset] NU=[unset] TP=[noriba]"), "{text}");
    assert_standard_osc(&out);
    // Nothing noriba does is typed at the prompt, so nothing reaches history.
    if let Ok(hist) = fs::read(h.home.join(".zsh_history")) {
        let hist = String::from_utf8_lossy(&hist);
        assert!(
            !hist.contains("_noriba") && !hist.contains("ZDOTDIR"),
            "{hist}"
        );
    }
}

/// With a ZDOTDIR in noriba's own environment, zsh reads the user's files
/// from there (not from $HOME) and sees that same ZDOTDIR, and the
/// integration stays on (QA SHELL-003): OSC 133 A-E + encoded OSC 7 flow.
#[test]
fn zsh_login_session_honours_the_users_own_zdotdir() {
    let h = hooks();
    let work = tricky_work_dir(&h);
    let zdot = h.home.join("zdot");
    fs::create_dir_all(&zdot).unwrap();
    for f in [".zshenv", ".zprofile", ".zlogin"] {
        fs::write(zdot.join(f), format!("echo NORIBA_T:{f}\n")).unwrap();
        fs::write(h.home.join(f), format!("echo DECOY:{f}\n")).unwrap();
    }
    fs::write(
        zdot.join(".zshrc"),
        r#"echo NORIBA_T:.zshrc
echo "ZD=[${ZDOTDIR-unset}] NU=[${NORIBA_USER_ZDOTDIR-unset}]"
"#,
    )
    .unwrap();
    fs::write(h.home.join(".zshrc"), "echo DECOY:.zshrc\n").unwrap();

    let spec = login_shell_pty_spec(
        Path::new("/bin/zsh"),
        120,
        40,
        None,
        true,
        Some(&h.hook),
        Some(zdot.as_os_str()),
        None,
    );
    let mut s = ShellSession::spawn(spec, &base_env(&h, &work));
    drive_standard_session(&mut s);
    let out = s.finish();

    assert_in_order(
        &out,
        &[
            "NORIBA_T:.zshenv",
            "NORIBA_T:.zprofile",
            "NORIBA_T:.zshrc",
            "NORIBA_T:.zlogin",
        ],
    );
    let text = String::from_utf8_lossy(&out);
    assert!(!text.contains("DECOY:"), "{text}");
    assert!(
        text.contains(&format!("ZD=[{}] NU=[unset]", zdot.display())),
        "{text}"
    );
    assert_standard_osc(&out);
}

/// QA SHELL-006: nothing noriba does is typed at the prompt, so zsh's
/// history (`fc -l` and the history file) never sees a hook line, and no
/// hook text is echoed before the first prompt. The temp `.zshrc` turns
/// the history file on explicitly (under the temp HOME), so the check
/// always runs instead of only when zsh happened to write a file.
#[test]
fn zsh_history_holds_no_hook_lines_and_nothing_is_echoed_before_the_first_prompt() {
    let h = hooks();
    let work = tricky_work_dir(&h);
    let histfile = h.home.join(".zsh_history");
    fs::write(
        h.home.join(".zshrc"),
        "HISTFILE=\"$HOME/.zsh_history\"\nHISTSIZE=100\nSAVEHIST=100\nsetopt INC_APPEND_HISTORY\n",
    )
    .unwrap();

    let spec = login_shell_pty_spec(
        Path::new("/bin/zsh"),
        120,
        40,
        None,
        true,
        Some(&h.hook),
        None,
        None,
    );
    let mut s = ShellSession::spawn(spec, &base_env(&h, &work));
    s.wait_for(PROMPT_END, 1, "first prompt");
    s.send_line("echo qa-history-marker");
    s.wait_for(PROMPT_END, 2, "prompt after echo");
    s.send_line("fc -l 1");
    s.wait_for(PROMPT_END, 3, "prompt after fc -l");
    s.send_line("exit");
    let out = s.finish();
    let text = String::from_utf8_lossy(&out);

    const HOOK_TEXT: [&str; 5] = [
        "_noriba",
        "noriba-integration",
        "ZDOTDIR",
        "precmd",
        "source",
    ];
    let first_prompt = find(&out, PROMPT_START).expect("133;A printed");
    let before = String::from_utf8_lossy(&out[..first_prompt]);
    for needle in HOOK_TEXT {
        assert!(
            !before.contains(needle),
            "{needle:?} echoed before the first prompt:\n{before}"
        );
    }
    // `fc -l` lists the typed command and nothing of noriba's. Its output
    // is what the shell printed between the second 133;C and the next 133;D.
    let fc_start = find_nth(&out, CMD_EXEC, 2).expect("133;C of fc -l") + CMD_EXEC.len();
    let fc_end = fc_start + find(&out[fc_start..], b"\x1b]133;D;").expect("133;D of fc -l");
    let fc_listing = String::from_utf8_lossy(&out[fc_start..fc_end]);
    assert!(
        fc_listing.contains("echo qa-history-marker"),
        "fc -l did not list the command:\n{fc_listing}"
    );
    for needle in ["_noriba", "noriba-integration", "ZDOTDIR"] {
        assert!(
            !fc_listing.contains(needle),
            "{needle:?} in fc -l:\n{fc_listing}"
        );
        assert!(!text.contains(needle), "{needle:?} in the session:\n{text}");
    }

    let hist = fs::read_to_string(&histfile).expect("zsh wrote the temp HISTFILE");
    assert!(hist.contains("echo qa-history-marker"), "{hist}");
    for needle in ["_noriba", "noriba-integration", "ZDOTDIR"] {
        assert!(!hist.contains(needle), "{needle:?} in history:\n{hist}");
    }
}

/// QA SHELL-009 (restart half, real shell): a zsh launched with a
/// restored cwd holding a space, '%' and Japanese starts there — `pwd`
/// prints the decoded path and the very first prompt's OSC 7 already
/// carries it percent-encoded.
#[test]
fn zsh_launched_with_a_restored_cwd_starts_there_and_reports_it_encoded() {
    let h = hooks();
    let work = tricky_work_dir(&h);
    let spec = login_shell_pty_spec(
        Path::new("/bin/zsh"),
        120,
        40,
        Some(&work),
        true,
        Some(&h.hook),
        None,
        None,
    );
    let mut s = ShellSession::spawn(spec, &base_env(&h, &work));
    s.wait_for(PROMPT_END, 1, "first prompt");
    let first_prompt = s.out.len();
    s.send_line("pwd");
    s.wait_for(PROMPT_END, 2, "prompt after pwd");
    s.send_line("exit");
    let out = s.finish();
    let text = String::from_utf8_lossy(&out);

    assert!(
        find(&out[..first_prompt], OSC_7_ENCODED_WORK_DIR).is_some(),
        "the first prompt must report the restored cwd, encoded:\n{text}"
    );
    assert!(
        text.contains(&format!("{}\r\n", work.display())),
        "pwd must print the decoded restored cwd {work:?}:\n{text}"
    );
}

/// Review Focus (XDG layout): the user's own `~/.zshenv` does
/// `export ZDOTDIR="$HOME/.config/zsh"` and keeps `.zprofile` / `.zshrc` /
/// `.zlogin` there. The shim sources `~/.zshenv` with ZDOTDIR unset, the
/// user's export survives, zsh then reads the rest from `~/.config/zsh`,
/// and the hooks (loaded by the shim's `always` block) still emit OSC
/// 133 A-E + encoded OSC 7.
#[test]
fn zsh_login_session_follows_a_zdotdir_exported_by_the_users_zshenv() {
    let h = hooks();
    let work = tricky_work_dir(&h);
    let xdg = h.home.join(".config").join("zsh");
    fs::create_dir_all(&xdg).unwrap();
    fs::write(
        h.home.join(".zshenv"),
        "echo NORIBA_T:.zshenv\nexport ZDOTDIR=\"$HOME/.config/zsh\"\n",
    )
    .unwrap();
    fs::write(xdg.join(".zprofile"), "echo NORIBA_T:.zprofile\n").unwrap();
    fs::write(
        xdg.join(".zshrc"),
        r#"echo NORIBA_T:.zshrc
echo "ZD=[${ZDOTDIR-unset}] NU=[${NORIBA_USER_ZDOTDIR-unset}]"
"#,
    )
    .unwrap();
    fs::write(xdg.join(".zlogin"), "echo NORIBA_T:.zlogin\n").unwrap();
    for f in [".zprofile", ".zshrc", ".zlogin"] {
        fs::write(h.home.join(f), format!("echo DECOY:{f}\n")).unwrap();
    }

    let spec = login_shell_pty_spec(
        Path::new("/bin/zsh"),
        120,
        40,
        None,
        true,
        Some(&h.hook),
        None,
        None,
    );
    let mut s = ShellSession::spawn(spec, &base_env(&h, &work));
    drive_standard_session(&mut s);
    let out = s.finish();

    assert_in_order(
        &out,
        &[
            "NORIBA_T:.zshenv",
            "NORIBA_T:.zprofile",
            "NORIBA_T:.zshrc",
            "NORIBA_T:.zlogin",
        ],
    );
    let text = String::from_utf8_lossy(&out);
    assert!(!text.contains("DECOY:"), "{text}");
    assert!(
        text.contains(&format!("ZD=[{}] NU=[unset]", xdg.display())),
        "{text}"
    );
    assert_standard_osc(&out);
}

/// Task 2 drafter note: a theme that rebuilds PS1 in its own precmd
/// (p10k / oh-my-zsh style) still gets marked prompts — the first one via
/// the zle line-init fallback, later ones via the PS1 wrap.
#[test]
fn zsh_prompt_marks_survive_a_theme_that_rebuilds_ps1_in_precmd() {
    let h = hooks();
    let work = tricky_work_dir(&h);
    fs::write(
        h.home.join(".zshrc"),
        "autoload -Uz add-zsh-hook\n_t_theme() { PS1='THEME> ' }\nadd-zsh-hook precmd _t_theme\n",
    )
    .unwrap();

    let spec = login_shell_pty_spec(
        Path::new("/bin/zsh"),
        120,
        40,
        None,
        true,
        Some(&h.hook),
        None,
        None,
    );
    let mut s = ShellSession::spawn(spec, &base_env(&h, &work));
    s.wait_for(PROMPT_END, 1, "first prompt (line-init fallback)");
    s.send_line("true");
    s.wait_for(PROMPT_END, 2, "second prompt");
    s.send_line("exit");
    let out = s.finish();

    assert!(
        find(&out, b"\x1b]133;A\x1b\\THEME> \x1b]133;B\x1b\\").is_some(),
        "the theme's PS1 must be wrapped from the second prompt on:\n{}",
        String::from_utf8_lossy(&out)
    );
}

/// spec §1-4: bash login emulation reads /etc/profile + the first login
/// file only, leaves no NORIBA_BASH_LOGIN behind, survives a user
/// PROMPT_COMMAND ending in ';', and emits OSC 133 A-E + encoded OSC 7
/// on macOS bash 3.2.
#[test]
fn bash_login_emulation_reads_bash_profile_only_and_emits_osc_133_and_7() {
    let h = hooks();
    let work = tricky_work_dir(&h);
    fs::write(
        h.home.join(".bash_profile"),
        r#"echo NORIBA_T:.bash_profile
echo "BL=[${NORIBA_BASH_LOGIN-unset}] TP=[$TERM_PROGRAM]"
PROMPT_COMMAND="history -a;"
"#,
    )
    .unwrap();
    for f in [".bash_login", ".profile", ".bashrc"] {
        fs::write(h.home.join(f), format!("echo DECOY:{f}\n")).unwrap();
    }

    let spec = login_shell_pty_spec(
        Path::new("/bin/bash"),
        120,
        40,
        None,
        true,
        Some(&h.hook),
        None,
        None,
    );
    let mut s = ShellSession::spawn(spec, &base_env(&h, &work));
    drive_standard_session(&mut s);
    let out = s.finish();

    let text = String::from_utf8_lossy(&out);
    assert!(text.contains("NORIBA_T:.bash_profile"), "{text}");
    assert!(
        !text.contains("DECOY:"),
        "only the first login file may run:\n{text}"
    );
    assert!(text.contains("BL=[unset] TP=[noriba]"), "{text}");
    assert_standard_osc(&out);
    let hist = fs::read_to_string(h.home.join(".bash_history")).expect("history -a wrote history");
    assert!(
        hist.contains("false") && !hist.contains("_noriba"),
        "{hist}"
    );
}

/// spec §1-5 fallback column: integration off → plain `zsh -l`, no OSC.
#[test]
fn integration_disabled_launches_a_plain_login_zsh() {
    let h = hooks();
    let work = tricky_work_dir(&h);
    fs::write(h.home.join(".zshrc"), "echo NORIBA_T:.zshrc\n").unwrap();
    fs::write(h.home.join(".zlogin"), "echo NORIBA_T:.zlogin\n").unwrap();

    let spec = login_shell_pty_spec(
        Path::new("/bin/zsh"),
        120,
        40,
        None,
        false,
        Some(&h.hook),
        None,
        None,
    );
    assert!(spec.env.iter().all(|(k, _)| k != "ZDOTDIR"));
    let mut s = ShellSession::spawn(spec, &base_env(&h, &work));
    s.wait_for(b"NORIBA_T:.zlogin", 1, "the end of zsh startup");
    s.send_line("exit");
    let out = s.finish();

    let text = String::from_utf8_lossy(&out);
    assert!(text.contains("NORIBA_T:.zshrc"), "{text}");
    assert!(
        find(&out, b"\x1b]133;").is_none(),
        "no OSC 133 without integration:\n{text}"
    );
    assert!(
        find(&out, b"\x1b]7;").is_none(),
        "no OSC 7 without integration:\n{text}"
    );
}

// ---- v0.5.0: the WSL noriba-cli script ------------------------------------

/// A temp folder holding a fake `noriba-cli.exe` that prints its arguments
/// and WSLENV.
fn fake_exe_dir(h: &Hooks) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = h.home.join("fakebin");
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join("noriba-cli.exe");
    fs::write(&p, "#!/bin/sh\necho \"EXE args=[$*] WSLENV=[$WSLENV]\"\n").unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

/// Run the written `bin/noriba-cli` the way an agent's non-interactive
/// shell does (`sh -c 'noriba-cli ...'`): only PATH and the environment
/// noriba passes, no shell hooks.
fn run_cli_script(h: &Hooks, path: &str, cli: Option<&Path>, args: &str) -> (bool, String) {
    let mut cmd = Command::new("/bin/sh");
    cmd.env_clear()
        .env("HOME", &h.home)
        .env("PATH", path)
        .env("LANG", "en_US.UTF-8")
        .arg("-c")
        .arg(format!("noriba-cli {args}"));
    if let Some(cli) = cli {
        cmd.env("NORIBA_CLI", cli);
    }
    let out = cmd.output().expect("run sh");
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    (out.status.success(), text)
}

#[test]
fn the_cli_script_runs_the_exe_noriba_passes_from_a_non_interactive_shell() {
    let h = hooks();
    let exe = fake_exe_dir(&h).join("noriba-cli.exe");
    let path = format!("/usr/bin:/bin:{}", h.hook.join("bin").display());
    let (ok, out) = run_cli_script(&h, &path, Some(&exe), "open a.md");
    assert!(ok, "{out:?}");
    assert!(out.contains("EXE args=[open a.md]"), "{out:?}");
    assert!(out.contains("WSL_DISTRO_NAME"), "{out:?}");
}

#[test]
fn the_cli_script_falls_back_to_the_exe_on_path() {
    let h = hooks();
    let dir = fake_exe_dir(&h);
    let path = format!(
        "{}:/usr/bin:/bin:{}",
        dir.display(),
        h.hook.join("bin").display()
    );
    let (ok, out) = run_cli_script(&h, &path, None, "close");
    assert!(ok, "{out:?}");
    assert!(out.contains("EXE args=[close]"), "{out:?}");
}

#[test]
fn the_cli_script_outside_noriba_says_so_and_exits_2() {
    let h = hooks();
    let path = format!("/usr/bin:/bin:{}", h.hook.join("bin").display());
    let mut cmd = Command::new("/bin/sh");
    let out = cmd
        .env_clear()
        .env("HOME", &h.home)
        .env("PATH", &path)
        .arg("-c")
        .arg("noriba-cli open a.md")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("noriba-cli"),
        "{out:?}"
    );
}

/// A stand-in for `noriba-cli.exe` that reports what the script gave it:
/// its stdin (a terminal, or what could be read from it), the flag, WSLENV
/// and its arguments. It exits 7.
fn reporting_exe(h: &Hooks) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = h.home.join("reportbin");
    fs::create_dir_all(&dir).unwrap();
    let p = dir.join("noriba-cli.exe");
    fs::write(
        &p,
        "#!/bin/sh\n\
         if [ -t 0 ]; then s=tty; else s=\"read:$(cat)\"; fi\n\
         echo \"EXE stdin=[$s] flag=[$NORIBA_CLI_STDIN_TTY] WSLENV=[$WSLENV] args=[$*]\"\n\
         exit 7\n",
    )
    .unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
    p
}

/// Run `line` in `/bin/sh` under a real PTY (stdin, stdout and stderr are
/// all the terminal, as in an agent's command terminal) with the written
/// script on PATH, and return everything printed.
fn run_cli_script_on_a_terminal(h: &Hooks, exe: &Path, line: &str) -> String {
    let base = [
        ("HOME", h.home.display().to_string()),
        (
            "PATH",
            format!("/usr/bin:/bin:{}", h.hook.join("bin").display()),
        ),
        ("LANG", "en_US.UTF-8".to_string()),
        ("NORIBA_CLI", exe.display().to_string()),
    ];
    let s = ShellSession::spawn(
        PtySpec {
            exe: "/bin/sh".into(),
            args: vec!["-c".into(), line.into()],
            cols: 80,
            rows: 24,
            cwd: None,
            env: Vec::new(),
        },
        &base,
    );
    String::from_utf8_lossy(&s.finish()).into_owned()
}

/// #442: on a terminal the exe gets /dev/null as stdin (WSL would wait for
/// an answer to its cursor position query otherwise) and the flag that says
/// so, passed on through WSLENV; its exit code comes back.
#[test]
fn the_cli_script_replaces_a_terminal_stdin_and_tells_the_exe() {
    let h = hooks();
    let exe = reporting_exe(&h);
    let out = run_cli_script_on_a_terminal(&h, &exe, "noriba-cli msg status; echo RC=$?");
    assert!(out.contains("EXE stdin=[read:] flag=[1]"), "{out:?}");
    assert!(
        out.contains("WSLENV=[WSL_DISTRO_NAME:NORIBA_CLI_STDIN_TTY]"),
        "{out:?}"
    );
    assert!(out.contains("args=[msg status]"), "{out:?}");
    assert!(out.contains("RC=7"), "{out:?}");
}

/// #442: `-` asks for stdin to its end, a terminal included.
#[test]
fn the_cli_script_keeps_a_terminal_stdin_for_a_dash_argument() {
    let h = hooks();
    let exe = reporting_exe(&h);
    let out = run_cli_script_on_a_terminal(&h, &exe, "noriba-cli msg send --role mac -");
    assert!(out.contains("EXE stdin=[tty] flag=[]"), "{out:?}");
    assert!(out.contains("WSLENV=[WSL_DISTRO_NAME]"), "{out:?}");
    assert!(out.contains("args=[msg send --role mac -]"), "{out:?}");
}

/// #442: a pipe on stdin reaches the exe untouched, also when stdout and
/// stderr are a terminal.
#[test]
fn the_cli_script_passes_a_piped_stdin_on() {
    let h = hooks();
    let exe = reporting_exe(&h);
    let out =
        run_cli_script_on_a_terminal(&h, &exe, "echo piped text | noriba-cli msg send --role mac");
    assert!(
        out.contains("EXE stdin=[read:piped text] flag=[]"),
        "{out:?}"
    );
    assert!(out.contains("WSLENV=[WSL_DISTRO_NAME]"), "{out:?}");
}

/// The WSL wrapper cannot run here (no /mnt/c), but it must at least be a
/// syntactically valid POSIX sh program.
#[test]
fn wsl_wrapper_is_valid_posix_sh() {
    let w = wsl_sh_c_wrapper(Path::new(
        r"C:\Users\me\AppData\Local\noriba\shell-integration",
    ))
    .expect("drive-letter path translates");
    let status = Command::new("/bin/sh")
        .arg("-n")
        .arg("-c")
        .arg(&w)
        .status()
        .expect("run /bin/sh -n");
    assert!(status.success(), "sh -n rejected the wrapper:\n{w}");
}

/// The WSL wrapper around a `terminal open -- <cmd>` command is valid POSIX
/// sh in both forms, and the closing form runs the command with the hook
/// `bin` folder appended to PATH.
#[test]
fn wsl_command_wrapper_is_valid_posix_sh_and_runs_the_command() {
    let hook = Path::new(r"C:\Users\me\AppData\Local\noriba\shell-integration");
    for close_on_exit in [false, true] {
        let w = wsl_sh_c_command_wrapper(hook, r"'echo' 'it'\''s'", close_on_exit)
            .expect("drive-letter path translates");
        let status = Command::new("/bin/sh")
            .arg("-n")
            .arg("-c")
            .arg(&w)
            .status()
            .expect("run /bin/sh -n");
        assert!(status.success(), "sh -n rejected the wrapper:\n{w}");
    }
    let w = wsl_sh_c_command_wrapper(hook, "'sh' '-c' 'echo \"$PATH\"'", true).unwrap();
    let out = Command::new("/bin/sh")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .arg("-c")
        .arg(&w)
        .output()
        .expect("run the wrapper");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "/usr/bin:/bin:/mnt/c/Users/me/AppData/Local/noriba/shell-integration/bin\n"
    );
}
