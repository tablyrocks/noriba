//! v0.5.0-mac.3: `NativePty` must bound the PTY output it buffers
//! internally (backpressure) and hand it out in O(1) per `read` call.
//!
//! Regression for `yes` / `ls -R` making the app progressively slower and
//! Ctrl+C appearing to do nothing: an unbounded reader queue let noriba
//! buffer tens of MiB, then replay that backlog long after the child died.
#![cfg(unix)]

use std::time::{Duration, Instant};

use noriba_pty::{NativePty, Pty, PtyError, PtySpec};

/// Upper bound on bytes noriba itself may hold (must match or exceed the
/// backend's internal bound), plus slack for the kernel PTY buffer and the
/// chunk the reader thread holds while blocked.
const BOUND_PLUS_SLACK: usize = 256 * 1024 + 1024 * 1024;

fn spawn_yes() -> NativePty {
    NativePty::spawn(PtySpec {
        exe: "/bin/sh".into(),
        args: vec!["-c".into(), "yes".into()],
        cols: 80,
        rows: 24,
        cwd: None,
        env: Vec::new(),
    })
    .expect("spawn /bin/sh -c yes")
}

#[test]
fn output_stops_promptly_after_ctrl_c() {
    let mut pty = spawn_yes();
    // Let `yes` run with nobody reading; without backpressure the reader
    // thread keeps buffering everything it can pull off the master.
    std::thread::sleep(Duration::from_secs(1));
    pty.write(b"\x03").expect("write ^C");

    // Keep consuming, as the GUI does: the interrupted child cannot finish
    // exiting until the tty output it already queued has drained (closing
    // the slave waits for it), so under backpressure somebody must read.
    // Stop on `Closed` (reader thread gone, queue drained) or when the
    // deadline / size cap is hit.
    let mut total = 0usize;
    let mut buf = [0u8; 8192];
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut died_at = None;
    loop {
        match pty.read(&mut buf) {
            Ok(0) => std::thread::sleep(Duration::from_millis(1)),
            Ok(n) => total += n,
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
        if died_at.is_none() && !pty.is_alive() {
            died_at = Some(Instant::now());
        }
        if total > BOUND_PLUS_SLACK || Instant::now() > deadline {
            break;
        }
    }
    let died_at = died_at.or_else(|| (!pty.is_alive()).then(Instant::now));
    assert!(
        died_at.is_some_and(|t| t < deadline - Duration::from_secs(5)),
        "child should die within 5s of ^C"
    );
    assert!(
        total <= BOUND_PLUS_SLACK,
        "drained at least {total} bytes after ^C; expected <= {BOUND_PLUS_SLACK}"
    );
}

#[test]
fn reads_stay_cheap_while_output_floods() {
    let mut pty = spawn_yes();
    // Build up whatever backlog the backend allows before measuring.
    std::thread::sleep(Duration::from_secs(2));

    let mut buf = [0u8; 8192];
    let mut times = Vec::with_capacity(200);
    let mut got = 0usize;
    for _ in 0..200 {
        let t = Instant::now();
        let n = pty.read(&mut buf).expect("read while yes runs");
        times.push(t.elapsed());
        got += n;
    }
    let _ = pty.write(b"\x03");
    assert!(got > 0, "expected some output from yes");
    // p95 rather than max, so a single descheduled read on a loaded
    // machine cannot flake the test; the old O(n) memmove made nearly
    // every read cost several milliseconds.
    times.sort();
    let p95 = times[times.len() * 95 / 100];
    assert!(
        p95 < Duration::from_millis(2),
        "p95 read took {p95:?} (max {:?}); expected < 2ms",
        times.last().unwrap()
    );
}

#[test]
fn dropping_pty_releases_reader_blocked_on_full_queue() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let wakes = Arc::new(AtomicUsize::new(0));
    let wakes_cb = wakes.clone();
    let wake: noriba_pty::WakeFn = Arc::new(move || {
        wakes_cb.fetch_add(1, Ordering::Relaxed);
    });
    let pty = NativePty::spawn_with_wake(
        PtySpec {
            exe: "/bin/sh".into(),
            args: vec!["-c".into(), "yes".into()],
            cols: 80,
            rows: 24,
            cwd: None,
            env: Vec::new(),
        },
        Some(wake.clone()),
    )
    .expect("spawn /bin/sh -c yes");

    // Wait until the queue is full and the reader thread is parked in
    // `send` (wake count stops moving).
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut last = usize::MAX;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(200));
        let now = wakes.load(Ordering::Relaxed);
        if now == last && now > 0 {
            break;
        }
        last = now;
    }
    assert!(
        wakes.load(Ordering::Relaxed) > 0,
        "reader never delivered output"
    );

    // Dropping the receiver must unblock the reader (send -> Err), which
    // closes the last master fd, hangs up the child, and lets the waiter
    // thread return. Both threads then drop their clone of `wake`.
    drop(pty);
    let deadline = Instant::now() + Duration::from_secs(10);
    while Arc::strong_count(&wake) > 1 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        Arc::strong_count(&wake),
        1,
        "reader and waiter threads should both exit after drop"
    );
}

#[test]
fn empty_buffer_read_reports_closed_after_exit() {
    // Same contract as `FakePty::read`: a zero-length read still reports
    // `Closed` once the child is gone and all output has been consumed.
    let mut pty = NativePty::spawn(PtySpec {
        exe: "/bin/sh".into(),
        args: vec!["-c".into(), "exit 0".into()],
        cols: 80,
        rows: 24,
        cwd: None,
        env: Vec::new(),
    })
    .expect("spawn /bin/sh -c 'exit 0'");

    let mut buf = [0u8; 4096];
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match pty.read(&mut buf) {
            Ok(_) => std::thread::sleep(Duration::from_millis(10)),
            Err(PtyError::Closed) => break,
            Err(e) => panic!("unexpected read error: {e:?}"),
        }
        assert!(Instant::now() < deadline, "stream never closed");
    }
    assert!(
        matches!(pty.read(&mut []), Err(PtyError::Closed)),
        "empty read after end of stream should be Closed"
    );
}
