//! #359: `PATH` search for an executable, with the filesystem check injected.

use std::ffi::OsStr;
use std::path::Path;

/// `exe` exists in one of the `;`-separated folders of `path_var`, judged by `exists`.
pub fn find_on_path(exe: &str, path_var: &OsStr, exists: &dyn Fn(&Path) -> bool) -> bool {
    path_var
        .to_string_lossy()
        .split(';')
        .map(str::trim)
        .map(|d| {
            d.strip_prefix('"')
                .and_then(|d| d.strip_suffix('"'))
                .unwrap_or(d)
        })
        .filter(|d| !d.is_empty())
        .any(|dir| exists(&Path::new(dir).join(exe)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records every probed path; reports a hit when the parent equals `hit_dir`.
    fn run(path_var: &str, hit_dir: &str) -> (bool, Vec<std::path::PathBuf>) {
        let seen = RefCell::new(Vec::new());
        let found = find_on_path("pwsh.exe", OsStr::new(path_var), &|p| {
            seen.borrow_mut().push(p.to_path_buf());
            p.parent().and_then(Path::to_str) == Some(hit_dir)
        });
        (found, seen.into_inner())
    }

    #[test]
    fn found_in_the_second_folder() {
        let (found, seen) = run("C:\\a;C:\\b", "C:\\b");
        assert!(found);
        assert_eq!(seen.len(), 2);
        assert_eq!(
            seen[1].file_name().and_then(|n| n.to_str()),
            Some("pwsh.exe")
        );
    }

    #[test]
    fn empty_entries_are_ignored() {
        let (found, seen) = run("C:\\a;;C:\\b", "nowhere");
        assert!(!found);
        assert_eq!(seen.len(), 2);
    }

    #[test]
    fn a_quoted_folder_is_checked_without_quotes() {
        let dir = "C:\\Program Files\\PowerShell\\7";
        let (found, seen) = run(&format!("\"{dir}\""), dir);
        assert!(found);
        assert_eq!(seen[0].parent().and_then(Path::to_str), Some(dir));
    }

    #[test]
    fn an_empty_path_finds_nothing() {
        let (found, seen) = run("", "x");
        assert!(!found);
        assert!(seen.is_empty());
    }

    #[test]
    fn a_whitespace_only_entry_is_skipped() {
        let (found, seen) = run("  ;C:\\a", "nowhere");
        assert!(!found);
        assert_eq!(seen.len(), 1);
    }
}
