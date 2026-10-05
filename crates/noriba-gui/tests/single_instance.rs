//! v0.4.21 single instance across real processes. Hermetic: the children
//! are this test binary itself (re-executed with a role in the environment),
//! never the `noriba` binary, and they lock a unique test key, so no real
//! noriba is booted, contended with or activated.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use noriba_gui::platform::{SingleInstanceStatus, acquire_single_instance_with_key};

const ROLE_ENV: &str = "NORIBA_SINGLE_INSTANCE_TEST_ROLE";
const KEY_ENV: &str = "NORIBA_SINGLE_INSTANCE_TEST_KEY";
const TIMEOUT: Duration = Duration::from_secs(10);

/// The child side: acquire `KEY_ENV`, print the outcome, and (role `hold`)
/// keep the lock until stdin closes. A no-op when run as a normal test.
#[test]
fn single_instance_child() {
    let (Ok(role), Ok(key)) = (std::env::var(ROLE_ENV), std::env::var(KEY_ENV)) else {
        return;
    };
    let status = acquire_single_instance_with_key(&key).expect("acquire");
    match &status {
        SingleInstanceStatus::Acquired(_) => println!("SI:ACQUIRED"),
        SingleInstanceStatus::AlreadyRunning => println!("SI:ALREADY_RUNNING"),
    }
    if role == "hold" && matches!(status, SingleInstanceStatus::Acquired(_)) {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
    }
}

struct Instance {
    child: Child,
    lines: Receiver<String>,
}

impl Instance {
    fn spawn(role: &str, key: &str) -> Self {
        Self::spawn_with_env(role, key, &[])
    }

    fn spawn_with_env(role: &str, key: &str, env: &[(&str, &std::path::Path)]) -> Self {
        let mut child = Command::new(std::env::current_exe().expect("test exe"))
            .envs(env.iter().copied())
            .args([
                "--exact",
                "single_instance_child",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(ROLE_ENV, role)
            .env(KEY_ENV, key)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn child");
        let stdout = child.stdout.take().expect("stdout");
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Self { child, lines }
    }

    /// The child's `SI:` outcome (libtest prints it after `test ... `).
    fn outcome(&self) -> String {
        let deadline = Instant::now() + TIMEOUT;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(line) => {
                    if let Some(at) = line.find("SI:") {
                        return line[at..].trim().to_owned();
                    }
                }
                Err(_) => break,
            }
        }
        panic!("child printed no outcome within {TIMEOUT:?}");
    }

    /// Wait for a clean exit, killing the child on timeout.
    fn wait_success(mut self) {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().expect("try_wait") {
                assert!(status.success(), "child exited with {status:?}");
                return;
            }
            if Instant::now() > deadline {
                let _ = self.child.kill();
                panic!("child did not exit within {TIMEOUT:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Let a `hold` child release the lock and exit normally.
    fn release(mut self) {
        drop(self.child.stdin.take());
        self.wait_success();
    }

    /// End a `hold` child without running any destructor (a crash).
    fn kill(mut self) {
        self.child.kill().expect("kill");
        let _ = self.child.wait();
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn unique_key(tag: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("test-{tag}-{}-{nanos}", std::process::id())
}

/// Removes the key's files (the Windows `.pid` in `%TEMP%`, the macOS
/// `.lock` in the launchd user temp dir) when dropped, also when the test
/// panics.
struct Cleanup(Vec<String>);

impl Drop for Cleanup {
    fn drop(&mut self) {
        for key in &self.0 {
            let _ = std::fs::remove_file(
                std::env::temp_dir().join(format!("noriba-instance-{key}.pid")),
            );
            #[cfg(target_os = "macos")]
            let _ =
                std::fs::remove_file(noriba_gui::platform::macos::single_instance::lock_path(key));
        }
    }
}

#[test]
fn a_second_process_reports_already_running_until_the_first_exits() {
    let key = unique_key("exit");
    let _cleanup = Cleanup(vec![key.clone()]);
    let first = Instance::spawn("hold", &key);
    assert_eq!(first.outcome(), "SI:ACQUIRED");

    let second = Instance::spawn("probe", &key);
    assert_eq!(second.outcome(), "SI:ALREADY_RUNNING");
    second.wait_success();

    first.release();
    let third = Instance::spawn("probe", &key);
    assert_eq!(
        third.outcome(),
        "SI:ACQUIRED",
        "the lock is free after a normal exit"
    );
    third.wait_success();
}

#[test]
fn the_lock_is_released_when_the_first_process_crashes() {
    let key = unique_key("crash");
    let _cleanup = Cleanup(vec![key.clone()]);
    let first = Instance::spawn("hold", &key);
    assert_eq!(first.outcome(), "SI:ACQUIRED");
    first.kill();

    // The OS drops an abandoned mutex / flock with the process.
    let next = Instance::spawn("probe", &key);
    assert_eq!(next.outcome(), "SI:ACQUIRED");
    next.wait_success();
}

#[test]
fn different_keys_do_not_block_each_other() {
    let (a, b) = (unique_key("a"), unique_key("b"));
    let _cleanup = Cleanup(vec![a.clone(), b.clone()]);
    let first = Instance::spawn("hold", &a);
    assert_eq!(first.outcome(), "SI:ACQUIRED");
    let other = Instance::spawn("probe", &b);
    assert_eq!(other.outcome(), "SI:ACQUIRED");
    other.wait_success();
    first.release();
}

/// A shell that sets its own `TMPDIR` (e.g. `/tmp`) must not get a lock of
/// its own: a terminal launch and a Finder launch would both be primaries.
#[cfg(target_os = "macos")]
#[test]
fn a_launch_with_another_tmpdir_still_finds_the_running_instance() {
    let key = unique_key("tmpdir");
    let _cleanup = Cleanup(vec![key.clone()]);
    let (a, b) = (
        tempfile::tempdir().expect("tempdir a"),
        tempfile::tempdir().expect("tempdir b"),
    );
    let first = Instance::spawn_with_env("hold", &key, &[("TMPDIR", a.path())]);
    assert_eq!(first.outcome(), "SI:ACQUIRED");
    let second = Instance::spawn_with_env("probe", &key, &[("TMPDIR", b.path())]);
    assert_eq!(second.outcome(), "SI:ALREADY_RUNNING");
    second.wait_success();
    first.release();
}
