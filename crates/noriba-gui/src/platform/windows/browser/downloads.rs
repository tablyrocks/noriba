//! `DownloadStarting` and `SaveAsUIShowing` (spec §4 [downloads]). The default
//! download UI is hidden; the file goes into the download folder under a
//! sanitized, unique name (never the server's, never overwriting, always
//! inside the folder). An executable type is held with a deferral until the
//! App answers (`ResolveDownload`); a deferral still held when the view closes
//! is completed with "discard" first (`complete_all`). Mark of the Web and
//! SmartScreen are left to WebView2 (`IsReputationCheckingRequired`).
//!
//! Fail closed: an error before the save is decided cancels the download.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::HWND;
use windows::core::{HSTRING, Interface, PWSTR};

use super::{Ctx, key};
use crate::browser::event::{BlockedKind, BrowserEvent};
use crate::state::ids::TerminalId;
use noriba_viewer::web::download::{is_executable, sanitize_file_name, unique_path};

/// Windows' `MAX_PATH` less the terminator: a path this long (UTF-16 units)
/// is the most the Win32 file APIs of the shell and WebView2 are trusted with.
const MAX_PATH_UNITS: usize = 259;
/// Room left for the ` (N)` the numbering adds (N up to 10,000).
const NUMBER_ROOM: usize = 8;
/// Attempts to win the race for a numbered name.
const RESERVE_ATTEMPTS: usize = 16;

struct Pending {
    tid: TerminalId,
    args: ICoreWebView2DownloadStartingEventArgs,
    deferral: ICoreWebView2Deferral,
    /// Kept so a cancel that `SetCancel` could not make is made on the
    /// operation itself.
    op: ICoreWebView2DownloadOperation,
    /// The empty file this download reserved.
    path: PathBuf,
}

thread_local! {
    static PENDING: RefCell<HashMap<(isize, u64), Pending>> = RefCell::new(HashMap::new());
    static NEXT: Cell<u64> = const { Cell::new(1) };
    /// Test seam: the folder a window's downloads go to instead of Downloads.
    static DIR_OVERRIDE: RefCell<HashMap<isize, PathBuf>> = RefCell::new(HashMap::new());
}

/// Test seam: downloads of this window go to `dir`.
pub(super) fn set_download_dir(hwnd: HWND, dir: PathBuf) {
    DIR_OVERRIDE.with(|m| m.borrow_mut().insert(key(hwnd), dir));
}

pub(super) fn clear_window(hwnd: HWND) {
    DIR_OVERRIDE.with(|m| m.borrow_mut().remove(&key(hwnd)));
}

fn download_dir(hwnd: HWND) -> Option<PathBuf> {
    DIR_OVERRIDE
        .with(|m| m.borrow().get(&key(hwnd)).cloned())
        .or_else(noriba_dirs::download_dir)
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// `name` cut (stem first, extension kept) so `dir\name` and the numbering
/// still fit `MAX_PATH`. `None` when even a minimal name cannot fit.
pub(super) fn fit_to_path(dir: &Path, name: &str) -> Option<String> {
    let dir_units = units(&dir.to_string_lossy());
    let budget = MAX_PATH_UNITS.checked_sub(dir_units + 1 + NUMBER_ROOM)?;
    if units(name) <= budget {
        return Some(name.to_owned());
    }
    let (stem, dot_ext) = match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    };
    let room = budget.checked_sub(units(dot_ext))?;
    let mut cut = String::new();
    for ch in stem.chars() {
        if units(&cut) + ch.len_utf16() > room {
            break;
        }
        cut.push(ch);
    }
    let cut = cut.trim_end_matches([' ', '.']);
    if cut.is_empty() {
        return None;
    }
    Some(format!("{cut}{dot_ext}"))
}

/// Create the (empty) file for the download with `create_new`, so a file that
/// is already there is never touched: the smallest free numbered name wins and
/// a race for it moves on to the next.
pub(super) fn reserve(dir: &Path, name: &str) -> io::Result<PathBuf> {
    reserve_with(dir, name, Path::exists)
}

/// `reserve` with the existence check given (a test makes it stale to play
/// the race).
fn reserve_with(dir: &Path, name: &str, exists: impl Fn(&Path) -> bool) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    for _ in 0..RESERVE_ATTEMPTS {
        let path =
            unique_path(dir, name, &exists).ok_or_else(|| io::Error::other("no free file name"))?;
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("lost every race for a file name"))
}

/// The sanitized, path-fitted name a suggested result path is saved under.
pub(super) fn target_name(dir: &Path, suggested: &str) -> Option<String> {
    fit_to_path(dir, &sanitize_file_name(suggested))
}

fn leaf(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Cancel with `primary`; if that fails, with `fallback`. `false`: neither
/// worked (logged by the caller).
fn cancel_with_fallback(
    primary: impl FnOnce() -> windows::core::Result<()>,
    fallback: impl FnOnce() -> windows::core::Result<()>,
) -> bool {
    match primary() {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(error = %e, "browser: SetCancel failed on a download, cancelling the operation");
            fallback().is_ok()
        }
    }
}

fn refuse(args: &ICoreWebView2DownloadStartingEventArgs) -> BrowserEvent {
    if !cancel_with_fallback(
        || unsafe { args.SetCancel(true) },
        || unsafe { args.DownloadOperation()?.Cancel() },
    ) {
        tracing::warn!("browser: a refused download could not be cancelled");
    }
    if let Err(e) = unsafe { args.SetHandled(true) } {
        tracing::warn!(error = %e, "browser: SetHandled failed on a refused download");
    }
    BrowserEvent::Blocked {
        what: BlockedKind::Download,
    }
}

fn discard_placeholder(path: &Path) {
    if std::fs::metadata(path).is_ok_and(|m| m.len() == 0) {
        drop(std::fs::remove_file(path));
    }
}

/// Decide the save. `Ok(Some(ev))`: the event for the App (a confirmation).
fn start(
    c: &Ctx,
    args: &ICoreWebView2DownloadStartingEventArgs,
) -> Result<Option<BrowserEvent>, String> {
    let dir = download_dir(c.hwnd()).ok_or("no download folder")?;
    let mut suggested = PWSTR::null();
    unsafe { args.ResultFilePath(&mut suggested) }.map_err(|e| format!("ResultFilePath: {e}"))?;
    let suggested = webview2_com::take_pwstr(suggested);
    let name = target_name(&dir, &suggested).ok_or("file name does not fit")?;
    let path = reserve(&dir, &name).map_err(|e| format!("reserve: {e}"))?;
    let undo = |e: String| {
        discard_placeholder(&path);
        e
    };
    unsafe { args.SetResultFilePath(&HSTRING::from(path.as_os_str())) }
        .map_err(|e| undo(format!("SetResultFilePath: {e}")))?;
    unsafe { args.SetHandled(true) }.map_err(|e| undo(format!("SetHandled: {e}")))?;
    let op =
        unsafe { args.DownloadOperation() }.map_err(|e| undo(format!("DownloadOperation: {e}")))?;
    let file_name = leaf(&path);
    let executable = is_executable(&file_name);
    let event = if executable {
        let deferral =
            unsafe { args.GetDeferral() }.map_err(|e| undo(format!("GetDeferral: {e}")))?;
        let request = NEXT.with(|n| n.replace(n.get() + 1));
        PENDING.with(|p| {
            p.borrow_mut().insert(
                (c.raw, request),
                Pending {
                    tid: c.tid,
                    args: args.clone(),
                    deferral,
                    op: op.clone(),
                    path: path.clone(),
                },
            )
        });
        Some(BrowserEvent::DownloadConfirm {
            request,
            file_name: file_name.clone(),
        })
    } else {
        None
    };
    watch(c, &op, file_name);
    Ok(event)
}

/// Report the saved file when the download completes; drop the empty file
/// an interrupted one leaves.
fn watch(c: &Ctx, op: &ICoreWebView2DownloadOperation, file_name: String) {
    let cc = c.clone();
    let mut tok = 0i64;
    let handler = webview2_com::StateChangedEventHandler::create(Box::new(move |sender, _| {
        let Some(op) = sender else { return Ok(()) };
        let mut state = COREWEBVIEW2_DOWNLOAD_STATE::default();
        unsafe { op.State(&mut state)? };
        let mut p = PWSTR::null();
        unsafe { op.ResultFilePath(&mut p)? };
        let path = PathBuf::from(webview2_com::take_pwstr(p));
        if state == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
            cc.send(BrowserEvent::DownloadSaved {
                file_name: file_name.clone(),
                path,
            });
        } else if state == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
            discard_placeholder(&path);
        }
        Ok(())
    }));
    if let Err(e) = unsafe { op.add_StateChanged(&handler, &mut tok) } {
        tracing::warn!(error = %e, "browser: cannot watch a download");
    }
}

/// The handler body: a refusal on any error, a confirmation for an
/// executable type, nothing otherwise.
pub(super) fn on_download(
    c: &Ctx,
    args: &ICoreWebView2DownloadStartingEventArgs,
) -> Option<BrowserEvent> {
    if c.is_parked() {
        // A parked page starts no download: cancelled, nothing held.
        refuse(args);
        return None;
    }
    match start(c, args) {
        Ok(ev) => ev,
        Err(e) => {
            tracing::warn!(error = %e, "browser: download refused");
            Some(refuse(args))
        }
    }
}

/// `SaveAsUIShowing` (the page's own "Save as"): always cancelled, and the
/// default dialog suppressed even when the cancel itself fails.
pub(super) fn on_save_as(args: &ICoreWebView2SaveAsUIShowingEventArgs) -> BrowserEvent {
    if let Err(e) = unsafe { args.SetCancel(true) } {
        tracing::warn!(error = %e, "browser: SetCancel failed on Save as");
        if let Err(e) = unsafe { args.SetSuppressDefaultDialog(true) } {
            tracing::warn!(error = %e, "browser: SetSuppressDefaultDialog failed on Save as");
        }
    }
    BrowserEvent::Blocked {
        what: BlockedKind::Download,
    }
}

fn finish(p: Pending, keep: bool) {
    if !keep {
        if !cancel_with_fallback(
            || unsafe { p.args.SetCancel(true) },
            || unsafe { p.op.Cancel() },
        ) {
            tracing::warn!("browser: a discarded download could not be cancelled");
        }
        discard_placeholder(&p.path);
    }
    if let Err(e) = unsafe { p.deferral.Complete() } {
        tracing::debug!(error = %e, "browser: completing a download failed");
    }
}

/// `ResolveDownload`: keep or discard the held download (`false`: none held).
pub(super) fn resolve(hwnd: HWND, request: u64, keep: bool) -> bool {
    match PENDING.with(|m| m.borrow_mut().remove(&(key(hwnd), request))) {
        Some(p) => {
            finish(p, keep);
            true
        }
        None => false,
    }
}

/// Discard every download held for `tid`.
pub(super) fn complete_all(hwnd: HWND, tid: TerminalId) {
    let mine: Vec<Pending> = PENDING.with(|m| {
        let mut m = m.borrow_mut();
        let keys: Vec<_> = m
            .iter()
            .filter(|((h, _), p)| *h == key(hwnd) && p.tid == tid)
            .map(|(k, _)| *k)
            .collect();
        keys.into_iter().filter_map(|k| m.remove(&k)).collect()
    });
    for p in mine {
        finish(p, false);
    }
}

/// How many downloads this thread has held for an answer so far (tests: a
/// request the App answers at once is gone before it can be seen held).
pub(super) fn requests_made() -> u64 {
    NEXT.with(Cell::get) - 1
}

/// The requests held for this window (tests).
pub(super) fn pending_requests(hwnd: HWND) -> Vec<u64> {
    PENDING.with(|m| {
        let mut v: Vec<u64> = m
            .borrow()
            .keys()
            .filter(|(h, _)| *h == key(hwnd))
            .map(|(_, r)| *r)
            .collect();
        v.sort_unstable();
        v
    })
}

impl super::view::BrowserView {
    pub(super) fn register_downloads(&mut self, c: &Ctx) -> Result<(), String> {
        let mut tok = 0i64;
        let cc = c.clone();
        let wv4: ICoreWebView2_4 = self
            .webview
            .cast()
            .map_err(|e| format!("WebView2_4: {e}"))?;
        unsafe {
            wv4.add_DownloadStarting(
                &webview2_com::DownloadStartingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args
                        && let Some(ev) = on_download(&cc, &args)
                    {
                        cc.send(ev);
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(|e| format!("DownloadStarting: {e}"))?;
        }
        let t = tok;
        self.guard_removers.push(Box::new(move || {
            drop(unsafe { wv4.remove_DownloadStarting(t) })
        }));

        let cc = c.clone();
        let wv25: ICoreWebView2_25 = self
            .webview
            .cast()
            .map_err(|e| format!("WebView2_25: {e}"))?;
        unsafe {
            wv25.add_SaveAsUIShowing(
                &webview2_com::SaveAsUIShowingEventHandler::create(Box::new(move |_, args| {
                    if let Some(args) = args {
                        cc.send(on_save_as(&args));
                    }
                    Ok(())
                })),
                &mut tok,
            )
            .map_err(|e| format!("SaveAsUIShowing: {e}"))?;
        }
        let t = tok;
        self.guard_removers.push(Box::new(move || {
            drop(unsafe { wv25.remove_SaveAsUIShowing(t) })
        }));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_the_sanitized_leaf_whatever_the_server_suggested() {
        let dir = Path::new("C:\\dl");
        assert_eq!(
            target_name(dir, "..\\..\\evil\u{202E}fdp.txt").as_deref(),
            Some("evilfdp.txt")
        );
        assert_eq!(
            target_name(dir, "C:\\Users\\u\\Downloads\\a.pdf").as_deref(),
            Some("a.pdf")
        );
        assert_eq!(target_name(dir, "/etc/passwd").as_deref(), Some("passwd"));
    }

    #[test]
    fn a_duplicate_gets_a_number_and_nothing_is_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let a = reserve(d.path(), "a.txt").unwrap();
        std::fs::write(&a, "mine").unwrap();
        let b = reserve(d.path(), "a.txt").unwrap();
        assert_eq!(leaf(&a), "a.txt");
        assert_eq!(leaf(&b), "a (1).txt");
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "mine");
        assert_eq!(leaf(&reserve(d.path(), "a.txt").unwrap()), "a (2).txt");
    }

    #[test]
    fn losing_the_race_for_a_name_never_overwrites_the_winner() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.txt"), "winner").unwrap();
        // The first look is stale: the name seems free though it is taken.
        let stale = Cell::new(true);
        let got = reserve_with(d.path(), "a.txt", |p| {
            if stale.replace(false) {
                false
            } else {
                p.exists()
            }
        })
        .unwrap();
        assert_eq!(leaf(&got), "a (1).txt");
        assert_eq!(
            std::fs::read_to_string(d.path().join("a.txt")).unwrap(),
            "winner"
        );
    }

    #[test]
    fn a_long_path_is_cut_to_fit_and_keeps_its_extension() {
        let dir = PathBuf::from(format!("C:\\{}", "d".repeat(200)));
        let name = format!("{}.pdf", "n".repeat(200));
        let fit = fit_to_path(&dir, &name).unwrap();
        assert!(fit.ends_with(".pdf"));
        assert!(units(&dir.to_string_lossy()) + 1 + units(&fit) + NUMBER_ROOM <= MAX_PATH_UNITS);
        // A short name is left alone; a folder that leaves no room refuses.
        assert_eq!(
            fit_to_path(Path::new("C:\\dl"), "a.txt").as_deref(),
            Some("a.txt")
        );
        let huge = PathBuf::from(format!("C:\\{}", "d".repeat(250)));
        assert_eq!(fit_to_path(&huge, "a.txt"), None);
    }

    #[test]
    fn a_failed_cancel_falls_back_to_the_operation() {
        let fail = || -> windows::core::Result<()> { Err(windows::core::Error::empty()) };
        let fell_back = Cell::new(false);
        assert!(cancel_with_fallback(
            || Ok(()),
            || {
                fell_back.set(true);
                Ok(())
            }
        ));
        assert!(
            !fell_back.get(),
            "the fallback ran though the cancel worked"
        );
        assert!(cancel_with_fallback(fail, || {
            fell_back.set(true);
            Ok(())
        }));
        assert!(fell_back.get());
        assert!(
            !cancel_with_fallback(fail, fail),
            "both failing is not a cancel"
        );
    }

    #[test]
    fn executable_types_are_asked_about() {
        assert!(is_executable("setup.exe"));
        assert!(is_executable("a.MSI"));
        assert!(!is_executable("report.pdf"));
    }
}
