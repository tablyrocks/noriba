//! v0.4.14: replay PTY output recorded from real full-screen apps (see
//! `crates/noriba-pty/examples/vt_record.rs`) and compare the resulting
//! screen with expectations written by hand from the input file's content
//! — never copied from noriba's own output. Each fixture directory under
//! `tests/fixtures/vt/` holds `output.bin`, `expected.txt`, `script.txt`
//! and `RECORDING.md`.

use noriba_terminal::Terminal;
use std::fs;
use std::path::Path;

struct Expected {
    cols: u16,
    rows: u16,
    cursor: Option<(u16, u16)>,
    lines: Vec<(u16, String)>,
}

fn parse_expected(text: &str, name: &str) -> Expected {
    let mut size = None;
    let mut cursor = None;
    let mut lines = Vec::new();
    for raw in text.lines() {
        if raw.starts_with('#') || raw.trim().is_empty() {
            continue;
        }
        if let Some(rest) = raw.strip_prefix("size ") {
            let (c, r) = rest.split_once(' ').expect("size <cols> <rows>");
            size = Some((c.parse().unwrap(), r.parse().unwrap()));
        } else if let Some(rest) = raw.strip_prefix("cursor ") {
            let (c, r) = rest.split_once(' ').expect("cursor <col> <row>");
            cursor = Some((c.parse().unwrap(), r.parse().unwrap()));
        } else if let Some((row, line)) = raw.split_once('|') {
            let row = row
                .parse()
                .unwrap_or_else(|_| panic!("{name}: bad row in {raw:?}"));
            lines.push((row, line.trim_end().to_string()));
        } else {
            panic!("{name}: unrecognised expected.txt line {raw:?}");
        }
    }
    let (cols, rows) = size.unwrap_or_else(|| panic!("{name}: expected.txt has no `size` line"));
    Expected {
        cols,
        rows,
        cursor,
        lines,
    }
}

fn row_text(t: &Terminal, row: u16) -> String {
    (0..t.cols())
        .map(|c| t.cell(c, row).ch)
        .collect::<String>()
        .trim_end()
        .to_string()
}

#[test]
fn recorded_full_screen_apps_render_as_expected() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/vt");
    let mut dirs: Vec<_> = fs::read_dir(&root)
        .unwrap_or_else(|e| panic!("{}: {e}", root.display()))
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    assert!(!dirs.is_empty(), "no fixtures under {}", root.display());

    let mut failures = Vec::new();
    for dir in &dirs {
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        let output = fs::read(dir.join("output.bin")).unwrap();
        let expected = parse_expected(
            &fs::read_to_string(dir.join("expected.txt")).unwrap(),
            &name,
        );
        assert!(
            !expected.lines.is_empty() || expected.cursor.is_some(),
            "{name}: expected.txt compares no row and no cursor"
        );
        let mut t = Terminal::new(expected.cols, expected.rows);
        t.feed(&output);
        for (row, want) in &expected.lines {
            let got = row_text(&t, *row);
            if &got != want {
                failures.push(format!("{name} row {row}: want {want:?}, got {got:?}"));
            }
        }
        if let Some((col, row)) = expected.cursor {
            let cur = t.cursor();
            if (cur.col, cur.row) != (col, row) {
                failures.push(format!(
                    "{name} cursor: want ({col}, {row}), got ({}, {})",
                    cur.col, cur.row
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
