#![cfg(target_os = "windows")]

use noriba_pty::{NativePty, Pty, PtyError, PtySpec};
use std::ffi::OsString;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn conpty_spawns_powershell_and_reads_some_output_within_timeout() {
    let spec = PtySpec {
        exe: PathBuf::from("powershell.exe"),
        args: vec![
            "-NoLogo".into(),
            "-NoProfile".into(),
            "-Command".into(),
            "Write-Output HELLO_NORIBA".into(),
        ],
        cols: 80,
        rows: 24,
        cwd: None,
        env: Vec::new(),
    };
    noriba_pty::conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(spec).expect("spawn should succeed");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut accumulated = Vec::new();
    let mut buf = [0u8; 4096];
    while Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(0) => thread::sleep(Duration::from_millis(50)),
            Ok(n) => {
                accumulated.extend_from_slice(&buf[..n]);
                if String::from_utf8_lossy(&accumulated).contains("HELLO_NORIBA") {
                    return;
                }
            }
            Err(_) => break,
        }
    }
    let s = String::from_utf8_lossy(&accumulated);
    panic!(
        "Expected 'HELLO_NORIBA' in ConPTY output within 5s; got: {}",
        s
    );
}

#[test]
fn conpty_captures_exit_code() {
    let spec = PtySpec {
        exe: "cmd.exe".into(),
        args: vec!["/C".into(), "exit 42".into()],
        cwd: None,
        cols: 80,
        rows: 24,
        env: Vec::new(),
    };
    noriba_pty::conpty::ensure_for_tests();
    let pty = NativePty::spawn(spec).expect("spawn cmd");
    // Wait for exit
    let start = std::time::Instant::now();
    while pty.is_alive() && start.elapsed() < std::time::Duration::from_secs(5) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(!pty.is_alive());
    let status = pty.exit_status().expect("exit status captured");
    assert_eq!(status.code, Some(42));
    assert!(!status.success);
}

/// v0.5.0-mac.5a: `PtySpec.env` reaches the ConPTY child as well.
#[test]
fn conpty_applies_spec_env() {
    let spec = PtySpec {
        exe: "cmd.exe".into(),
        args: vec!["/C".into(), "echo [%NORIBA_PTY_ENV_TEST%]".into()],
        cols: 80,
        rows: 24,
        cwd: None,
        env: vec![("NORIBA_PTY_ENV_TEST".into(), "hello-conpty".into())],
    };
    noriba_pty::conpty::ensure_for_tests();
    let mut pty = NativePty::spawn(spec).expect("spawn cmd");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    while std::time::Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
        if String::from_utf8_lossy(&out).contains("[hello-conpty]") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(
        String::from_utf8_lossy(&out).contains("[hello-conpty]"),
        "got {:?}",
        String::from_utf8_lossy(&out)
    );
}

// ---- Phase 1 helpers (shared by ignored bench tests below) ----

fn spawn_ps(idx: usize) -> Result<NativePty, PtyError> {
    let spec = PtySpec {
        exe: PathBuf::from("powershell.exe"),
        args: vec![OsString::from("-NoLogo"), OsString::from("-NoExit")],
        cols: 120,
        rows: 40,
        cwd: None,
        env: Vec::new(),
    };
    noriba_pty::conpty::ensure_for_tests();
    let pty = NativePty::spawn(spec)?;
    eprintln!("[phase1] spawned session-{idx:02}");
    Ok(pty)
}

/// Drain any startup banner bytes so the subsequent load-phase counts
/// don't include the prompt / banner noise.
fn drain_briefly(sessions: &mut [NativePty], ms: u64) {
    thread::sleep(Duration::from_millis(ms));
    let mut buf = [0u8; 8192];
    for s in sessions.iter_mut() {
        while let Ok(n) = s.read(&mut buf) {
            if n == 0 {
                break;
            }
        }
    }
}

/// Round-robin read across all sessions until `duration` elapses. Returns
/// per-session (bytes_read, lines_read). Lines are approximated by
/// counting `\n` occurrences.
fn pump_and_count(sessions: &mut [NativePty], duration: Duration) -> Vec<(u64, u64)> {
    let mut stats: Vec<(u64, u64)> = vec![(0, 0); sessions.len()];
    let deadline = Instant::now() + duration;
    let mut buf = [0u8; 8192];
    while Instant::now() < deadline {
        let mut any = false;
        for (s, (bytes, lines)) in sessions.iter_mut().zip(stats.iter_mut()) {
            if let Ok(n) = s.read(&mut buf)
                && n > 0
            {
                any = true;
                *bytes += n as u64;
                *lines += buf[..n].iter().filter(|&&b| b == b'\n').count() as u64;
            }
        }
        if !any {
            thread::sleep(Duration::from_millis(2));
        }
    }
    stats
}

/// Manual bench: spawn 10 PowerShell sessions, each running a script that
/// writes ~100 lines/sec for 30s (3000 lines total). Prints per-session
/// byte/line counts and spawn/teardown timing. Ignored by default; run
/// with:
///
///     cargo test -p noriba-pty --test conpty_smoke -- \
///         --ignored --nocapture bench_n10_normal_load_manual
///
/// While the test is running, keep Task Manager visible (with Handles
/// column enabled) to observe memory / handle / thread footprint.
#[test]
#[ignore]
fn bench_n10_normal_load_manual() {
    const N: usize = 10;
    const LOAD_SECS: u64 = 30;

    eprintln!("=== Phase 1: bench_n10_normal_load_manual (N={N}, load={LOAD_SECS}s) ===");
    eprintln!("[phase1] BEFORE STARTING: note Task Manager values for this test process");
    eprintln!("[phase1]                  Working Set / Handles / Threads columns");
    eprintln!("[phase1] Test starts in 5 seconds...");
    thread::sleep(Duration::from_secs(5));

    let spawn_start = Instant::now();
    let mut sessions: Vec<NativePty> = Vec::with_capacity(N);
    let mut spawn_errors = 0usize;
    for idx in 0..N {
        match spawn_ps(idx) {
            Ok(p) => sessions.push(p),
            Err(e) => {
                eprintln!("[phase1] spawn-{idx:02} FAILED: {e:?}");
                spawn_errors += 1;
            }
        }
    }
    let spawn_elapsed = spawn_start.elapsed();
    eprintln!(
        "[phase1] spawn: {}/{N} succeeded, {spawn_errors} failed, elapsed={:.3}s",
        sessions.len(),
        spawn_elapsed.as_secs_f64()
    );
    assert!(
        !sessions.is_empty(),
        "Phase 1 aborted: zero sessions spawned"
    );

    drain_briefly(&mut sessions, 500);

    let load_script =
        b"1..3000 | ForEach-Object { Write-Host \"line $_\" ; Start-Sleep -Milliseconds 10 }\r\n";
    for (idx, s) in sessions.iter_mut().enumerate() {
        if let Err(e) = s.write(load_script) {
            eprintln!("[phase1] write-{idx:02} FAILED: {e:?}");
        }
    }

    eprintln!("[phase1] load injected. Note Task Manager PEAK values during next {LOAD_SECS}s.");
    let stats = pump_and_count(&mut sessions, Duration::from_secs(LOAD_SECS));

    eprintln!("[phase1] --- per-session stats ---");
    for (idx, (bytes, lines)) in stats.iter().enumerate() {
        let alive = sessions[idx].is_alive();
        eprintln!("[phase1]   session-{idx:02}: bytes={bytes:>8} lines={lines:>5} alive={alive}");
    }
    let total_bytes: u64 = stats.iter().map(|(b, _)| *b).sum();
    let total_lines: u64 = stats.iter().map(|(_, l)| *l).sum();
    eprintln!("[phase1]   TOTAL:      bytes={total_bytes:>8} lines={total_lines:>5}");

    eprintln!("[phase1] AFTER LOAD: note Task Manager values one more time");
    eprintln!("[phase1] Waiting 3s before teardown so values stabilize...");
    thread::sleep(Duration::from_secs(3));

    let td_start = Instant::now();
    drop(sessions);
    eprintln!(
        "[phase1] teardown: {:.3}s",
        td_start.elapsed().as_secs_f64()
    );
    eprintln!("=== bench_n10_normal_load_manual DONE ===");
}

/// Manual bench: 10 sessions, each running an unthrottled 30000-line
/// write loop. Aim: see what happens when the mpsc channel between the
/// reader thread and the consumer is under maximum pressure. Run with:
///
///     cargo test -p noriba-pty --test conpty_smoke -- \
///         --ignored --nocapture bench_n10_burst_manual
#[test]
#[ignore]
fn bench_n10_burst_manual() {
    const N: usize = 10;
    const LOAD_SECS: u64 = 30;

    eprintln!("=== Phase 1: bench_n10_burst_manual (N={N}, load={LOAD_SECS}s) ===");
    eprintln!("[phase1] BEFORE STARTING: note Task Manager values (baseline)");
    eprintln!("[phase1] Test starts in 5 seconds...");
    thread::sleep(Duration::from_secs(5));

    let mut sessions: Vec<NativePty> = Vec::with_capacity(N);
    for idx in 0..N {
        match spawn_ps(idx) {
            Ok(p) => sessions.push(p),
            Err(e) => eprintln!("[phase1] spawn-{idx:02} FAILED: {e:?}"),
        }
    }
    assert!(!sessions.is_empty());
    drain_briefly(&mut sessions, 500);

    // No Start-Sleep — as fast as PowerShell can emit.
    let burst_script = b"1..30000 | ForEach-Object { Write-Host \"burst-line $_\" }\r\n";
    for s in sessions.iter_mut() {
        let _ = s.write(burst_script);
    }
    eprintln!("[phase1] burst injected. Watch Task Manager for the next {LOAD_SECS}s.");

    let stats = pump_and_count(&mut sessions, Duration::from_secs(LOAD_SECS));
    eprintln!("[phase1] --- per-session stats ---");
    for (idx, (bytes, lines)) in stats.iter().enumerate() {
        eprintln!(
            "[phase1]   session-{idx:02}: bytes={bytes:>10} lines={lines:>6} alive={}",
            sessions[idx].is_alive()
        );
    }
    let total_bytes: u64 = stats.iter().map(|(b, _)| *b).sum();
    eprintln!("[phase1]   TOTAL bytes={total_bytes}");

    eprintln!("[phase1] AFTER LOAD: note Task Manager PEAK values (this run)");
    thread::sleep(Duration::from_secs(3));
    let td_start = Instant::now();
    drop(sessions);
    eprintln!(
        "[phase1] teardown: {:.3}s",
        td_start.elapsed().as_secs_f64()
    );
    eprintln!("=== bench_n10_burst_manual DONE ===");
}

/// Manual bench: 5 sessions where session-00 runs an infinite
/// `Write-Host` loop and the other 4 run the same normal load as
/// bench_n10_normal_load_manual. Aim: verify that the runaway
/// session does not starve the others. Run with:
///
///     cargo test -p noriba-pty --test conpty_smoke -- \
///         --ignored --nocapture bench_n5_runaway_manual
///
/// The runaway session is killed by teardown (drop). Its byte count
/// is expected to dominate; the key observation is whether the other
/// 4 sessions still complete their 3000 lines within LOAD_SECS.
#[test]
#[ignore]
fn bench_n5_runaway_manual() {
    const N: usize = 5;
    const LOAD_SECS: u64 = 30;

    eprintln!("=== Phase 1: bench_n5_runaway_manual (N={N}, load={LOAD_SECS}s) ===");
    eprintln!("[phase1] BEFORE STARTING: note Task Manager values (baseline)");
    eprintln!("[phase1] Test starts in 5 seconds...");
    thread::sleep(Duration::from_secs(5));

    let mut sessions: Vec<NativePty> = Vec::with_capacity(N);
    for idx in 0..N {
        match spawn_ps(idx) {
            Ok(p) => sessions.push(p),
            Err(e) => eprintln!("[phase1] spawn-{idx:02} FAILED: {e:?}"),
        }
    }
    assert!(sessions.len() >= 2, "runaway test needs >= 2 sessions");
    drain_briefly(&mut sessions, 500);

    let runaway_script = b"while ($true) { Write-Host \"runaway\" }\r\n";
    let normal_script =
        b"1..3000 | ForEach-Object { Write-Host \"line $_\" ; Start-Sleep -Milliseconds 10 }\r\n";
    for (idx, s) in sessions.iter_mut().enumerate() {
        let script: &[u8] = if idx == 0 {
            runaway_script
        } else {
            normal_script
        };
        let _ = s.write(script);
    }
    eprintln!("[phase1] runaway on session-00, normal load on others. Pumping {LOAD_SECS}s...");

    let stats = pump_and_count(&mut sessions, Duration::from_secs(LOAD_SECS));
    eprintln!("[phase1] --- per-session stats ---");
    for (idx, (bytes, lines)) in stats.iter().enumerate() {
        let role = if idx == 0 { "runaway" } else { "normal " };
        eprintln!(
            "[phase1]   session-{idx:02} [{role}]: bytes={bytes:>10} lines={lines:>6} alive={}",
            sessions[idx].is_alive()
        );
    }
    eprintln!(
        "[phase1] KEY CHECK: sessions 01..04 should each show ~3000 lines. \
         Significantly fewer = runaway is starving them."
    );

    thread::sleep(Duration::from_secs(3));
    let td_start = Instant::now();
    drop(sessions);
    eprintln!(
        "[phase1] teardown (kills runaway): {:.3}s",
        td_start.elapsed().as_secs_f64()
    );
    eprintln!("=== bench_n5_runaway_manual DONE ===");
}
