//! Downloads of a browser page (`WKDownloadDelegate`, spec §4 [downloads]).
//!
//! WebKit writes the file into a private staging folder under the name
//! noriba chose (the sanitized leaf of the suggested name; `WKDownload`
//! neither cleans nor numbers it). When it is complete it is quarantined
//! there and only then moved into the download folder with
//! `renamex_np(RENAME_EXCL)`: the move never replaces a file and a name
//! taken meanwhile moves on to the next number. Nothing is ever opened.
//!
//! A document's first download runs; each later one needs the page shown
//! and a press of the user (`browser::download_flood`), so a page cannot
//! fill the download folder by itself.
//!
//! An executable type is not started until the App answers (Save /
//! Discard): its completion handler waits in the host's table and is
//! called exactly once, by `ResolveDownload` or with "discard" when its
//! page closes, is replaced, crashes or noriba quits (`complete_held`).
//!
//! Fail closed: any error before the destination is decided, while
//! quarantining or while placing the file cancels the download or deletes
//! the file, and the user is told (`Blocked{Download}`).

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use block2::{DynBlock, RcBlock};
use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_foundation::{NSMutableDictionary, NSString, NSURL, NSURLQuarantinePropertiesKey};
use objc2_web_kit::WKDownload;

use noriba_viewer::web::WebUrl;
use noriba_viewer::web::download::{is_executable, sanitize_file_name, unique_path};

pub(super) use super::download_delegate::DownloadDelegate;
use crate::browser::event::{BlockedKind, BrowserEvent};
use crate::platform::macos::side_effects;
use crate::platform::macos::window::Window;
use crate::state::ids::TerminalId;

/// Attempts to win the race for a numbered name.
const PLACE_ATTEMPTS: usize = 16;
/// The longest path (bytes) handed to the file APIs (`PATH_MAX` less the
/// terminator).
const MAX_PATH_BYTES: usize = 1023;

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    // LaunchServices' quarantine property keys (`LSQuarantine.h`); CFString
    // is toll-free bridged to NSString.
    static kLSQuarantineAgentNameKey: &'static NSString;
    static kLSQuarantineTypeKey: &'static NSString;
    static kLSQuarantineTypeWebDownload: &'static NSString;
    static kLSQuarantineOriginURLKey: &'static NSString;
}

/// `decideDestination`'s completion handler: a file URL starts the
/// download there, `nil` cancels it.
type DestinationHandler = RcBlock<dyn Fn(*mut NSURL)>;

/// One download WebKit handed over.
pub(super) struct Active {
    tid: TerminalId,
    download: Retained<WKDownload>,
    /// The sanitized name it is saved under (before numbering).
    name: String,
    /// The file WebKit writes, in its own staging folder.
    staged: Option<PathBuf>,
    /// What its quarantine names as the origin, read when it started: the
    /// page may be somewhere else by the time it is complete.
    origin: Option<String>,
    /// An executable type waiting for Save / Discard.
    held: Option<(u64, DestinationHandler)>,
}

/// The downloads of one window's browser pages.
#[derive(Default)]
pub(super) struct Downloads {
    active: Vec<Active>,
    /// Test-only: the folder downloads go to instead of the user's.
    pub(super) dir_override: Option<PathBuf>,
}

impl Downloads {
    fn position(&self, download: &WKDownload) -> Option<usize> {
        self.active
            .iter()
            .position(|a| std::ptr::eq(&*a.download, download))
    }

    /// Test-only: the requests waiting for Save / Discard.
    pub(super) fn held_requests(&self) -> Vec<u64> {
        let mut v: Vec<u64> = self
            .active
            .iter()
            .filter_map(|a| a.held.as_ref().map(|(r, _)| *r))
            .collect();
        v.sort_unstable();
        v
    }

    /// Test-only: downloads handed over and not finished yet.
    pub(super) fn active_count(&self) -> usize {
        self.active.len()
    }

    /// Test-only: the quarantine origin recorded for each of them.
    pub(super) fn origins(&self) -> Vec<Option<String>> {
        self.active.iter().map(|a| a.origin.clone()).collect()
    }
}

/// The folder a saved file goes to. While a test records side effects only
/// the folder it named is used: a test never writes to the user's own.
fn download_dir(window: &Window) -> Option<PathBuf> {
    window
        .with_browser_host(|h| h.downloads.dir_override.clone())
        .flatten()
        .or_else(|| {
            (!side_effects::recording())
                .then(dirs::download_dir)
                .flatten()
        })
}

fn leaf(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn c_path(path: &Path) -> io::Result<CString> {
    let bytes = path.as_os_str().as_bytes();
    if bytes.len() > MAX_PATH_BYTES {
        return Err(io::Error::other("the path is too long"));
    }
    CString::new(bytes).map_err(|_| io::Error::other("the path holds a NUL"))
}

/// `rename(2)` that fails with `AlreadyExists` instead of replacing `to`.
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    let (from, to) = (c_path(from)?, c_path(to)?);
    // SAFETY: both are valid NUL-terminated paths for the call's duration.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Whether a rename failed because the two paths cannot be renamed
/// exclusively: another volume, or one without `RENAME_EXCL`.
fn cannot_rename(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error(),
        Some(libc::EXDEV | libc::ENOTSUP | libc::EINVAL)
    )
}

/// A copy of `staged` in `dir` under a hidden name of its own, for a
/// download folder the staged file cannot be renamed into. The file is
/// created empty (never over another: `create_new`), marked with `mark`
/// (the quarantine) and only then filled, so the download's bytes are
/// never in the folder without the mark. Any failure removes it.
fn marked_copy(
    dir: &Path,
    staged: &Path,
    mark: &impl Fn(&Path) -> Result<(), String>,
) -> io::Result<PathBuf> {
    use std::os::unix::fs::OpenOptionsExt;
    let temp = dir.join(format!(".noriba-{}.download", uuid::Uuid::new_v4()));
    let mut dst = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temp)?;
    let filled = mark(&temp).map_err(io::Error::other).and_then(|()| {
        let mut src = std::fs::File::open(staged)?;
        io::copy(&mut src, &mut dst).map(drop)
    });
    drop(dst);
    match filled {
        Ok(()) => Ok(temp),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(e)
        }
    }
}

/// Give the file `from` the free name `to` in the same folder without
/// replacing anything: an exclusive rename, or where the volume has none a
/// hard link (which fails when `to` exists) and the old name removed.
fn rename_in_folder(
    from: &Path,
    to: &Path,
    rename: &impl Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    match rename(from, to) {
        Err(e) if cannot_rename(&e) => {
            std::fs::hard_link(from, to)?;
            std::fs::remove_file(from)
        }
        other => other,
    }
}

/// Move the complete, already marked file `staged` into `dir` as `name`,
/// or as the first free numbered name. Never replaces a file: a name taken
/// between the look and the move goes on to the next. Where it cannot be
/// renamed into `dir` it is copied there under a hidden name, marked
/// before it holds a byte ([`marked_copy`]), and that copy gets the name.
/// `rename` is `rename_new` (a test gives one that plays another volume).
fn place_with(
    dir: &Path,
    name: &str,
    staged: &Path,
    exists: impl Fn(&Path) -> bool,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
    mark: impl Fn(&Path) -> Result<(), String>,
) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    // The marked copy, once the first rename showed it is needed.
    let mut copy: Option<PathBuf> = None;
    let placed = (|| {
        for _ in 0..PLACE_ATTEMPTS {
            let target = unique_path(dir, name, &exists)
                .ok_or_else(|| io::Error::other("no free file name"))?;
            let moved = match &copy {
                Some(temp) => rename_in_folder(temp, &target, &rename),
                None => match rename(staged, &target) {
                    Err(e) if cannot_rename(&e) => {
                        let temp = marked_copy(dir, staged, &mark)?;
                        let moved = rename_in_folder(&temp, &target, &rename);
                        copy = Some(temp);
                        moved
                    }
                    other => other,
                },
            };
            match moved {
                Ok(()) => return Ok(target),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("lost every race for a file name"))
    })();
    // A copy that did not get its name must not stay behind.
    if let (Err(_), Some(temp)) = (&placed, &copy) {
        let _ = std::fs::remove_file(temp);
    }
    placed
}

/// Quarantine the complete file `staged` and put it into `dir` (see
/// [`place_with`]). The staged file is marked first, so a renamed file
/// arrives marked; a copy is marked before it is filled. Nothing unmarked
/// is ever in the download folder, and when marking fails nothing is kept
/// (fail closed).
fn keep(
    dir: &Path,
    name: &str,
    staged: &Path,
    origin: Option<&str>,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<PathBuf, String> {
    quarantine(staged, origin).map_err(|e| format!("quarantine: {e}"))?;
    place_with(dir, name, staged, Path::exists, rename, |p| {
        quarantine(p, origin)
    })
    .map_err(|e| format!("place: {e}"))
}

/// What a quarantine names as the file's origin: scheme and host of the
/// request it came from, or of the page for content the page made itself
/// (`blob:` / `data:`). Never more than scheme and host.
pub(crate) fn quarantine_origin(
    request_url: Option<&str>,
    page_url: Option<&str>,
) -> Option<String> {
    [request_url, page_url]
        .into_iter()
        .flatten()
        .find_map(|u| WebUrl::parse(u).ok())
        .map(|u| u.redacted())
}

/// Mark `path` as downloaded from the web by noriba, so Gatekeeper checks
/// it before it first runs. `origin` is the page's scheme and host only.
pub(super) fn quarantine(path: &Path, origin: Option<&str>) -> Result<(), String> {
    let text = path.to_str().ok_or("the path is not UTF-8")?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(text));
    let props = NSMutableDictionary::<NSString, AnyObject>::new();
    // SAFETY: immutable LaunchServices constants; the values are the
    // CFString / CFURL types the keys are documented to take.
    unsafe {
        props.insert(kLSQuarantineAgentNameKey, &*NSString::from_str("noriba"));
        props.insert(kLSQuarantineTypeKey, kLSQuarantineTypeWebDownload);
        if let Some(origin) = origin.and_then(|o| NSURL::URLWithString(&NSString::from_str(o))) {
            props.insert(kLSQuarantineOriginURLKey, &*origin);
        }
        // Only the domain and the code: the description names the file.
        url.setResourceValue_forKey_error(Some(&props), NSURLQuarantinePropertiesKey)
            .map_err(|e| format!("{} {}", e.domain(), e.code()))
    }
}

/// The quarantine origin of `download` in `tid`'s page as it is now (see
/// [`quarantine_origin`]); read when the download starts.
fn origin_of(window: &Window, tid: TerminalId, download: &WKDownload) -> Option<String> {
    // SAFETY: main thread; plain getters of a live download / web view.
    let request = unsafe { download.originalRequest() }
        .and_then(|r| r.URL())
        .and_then(|u| u.absoluteString())
        .map(|s| s.to_string());
    let page = window
        .with_browser_host(|h| h.pages.get(&tid).map(|p| p.web.clone()))
        .flatten()
        .and_then(|web| unsafe { web.URL() })
        .and_then(|u| u.absoluteString())
        .map(|s| s.to_string());
    quarantine_origin(request.as_deref(), page.as_deref())
}

/// A staging folder of its own for one download, readable by the user only.
fn staging_dir() -> io::Result<PathBuf> {
    use std::os::unix::fs::DirBuilderExt;
    let dir = std::env::temp_dir().join(format!("noriba-download-{}", uuid::Uuid::new_v4()));
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    Ok(dir)
}

fn discard_staged(staged: Option<&Path>) {
    if let Some(dir) = staged.and_then(Path::parent) {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// WebKit turned a navigation into `download`: it reports to the page's
/// delegate from now on. With no page left to own it, it is cancelled.
///
/// The flood gate decides here, for every way a download starts: beyond
/// its document's first, one runs only for a press of the user in the
/// shown page; the others are cancelled and the user is told.
pub(super) fn started(window: &Window, tid: TerminalId, download: &WKDownload) {
    let origin = origin_of(window, tid, download);
    let now = std::time::Instant::now();
    // `Some(None)`: the page is there but the gate refused.
    let delegate = window
        .with_browser_host(|h| {
            let shown = !h.minimized;
            let page = h.pages.get_mut(&tid)?;
            if !page.flood.allow(shown && page.hidden == Some(false), now) {
                return Some(None);
            }
            let delegate = page.downloads.clone();
            h.downloads.active.push(Active {
                tid,
                download: download.retain(),
                name: String::new(),
                staged: None,
                origin,
                held: None,
            });
            Some(Some(delegate))
        })
        .flatten();
    match delegate {
        // SAFETY: main thread; the page keeps the delegate alive until its
        // downloads are cancelled (`cancel_all`).
        Some(Some(d)) => unsafe { download.setDelegate(Some(ProtocolObject::from_ref(&*d))) },
        Some(None) => {
            tracing::warn!("browser: a download the user did not ask for was cancelled");
            // SAFETY: main thread; cancelling has no preconditions.
            unsafe { download.cancel(None) };
            blocked(window, tid);
        }
        // SAFETY: as above.
        None => unsafe { download.cancel(None) },
    }
}

/// Take `download` out of the table.
fn take(window: &Window, download: &WKDownload) -> Option<Active> {
    window
        .with_browser_host(|h| {
            let i = h.downloads.position(download)?;
            Some(h.downloads.active.swap_remove(i))
        })
        .flatten()
}

fn blocked(window: &Window, tid: TerminalId) {
    super::send_event(
        window,
        tid,
        BrowserEvent::Blocked {
            what: BlockedKind::Download,
        },
    );
}

/// `decideDestination`: choose the staged file, or hold an executable type
/// for the App. An error answers `nil`, which cancels the download.
pub(super) fn decide_destination(
    window: &Window,
    download: &WKDownload,
    suggested: &str,
    completion_handler: &DynBlock<dyn Fn(*mut NSURL)>,
) {
    let name = sanitize_file_name(suggested);
    let staged = download_dir(window)
        .ok_or_else(|| "no download folder".to_owned())
        .and_then(|_| staging_dir().map_err(|e| format!("staging folder: {e}")))
        .map(|dir| dir.join(&name));
    let staged = match staged {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(error = %e, "browser: download refused");
            completion_handler.call((std::ptr::null_mut(),));
            if let Some(a) = take(window, download) {
                blocked(window, a.tid);
            }
            return;
        }
    };
    let executable = is_executable(&name);
    // What the user is asked about: the name the file would get now (a
    // number when the plain name is taken), as it is shown once saved.
    let shown_name = download_dir(window)
        .and_then(|dir| unique_path(&dir, &name, Path::exists))
        .map_or_else(|| name.clone(), |p| leaf(&p));
    // Recorded (or held) inside the borrow, answered after it.
    let known = window
        .with_browser_host(|h| {
            let request = executable.then(|| h.next_request());
            let a = h
                .downloads
                .position(download)
                .map(|i| &mut h.downloads.active[i])?;
            a.name.clone_from(&name);
            a.staged = Some(staged.clone());
            if let Some(request) = request {
                a.held = Some((request, completion_handler.copy()));
            }
            Some((a.tid, request))
        })
        .flatten();
    match known {
        Some((tid, Some(request))) => super::send_event(
            window,
            tid,
            BrowserEvent::DownloadConfirm {
                request,
                file_name: shown_name,
            },
        ),
        Some((_, None)) => call_with_path(completion_handler, &staged),
        // Not a download of ours (its page is gone): it does not run.
        None => {
            discard_staged(Some(&staged));
            completion_handler.call((std::ptr::null_mut(),));
        }
    }
}

fn call_with_path(handler: &DynBlock<dyn Fn(*mut NSURL)>, path: &Path) {
    match path.to_str() {
        Some(text) => {
            let url = NSURL::fileURLWithPath(&NSString::from_str(text));
            handler.call((Retained::as_ptr(&url).cast_mut(),));
        }
        None => handler.call((std::ptr::null_mut(),)),
    }
}

/// `ResolveDownload`: start (`keep`) or discard the held download
/// (`false`: none is held under `request`). A discarded one leaves the
/// table at once, with its staging folder.
pub(super) fn resolve(window: &Window, request: u64, keep: bool) -> bool {
    // Taken out inside the borrow; called and released after it.
    let held = window
        .with_browser_host(|h| {
            let active = &mut h.downloads.active;
            let i = active
                .iter()
                .position(|a| a.held.as_ref().is_some_and(|(r, _)| *r == request))?;
            if keep {
                let (_, handler) = active[i].held.take()?;
                Some((handler, active[i].staged.clone(), None))
            } else {
                let mut a = active.swap_remove(i);
                let (_, handler) = a.held.take()?;
                Some((handler, a.staged.clone(), Some(a)))
            }
        })
        .flatten();
    let Some((handler, staged, discarded)) = held else {
        return false;
    };
    match discarded {
        None => match staged.as_deref() {
            Some(staged) => call_with_path(&handler, staged),
            None => handler.call((std::ptr::null_mut(),)),
        },
        Some(a) => discard(a, &handler),
    }
    true
}

/// Refuse a held download: `nil` for its destination, then an explicit
/// cancel (a download of page-made `blob:` content otherwise stays alive
/// in the network process), and its staging folder goes.
fn discard(a: Active, handler: &DestinationHandler) {
    handler.call((std::ptr::null_mut(),));
    // SAFETY: main thread; cancelling (a download already cancelled, even)
    // has no preconditions. The delegate is detached first: nothing is
    // left to report.
    unsafe {
        a.download.setDelegate(None);
        a.download.cancel(None);
    }
    discard_staged(a.staged.as_deref());
}

/// Discard every download of `tid` (`None`: of every page) still waiting
/// for Save / Discard (its page is replaced or crashed); downloads already
/// running go on.
pub(super) fn complete_held(window: &Window, tid: Option<TerminalId>) {
    let held: Vec<Active> = window
        .with_browser_host(|h| {
            let (held, kept) = std::mem::take(&mut h.downloads.active)
                .into_iter()
                .partition(|a| a.held.is_some() && tid.is_none_or(|t| a.tid == t));
            h.downloads.active = kept;
            held
        })
        .unwrap_or_default();
    for mut a in held {
        if let Some((_, handler)) = a.held.take() {
            discard(a, &handler);
        }
    }
}

/// The page of `tid` (`None`: every page) is going away: its held downloads
/// are discarded and the running ones cancelled, with their staged files.
pub(super) fn cancel_all(window: &Window, tid: Option<TerminalId>) {
    complete_held(window, tid);
    let gone: Vec<Active> = window
        .with_browser_host(|h| {
            let (gone, kept) = std::mem::take(&mut h.downloads.active)
                .into_iter()
                .partition(|a| tid.is_none_or(|t| a.tid == t));
            h.downloads.active = kept;
            gone
        })
        .unwrap_or_default();
    for a in gone {
        // SAFETY: main thread; cancelling (twice, even) has no
        // preconditions, and the delegate is detached first so nothing
        // reports back for a page that is gone.
        unsafe {
            a.download.setDelegate(None);
            a.download.cancel(None);
        }
        discard_staged(a.staged.as_deref());
    }
}

/// `downloadDidFinish`: quarantine the complete file, move it into the
/// download folder and tell the App. Any failure deletes it.
pub(super) fn finished(window: &Window, download: &WKDownload) {
    let Some(a) = take(window, download) else {
        return;
    };
    let placed = (|| -> Result<PathBuf, String> {
        let staged = a.staged.as_deref().ok_or("no staged file")?;
        let dir = download_dir(window).ok_or("no download folder")?;
        keep(&dir, &a.name, staged, a.origin.as_deref(), rename_new)
    })();
    discard_staged(a.staged.as_deref());
    match placed {
        Ok(path) => super::send_event(
            window,
            a.tid,
            BrowserEvent::DownloadSaved {
                file_name: leaf(&path),
                path,
            },
        ),
        Err(e) => {
            tracing::warn!(error = %e, "browser: a finished download was not kept");
            blocked(window, a.tid);
        }
    }
}

/// `didFailWithError` (a cancel included): nothing of it stays.
pub(super) fn failed(window: &Window, download: &WKDownload) {
    if let Some(a) = take(window, download) {
        // A handler still held is answered so it is never dropped uncalled.
        if let Some((_, handler)) = a.held {
            handler.call((std::ptr::null_mut(),));
        }
        discard_staged(a.staged.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn staged(dir: &Path, body: &str) -> PathBuf {
        let p = dir.join("staged.bin");
        std::fs::write(&p, body).unwrap();
        p
    }

    /// No mark: for the tests that are not about the quarantine.
    fn unmarked(_: &Path) -> Result<(), String> {
        Ok(())
    }

    /// The names in `dir`, sorted.
    fn names(dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn a_duplicate_gets_a_number_and_nothing_is_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let (dl, st) = (d.path().join("dl"), d.path().join("st"));
        std::fs::create_dir_all(&st).unwrap();
        let place = |body: &str| {
            place_with(
                &dl,
                "a.txt",
                &staged(&st, body),
                Path::exists,
                rename_new,
                unmarked,
            )
            .unwrap()
        };
        let (a, b, c) = (place("one"), place("two"), place("three"));
        assert_eq!(
            (leaf(&a), leaf(&b), leaf(&c)),
            ("a.txt".into(), "a (1).txt".into(), "a (2).txt".into())
        );
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "one");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "two");
        assert!(!st.join("staged.bin").exists(), "the staged file was moved");
    }

    #[test]
    fn losing_the_race_for_a_name_never_overwrites_the_winner() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.txt"), "winner").unwrap();
        let st = tempfile::tempdir().unwrap();
        // The first look is stale: the name seems free though it is taken.
        let stale = Cell::new(true);
        let got = place_with(
            d.path(),
            "a.txt",
            &staged(st.path(), "late"),
            |p| {
                if stale.replace(false) {
                    false
                } else {
                    p.exists()
                }
            },
            rename_new,
            unmarked,
        )
        .unwrap();
        assert_eq!(leaf(&got), "a (1).txt");
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.txt")).unwrap(),
            "winner"
        );
        assert_eq!(std::fs::read_to_string(&got).unwrap(), "late");
    }

    /// A volume without `RENAME_EXCL`.
    fn no_exclusive_rename(_: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::from_raw_os_error(libc::ENOTSUP))
    }

    #[test]
    fn an_exclusive_rename_and_copy_refuse_an_existing_file() {
        let d = tempfile::tempdir().unwrap();
        let (from, to) = (d.path().join("from"), d.path().join("to"));
        std::fs::write(&from, "new").unwrap();
        std::fs::write(&to, "old").unwrap();
        // The staged file's own rename, and the two ways a copy gets its
        // name (with and without an exclusive rename on the volume).
        for attempt in [
            rename_new(&from, &to),
            rename_in_folder(&from, &to, &rename_new),
            rename_in_folder(&from, &to, &no_exclusive_rename),
        ] {
            assert_eq!(attempt.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        }
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "old");
        assert_eq!(std::fs::read_to_string(&from).unwrap(), "new");
        // A free name is taken by either, and the old name is gone.
        let free = d.path().join("free");
        rename_in_folder(&from, &free, &no_exclusive_rename).unwrap();
        assert_eq!(std::fs::read_to_string(&free).unwrap(), "new");
        assert!(!from.exists());
    }

    #[test]
    fn a_path_longer_than_the_system_allows_is_an_error_not_a_panic() {
        let d = tempfile::tempdir().unwrap();
        let from = staged(d.path(), "x");
        let deep = d.path().join("d".repeat(MAX_PATH_BYTES));
        assert!(rename_new(&from, &deep).is_err());
        assert!(from.exists());
    }

    /// The value of `com.apple.quarantine` on `path` (`None`: not set).
    fn quarantine_value(path: &Path) -> Option<String> {
        let name = CString::new("com.apple.quarantine").unwrap();
        let path = c_path(path).unwrap();
        let mut value = [0u8; 512];
        // SAFETY: valid NUL-terminated strings and a buffer of the given size.
        let len = unsafe {
            libc::getxattr(
                path.as_ptr(),
                name.as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
                0,
                0,
            )
        };
        usize::try_from(len)
            .ok()
            .map(|n| String::from_utf8_lossy(&value[..n]).into_owned())
    }

    /// A download folder on another volume: a rename across folders fails
    /// with `EXDEV`, one inside a folder is the real exclusive rename.
    fn other_volume(from: &Path, to: &Path) -> io::Result<()> {
        if from.parent() == to.parent() {
            rename_new(from, to)
        } else {
            Err(io::Error::from_raw_os_error(libc::EXDEV))
        }
    }

    #[test]
    fn a_file_copied_from_another_volume_is_quarantined_too() {
        let d = tempfile::tempdir().unwrap();
        let (dl, st) = (d.path().join("dl"), d.path().join("st"));
        std::fs::create_dir_all(&st).unwrap();
        // What the copy looked like when it was given its name.
        let seen = RefCell::new(Vec::new());
        let kept = keep(
            &dl,
            "tool.dmg",
            &staged(&st, "payload"),
            Some("https://example.com"),
            |from, to| {
                if from.parent() == to.parent() {
                    seen.borrow_mut().push((
                        leaf(from),
                        quarantine_value(from).is_some_and(|m| m.contains(";noriba;")),
                        std::fs::read_to_string(from).unwrap(),
                    ));
                }
                other_volume(from, to)
            },
        )
        .unwrap();
        assert_eq!(leaf(&kept), "tool.dmg");
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "payload");
        let mark = quarantine_value(&kept).expect("the copy is quarantined");
        assert!(mark.contains(";noriba;"), "{mark}");
        let seen = seen.into_inner();
        assert_eq!(seen.len(), 1, "{seen:?}");
        let (temp, marked, body) = &seen[0];
        assert!(temp.starts_with(".noriba-"), "a hidden name: {temp}");
        assert!(marked, "marked before it got its name");
        assert_eq!(body, "payload");
        assert_eq!(names(&dl), vec!["tool.dmg"], "no copy is left behind");

        // The mark is set while the copy is still empty.
        let empty_when_marked = Cell::new(false);
        let temp = marked_copy(&dl, &staged(&st, "data"), &|p| {
            empty_when_marked.set(std::fs::metadata(p).unwrap().len() == 0);
            quarantine(p, None)
        })
        .unwrap();
        assert!(empty_when_marked.get());
        assert_eq!(std::fs::read_to_string(&temp).unwrap(), "data");
        assert!(quarantine_value(&temp).is_some());
        std::fs::remove_file(&temp).unwrap();

        // The renamed file keeps the mark it got while staged.
        let moved = keep(&dl, "doc.pdf", &staged(&st, "p"), None, rename_new).unwrap();
        assert!(quarantine_value(&moved).is_some_and(|m| m.contains(";noriba;")));
    }

    #[test]
    fn a_copy_that_cannot_be_marked_or_named_leaves_nothing() {
        let d = tempfile::tempdir().unwrap();
        let (dl, st) = (d.path().join("dl"), d.path().join("st"));
        std::fs::create_dir_all(&st).unwrap();
        std::fs::create_dir_all(&dl).unwrap();
        std::fs::write(dl.join("mine.txt"), "mine").unwrap();
        let file = staged(&st, "payload");
        // The mark fails: no copy, under any name.
        let refused = place_with(&dl, "a.bin", &file, Path::exists, other_volume, |_| {
            Err("no mark".to_owned())
        });
        assert!(refused.is_err());
        assert_eq!(names(&dl), vec!["mine.txt"]);
        // Every name is lost to someone else: the copy does not stay.
        let lost = place_with(&dl, "mine.txt", &file, |_| false, other_volume, unmarked);
        assert!(lost.is_err());
        assert_eq!(names(&dl), vec!["mine.txt"]);
        assert_eq!(
            std::fs::read_to_string(dl.join("mine.txt")).unwrap(),
            "mine"
        );
        assert!(file.exists(), "the staged file is the caller's to remove");
    }

    #[test]
    fn a_copy_gets_the_next_number_and_works_without_an_exclusive_rename() {
        let d = tempfile::tempdir().unwrap();
        let (dl, st) = (d.path().join("dl"), d.path().join("st"));
        std::fs::create_dir_all(&st).unwrap();
        std::fs::create_dir_all(&dl).unwrap();
        std::fs::write(dl.join("a.txt"), "winner").unwrap();
        // The first look is stale: the name seems free though it is taken.
        for rename in [other_volume, no_exclusive_rename] {
            let stale = Cell::new(true);
            let got = place_with(
                &dl,
                "a.txt",
                &staged(&st, "late"),
                |p| {
                    if stale.replace(false) {
                        false
                    } else {
                        p.exists()
                    }
                },
                rename,
                |p| quarantine(p, None),
            )
            .unwrap();
            assert_eq!(std::fs::read_to_string(&got).unwrap(), "late");
            assert!(quarantine_value(&got).is_some());
            assert_ne!(leaf(&got), "a.txt");
            std::fs::remove_file(&got).unwrap();
            assert_eq!(names(&dl), vec!["a.txt"], "no copy is left behind");
        }
        assert_eq!(std::fs::read_to_string(dl.join("a.txt")).unwrap(), "winner");
    }

    #[test]
    fn the_origin_is_scheme_and_host_of_the_request_or_else_of_the_page() {
        assert_eq!(
            quarantine_origin(
                Some("https://dl.example.com/a/b.zip?token=secret#f"),
                Some("https://www.example.com/page")
            )
            .as_deref(),
            Some("https://dl.example.com")
        );
        // Content the page made itself: the page's own origin.
        for made in ["blob:https://www.example.com/1234", "data:text/plain,x"] {
            assert_eq!(
                quarantine_origin(Some(made), Some("https://www.example.com/page?q=1")).as_deref(),
                Some("https://www.example.com"),
                "{made}"
            );
        }
        assert_eq!(quarantine_origin(None, None), None);
        assert_eq!(quarantine_origin(Some("blob:x"), Some("about:blank")), None);
    }

    #[test]
    fn quarantine_marks_the_file_with_the_noriba_agent() {
        let d = tempfile::tempdir().unwrap();
        let f = staged(d.path(), "x");
        assert_eq!(quarantine_value(&f), None);
        quarantine(&f, Some("https://example.com")).unwrap();
        let mark = quarantine_value(&f).expect("com.apple.quarantine is set");
        assert!(mark.contains(";noriba;"), "{mark}");
    }
}
