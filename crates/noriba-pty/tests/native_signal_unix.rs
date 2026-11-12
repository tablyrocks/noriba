//! v0.5.0-mac.5a (spec §4): a child killed by a signal must surface the
//! signal name in `ProcessExitStatus.signal` so the DEAD header can say
//! "Terminated by signal: …" instead of "Process exited with code 1".
//!
//! Note: on macOS a child dying of SIGSEGV may leave an `sh-*.ips` crash
//! report in `~/Library/Logs/DiagnosticReports/` (ReportCrash handles
//! fatal signals with a core-dump default action). That is harmless.
#![cfg(unix)]

use std::time::{Duration, Instant};

use noriba_pty::{NativePty, ProcessExitStatus, Pty, PtyError, PtySpec};

/// Spawn `/bin/sh -c <script>`, drain its output until it exits, and wait
/// for the waiter thread to publish the exit status.
fn run_sh(script: &str) -> ProcessExitStatus {
    let spec = PtySpec {
        exe: "/bin/sh".into(),
        args: vec!["-c".into(), script.into()],
        cols: 80,
        rows: 24,
        cwd: None,
        env: Vec::new(),
    };
    let mut pty = NativePty::spawn(spec).expect("spawn /bin/sh");
    // Generous: ReportCrash can delay a SIGSEGV death by a second or two.
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut buf = [0u8; 4096];
    while pty.is_alive() && Instant::now() < deadline {
        match pty.read(&mut buf) {
            Ok(_) => {}
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // `alive` can flip (reader EOF) before the waiter stores the status.
    loop {
        if let Some(st) = pty.exit_status() {
            return st;
        }
        assert!(
            Instant::now() < deadline,
            "exit status not captured within 20s for {script:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn sigsegv_death_reports_the_signal_name() {
    let st = run_sh("kill -SEGV $$");
    assert!(!st.success);
    let sig = st.signal.expect("signal name for a SIGSEGV death");
    assert!(sig.contains("Segmentation fault"), "got {sig:?}");
    #[cfg(target_os = "macos")]
    assert_eq!(sig, "Segmentation fault: 11");
}

#[test]
fn sigkill_death_reports_the_signal_name() {
    let st = run_sh("kill -9 $$");
    assert!(!st.success);
    let sig = st.signal.expect("signal name for a SIGKILL death");
    assert!(sig.contains("Killed"), "got {sig:?}");
    #[cfg(target_os = "macos")]
    assert_eq!(sig, "Killed: 9");
}

#[test]
fn plain_exit_code_has_no_signal() {
    let st = run_sh("exit 3");
    assert_eq!(st.code, Some(3));
    assert!(!st.success);
    assert_eq!(st.signal, None);
}
