use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use noriba_gui::state::ids::TerminalId;
use noriba_gui::viewer::watch::{LoadEvent, Loader, WatchKey};

fn loader() -> (Loader, Arc<AtomicUsize>) {
    let wakes = Arc::new(AtomicUsize::new(0));
    let w = wakes.clone();
    (
        Loader::spawn(
            Arc::new(move || {
                w.fetch_add(1, Ordering::SeqCst);
            }),
            "https://noriba.viewer/",
        ),
        wakes,
    )
}

fn next(l: &Loader, timeout: Duration) -> Option<LoadEvent> {
    let end = Instant::now() + timeout;
    while Instant::now() < end {
        if let Some(e) = l.try_recv() {
            return Some(e);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

fn key() -> WatchKey {
    WatchKey {
        tid: TerminalId::new(),
        generation: 1,
    }
}

#[test]
fn initial_load_renders_markdown_and_wakes() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.md");
    std::fs::write(&f, "# Hi\n").unwrap();
    let (l, wakes) = loader();
    let k = key();
    l.watch(k, f);
    match next(&l, Duration::from_secs(5)).expect("loaded") {
        LoadEvent::Loaded { key, content } => {
            assert_eq!(key, k);
            assert!(content.html.contains("<h1"));
            assert_eq!(content.raw, "# Hi\n");
        }
        other => panic!("{other:?}"),
    }
    assert!(wakes.load(Ordering::SeqCst) >= 1);
}

#[test]
fn rapid_saves_end_with_the_last_content() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.md");
    std::fs::write(&f, "v0\n").unwrap();
    let (l, _) = loader();
    let k = key();
    l.watch(k, f.clone());
    next(&l, Duration::from_secs(5)).unwrap();
    for i in 1..=5 {
        std::fs::write(&f, format!("v{i}\n")).unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut last = None;
    while let Some(e) = next(&l, Duration::from_secs(2)) {
        if let LoadEvent::Loaded { content, .. } = e {
            last = Some(content.raw.clone());
        }
    }
    assert_eq!(last.as_deref(), Some("v5\n"));
}

#[test]
fn rename_over_save_is_followed() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.md");
    std::fs::write(&f, "old\n").unwrap();
    let (l, _) = loader();
    let k = key();
    l.watch(k, f.clone());
    next(&l, Duration::from_secs(5)).unwrap();
    let tmp = dir.path().join("a.md.tmp");
    std::fs::write(&tmp, "new\n").unwrap();
    std::fs::rename(&tmp, &f).unwrap();
    let got = std::iter::from_fn(|| next(&l, Duration::from_secs(3))).find_map(|e| match e {
        LoadEvent::Loaded { content, .. } => Some(content.raw.clone()),
        _ => None,
    });
    assert_eq!(got.as_deref(), Some("new\n"));
}

#[test]
fn delete_reports_missing_and_reappearing_reloads() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.md");
    std::fs::write(&f, "x\n").unwrap();
    let (l, _) = loader();
    let k = key();
    l.watch(k, f.clone());
    next(&l, Duration::from_secs(5)).unwrap();
    std::fs::remove_file(&f).unwrap();
    assert!(
        std::iter::from_fn(|| next(&l, Duration::from_secs(3)))
            .any(|e| matches!(e, LoadEvent::Missing { .. }))
    );
    std::fs::write(&f, "back\n").unwrap();
    assert!(
        std::iter::from_fn(|| next(&l, Duration::from_secs(3)))
            .any(|e| matches!(e, LoadEvent::Loaded { ref content, .. } if content.raw == "back\n"))
    );
}

#[test]
fn files_over_the_limit_are_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("big.md");
    let file = std::fs::File::create(&f).unwrap();
    file.set_len(noriba_viewer::resolve::MAX_FILE_BYTES + 1)
        .unwrap();
    let (l, _) = loader();
    l.watch(key(), f);
    assert!(matches!(
        next(&l, Duration::from_secs(5)),
        Some(LoadEvent::TooLarge { .. })
    ));
}

#[test]
fn unwatched_keys_produce_no_more_events() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.md");
    std::fs::write(&f, "x\n").unwrap();
    let (l, _) = loader();
    let k = key();
    l.watch(k, f.clone());
    next(&l, Duration::from_secs(5)).unwrap();
    l.unwatch(k);
    std::fs::write(&f, "y\n").unwrap();
    assert!(next(&l, Duration::from_millis(800)).is_none());
}

#[test]
fn dropping_the_loader_ends_its_thread() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.md");
    std::fs::write(&f, "x\n").unwrap();
    let (mut l, _) = loader();
    l.watch(key(), f);
    next(&l, Duration::from_secs(5)).unwrap();
    let handle = l.test_take_thread().unwrap();
    drop(l);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = handle.join();
        let _ = tx.send(());
    });
    assert!(
        rx.recv_timeout(Duration::from_secs(2)).is_ok(),
        "the loader thread must end"
    );
}

#[cfg(windows)]
#[test]
fn a_differently_cased_path_still_follows_changes() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.md");
    std::fs::write(&f, "one\n").unwrap();
    let (l, _) = loader();
    l.watch(key(), dir.path().join("A.md"));
    next(&l, Duration::from_secs(5)).unwrap();
    std::fs::write(&f, "two\n").unwrap();
    let got = std::iter::from_fn(|| next(&l, Duration::from_secs(3))).find_map(|e| match e {
        LoadEvent::Loaded { content, .. } => Some(content.raw.clone()),
        _ => None,
    });
    assert_eq!(got.as_deref(), Some("two\n"));
}

#[cfg(unix)]
#[test]
fn a_symlinked_parent_still_follows_changes() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    std::fs::create_dir(&real).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    std::fs::write(real.join("a.md"), "one\n").unwrap();
    let (l, _) = loader();
    l.watch(key(), link.join("a.md"));
    next(&l, Duration::from_secs(5)).unwrap();
    std::fs::write(real.join("a.md"), "two\n").unwrap();
    let got = std::iter::from_fn(|| next(&l, Duration::from_secs(3))).find_map(|e| match e {
        LoadEvent::Loaded { content, .. } => Some(content.raw.clone()),
        _ => None,
    });
    assert_eq!(got.as_deref(), Some("two\n"));
}
