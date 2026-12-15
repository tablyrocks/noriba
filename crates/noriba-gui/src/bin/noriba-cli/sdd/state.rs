//! The SDD scratch folder (`--dir`) and the files `noriba-cli sdd` keeps in it (#382).

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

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
    /// What this holder wrote into the lock file (`<pid> <nanos>`). The guard
    /// removes the file only while it still holds this text, so a holder whose
    /// lock was taken over as stale never deletes the new holder's lock.
    token: String,
}

/// The registry of the tabs a run has opened: `<TID> <role>` per line.
const TERMINALS_FILE: &str = "terminals.txt";

/// The run's environment notes; `idle_minutes` is read from here.
const ENVIRONMENT_FILE: &str = "environment.md";

/// `sdd wait`'s idle limit when `environment.md` does not give a valid one.
const DEFAULT_IDLE_MINUTES: u32 = 10;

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
    /// removed. Two waiters that both see it stale can both remove it, and
    /// one then removes the other's fresh lock; both would hold a lock for a
    /// while. The worst case is one lost state write. The file holds its
    /// holder's token, and a guard removes the file only while the token is
    /// still its own, so a late guard never removes a lock that is not its.
    fn lock_with(&self, wait: Duration, poll: Duration, stale: Duration) -> io::Result<SddLock> {
        let path = self.path.join(LOCK_FILE);
        let started = Instant::now();
        loop {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut f) => {
                    // The pid helps whoever finds a leftover lock; a failed
                    // write does not make the lock any less held, but the
                    // guard then finds another text and leaves the file.
                    let token = new_token();
                    let _ = f.write_all(token.as_bytes());
                    return Ok(SddLock { path, token });
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                // Windows answers a create that races a delete of the same
                // name (the other holder's release) with access denied: busy.
                Err(e) if cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied => {}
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
    /// A leftover tmp of that name is removed first and the new one is made
    /// with `create_new`, so a link planted at that name is never followed.
    pub(crate) fn replace(&self, name: &str, text: &str) -> io::Result<()> {
        let tmp = self.path.join(format!("{name}.{}.tmp", std::process::id()));
        match fs::remove_file(&tmp) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        if let Err(e) = f.write_all(text.as_bytes()) {
            drop(f);
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        drop(f);
        fs::rename(&tmp, self.path.join(name)).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })
    }

    /// Add `<tid> <role>` to the registry of opened tabs. The read, the
    /// append and the write back run under the lock, through `replace`.
    pub(crate) fn register(&self, tid: &str, role: &str) -> io::Result<()> {
        let _lock = self.lock()?;
        let mut text = self.read(TERMINALS_FILE)?.unwrap_or_default();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&format!("{tid} {role}\n"));
        self.replace(TERMINALS_FILE, &text)
    }

    /// Remove the lines of `tid` from the registry, keeping every other line
    /// as it is. A TID that is not there, or no registry at all, is not an
    /// error. The read and the write back run under the lock, through `replace`.
    pub(crate) fn unregister(&self, tid: &str) -> io::Result<()> {
        let _lock = self.lock()?;
        let Some(text) = self.read(TERMINALS_FILE)? else {
            return Ok(());
        };
        let kept: String = text
            .split_inclusive('\n')
            .filter(|l| l.split_once(' ').is_none_or(|(t, _)| t != tid))
            .collect();
        if kept == text {
            return Ok(());
        }
        self.replace(TERMINALS_FILE, &kept)
    }

    /// The tabs `register` stored, as `(TID, role)` in the order they were opened.
    pub(crate) fn registered(&self) -> io::Result<Vec<(String, String)>> {
        Ok(self
            .read(TERMINALS_FILE)?
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once(' '))
            .map(|(tid, role)| (tid.to_string(), role.to_string()))
            .collect())
    }

    /// Minutes of silence after which `sdd wait` calls a tab stalled: the
    /// first `- idle_minutes: <N>` line of `environment.md`. A missing or
    /// unreadable file, and a value that is not a positive integer, give
    /// `DEFAULT_IDLE_MINUTES`. (`- wake:` is read by the skill, not here.)
    pub(crate) fn idle_minutes(&self) -> u32 {
        let Ok(Some(text)) = self.read(ENVIRONMENT_FILE) else {
            return DEFAULT_IDLE_MINUTES;
        };
        text.lines()
            .find_map(|l| l.strip_prefix("- idle_minutes:"))
            .and_then(|v| v.trim().parse::<u32>().ok())
            .filter(|n| *n > 0)
            .unwrap_or(DEFAULT_IDLE_MINUTES)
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

/// `<pid> <nanos since the epoch>`: no other holder writes the same text.
fn new_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{} {nanos}", std::process::id())
}

impl Drop for SddLock {
    fn drop(&mut self) {
        // A lock taken over as stale is another holder's now.
        if fs::read_to_string(&self.path).is_ok_and(|text| text == self.token) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
