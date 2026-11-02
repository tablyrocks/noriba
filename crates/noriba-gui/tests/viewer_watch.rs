use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use noriba_gui::state::ids::TerminalId;
use noriba_gui::viewer::state::DocContent;
use noriba_gui::viewer::watch::{LoadEvent, Loader, WatchKey};

fn raw_of(c: &DocContent) -> &str {
    match c {
        DocContent::Markdown { raw, .. } => raw,
        DocContent::Pdf { .. }
        | DocContent::Code { .. }
        | DocContent::Image { .. }
        | DocContent::Mermaid { .. } => {
            panic!("expected Markdown content")
        }
    }
}

fn html_of(c: &DocContent) -> &str {
    match c {
        DocContent::Markdown { html, .. } => html,
        DocContent::Pdf { .. }
        | DocContent::Code { .. }
        | DocContent::Image { .. }
        | DocContent::Mermaid { .. } => {
            panic!("expected Markdown content")
        }
    }
}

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

/// Wait until the loader's registrar has finished `n` directory
/// registrations, so a following change is reported by the OS watcher. On
/// macOS each registration is a ~1 s round trip to `fseventsd`, which also
/// serialises the registrations of the loaders of parallel tests.
fn wait_registered(l: &Loader, n: u64) {
    let end = Instant::now() + Duration::from_secs(60);
    while l.test_registrations_done() < n {
        assert!(Instant::now() < end, "the watch was never registered");
        std::thread::sleep(Duration::from_millis(20));
    }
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
            assert!(html_of(&content).contains("<h1"));
            assert_eq!(raw_of(&content), "# Hi\n");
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
    wait_registered(&l, 1);
    for i in 1..=5 {
        std::fs::write(&f, format!("v{i}\n")).unwrap();
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut last = None;
    while let Some(e) = next(&l, Duration::from_secs(2)) {
        if let LoadEvent::Loaded { content, .. } = e {
            last = Some(raw_of(&content).to_string());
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
    wait_registered(&l, 1);
    let tmp = dir.path().join("a.md.tmp");
    std::fs::write(&tmp, "new\n").unwrap();
    std::fs::rename(&tmp, &f).unwrap();
    let got = std::iter::from_fn(|| next(&l, Duration::from_secs(3))).find_map(|e| match e {
        LoadEvent::Loaded { content, .. } => Some(raw_of(&content).to_string()),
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
    wait_registered(&l, 1);
    std::fs::remove_file(&f).unwrap();
    assert!(
        std::iter::from_fn(|| next(&l, Duration::from_secs(3)))
            .any(|e| matches!(e, LoadEvent::Missing { .. }))
    );
    std::fs::write(&f, "back\n").unwrap();
    assert!(std::iter::from_fn(|| next(&l, Duration::from_secs(3))).any(
        |e| matches!(e, LoadEvent::Loaded { ref content, .. } if raw_of(content) == "back\n")
    ));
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
    wait_registered(&l, 1);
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
    wait_registered(&l, 1);
    std::fs::write(&f, "two\n").unwrap();
    let got = std::iter::from_fn(|| next(&l, Duration::from_secs(3))).find_map(|e| match e {
        LoadEvent::Loaded { content, .. } => Some(raw_of(&content).to_string()),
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
    wait_registered(&l, 1);
    std::fs::write(real.join("a.md"), "two\n").unwrap();
    let got = std::iter::from_fn(|| next(&l, Duration::from_secs(3))).find_map(|e| match e {
        LoadEvent::Loaded { content, .. } => Some(raw_of(&content).to_string()),
        _ => None,
    });
    assert_eq!(got.as_deref(), Some("two\n"));
}

#[test]
fn the_first_load_does_not_wait_for_the_watch_registration() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.md");
    std::fs::write(&f, "first\n").unwrap();
    let (l, gate) =
        Loader::test_spawn_with_registration_gate(Arc::new(|| {}), "https://noriba.viewer/");
    l.watch(key(), f);
    // The registration is held by the gate, yet the file is already loaded.
    match next(&l, Duration::from_secs(5)).expect("loaded before the watch is registered") {
        LoadEvent::Loaded { content, .. } => assert_eq!(raw_of(&content), "first\n"),
        other => panic!("{other:?}"),
    }
    assert_eq!(l.test_registrations_done(), 0);
    drop(gate);
}

#[test]
fn a_change_made_while_the_watch_registers_is_picked_up() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.md");
    std::fs::write(&f, "before\n").unwrap();
    let (l, gate) =
        Loader::test_spawn_with_registration_gate(Arc::new(|| {}), "https://noriba.viewer/");
    l.watch(key(), f.clone());
    next(&l, Duration::from_secs(5)).unwrap();
    // No watcher is registered yet, so this write produces no event.
    std::fs::write(&f, "during\n").unwrap();
    gate.send(()).unwrap();
    wait_registered(&l, 1);
    let got = std::iter::from_fn(|| next(&l, Duration::from_secs(3))).find_map(|e| match e {
        LoadEvent::Loaded { content, .. } => Some(raw_of(&content).to_string()),
        _ => None,
    });
    assert_eq!(got.as_deref(), Some("during\n"));
}

#[test]
fn an_image_is_loaded_as_bytes_with_its_mime_and_the_same_bytes_are_not_pushed_again() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("a.png");
    std::fs::write(&f, b"\x89PNG\r\n\x1a\nx").unwrap();
    let (l, wakes) = loader();
    let k = key();
    l.watch(k, f.clone());
    match next(&l, Duration::from_secs(5)).expect("loaded") {
        LoadEvent::Loaded { key, content } => {
            assert_eq!(key, k);
            match &*content {
                DocContent::Image { bytes, mime, .. } => {
                    assert_eq!(bytes.as_slice(), b"\x89PNG\r\n\x1a\nx");
                    assert_eq!(*mime, "image/png");
                }
                other => panic!("expected Image content, got {other:?}"),
            }
        }
        other => panic!("{other:?}"),
    }
    assert!(wakes.load(Ordering::SeqCst) >= 1);
    wait_registered(&l, 1);
    std::fs::write(&f, b"\x89PNG\r\n\x1a\nx").unwrap();
    assert!(
        next(&l, Duration::from_millis(800)).is_none(),
        "the same bytes are not pushed again"
    );
    std::fs::write(&f, b"\x89PNG\r\n\x1a\ny").unwrap();
    let changed = std::iter::from_fn(|| next(&l, Duration::from_secs(5))).find_map(|e| match e {
        LoadEvent::Loaded { content, .. } => match &*content {
            DocContent::Image { bytes, .. } => Some(bytes.clone()),
            _ => None,
        },
        _ => None,
    });
    assert!(
        changed.is_some_and(|b| b.ends_with(b"y")),
        "the new bytes are pushed"
    );
}
