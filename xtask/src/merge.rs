//! qa merge / qa status (thin: git + file IO over checklist and results).

use crate::checklist;
use crate::gitinfo;
use crate::manifest::{self, Os};
use crate::results::{self, RunResults, Verdict};
use std::fs;
use std::path::{Path, PathBuf};

fn load(root: &Path, release: &str, os: Os) -> Result<Option<RunResults>, String> {
    let path = results::results_path(root, release, os);
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map(Some)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// (same code on both OSes, the newer commit)
fn compare_commits(
    root: &Path,
    win: Option<&RunResults>,
    mac: Option<&RunResults>,
) -> Result<(bool, String), String> {
    match (win, mac) {
        (Some(w), Some(m)) if w.commit == m.commit => Ok((true, w.commit.clone())),
        (Some(w), Some(m)) => {
            let files = gitinfo::changed_files(root, &w.commit, &m.commit)?;
            let newer = if gitinfo::is_ancestor(root, &w.commit, &m.commit)? {
                m.commit.clone()
            } else {
                w.commit.clone()
            };
            Ok((results::only_results_changed(&files), newer))
        }
        (Some(r), None) | (None, Some(r)) => Ok((true, r.commit.clone())),
        (None, None) => {
            Err("no results found; run `cargo xtask qa run --record <ver>` on each OS first".into())
        }
    }
}

fn read_previous(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!(
            "{}: cannot read existing checklist ({e}); refusing to overwrite it",
            path.display()
        )),
    }
}

fn checklist_path(root: &Path, release: &str) -> PathBuf {
    root.join("docs")
        .join("qa")
        .join("results")
        .join(format!("{release}-manual.md"))
}

fn print(v: &Verdict) {
    for w in &v.warnings {
        eprintln!("warning: {w}");
    }
    for e in &v.errors {
        eprintln!("error: {e}");
    }
}

pub fn merge(
    root: &Path,
    release: &str,
    since: Option<&str>,
    allow_mixed: bool,
) -> Result<u8, String> {
    let win = load(root, release, Os::Windows)?;
    let mac = load(root, release, Os::Macos)?;
    let (same, newer) = compare_commits(root, win.as_ref(), mac.as_ref())?;
    let v = results::verdict(release, win.as_ref(), mac.as_ref(), same, allow_mixed);
    let m = manifest::load_dir(&root.join("docs").join("qa")).map_err(|errs| {
        errs.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let items: Vec<manifest::Item> = m.items().cloned().collect();
    let since = match since {
        Some(s) => s.to_string(),
        None => gitinfo::describe_prev_tag(root, &newer)?,
    };
    let changed = gitinfo::changed_files(root, &since, &newer)?;
    let cl = checklist::build(
        release,
        &items,
        &changed,
        &since,
        win.as_ref(),
        mac.as_ref(),
        &v,
    );
    let path = checklist_path(root, release);
    let previous = read_previous(&path)?;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::write(&path, checklist::render(&cl, &previous))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    print(&v);
    println!(
        "checklist: {} (since {since}, {} changed files)",
        path.display(),
        changed.len()
    );
    Ok(if v.errors.is_empty() { 0 } else { 1 })
}

pub fn status(root: &Path, release: &str, allow_mixed: bool) -> Result<u8, String> {
    let win = load(root, release, Os::Windows)?;
    let mac = load(root, release, Os::Macos)?;
    let (same, _) = compare_commits(root, win.as_ref(), mac.as_ref())?;
    let v = results::verdict(release, win.as_ref(), mac.as_ref(), same, allow_mixed);
    let path = checklist_path(root, release);
    let md = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "{} not found; run `cargo xtask qa merge {release}`",
                path.display()
            ));
        }
        Err(e) => return Err(format!("{}: cannot read checklist ({e})", path.display())),
    };
    let (open, ng) = checklist::count_open(&md);
    print(&v);
    println!(
        "qa status {release}: {} automated problems, {open} unchecked, {ng} NG",
        v.errors.len()
    );
    Ok(if v.errors.is_empty() && open == 0 && ng == 0 {
        0
    } else {
        1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_checklist_is_empty_but_other_errors_are_not() {
        let dir = std::env::temp_dir().join(format!("xtask-merge-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(read_previous(&dir.join("nope.md")).unwrap(), "");
        let bad = dir.join("bad.md");
        fs::write(&bad, [0xff, 0xfe, 0x00, 0x81]).unwrap();
        assert!(read_previous(&bad).is_err());
        assert!(read_previous(&dir).is_err());
        fs::remove_dir_all(&dir).ok();
    }
}
