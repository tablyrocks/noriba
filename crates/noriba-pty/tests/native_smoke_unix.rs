//! v0.5.0-mac.1a: unix smoke test for `NativePty`.
//!
//! Compiled for macOS by `cargo check-mac` but NOT executed in mac.1a
//! (no macOS host). Running it on a real Mac is the first task of
//! v0.5.0-mac.2.
#![cfg(unix)]

use std::time::{Duration, Instant};

use noriba_pty::{NativePty, Pty, PtyError, PtySpec};

#[test]
fn native_pty_runs_sh_and_reports_exit_code() {
    let spec = PtySpec {
        exe: "/bin/sh".into(),
        args: vec!["-c".into(), "echo hi; exit 3".into()],
        cols: 80,
        rows: 24,
        cwd: None,
        env: Vec::new(),
    };
    let mut pty = NativePty::spawn(spec).expect("spawn /bin/sh");

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    while pty.is_alive() && Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(n) => out.extend_from_slice(&buf[..n]),
            // The reader thread has exited and its buffer is drained —
            // treat this as end-of-stream, same as the drain loop below.
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // Drain whatever arrived between the last read and the exit flip.
    loop {
        match pty.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
    }

    assert!(!pty.is_alive(), "child should have exited within 10s");
    assert!(
        String::from_utf8_lossy(&out).contains("hi"),
        "expected `hi` in output, got {:?}",
        String::from_utf8_lossy(&out)
    );

    // `alive` may flip false before the waiter thread finishes storing the
    // exit status (the reader thread's EOF can race the waiter's
    // `child.wait()` return) — poll until it lands or the deadline passes.
    let mut exit_status = pty.exit_status();
    while exit_status.is_none() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
        exit_status = pty.exit_status();
    }

    assert_eq!(exit_status.and_then(|s| s.code), Some(3));
}

/// Read everything `pty` prints until its child exits (or 10 s pass),
/// then drain whatever arrived between the last read and the exit flip.
fn collect_until_exit(pty: &mut NativePty) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    while pty.is_alive() && Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    loop {
        match pty.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
    }
    assert!(!pty.is_alive(), "child should have exited within 10s");
    out
}

/// v0.5.0-mac.5a: `PtySpec.env` adds new variables and overrides
/// inherited ones (HOME), while everything else is still inherited (PATH).
///
/// The overriding HOME must be an existing directory: with `cwd: None`,
/// portable-pty 0.8.1 (`CommandBuilder::as_command`) chdirs the child to
/// `HOME` read from the *builder's* env, so a missing directory makes the
/// spawn fail with ENOENT (verified).
#[test]
fn native_pty_applies_spec_env_on_top_of_inherited_env() {
    let home = std::env::temp_dir().join(format!("noriba-env-home-{}", std::process::id()));
    std::fs::create_dir_all(&home).expect("create temp HOME");
    let home_str = home.to_str().expect("utf-8 temp dir").to_owned();
    let spec = PtySpec {
        exe: "/bin/sh".into(),
        args: vec![
            "-c".into(),
            r#"printf '[%s][%s][%s]' "$NORIBA_PTY_ENV_TEST" "$HOME" "${PATH:+path-set}""#.into(),
        ],
        cols: 80,
        rows: 24,
        cwd: None,
        env: vec![
            ("NORIBA_PTY_ENV_TEST".into(), "hello world".into()),
            ("HOME".into(), home_str.clone()),
        ],
    };
    let mut pty = NativePty::spawn(spec).expect("spawn /bin/sh");
    let out = String::from_utf8_lossy(&collect_until_exit(&mut pty)).into_owned();
    let _ = std::fs::remove_dir_all(&home);
    assert!(
        out.contains(&format!("[hello world][{home_str}][path-set]")),
        "expected spec env applied over the inherited env, got {out:?}"
    );
}

/// A later duplicate key wins (the pairs are applied in order).
#[test]
fn native_pty_spec_env_last_duplicate_wins() {
    let spec = PtySpec {
        exe: "/bin/sh".into(),
        args: vec!["-c".into(), r#"printf '[%s]' "$NORIBA_PTY_DUP""#.into()],
        cols: 80,
        rows: 24,
        cwd: None,
        env: vec![
            ("NORIBA_PTY_DUP".into(), "first".into()),
            ("NORIBA_PTY_DUP".into(), "second".into()),
        ],
    };
    let mut pty = NativePty::spawn(spec).expect("spawn /bin/sh");
    let out = String::from_utf8_lossy(&collect_until_exit(&mut pty)).into_owned();
    assert!(out.contains("[second]"), "got {out:?}");
}
