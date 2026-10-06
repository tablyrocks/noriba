//! Viewer watch + load thread (spec §3.2, §3.3). Reads files off the UI
//! thread (read into memory, close at once: no Windows share lock), renders
//! Markdown, and hands results to Phase A through a channel + WakeFn, like
//! the PTY reader.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

use noriba_pty::WakeFn;
use notify::{PollWatcher, RecommendedWatcher, RecursiveMode, Watcher};

use crate::state::ids::TerminalId;
use crate::viewer::state::DocContent;

pub const DEBOUNCE: Duration = Duration::from_millis(150);
pub const RETRY_DELAYS_MS: [u64; 5] = [200, 400, 800, 1600, 3200];
const POLL_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WatchKey {
    pub tid: TerminalId,
    pub generation: u64,
}

#[derive(Debug)]
pub enum LoadEvent {
    Loaded {
        key: WatchKey,
        content: Arc<DocContent>,
    },
    Missing {
        key: WatchKey,
    },
    TooLarge {
        key: WatchKey,
    },
    Failed {
        key: WatchKey,
        error: String,
    },
}

enum Command {
    Watch(WatchKey, PathBuf),
    Unwatch(WatchKey),
    FsEvent(PathBuf),
    /// Sent when the `Loader` is dropped: the thread returns and drops its watchers.
    Shutdown,
}

pub struct Loader {
    commands: Sender<Command>,
    events: Receiver<LoadEvent>,
    thread: Option<std::thread::JoinHandle<()>>,
}

pub fn is_unc(path: &Path) -> bool {
    let s = path.as_os_str().to_string_lossy();
    s.starts_with(r"\\?\UNC\") || (s.starts_with(r"\\") && !s.starts_with(r"\\?\"))
}

#[cfg(test)]
mod unc_tests {
    use super::*;

    #[test]
    fn unc_detection_covers_plain_and_verbatim_unc() {
        assert!(is_unc(Path::new(r"\\srv\share\a.md")));
        assert!(is_unc(Path::new(r"\\?\UNC\srv\share\a.md")));
        assert!(!is_unc(Path::new(r"\\?\C:\a.md")));
        assert!(!is_unc(Path::new(r"C:\a.md")));
    }
}

impl Loader {
    pub fn spawn(wake: WakeFn, asset_base: &'static str) -> Loader {
        let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
        let (ev_tx, ev_rx) = mpsc::channel::<LoadEvent>();
        let fs_tx = cmd_tx.clone();
        let thread = std::thread::Builder::new()
            .name("noriba-viewer-loader".into())
            .spawn(move || run(cmd_rx, fs_tx, ev_tx, wake, asset_base))
            .expect("spawn viewer loader");
        Loader {
            commands: cmd_tx,
            events: ev_rx,
            thread: Some(thread),
        }
    }

    /// Test-only: the loader thread's handle, to observe that it ends.
    #[doc(hidden)]
    pub fn test_take_thread(&mut self) -> Option<std::thread::JoinHandle<()>> {
        self.thread.take()
    }

    pub fn watch(&self, key: WatchKey, path: PathBuf) {
        let _ = self.commands.send(Command::Watch(key, path));
    }

    pub fn unwatch(&self, key: WatchKey) {
        let _ = self.commands.send(Command::Unwatch(key));
    }

    pub fn try_recv(&self) -> Option<LoadEvent> {
        self.events.try_recv().ok()
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        // The watcher handlers keep clones of the command sender alive, so
        // the channel never disconnects by itself: ask the thread to stop.
        let _ = self.commands.send(Command::Shutdown);
    }
}

struct Entry {
    /// The path as given (used to read the file).
    path: PathBuf,
    /// Canonical parent directory + file name: the key events match on.
    dir: PathBuf,
    name: std::ffi::OsString,
    last: Option<Arc<DocContent>>,
    due: Option<Instant>,
    retries: usize,
}

fn run(
    rx: Receiver<Command>,
    fs_tx: Sender<Command>,
    ev: Sender<LoadEvent>,
    wake: WakeFn,
    base: &'static str,
) {
    let mut entries: HashMap<WatchKey, Entry> = HashMap::new();
    let notify_tx = fs_tx.clone();
    let handler = move |res: notify::Result<notify::Event>| {
        if let Ok(e) = res {
            for p in e.paths {
                let _ = notify_tx.send(Command::FsEvent(p));
            }
        }
    };
    let mut native: Option<RecommendedWatcher> = notify::recommended_watcher(handler.clone()).ok();
    let mut poll: Option<PollWatcher> = PollWatcher::new(
        handler,
        notify::Config::default().with_poll_interval(POLL_INTERVAL),
    )
    .ok();
    let mut watched_dirs: HashMap<PathBuf, usize> = HashMap::new();

    loop {
        let timeout = entries
            .values()
            .filter_map(|e| e.due)
            .min()
            .map(|d| d.saturating_duration_since(Instant::now()))
            .unwrap_or(Duration::from_secs(3600));
        match rx.recv_timeout(timeout) {
            Ok(Command::Shutdown) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Ok(Command::Watch(key, path)) => {
                if let Some(dir) = path.parent().map(Path::to_path_buf) {
                    let n = watched_dirs.entry(dir.clone()).or_insert(0);
                    if *n == 0 {
                        let w: Option<&mut dyn Watcher> = if is_unc(&dir) {
                            poll.as_mut().map(|w| w as &mut dyn Watcher)
                        } else {
                            native.as_mut().map(|w| w as &mut dyn Watcher)
                        };
                        if let Some(w) = w {
                            let _ = w.watch(&dir, RecursiveMode::NonRecursive);
                        }
                    }
                    *n += 1;
                }
                entries.insert(
                    key,
                    Entry {
                        dir: canonical_dir(path.parent().unwrap_or(Path::new(""))),
                        name: path.file_name().unwrap_or_default().to_owned(),
                        path,
                        last: None,
                        due: Some(Instant::now()),
                        retries: 0,
                    },
                );
            }
            Ok(Command::Unwatch(key)) => {
                if let Some(e) = entries.remove(&key)
                    && let Some(dir) = e.path.parent()
                    && let Some(n) = watched_dirs.get_mut(dir)
                {
                    *n -= 1;
                    if *n == 0 {
                        watched_dirs.remove(dir);
                        if let Some(w) = native.as_mut() {
                            let _ = w.unwatch(dir);
                        }
                        if let Some(w) = poll.as_mut() {
                            let _ = w.unwatch(dir);
                        }
                    }
                }
            }
            Ok(Command::FsEvent(p)) => {
                for e in entries.values_mut() {
                    if event_matches(&e.dir, &e.name, &p) {
                        e.due = Some(Instant::now() + DEBOUNCE);
                        e.retries = 0;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let now = Instant::now();
        let due: Vec<WatchKey> = entries
            .iter()
            .filter(|(_, e)| e.due.is_some_and(|d| d <= now))
            .map(|(k, _)| *k)
            .collect();
        for key in due {
            let e = entries.get_mut(&key).expect("key from the same map");
            e.due = None;
            if let Some(event) = load(key, e, base) {
                if ev.send(event).is_err() {
                    return;
                }
                wake();
            }
        }
    }
}

/// Strip the Windows verbatim prefix (`\\?\` / `\\?\UNC\`) so both sides of
/// a comparison use the plain form `notify` reports.
pub fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

/// Canonical form of a directory for matching; the raw path when it cannot
/// be canonicalised (for example it was just deleted).
fn canonical_dir(dir: &Path) -> PathBuf {
    strip_verbatim(&std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()))
}

fn names_equal(a: &std::ffi::OsStr, b: &std::ffi::OsStr) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// Whether the event `path` names the watched file (`dir` canonical, `name`).
pub fn event_matches(dir: &Path, name: &std::ffi::OsStr, path: &Path) -> bool {
    let (Some(parent), Some(file)) = (path.parent(), path.file_name()) else {
        return false;
    };
    names_equal(name, file) && canonical_dir(parent) == dir
}

/// One load attempt; `None` when nothing changed or a retry was scheduled.
fn load(key: WatchKey, e: &mut Entry, base: &str) -> Option<LoadEvent> {
    let meta = match std::fs::metadata(&e.path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            // Forget the last content so a file that reappears with the same
            // bytes is reported as loaded again.
            e.last = None;
            return Some(LoadEvent::Missing { key });
        }
        Err(err) => return retry(key, e, err.to_string()),
    };
    if meta.len() > noriba_viewer::resolve::MAX_FILE_BYTES {
        return Some(LoadEvent::TooLarge { key });
    }
    let bytes = match std::fs::read(&e.path) {
        Ok(b) => b,
        Err(err) => return retry(key, e, err.to_string()),
    };
    let raw = noriba_viewer::markdown::normalize_source(&bytes);
    if e.last.as_ref().is_some_and(|c| c.raw == raw) {
        return None;
    }
    let html = noriba_viewer::markdown::render(
        &raw,
        &noriba_viewer::markdown::RenderOptions { asset_base: base },
    );
    let content = Arc::new(DocContent { html, raw });
    e.last = Some(content.clone());
    e.retries = 0;
    Some(LoadEvent::Loaded { key, content })
}

fn retry(key: WatchKey, e: &mut Entry, error: String) -> Option<LoadEvent> {
    match RETRY_DELAYS_MS.get(e.retries) {
        Some(ms) => {
            e.retries += 1;
            e.due = Some(Instant::now() + Duration::from_millis(*ms));
            None
        }
        None => Some(LoadEvent::Failed { key, error }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn verbatim_and_plain_forms_match() {
        let dir = std::env::temp_dir();
        let canon = canonical_dir(&dir);
        let verbatim = std::fs::canonicalize(&dir).unwrap();
        assert!(verbatim.to_string_lossy().starts_with(r"\\?\"));
        let name = std::ffi::OsString::from("a.md");
        assert!(event_matches(&canon, &name, &dir.join("A.MD")));
        assert!(event_matches(&canon, &name, &verbatim.join("a.md")));
        assert!(!event_matches(&canon, &name, &dir.join("b.md")));
    }

    #[test]
    fn strip_verbatim_handles_drive_and_unc_forms() {
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\C:\x\a.md")),
            PathBuf::from(r"C:\x\a.md")
        );
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\UNC\srv\share\a.md")),
            PathBuf::from(r"\\srv\share\a.md")
        );
        assert_eq!(strip_verbatim(Path::new("/a/b")), PathBuf::from("/a/b"));
    }
}
