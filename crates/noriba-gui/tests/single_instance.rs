use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

struct ChildGuard(Option<std::process::Child>);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        if let Some(mut child) = self.0.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

#[test]
fn test_duplicate_instance_exits_cleanly() {
    let exe = env!("CARGO_BIN_EXE_noriba");

    let tmp = tempfile::tempdir().expect("tempdir");
    let log1 = tmp.path().join("primary.log");
    let log2 = tmp.path().join("secondary.log");

    // Spawn primary process. Give it isolated trace log to be hermetic.
    let primary = Command::new(exe)
        .env("NORIBA_TRACE_LOG", &log1)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn primary noriba");
    let primary_pid = primary.id();
    let mut primary_guard = ChildGuard(Some(primary));

    // Poll until primary process acquires the single-instance lock and writes its PID.
    let key = noriba_gui::platform::exe_hash_key(std::path::Path::new(exe));
    let win_pid_file = std::env::temp_dir().join(format!("noriba-instance-{key}.pid"));
    let mac_lock_file = std::env::temp_dir().join(format!("noriba-instance-{key}.lock"));

    let poll_start = Instant::now();
    let mut ready = false;
    while poll_start.elapsed() < Duration::from_secs(5) {
        if let Some(Ok(Some(exit_status))) = primary_guard.0.as_mut().map(|c| c.try_wait()) {
            panic!("primary process exited prematurely with status: {exit_status:?}");
        }

        let pid_matches = std::fs::read_to_string(&win_pid_file)
            .or_else(|_| std::fs::read_to_string(&mac_lock_file))
            .map(|content| content.trim() == primary_pid.to_string())
            .unwrap_or(false);
        if pid_matches {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        ready,
        "primary process failed to acquire single instance lock within 5 seconds"
    );

    // Spawn secondary process pointing to the exact same binary
    let secondary_start = Instant::now();
    let secondary_output = Command::new(exe)
        .env("NORIBA_TRACE_LOG", &log2)
        .stdin(Stdio::null())
        .output()
        .expect("failed to run secondary noriba");

    // Secondary must exit cleanly with code 0 in short order (e.g. within 5 seconds)
    assert!(
        secondary_output.status.success(),
        "secondary process failed with status: {:?}",
        secondary_output.status
    );
    assert!(
        secondary_start.elapsed() < Duration::from_secs(5),
        "secondary took too long to exit: {:?}",
        secondary_start.elapsed()
    );

    // Clean up primary process explicitly
    drop(primary_guard);
}
