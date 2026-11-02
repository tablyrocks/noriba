//! Viewer watch + load thread (spec §3.2, §3.3). Reads files off the UI
//! thread (read into memory, close at once: no Windows share lock), renders
//! Markdown, and hands results to Phase A through a channel + WakeFn, like
//! the PTY reader.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::time::{Duration, Instant};

use noriba_pty::WakeFn;
use notify::{PollWatcher, RecommendedWatcher, RecursiveMode, Watcher};

use crate::state::ids::TerminalId;
use noriba_viewer::resolve::DocumentKind;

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
    /// A source file whose bytes look binary.
    Binary {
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
    /// The registrar finished registering this directory (raw parent path):
    /// re-check its files, since a change made while the registration was
    /// in flight produced no event.
    Registered(PathBuf),
    /// Sent when the `Loader` is dropped: the thread returns, which ends the
    /// registrar too (it drops the watchers).
    Shutdown,
}

/// Work for the registrar thread, keyed by the raw parent directory.
enum Registration {
    Watch(PathBuf),
    Unwatch(PathBuf),
}

pub struct Loader {
    commands: Sender<Command>,
    events: Receiver<LoadEvent>,
    thread: Option<std::thread::JoinHandle<()>>,
    registrations: Arc<AtomicU64>,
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
        Self::spawn_inner(wake, asset_base, None)
    }

    /// Test-only: a loader whose registrar takes one token from the returned
    /// sender before each directory registration, so a test can hold a
    /// registration in flight.
    #[doc(hidden)]
    pub fn test_spawn_with_registration_gate(
        wake: WakeFn,
        asset_base: &'static str,
    ) -> (Loader, SyncSender<()>) {
        let (gate_tx, gate_rx) = mpsc::sync_channel::<()>(0);
        (Self::spawn_inner(wake, asset_base, Some(gate_rx)), gate_tx)
    }

    fn spawn_inner(wake: WakeFn, asset_base: &'static str, gate: Option<Receiver<()>>) -> Loader {
        let (cmd_tx, cmd_rx) = mpsc::channel::<Command>();
        let (ev_tx, ev_rx) = mpsc::channel::<LoadEvent>();
        let (reg_tx, reg_rx) = mpsc::channel::<Registration>();
        let registrations = Arc::new(AtomicU64::new(0));
        let fs_tx = cmd_tx.clone();
        let done = registrations.clone();
        std::thread::Builder::new()
            .name("noriba-viewer-registrar".into())
            .spawn(move || register_loop(reg_rx, fs_tx, gate, done))
            .expect("spawn viewer registrar");
        let thread = std::thread::Builder::new()
            .name("noriba-viewer-loader".into())
            .spawn(move || run(cmd_rx, reg_tx, ev_tx, wake, asset_base))
            .expect("spawn viewer loader");
        Loader {
            commands: cmd_tx,
            events: ev_rx,
            thread: Some(thread),
            registrations,
        }
    }

    /// Test-only: the loader thread's handle, to observe that it ends.
    #[doc(hidden)]
    pub fn test_take_thread(&mut self) -> Option<std::thread::JoinHandle<()>> {
        self.thread.take()
    }

    /// Test-only: how many directory registrations the registrar has
    /// finished (successful or not). A test that changes a file and expects
    /// a watch event waits for this first.
    #[doc(hidden)]
    pub fn test_registrations_done(&self) -> u64 {
        self.registrations.load(Ordering::SeqCst)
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
    kind: DocumentKind,
    last: Option<Arc<DocContent>>,
    due: Option<Instant>,
    retries: usize,
}

/// Registers and unregisters directories with the OS watchers, off the
/// loader thread: on macOS each FSEvents stream (re)start is a synchronous
/// round trip to `fseventsd` that takes about a second (and `fseventsd`
/// serialises them), which would otherwise hold back every load. Ends when
/// the loader thread drops its sender, dropping the watchers here.
fn register_loop(
    rx: Receiver<Registration>,
    fs_tx: Sender<Command>,
    gate: Option<Receiver<()>>,
    done: Arc<AtomicU64>,
) {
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
    while let Ok(r) = rx.recv() {
        match r {
            Registration::Watch(dir) => {
                if let Some(g) = &gate
                    && g.recv().is_err()
                {
                    return;
                }
                let w: Option<&mut dyn Watcher> = if is_unc(&dir) {
                    poll.as_mut().map(|w| w as &mut dyn Watcher)
                } else {
                    native.as_mut().map(|w| w as &mut dyn Watcher)
                };
                if let Some(w) = w {
                    let _ = w.watch(&dir, RecursiveMode::NonRecursive);
                }
                done.fetch_add(1, Ordering::SeqCst);
                if fs_tx.send(Command::Registered(dir)).is_err() {
                    return;
                }
            }
            Registration::Unwatch(dir) => {
                if let Some(w) = native.as_mut() {
                    let _ = w.unwatch(&dir);
                }
                if let Some(w) = poll.as_mut() {
                    let _ = w.unwatch(&dir);
                }
            }
        }
    }
}

fn run(
    rx: Receiver<Command>,
    reg: Sender<Registration>,
    ev: Sender<LoadEvent>,
    wake: WakeFn,
    base: &'static str,
) {
    let mut entries: HashMap<WatchKey, Entry> = HashMap::new();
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
                        let _ = reg.send(Registration::Watch(dir));
                    }
                    *n += 1;
                }
                let kind = noriba_viewer::resolve::document_kind(&path);
                entries.insert(
                    key,
                    Entry {
                        dir: canonical_dir(path.parent().unwrap_or(Path::new(""))),
                        name: path.file_name().unwrap_or_default().to_owned(),
                        kind,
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
                        let _ = reg.send(Registration::Unwatch(dir.to_path_buf()));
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
            Ok(Command::Registered(dir)) => {
                for e in entries.values_mut() {
                    if e.path.parent() == Some(dir.as_path()) {
                        e.due = Some(Instant::now());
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

/// FNV-1a 64 of `bytes`: the PDF change detector (spec §3.1).
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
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
    if meta.len() > e.kind.max_bytes() {
        // As for a missing file: a file that shrinks back to the content
        // last shown must be reported as loaded again, not left too large.
        e.last = None;
        return Some(LoadEvent::TooLarge { key });
    }
    let bytes = match std::fs::read(&e.path) {
        Ok(b) => b,
        Err(err) => return retry(key, e, err.to_string()),
    };
    let content = match e.kind {
        DocumentKind::Code => {
            if noriba_viewer::code::looks_binary(&bytes) {
                // As for a missing file: text written over it later must be
                // reported even when it equals the last text shown.
                e.last = None;
                return Some(LoadEvent::Binary { key });
            }
            let highlight = noriba_viewer::code::highlight_allowed(bytes.len());
            let text = noriba_viewer::markdown::normalize_source(&bytes);
            if let Some(DocContent::Code { text: last, .. }) = e.last.as_deref()
                && *last == text
            {
                return None;
            }
            DocContent::Code {
                text,
                language: noriba_viewer::code::language_for(&e.path).id,
                highlight,
            }
        }
        DocumentKind::Pdf => {
            let digest = fnv1a64(&bytes);
            if let Some(DocContent::Pdf {
                digest: last,
                bytes: last_bytes,
            }) = e.last.as_deref()
                && *last == digest
                && last_bytes.len() == bytes.len()
            {
                return None;
            }
            DocContent::Pdf { bytes, digest }
        }
        DocumentKind::Image => {
            let digest = fnv1a64(&bytes);
            if let Some(DocContent::Image {
                digest: last,
                bytes: last_bytes,
                ..
            }) = e.last.as_deref()
                && *last == digest
                && last_bytes.len() == bytes.len()
            {
                return None;
            }
            DocContent::Image {
                bytes,
                mime: crate::viewer::resource::image_mime(&e.path),
                digest,
            }
        }
        DocumentKind::Markdown => {
            let raw = noriba_viewer::markdown::normalize_source(&bytes);
            if let Some(DocContent::Markdown { raw: last, .. }) = e.last.as_deref()
                && *last == raw
            {
                return None;
            }
            let html = noriba_viewer::markdown::render(
                &raw,
                &noriba_viewer::markdown::RenderOptions { asset_base: base },
            );
            DocContent::Markdown { html, raw }
        }
        DocumentKind::Mermaid => {
            let text = noriba_viewer::markdown::normalize_source(&bytes);
            if let Some(DocContent::Mermaid { text: last }) = e.last.as_deref()
                && *last == text
            {
                return None;
            }
            DocContent::Mermaid { text }
        }
    };
    let content = Arc::new(content);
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
    use noriba_viewer::resolve::{MAX_FILE_BYTES, MAX_PDF_BYTES};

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

    fn entry(path: &Path) -> Entry {
        Entry {
            path: path.to_path_buf(),
            dir: canonical_dir(path.parent().unwrap()),
            name: path.file_name().unwrap().to_os_string(),
            kind: noriba_viewer::resolve::document_kind(path),
            last: None,
            due: None,
            retries: 0,
        }
    }

    #[test]
    fn a_pdf_is_loaded_as_bytes_with_a_digest_and_only_when_it_changes() {
        let key = WatchKey {
            tid: crate::state::ids::TerminalId::new(),
            generation: 1,
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("r.pdf");
        let one = noriba_viewer::test_pdf::simple_text(1);
        std::fs::write(&path, &one).unwrap();
        let mut e = entry(&path);
        let base = "https://noriba.viewer/";
        let Some(LoadEvent::Loaded { content, .. }) = load(key, &mut e, base) else {
            panic!("loaded")
        };
        let DocContent::Pdf { bytes, digest } = &*content else {
            panic!("pdf content")
        };
        assert_eq!(bytes, &one);
        assert_eq!(*digest, fnv1a64(&one));
        assert!(
            load(key, &mut e, base).is_none(),
            "same bytes: nothing pushed"
        );
        std::fs::write(&path, noriba_viewer::test_pdf::simple_text(2)).unwrap();
        assert!(matches!(
            load(key, &mut e, base),
            Some(LoadEvent::Loaded { .. })
        ));
    }

    fn code_key() -> WatchKey {
        WatchKey {
            tid: crate::state::ids::TerminalId::new(),
            generation: 1,
        }
    }

    #[test]
    fn a_source_file_is_loaded_as_normalized_text_with_its_language() {
        let key = code_key();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.rs");
        std::fs::write(&path, "\u{FEFF}fn main() {}\r\n// end\r\n").unwrap();
        let mut e = entry(&path);
        let base = "https://noriba.viewer/";
        let Some(LoadEvent::Loaded { content, .. }) = load(key, &mut e, base) else {
            panic!("loaded")
        };
        let DocContent::Code {
            text,
            language,
            highlight,
        } = &*content
        else {
            panic!("code content")
        };
        assert_eq!(text, "fn main() {}\n// end\n");
        assert_eq!(*language, "rust");
        assert!(*highlight);
        assert!(
            load(key, &mut e, base).is_none(),
            "same text: nothing pushed"
        );
        std::fs::write(&path, "fn main() {}\n// end\n// more\n").unwrap();
        assert!(matches!(
            load(key, &mut e, base),
            Some(LoadEvent::Loaded { .. })
        ));
    }

    #[test]
    fn a_big_source_file_is_loaded_without_highlighting() {
        let key = code_key();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.js");
        let n = noriba_viewer::code::MAX_HIGHLIGHT_BYTES + 1;
        std::fs::write(&path, "x\n".repeat(n / 2 + 1)).unwrap();
        let mut e = entry(&path);
        let Some(LoadEvent::Loaded { content, .. }) = load(key, &mut e, "x/") else {
            panic!("loaded")
        };
        let DocContent::Code {
            highlight,
            language,
            ..
        } = &*content
        else {
            panic!("code content")
        };
        assert!(!highlight);
        assert_eq!(*language, "javascript");
    }

    #[test]
    fn a_binary_file_is_reported_and_text_written_over_it_is_loaded_again() {
        let key = code_key();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.bin");
        std::fs::write(&path, b"MZ\0\0garbage").unwrap();
        let mut e = entry(&path);
        assert!(matches!(
            load(key, &mut e, "x/"),
            Some(LoadEvent::Binary { .. })
        ));
        std::fs::write(&path, "plain\n").unwrap();
        assert!(matches!(
            load(key, &mut e, "x/"),
            Some(LoadEvent::Loaded { .. })
        ));
        std::fs::write(&path, b"\0\0").unwrap();
        assert!(matches!(
            load(key, &mut e, "x/"),
            Some(LoadEvent::Binary { .. })
        ));
        std::fs::write(&path, "plain\n").unwrap();
        assert!(
            matches!(load(key, &mut e, "x/"), Some(LoadEvent::Loaded { .. })),
            "the text shown before the binary one is shown again"
        );
    }

    #[test]
    fn the_size_limit_depends_on_the_kind() {
        let key = WatchKey {
            tid: crate::state::ids::TerminalId::new(),
            generation: 1,
        };
        let dir = tempfile::tempdir().unwrap();
        for (name, limit) in [
            ("a.md", MAX_FILE_BYTES),
            ("a.pdf", MAX_PDF_BYTES),
            ("a.rs", MAX_FILE_BYTES),
        ] {
            let path = dir.path().join(name);
            let f = std::fs::File::create(&path).unwrap();
            f.set_len(limit + 1).unwrap();
            drop(f);
            let mut e = entry(&path);
            assert!(
                matches!(load(key, &mut e, "x/"), Some(LoadEvent::TooLarge { .. })),
                "{name}"
            );
            // At the limit the file is read (a PDF that is not one is still "loaded": pdf.js decides).
            let f = std::fs::File::create(&path).unwrap();
            f.set_len(limit).unwrap();
            drop(f);
            // Overwrite the head with text so a source file is not mistaken for binary.
            {
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
                f.write_all(&[b'x'; 8192]).unwrap();
            }
            assert!(
                matches!(load(key, &mut e, "x/"), Some(LoadEvent::Loaded { .. })),
                "{name}"
            );
        }
    }

    #[test]
    fn fnv1a64_matches_the_reference_vectors() {
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    /// A file that grows past the limit and then shrinks back to the content
    /// shown before is shown again (it must not stay "too large").
    #[test]
    fn a_file_that_shrinks_back_to_its_last_content_is_loaded_again() {
        let key = WatchKey {
            tid: crate::state::ids::TerminalId::new(),
            generation: 1,
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.md");
        std::fs::write(
            &path, "# a
",
        )
        .unwrap();
        let mut e = entry(&path);
        let base = "https://noriba.viewer/";
        assert!(matches!(
            load(key, &mut e, base),
            Some(LoadEvent::Loaded { .. })
        ));
        let big = std::fs::File::create(&path).unwrap();
        big.set_len(noriba_viewer::resolve::MAX_FILE_BYTES + 1)
            .unwrap();
        drop(big);
        assert!(matches!(
            load(key, &mut e, base),
            Some(LoadEvent::TooLarge { .. })
        ));
        std::fs::write(
            &path, "# a
",
        )
        .unwrap();
        assert!(
            matches!(load(key, &mut e, base), Some(LoadEvent::Loaded { .. })),
            "the same content as before the growth is shown again"
        );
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
