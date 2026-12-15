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

#[test]
fn a_guard_whose_lock_was_taken_over_does_not_delete_the_new_holders_file() {
    let (t, d) = dir();
    let first = d.lock_with(SHORT, POLL, NEVER_STALE).unwrap();
    // A waiter judged the first holder stale and replaced the file.
    let lock = t.path().join("sdd.lock");
    fs::remove_file(&lock).unwrap();
    let second = d.lock_with(SHORT, POLL, NEVER_STALE).unwrap();
    drop(first);
    assert!(
        lock.exists(),
        "the first guard removed the second holder's lock"
    );
    drop(second);
    assert!(!lock.exists());
}

#[test]
fn the_lock_file_holds_the_pid_and_a_nonce() {
    let (t, d) = dir();
    let _g = d.lock_with(SHORT, POLL, NEVER_STALE).unwrap();
    let text = fs::read_to_string(t.path().join("sdd.lock")).unwrap();
    let mut words = text.split_whitespace();
    assert_eq!(words.next(), Some(std::process::id().to_string().as_str()));
    assert!(
        words.next().is_some_and(|n| n.parse::<u128>().is_ok()),
        "{text}"
    );
}

#[test]
fn two_locks_of_one_process_hold_different_tokens() {
    let (t, d) = dir();
    let g1 = d.lock_with(SHORT, POLL, NEVER_STALE).unwrap();
    let first = fs::read_to_string(t.path().join("sdd.lock")).unwrap();
    drop(g1);
    let _g2 = d.lock_with(SHORT, POLL, NEVER_STALE).unwrap();
    let second = fs::read_to_string(t.path().join("sdd.lock")).unwrap();
    assert_ne!(first, second);
}

#[test]
fn register_appends_and_registered_reads_back() {
    let (t, d) = dir();
    assert_eq!(d.registered().unwrap(), Vec::<(String, String)>::new());
    d.register("tid-1", "worker").unwrap();
    d.register("tid-2", "reviewer").unwrap();
    assert_eq!(
        fs::read_to_string(t.path().join("terminals.txt")).unwrap(),
        "tid-1 worker\ntid-2 reviewer\n"
    );
    assert_eq!(
        d.registered().unwrap(),
        vec![
            ("tid-1".to_string(), "worker".to_string()),
            ("tid-2".to_string(), "reviewer".to_string())
        ]
    );
    // The lock is released and no temp file is left.
    assert!(!t.path().join("sdd.lock").exists());
    let names: Vec<String> = fs::read_dir(t.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["terminals.txt".to_string()]);
}

#[test]
fn unregister_drops_only_its_line_and_keeps_the_others() {
    let (t, d) = dir();
    d.register("tid-1", "worker").unwrap();
    d.register("tid-2", "reviewer").unwrap();
    d.register("tid-3", "worker").unwrap();
    d.unregister("tid-2").unwrap();
    assert_eq!(
        fs::read_to_string(t.path().join("terminals.txt")).unwrap(),
        "tid-1 worker\ntid-3 worker\n"
    );
    // An absent ID, and an absent file, are not errors.
    d.unregister("tid-9").unwrap();
    d.unregister("tid-1").unwrap();
    d.unregister("tid-3").unwrap();
    assert_eq!(d.registered().unwrap(), Vec::<(String, String)>::new());
    let (t2, empty) = dir();
    empty.unregister("tid-1").unwrap();
    assert!(!t.path().join("sdd.lock").exists());
    assert!(!t2.path().join("sdd.lock").exists());
}

#[test]
fn idle_minutes_defaults_to_10_without_an_environment_file() {
    let (_t, d) = dir();
    assert_eq!(d.idle_minutes(), 10);
}

#[test]
fn idle_minutes_is_read_from_environment_md() {
    let (t, d) = dir();
    fs::write(
        t.path().join("environment.md"),
        "# Environment\n- shell: pwsh\n- idle_minutes: 25\n- wake: wait\n",
    )
    .unwrap();
    assert_eq!(d.idle_minutes(), 25);
}

#[test]
fn an_invalid_idle_minutes_falls_back_to_10() {
    let (t, d) = dir();
    for bad in ["0", "-3", "abc", "", "1.5", "99999999999999999999", "5 min"] {
        fs::write(
            t.path().join("environment.md"),
            format!("- idle_minutes: {bad}\n"),
        )
        .unwrap();
        assert_eq!(d.idle_minutes(), 10, "{bad:?}");
    }
    // The key must be the whole word at the start of a list line.
    fs::write(
        t.path().join("environment.md"),
        "idle_minutes: 7\n- x_idle_minutes: 7\n",
    )
    .unwrap();
    assert_eq!(d.idle_minutes(), 10);
}

#[test]
fn replace_removes_a_leftover_tmp_of_its_name_and_writes_a_fresh_file() {
    let (t, d) = dir();
    let tmp = t.path().join(format!("a.txt.{}.tmp", std::process::id()));
    fs::write(&tmp, "stale leftover").unwrap();
    d.replace("a.txt", "fresh").unwrap();
    assert_eq!(d.read("a.txt").unwrap().as_deref(), Some("fresh"));
    assert!(!tmp.exists());
}

#[cfg(unix)]
#[test]
fn replace_does_not_follow_a_symlink_planted_at_its_tmp_name() {
    let (t, d) = dir();
    let victim = t.path().join("victim.txt");
    fs::write(&victim, "keep").unwrap();
    let tmp = t.path().join(format!("a.txt.{}.tmp", std::process::id()));
    std::os::unix::fs::symlink(&victim, &tmp).unwrap();
    d.replace("a.txt", "fresh").unwrap();
    assert_eq!(fs::read_to_string(&victim).unwrap(), "keep");
    assert_eq!(d.read("a.txt").unwrap().as_deref(), Some("fresh"));
}
