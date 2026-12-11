use super::*;
use crate::demo::report::parse_result;
use serde_json::json;

const A: &str = "35b404f4-b951-425d-9ccf-9c5edd03a6d7";
const B: &str = "6f61aa13-6783-47a2-a813-9cf1a7d5fc47";

fn base() -> tempfile::TempDir {
    tempfile::tempdir().expect("temp dir")
}

#[test]
fn create_twice_gives_two_different_directories() {
    let base = base();
    let one = RunDir::create(base.path()).unwrap();
    let two = RunDir::create(base.path()).unwrap();
    assert_ne!(one.path(), two.path());
    assert!(one.path().is_dir() && two.path().is_dir());
    for dir in [&one, &two] {
        let name = dir.path().file_name().unwrap().to_str().unwrap();
        let id = name.strip_prefix("noriba-demo-").expect("prefix");
        assert!(uuid::Uuid::parse_str(id).is_ok(), "{name}");
        assert_eq!(dir.path().parent(), Some(base.path()));
    }
}

#[test]
fn an_existing_name_is_an_error_and_is_never_reused() {
    let base = base();
    let first = RunDir::create_named(base.path(), "noriba-demo-fixed").unwrap();
    first.log("kept").unwrap();
    let err = RunDir::create_named(base.path(), "noriba-demo-fixed")
        .err()
        .expect("a collision must fail");
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    // The first directory is untouched.
    assert_eq!(
        std::fs::read_to_string(first.path().join("controller.log")).unwrap(),
        "kept\n"
    );
}

#[test]
fn a_missing_base_is_an_error_not_created() {
    let base = base();
    let missing = base.path().join("no").join("such");
    assert!(RunDir::create(&missing).is_err());
    assert!(!missing.exists());
}

#[test]
fn open_existing_opens_a_directory() {
    let base = base();
    let made = RunDir::create(base.path()).unwrap();
    let opened = RunDir::open_existing(made.path()).unwrap();
    assert_eq!(opened.path(), made.path());
}

#[test]
fn open_existing_refuses_a_file_and_says_so() {
    let base = base();
    let file = base.path().join("plain");
    std::fs::write(&file, b"x").unwrap();
    let err = RunDir::open_existing(&file)
        .err()
        .expect("a file is refused");
    assert!(err.to_string().contains("not a directory"), "{err}");
}

#[test]
fn open_existing_refuses_a_missing_path() {
    let base = base();
    assert!(RunDir::open_existing(&base.path().join("absent")).is_err());
}

#[cfg(unix)]
#[test]
fn open_existing_refuses_a_symlink_and_says_so() {
    let base = base();
    let real = RunDir::create(base.path()).unwrap();
    let link = base.path().join("link");
    std::os::unix::fs::symlink(real.path(), &link).unwrap();
    let err = RunDir::open_existing(&link)
        .err()
        .expect("a symlink is refused");
    assert!(err.to_string().contains("symlink"), "{err}");
}

#[test]
fn register_unregister_and_registered_round_trip() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    assert!(dir.registered().unwrap().is_empty());
    dir.register(A, "demo-worker").unwrap();
    dir.register(B, "demo-reviewer").unwrap();
    assert_eq!(dir.registered().unwrap(), vec![A, B]);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("terminals.txt")).unwrap(),
        format!("{A} demo-worker\n{B} demo-reviewer\n")
    );
    dir.unregister(A).unwrap();
    assert_eq!(dir.registered().unwrap(), vec![B]);
    dir.unregister(B).unwrap();
    assert!(dir.registered().unwrap().is_empty());
}

#[test]
fn unregistering_an_unknown_tid_changes_nothing() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    // No file yet: still fine, and it does not create one that lists anything.
    dir.unregister(A).unwrap();
    assert!(dir.registered().unwrap().is_empty());
    dir.register(B, "demo-worker").unwrap();
    dir.unregister(A).unwrap();
    assert_eq!(dir.registered().unwrap(), vec![B]);
}

#[test]
fn registered_skips_blank_lines_and_keeps_file_order() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    std::fs::write(
        dir.path().join("terminals.txt"),
        format!("\n{B} demo-reviewer\n\n  \n{A} demo-worker\n"),
    )
    .unwrap();
    assert_eq!(dir.registered().unwrap(), vec![B, A]);
}

#[test]
fn a_log_line_is_appended_and_sanitised() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    dir.log("step 1/12 open-worker").unwrap();
    dir.log("evil \x1b[31m\u{202e}text\u{7}\nsecond line")
        .unwrap();
    let written = std::fs::read_to_string(dir.path().join("controller.log")).unwrap();
    let lines: Vec<&str> = written.lines().collect();
    assert_eq!(lines[0], "step 1/12 open-worker");
    assert_eq!(lines.len(), 2, "one line per call: {written:?}");
    assert!(
        !written.contains(['\x1b', '\u{202e}', '\u{7}']),
        "{written:?}"
    );
    assert!(lines[1].starts_with("evil "), "{written:?}");
}

#[test]
fn a_very_long_log_line_is_capped() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    dir.log(&"a".repeat(5000)).unwrap();
    let written = std::fs::read_to_string(dir.path().join("controller.log")).unwrap();
    assert!(written.chars().count() < 400, "{}", written.chars().count());
    assert!(written.trim_end().ends_with('…'));
}

#[test]
fn write_result_leaves_no_tmp_and_parses_back() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    let doc = json!({
        "schema": 1, "ok": true, "mode": "check", "noriba_cli": "0", "os": "x",
        "elapsed_ms": 5, "steps": [], "error": null, "run_dir": null
    });
    dir.write_result(&doc).unwrap();
    assert!(!dir.path().join("result.json.tmp").exists());
    let text = std::fs::read_to_string(dir.path().join("result.json")).unwrap();
    let parsed = parse_result(&text).unwrap();
    assert!(parsed.ok);
    assert_eq!(parsed.elapsed_ms, 5);
}

#[test]
fn write_result_replaces_an_earlier_result() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    let doc = |ms: u64| {
        json!({
            "schema": 1, "ok": false, "mode": "demo", "noriba_cli": "0", "os": "x",
            "elapsed_ms": ms, "steps": [], "error": null, "run_dir": null
        })
    };
    dir.write_result(&doc(1)).unwrap();
    dir.write_result(&doc(2)).unwrap();
    let text = std::fs::read_to_string(dir.path().join("result.json")).unwrap();
    assert_eq!(parse_result(&text).unwrap().elapsed_ms, 2);
}

#[test]
fn remove_deletes_the_directory_and_what_is_in_it() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    dir.register(A, "demo-worker").unwrap();
    dir.log("x").unwrap();
    let path = dir.path().to_path_buf();
    dir.remove().unwrap();
    assert!(!path.exists());
}

#[test]
fn write_result_goes_through_a_tmp_file_and_a_rename() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    // A directory where the tmp file belongs: only a write to that name can fail,
    // and a direct write to `result.json` would not touch it.
    std::fs::create_dir(dir.path().join("result.json.tmp")).unwrap();
    let doc = json!({ "schema": 1 });
    assert!(dir.write_result(&doc).is_err());
    assert!(!dir.path().join("result.json").exists());
}

#[test]
fn unregister_goes_through_a_tmp_file_and_a_rename() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    dir.register(A, "demo-worker").unwrap();
    dir.register(B, "demo-reviewer").unwrap();
    // A directory where the tmp file belongs: only a write to that name can
    // fail, and a rewrite in place would never touch it.
    std::fs::create_dir(dir.path().join("terminals.txt.tmp")).unwrap();
    assert!(dir.unregister(A).is_err());
    assert_eq!(
        dir.registered().unwrap(),
        vec![A, B],
        "the registry is intact"
    );
}

#[test]
fn unregister_leaves_no_tmp_file_behind() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    dir.register(A, "demo-worker").unwrap();
    dir.unregister(A).unwrap();
    assert!(!dir.path().join("terminals.txt.tmp").exists());
}

#[test]
fn finish_logs_the_line_and_writes_the_result_even_when_the_log_is_unwritable() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    let doc = json!({
        "schema": 1, "ok": true, "mode": "check", "noriba_cli": "0", "os": "x",
        "elapsed_ms": 1, "steps": [], "error": null, "run_dir": null
    });
    dir.finish("finished: PASS", &doc).unwrap();
    let log = std::fs::read_to_string(dir.path().join("controller.log")).unwrap();
    assert_eq!(log, "finished: PASS\n");
    assert!(dir.path().join("result.json").is_file());

    // A log that cannot be written (a directory in its place) never stops the result.
    let other = RunDir::create(base.path()).unwrap();
    std::fs::create_dir(other.path().join("controller.log")).unwrap();
    other.finish("finished: PASS", &doc).unwrap();
    assert!(other.path().join("result.json").is_file());
}

#[test]
fn write_new_writes_a_file_in_the_run_dir() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    let path = dir.write_new("intro.md", "# hello\n").unwrap();
    assert_eq!(path, dir.path().join("intro.md"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# hello\n");
}

#[test]
fn write_new_refuses_an_existing_file_and_leaves_it_alone() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    std::fs::write(dir.path().join("intro.md"), "planted").unwrap();
    let err = dir.write_new("intro.md", "mine").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("intro.md")).unwrap(),
        "planted"
    );
}

#[test]
fn write_new_refuses_a_name_with_a_path() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    for name in [
        "../x.md",
        "a/b.md",
        "a\\b.md",
        "",
        ".",
        "intro.md:x",
        "C:x.md",
    ] {
        assert!(dir.write_new(name, "x").is_err(), "{name:?}");
    }
}

/// A symlink at `link` to `target`; `false` when the OS refuses to make one
/// (Windows without the privilege), so that test is skipped there.
fn plant_symlink(target: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(target, link);
    made.is_ok()
}

#[test]
fn write_new_does_not_follow_a_planted_dangling_symlink() {
    let base = base();
    let dir = RunDir::create(base.path()).unwrap();
    let target = base.path().join("target.md");
    if !plant_symlink(&target, &dir.path().join("intro.md")) {
        eprintln!("skipped: this OS refused to create a symlink");
        return;
    }
    let err = dir.write_new("intro.md", "mine").unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    // A followed link would have created the target.
    assert!(!target.exists());
}
