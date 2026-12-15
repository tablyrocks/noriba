use super::*;
use std::fs;

fn dir() -> (tempfile::TempDir, SddDir) {
    let t = tempfile::tempdir().unwrap();
    let d = SddDir::open(t.path()).unwrap();
    (t, d)
}

fn rows(d: &SddDir) -> Vec<Baseline> {
    parse(&d.read(FILE).unwrap().unwrap_or_default()).unwrap()
}

#[test]
fn fnv1a_matches_the_published_vectors() {
    assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
    assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
    assert_eq!(fnv1a(b"foobar"), 0x8594_4171_f739_67e8);
}

#[test]
fn a_missing_file_records_zero_and_an_empty_hash() {
    let (t, d) = dir();
    let f = t.path().join("h.md");
    record_baseline(&d, &f).unwrap();
    let text = d.read(FILE).unwrap().unwrap();
    let cols: Vec<&str> = text.trim_end().split('\t').collect();
    assert_eq!(cols.len(), 4, "{text:?}");
    assert_eq!(cols[0], f.to_str().unwrap());
    assert_eq!((cols[1], cols[2]), ("0", ""));
    assert!(cols[3].parse::<u64>().is_ok());
}

#[test]
fn an_existing_file_records_its_length_and_hash() {
    let (t, d) = dir();
    let f = t.path().join("h.md");
    fs::write(&f, "foobar").unwrap();
    record_baseline(&d, &f).unwrap();
    let r = rows(&d);
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].file, f.to_str().unwrap());
    assert_eq!(r[0].len, 6);
    assert_eq!(r[0].hash, "85944171f73967e8");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(r[0].time.abs_diff(now) < 60);
}

#[test]
fn recording_again_replaces_the_row_and_keeps_the_others() {
    let (t, d) = dir();
    let a = t.path().join("a.md");
    let b = t.path().join("b.md");
    fs::write(&a, "one").unwrap();
    fs::write(&b, "bee").unwrap();
    record_baseline(&d, &a).unwrap();
    record_baseline(&d, &b).unwrap();
    fs::write(&a, "three").unwrap();
    record_baseline(&d, &a).unwrap();
    let r = rows(&d);
    assert_eq!(r.len(), 2);
    let of = |p: &std::path::Path| r.iter().find(|x| x.file == p.to_str().unwrap()).unwrap();
    assert_eq!(of(&a).len, 5);
    assert_eq!(of(&b).len, 3);
}

#[test]
fn a_path_with_a_tab_or_newline_is_refused() {
    let (t, d) = dir();
    for name in ["a\tb.md", "a\nb.md"] {
        let e = record_baseline(&d, &t.path().join(name)).unwrap_err();
        assert!(e.to_string().contains("tab or line break"), "{e}");
    }
    assert_eq!(d.read(FILE).unwrap(), None);
}

#[test]
fn a_directory_in_place_of_the_file_is_an_error_and_writes_nothing() {
    let (t, d) = dir();
    let f = t.path().join("sub");
    fs::create_dir(&f).unwrap();
    assert!(record_baseline(&d, &f).is_err());
    assert_eq!(d.read(FILE).unwrap(), None);
}

#[test]
fn a_corrupt_store_is_reported_not_overwritten() {
    let (t, d) = dir();
    d.replace(FILE, "only-one-column\n").unwrap();
    let e = record_baseline(&d, &t.path().join("h.md")).unwrap_err();
    assert!(e.to_string().contains(FILE), "{e}");
    assert_eq!(d.read(FILE).unwrap().as_deref(), Some("only-one-column\n"));
}

#[test]
fn the_lock_is_released_afterwards() {
    let (t, d) = dir();
    record_baseline(&d, &t.path().join("h.md")).unwrap();
    assert!(!t.path().join("sdd.lock").exists());
}

#[test]
fn a_recorded_baseline_matches_its_own_file_and_what_was_appended_to_it() {
    let (t, d) = dir();
    let f = t.path().join("h.md");
    let mut bytes = vec![0xff, b'\n'];
    bytes.extend_from_slice(b"Status: DONE - old\n");
    fs::write(&f, &bytes).unwrap();
    record_baseline(&d, &f).unwrap();
    let b = rows(&d).remove(0);
    assert!(b.is_prefix_of(&bytes));
    bytes.extend_from_slice(b"more\n");
    assert!(b.is_prefix_of(&bytes));
    // Changed content, or a shorter file, is not an append.
    bytes[2] = b'X';
    assert!(!b.is_prefix_of(&bytes));
    assert!(!b.is_prefix_of(b"short"));
}

#[test]
fn an_empty_baseline_is_a_prefix_of_nothing() {
    let (t, d) = dir();
    let f = t.path().join("missing.md");
    record_baseline(&d, &f).unwrap();
    let b = rows(&d).remove(0);
    assert!(!b.is_prefix_of(b""));
    assert!(!b.is_prefix_of(b"anything\n"));
}
