//! The run directory of a rehearsal (#370, spec sections 4 and 5.2): a fresh
//! directory the entry command creates and the controller writes into.
//!
//! It holds only text this program wrote: `terminals.txt` (the terminals the
//! controller opened, so a crashed run can be cleaned up), `controller.log` and
//! `result.json`. The name is unguessable and created with `create_dir`
//! (never `create_dir_all`), so an existing path is never reused or followed.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use super::message::display_safe;

/// The terminals the controller opened, one `<tid> <role>` per line.
const TERMINALS_FILE: &str = "terminals.txt";
const LOG_FILE: &str = "controller.log";
const RESULT_FILE: &str = "result.json";
const RESULT_TMP_FILE: &str = "result.json.tmp";
const TERMINALS_TMP_FILE: &str = "terminals.txt.tmp";

/// The longest a logged line is: it is cut with `…` after this many characters.
const LOG_LINE_COLS: usize = 300;

pub(crate) struct RunDir {
    path: PathBuf,
}

impl RunDir {
    // Used by the entry command from Task 13; test-only until then.
    #[cfg(test)]
    /// `noriba-demo-<uuid v4>` created under `base`; fails when `base` is
    /// missing or the name exists (it never is, but it is never reused either).
    pub(crate) fn create(base: &Path) -> io::Result<RunDir> {
        Self::create_named(base, &format!("noriba-demo-{}", uuid::Uuid::new_v4()))
    }

    // Used by the entry command from Task 13; test-only until then.
    #[cfg(test)]
    /// `create` with a fixed name, so a test can force a collision.
    fn create_named(base: &Path, name: &str) -> io::Result<RunDir> {
        let path = base.join(name);
        fs::create_dir(&path)?;
        Ok(RunDir { path })
    }

    /// The directory the entry command made, given to the controller. A
    /// symlink is refused (the path may have been swapped for a link to
    /// somewhere else), and so is anything that is not a directory.
    pub(crate) fn open_existing(path: &Path) -> io::Result<RunDir> {
        let meta = fs::symlink_metadata(path)?;
        if meta.file_type().is_symlink() {
            return Err(io::Error::other(format!(
                "the run directory is a symlink: {}",
                path.display()
            )));
        }
        if !meta.is_dir() {
            return Err(io::Error::other(format!(
                "the run directory is not a directory: {}",
                path.display()
            )));
        }
        Ok(RunDir {
            path: path.to_path_buf(),
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Writes a new file `name` (a plain file name: no
    /// separator and no `:`, which names an NTFS stream on Windows) into the run directory and
    /// returns its path. An existing file, or a symlink planted under that
    /// name, is never followed or overwritten.
    pub(crate) fn write_new(&self, name: &str, text: &str) -> io::Result<PathBuf> {
        let mut parts = Path::new(name).components();
        let plain = matches!(
            (parts.next(), parts.next()),
            (Some(std::path::Component::Normal(_)), None)
        ) && !name.contains(['/', '\\', ':']);
        if !plain {
            return Err(io::Error::other(format!("not a plain file name: {name}")));
        }
        let path = self.path.join(name);
        // `create_new` fails on anything already at the path, a symlink
        // included, so nothing existing is followed or overwritten.
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.write_all(text.as_bytes())?;
        Ok(path)
    }

    /// Appends `<tid> <role>` to `terminals.txt`.
    pub(crate) fn register(&self, tid: &str, role: &str) -> io::Result<()> {
        self.append(TERMINALS_FILE, &format!("{tid} {role}"))
    }

    /// Rewrites `terminals.txt` (tmp file, then rename) without the lines of
    /// `tid`; a TID that is not there (or no file at all) changes nothing.
    pub(crate) fn unregister(&self, tid: &str) -> io::Result<()> {
        let file = self.path.join(TERMINALS_FILE);
        let text = match fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        let kept: String = text
            .lines()
            .filter(|line| line.split_whitespace().next() != Some(tid))
            .map(|line| format!("{line}\n"))
            .collect();
        if kept.len() == text.len() {
            return Ok(());
        }
        // Written beside it and renamed: the entry may read the registry at any
        // moment and must never see it half written.
        let tmp = self.path.join(TERMINALS_TMP_FILE);
        fs::write(&tmp, kept)?;
        fs::rename(&tmp, &file)
    }

    /// The registered TIDs in file order, blank lines skipped.
    pub(crate) fn registered(&self) -> io::Result<Vec<String>> {
        let text = match fs::read_to_string(self.path.join(TERMINALS_FILE)) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        Ok(text
            .lines()
            .filter_map(|line| line.split_whitespace().next())
            .map(str::to_string)
            .collect())
    }

    /// Appends one line to `controller.log`. The line goes through
    /// `display_safe`, so nothing a delivery carried can put a control
    /// character into a file the entry command prints later.
    pub(crate) fn log(&self, line: &str) -> io::Result<()> {
        self.append(LOG_FILE, &display_safe(line, 1, LOG_LINE_COLS))
    }

    /// The end of a run: the last log line (`line`), then `result.json`.
    ///
    /// The order is the point: the entry removes the run directory as soon as
    /// `result.json` appears, so nothing may be written after it, and the log
    /// line is written even when the result cannot be (a failed log write
    /// never stops the result).
    pub(crate) fn finish(&self, line: &str, json: &serde_json::Value) -> io::Result<()> {
        let _ = self.log(line);
        self.write_result(json)
    }

    /// Writes `result.json.tmp`, then renames it to `result.json`: the entry
    /// command polls for `result.json` and must never read half a file.
    pub(crate) fn write_result(&self, json: &serde_json::Value) -> io::Result<()> {
        let tmp = self.path.join(RESULT_TMP_FILE);
        let text = serde_json::to_string_pretty(json).map_err(io::Error::other)?;
        fs::write(&tmp, text)?;
        fs::rename(&tmp, self.path.join(RESULT_FILE))
    }

    // Used by the entry command from Task 13; test-only until then.
    #[cfg(test)]
    /// Deletes the directory and what is in it.
    pub(crate) fn remove(self) -> io::Result<()> {
        fs::remove_dir_all(&self.path)
    }

    fn append(&self, name: &str, line: &str) -> io::Result<()> {
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.path.join(name))?;
        writeln!(file, "{line}")
    }
}

#[cfg(test)]
mod tests;
