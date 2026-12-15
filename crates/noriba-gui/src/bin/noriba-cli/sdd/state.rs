//! The SDD scratch folder (`--dir`) and the files `noriba-cli sdd` keeps in it (#382).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// How long `lock` waits for another holder before it gives up.
const LOCK_WAIT: Duration = Duration::from_secs(5);
/// A lock file older than this is a crashed holder's and is replaced.
const LOCK_STALE: Duration = Duration::from_secs(60);
/// The pause between two tries of `lock`.
const LOCK_POLL: Duration = Duration::from_millis(50);

/// The lock file name inside the folder.
const LOCK_FILE: &str = "sdd.lock";

pub(crate) struct SddDir {
    path: PathBuf,
}

/// Held while a file of the folder is read, changed and written back.
pub(crate) struct SddLock {
    path: PathBuf,
}

impl SddDir {
    /// The folder the caller named with `--dir`. A symlink is refused (the
    /// path may have been swapped for a link to somewhere else) and so is
    /// anything that is not a directory, as `RunDir::open_existing` does for
    /// a rehearsal's run directory.
    pub(crate) fn open(path: &Path) -> io::Result<SddDir> {
        let meta = fs::symlink_metadata(path)?;
        if meta.file_type().is_symlink() {
            return Err(io::Error::other(format!(
                "the SDD folder is a symlink: {}",
                path.display()
            )));
        }
        if !meta.is_dir() {
            return Err(io::Error::other(format!(
                "the SDD folder is not a directory: {}",
                path.display()
            )));
        }
        Ok(SddDir {
            path: path.to_path_buf(),
        })
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Take the folder's lock, waiting up to `LOCK_WAIT` for another holder.
    pub(crate) fn lock(&self) -> io::Result<SddLock> {
        self.lock_with(LOCK_WAIT, LOCK_POLL, LOCK_STALE)
    }

    /// `lock` with its timings as arguments, so a test need not wait seconds.
    ///
    /// The lock is a file made with `create_new`, so two holders never both
    /// get one. A file older than `stale` is a crashed holder's and is
    /// removed; two waiters that both see it stale can in theory both remove
    /// and one then removes the other's fresh lock, which needs a holder that
    /// died more than a minute ago and two commands starting in the same
    /// instant, and costs one lost progress-row update at worst.
    fn lock_with(&self, wait: Duration, poll: Duration, stale: Duration) -> io::Result<SddLock> {
        let path = self.path.join(LOCK_FILE);
        let started = Instant::now();
        loop {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    // The pid helps whoever finds a leftover lock; a failed
                    // write does not make the lock any less held.
                    let _ = write!(f, "{}", std::process::id());
                    return Ok(SddLock { path });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
            let age = fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok());
            if age.is_some_and(|a| a >= stale) {
                match fs::remove_file(&path) {
                    Ok(()) => continue,
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(e),
                }
            }
            if started.elapsed() >= wait {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    format!(
                        "another sdd command holds {} (waited {} s)",
                        path.display(),
                        wait.as_secs_f32()
                    ),
                ));
            }
            std::thread::sleep(poll);
        }
    }

    /// Write `text` to `name` in one step: a `<name>.<pid>.tmp` beside it,
    /// then a rename over the old file, so a reader never sees half a file.
    pub(crate) fn replace(&self, name: &str, text: &str) -> io::Result<()> {
        let tmp = self.path.join(format!("{name}.{}.tmp", std::process::id()));
        fs::write(&tmp, text)?;
        fs::rename(&tmp, self.path.join(name)).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })
    }

    /// The text of `name`, or `None` when the file does not exist.
    pub(crate) fn read(&self, name: &str) -> io::Result<Option<String>> {
        match fs::read_to_string(self.path.join(name)) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
}

impl Drop for SddLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
