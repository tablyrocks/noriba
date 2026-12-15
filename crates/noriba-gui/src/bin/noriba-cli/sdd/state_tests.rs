use super::*;
use std::fs;

fn dir() -> (tempfile::TempDir, SddDir) {
    let t = tempfile::tempdir().unwrap();
    let d = SddDir::open(t.path()).unwrap();
    (t, d)
}

const SHORT: Duration = Duration::from_millis(120);
const POLL: Duration = Duration::from_millis(10);
const NEVER_STALE: Duration = Duration::from_secs(3600);

#[test]
fn open_refuses_a_file() {
    let t = tempfile::tempdir().unwrap();
    let f = t.path().join("plain");
    fs::write(&f, "x").unwrap();
    let e = SddDir::open(&f).err().expect("a file is refused");
    assert!(e.to_string().contains("not a directory"), "{e}");
}

#[test]
fn open_refuses_a_missing_path() {
    let t = tempfile::tempdir().unwrap();
    assert!(SddDir::open(&t.path().join("nope")).is_err());
}

#[cfg(unix)]
#[test]
fn open_refuses_a_symlink() {
    let t = tempfile::tempdir().unwrap();
    let real = t.path().join("real");
    fs::create_dir(&real).unwrap();
    let link = t.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let e = SddDir::open(&link).err().expect("a symlink is refused");
    assert!(e.to_string().contains("symlink"), "{e}");
}

#[test]
fn open_accepts_a_directory_and_keeps_its_path() {
    let (t, d) = dir();
    assert_eq!(d.path(), t.path());
}

#[test]
fn read_of_a_missing_file_is_none() {
    let (_t, d) = dir();
    assert_eq!(d.read("nothing.txt").unwrap(), None);
}

#[test]
fn replace_writes_overwrites_and_leaves_no_tmp() {
    let (t, d) = dir();
    d.replace("a.txt", "one").unwrap();
    assert_eq!(d.read("a.txt").unwrap().as_deref(), Some("one"));
    // The second call renames over an existing file (the Windows case too).
    d.replace("a.txt", "two").unwrap();
    assert_eq!(d.read("a.txt").unwrap().as_deref(), Some("two"));
    let names: Vec<String> = fs::read_dir(t.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["a.txt".to_string()]);
}

#[test]
fn a_second_lock_fails_after_the_timeout_and_the_first_stays() {
    let (t, d) = dir();
    let first = d.lock_with(SHORT, POLL, NEVER_STALE).unwrap();
    let started = std::time::Instant::now();
    let e = d
        .lock_with(SHORT, POLL, NEVER_STALE)
        .err()
        .expect("the lock is held");
    assert!(started.elapsed() >= SHORT);
    assert_eq!(e.kind(), io::ErrorKind::TimedOut, "{e}");
    assert!(t.path().join("sdd.lock").exists());
    drop(first);
}

#[test]
fn dropping_the_guard_removes_the_lock_file() {
    let (t, d) = dir();
    let g = d.lock_with(SHORT, POLL, NEVER_STALE).unwrap();
    assert!(t.path().join("sdd.lock").exists());
    drop(g);
    assert!(!t.path().join("sdd.lock").exists());
    // And it can be taken again.
    d.lock_with(SHORT, POLL, NEVER_STALE).unwrap();
}

#[test]
fn a_stale_lock_is_taken_over() {
    let (t, d) = dir();
    fs::write(t.path().join("sdd.lock"), "").unwrap();
    // Any lock is older than a zero stale age.
    let g = d.lock_with(SHORT, POLL, Duration::ZERO).unwrap();
    drop(g);
    assert!(!t.path().join("sdd.lock").exists());
}

#[test]
fn a_fresh_lock_is_not_taken_over() {
    let (t, d) = dir();
    fs::write(t.path().join("sdd.lock"), "").unwrap();
    assert!(d.lock_with(SHORT, POLL, NEVER_STALE).is_err());
    assert!(t.path().join("sdd.lock").exists());
}
