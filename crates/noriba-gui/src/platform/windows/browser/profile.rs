//! "Clear browser data" (spec §4 [where logins are kept]): a window-level
//! request that works with no terminal. The shared profile is cleared through
//! a live WebView; with an environment but no page open, through a throwaway
//! controller made only for that; with no environment held now the folder is
//! deleted (also after the browser process exited or the browser failed: then
//! nothing else could clear it, and a delete that fails part way because the
//! old process still holds files is reported to the user). The folder is never
//! deleted under a live environment (the browser process has its files open).
//! A second noriba process on the same folder (`NORIBA_NO_SINGLE_INSTANCE`) is
//! outside this per-window check.

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use windows::Win32::Foundation::HWND;
use windows::core::Interface;

use super::Internal;
use crate::state::ids::TerminalId;

/// Which clear a completion belongs to, so it releases only its own hold.
/// Every clear has a unique `id` (`ClearLedger::begin`); a completion removes
/// exactly its own id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::platform::windows) enum ClearVia {
    /// Through a view that was already ready.
    Ready(u64),
    /// Through the throwaway controller.
    Throwaway(u64),
    /// Through a view whose first page waits for it: the terminal and the
    /// generation the view was made for.
    FirstLoad { tid: TerminalId, born: u64, id: u64 },
}

impl ClearVia {
    /// The unique id of this clear.
    pub(super) fn id(self) -> u64 {
        match self {
            ClearVia::Ready(id) | ClearVia::Throwaway(id) | ClearVia::FirstLoad { id, .. } => id,
        }
    }

    /// Whether this completion ends the throwaway controller's job.
    pub(super) fn ends_throwaway(self) -> bool {
        matches!(self, ClearVia::Throwaway(_))
    }

    /// Whether this completion releases the held first page of the view of
    /// `tid` that was made for generation `born` (a view of the same terminal
    /// made later has another one).
    pub(super) fn releases(self, tid: TerminalId, born: u64) -> bool {
        matches!(self, ClearVia::FirstLoad { tid: t, born: g, .. } if t == tid && g == born)
    }
}

/// The clears started and not completed yet, by unique id. Nothing here
/// assumes the order in which the profile finishes them: a completion removes
/// exactly its own id, whether its view is open, parked or gone.
#[derive(Debug, Default)]
pub(super) struct ClearLedger {
    next: u64,
    in_flight: std::collections::BTreeSet<u64>,
}

impl ClearLedger {
    /// Start counting a new clear and return its id.
    pub(super) fn begin(&mut self) -> u64 {
        self.next += 1;
        self.in_flight.insert(self.next);
        self.next
    }

    /// A completion arrived: stop counting exactly this clear (`false` when
    /// it was not counted, for example after `reset`).
    pub(super) fn complete(&mut self, id: u64) -> bool {
        self.in_flight.remove(&id)
    }

    pub(super) fn contains(&self, id: u64) -> bool {
        self.in_flight.contains(&id)
    }

    pub(super) fn len(&self) -> usize {
        self.in_flight.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.in_flight.is_empty()
    }

    /// The environment is gone: no clear can complete any more.
    pub(super) fn reset(&mut self) {
        self.in_flight.clear();
    }
}

/// What the host does with a confirmed request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ClearPlan {
    /// `Profile2::ClearBrowsingDataAll` through a ready WebView.
    Profile,
    /// A WebView is still being made: the request waits for it.
    Wait,
    /// An environment exists but no WebView does: make a throwaway,
    /// never-shown controller and clear through it.
    Throwaway,
    /// Nothing uses the profile folder: delete it.
    DeleteFolder,
}

/// `controllers_pending`: a view or the throwaway controller is being made
/// (or the environment itself is).
pub(super) fn clear_plan(
    has_ready_view: bool,
    controllers_pending: bool,
    environment_made: bool,
) -> ClearPlan {
    if has_ready_view {
        ClearPlan::Profile
    } else if controllers_pending {
        ClearPlan::Wait
    } else if environment_made {
        ClearPlan::Throwaway
    } else {
        ClearPlan::DeleteFolder
    }
}

/// Move the profile folder `dir` out of the way at once (a rename, so the
/// name is free and nothing can open it again) and return where it went.
/// `Ok(None)`: there was no folder. The slow part, deleting the files of a big
/// profile, is `sweep_tombstones` on a worker thread.
pub(super) fn tombstone_folder(
    dir: &std::path::Path,
) -> std::io::Result<Option<std::path::PathBuf>> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let mut name = dir.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".deleting-{nanos}"));
    let tomb = dir.with_file_name(name);
    match std::fs::rename(dir, &tomb) {
        Ok(()) => Ok(Some(tomb)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Delete one tombstone. A folder that is already gone (another sweep, from
/// the host start or another window, got there first) is success.
fn remove_tombstone(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Delete every `<data folder name>.deleting-*` sibling of `data_dir`: the
/// folders `tombstone_folder` renamed away, including the ones an exit or a
/// failure left behind (they still hold the old logins). Returns the first
/// error after trying them all.
pub(super) fn sweep_tombstones(data_dir: &std::path::Path) -> std::io::Result<()> {
    // One sweep at a time: two inside the same tombstone could fail with
    // something other than NotFound (a directory that is not empty yet).
    static ONE_SWEEP: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE_SWEEP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (Some(parent), Some(name)) = (data_dir.parent(), data_dir.file_name()) else {
        return Ok(());
    };
    let prefix = format!("{}.deleting-", name.to_string_lossy());
    let Ok(entries) = std::fs::read_dir(parent) else {
        return Ok(());
    };
    let mut first_error = None;
    for entry in entries.filter_map(Result::ok) {
        if entry.file_name().to_string_lossy().starts_with(&prefix)
            && let Err(e) = remove_tombstone(&entry.path())
        {
            first_error.get_or_insert(e);
        }
    }
    first_error.map_or(Ok(()), Err)
}

/// Sweep the tombstones off the UI thread (a big profile takes seconds). With
/// `report`, a failure is told through the notice of every failed clear; at
/// host start (`report` false) it is only logged.
pub(super) fn sweep_tombstones_in_background(
    hwnd: HWND,
    data_dir: std::path::PathBuf,
    report: bool,
) {
    let raw = hwnd.0 as isize;
    let spawned = std::thread::Builder::new()
        .name("noriba-browser-clear".into())
        .spawn(move || {
            if let Err(e) = sweep_tombstones(&data_dir) {
                if report {
                    super::report_clear_failure(
                        HWND(raw as *mut core::ffi::c_void),
                        format!("could not delete the browser data folder: {e}"),
                    );
                } else {
                    tracing::warn!(error = %e, "browser: sweeping old profile folders failed");
                }
            }
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "browser: could not start the profile sweep");
        if report {
            super::report_clear_failure(
                hwnd,
                format!("could not start deleting the browser data folder: {e}"),
            );
        }
    }
}

/// Start clearing everything the profile of `webview` keeps; the outcome is
/// queued as `Internal::ClearCompleted(via, ..)`.
pub(super) fn start_clear(hwnd: HWND, webview: &ICoreWebView2, via: ClearVia) {
    if super::test_seams::take_clear_failure(hwnd) {
        return super::queue_internal(
            hwnd,
            Internal::ClearCompleted(via, Err("test failure".into())),
        );
    }
    let started = (|| -> windows::core::Result<()> {
        let profile = unsafe { webview.cast::<ICoreWebView2_13>()?.Profile()? };
        let profile2: ICoreWebView2Profile2 = profile.cast()?;
        let raw = hwnd.0 as isize;
        let handler =
            webview2_com::ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
                super::queue_internal(
                    HWND(raw as *mut core::ffi::c_void),
                    Internal::ClearCompleted(via, result.map_err(|e| e.to_string())),
                );
                Ok(())
            }));
        unsafe { profile2.ClearBrowsingDataAll(&handler) }
    })();
    if let Err(e) = started {
        super::queue_internal(
            hwnd,
            Internal::ClearCompleted(via, Err(format!("could not start clearing: {e}"))),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_completion_releases_only_its_own_hold() {
        let (t, other) = (TerminalId::new(), TerminalId::new());
        let via = ClearVia::FirstLoad {
            tid: t,
            born: 3,
            id: 1,
        };
        assert!(via.releases(t, 3));
        assert!(!via.releases(t, 4), "a view made later was released");
        assert!(!via.releases(other, 3), "another terminal was released");
        assert!(!ClearVia::Ready(1).releases(t, 3));
        assert!(!ClearVia::Throwaway(1).releases(t, 3));
    }

    #[test]
    fn only_the_throwaways_own_completion_ends_it() {
        assert!(ClearVia::Throwaway(1).ends_throwaway());
        assert!(!ClearVia::Ready(1).ends_throwaway());
        assert!(
            !ClearVia::FirstLoad {
                tid: TerminalId::new(),
                born: 1,
                id: 2
            }
            .ends_throwaway()
        );
    }

    #[test]
    fn a_completion_removes_exactly_its_own_clear_whatever_the_order() {
        // Clear Z (the first confirmation) and clear X (the second one) are
        // both running; Z completing must not retire X, and a completion that
        // arrives late (or twice) removes nothing else.
        let mut ledger = ClearLedger::default();
        let z = ledger.begin();
        let x = ledger.begin();
        assert_eq!(ledger.len(), 2);
        assert!(ledger.complete(z));
        assert!(ledger.contains(x), "X was retired by Z's completion");
        assert!(!ledger.is_empty(), "a view made now must still hold");
        assert!(!ledger.complete(z), "a second completion removed something");
        assert!(ledger.contains(x));
        assert!(ledger.complete(x));
        assert!(ledger.is_empty());
    }

    #[test]
    fn ids_are_never_reused_and_a_reset_forgets_every_clear() {
        let mut ledger = ClearLedger::default();
        let a = ledger.begin();
        ledger.reset();
        assert!(ledger.is_empty());
        let b = ledger.begin();
        assert_ne!(a, b);
        assert!(
            !ledger.complete(a),
            "a completion from before the reset counted"
        );
        assert!(ledger.contains(b));
    }

    #[test]
    fn a_ready_view_clears_the_profile_through_itself() {
        assert_eq!(clear_plan(true, true, true), ClearPlan::Profile);
    }

    #[test]
    fn the_folder_is_renamed_away_at_once_and_a_missing_one_is_fine() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("browser");
        assert!(tombstone_folder(&data).unwrap().is_none());
        std::fs::create_dir_all(data.join("sub")).unwrap();
        std::fs::write(data.join("sub").join("f"), "x").unwrap();
        let tomb = tombstone_folder(&data).unwrap().expect("a tombstone");
        assert!(!data.exists(), "the name is free at once");
        assert!(tomb.join("sub").join("f").exists());
        assert_eq!(tomb.parent(), data.parent());
        assert!(
            tomb.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("browser.deleting-")
        );
    }

    #[test]
    fn the_sweep_removes_every_tombstone_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("browser");
        std::fs::create_dir_all(data.join("keep")).unwrap();
        for n in ["browser.deleting-1", "browser.deleting-22"] {
            std::fs::create_dir_all(dir.path().join(n).join("sub")).unwrap();
            std::fs::write(dir.path().join(n).join("sub").join("f"), "x").unwrap();
        }
        std::fs::create_dir_all(dir.path().join("browser-debug.deleting-3")).unwrap();
        std::fs::create_dir_all(dir.path().join("other")).unwrap();
        sweep_tombstones(&data).unwrap();
        assert!(data.join("keep").exists(), "the live profile stays");
        assert!(!dir.path().join("browser.deleting-1").exists());
        assert!(!dir.path().join("browser.deleting-22").exists());
        assert!(dir.path().join("browser-debug.deleting-3").exists());
        assert!(dir.path().join("other").exists());
        // Nothing to sweep, or no folder at all, is fine.
        sweep_tombstones(&data).unwrap();
        sweep_tombstones(&dir.path().join("missing").join("browser")).unwrap();
    }

    #[test]
    fn two_sweeps_at_once_both_succeed() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("browser");
        for i in 0..20 {
            let t = dir
                .path()
                .join(format!("browser.deleting-{i}"))
                .join("a")
                .join("b");
            std::fs::create_dir_all(&t).unwrap();
            std::fs::write(t.join("f"), "x").unwrap();
        }
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let d = data.clone();
                std::thread::spawn(move || sweep_tombstones(&d))
            })
            .collect();
        for h in handles {
            h.join().unwrap().unwrap();
        }
    }

    #[test]
    fn a_tombstone_another_sweep_already_removed_is_not_a_failure() {
        let dir = tempfile::tempdir().unwrap();
        assert!(remove_tombstone(&dir.path().join("browser.deleting-9")).is_ok());
        let real = dir.path().join("browser.deleting-10");
        std::fs::create_dir_all(&real).unwrap();
        assert!(remove_tombstone(&real).is_ok());
        assert!(!real.exists());
        // Something that is not a folder is still an error worth telling.
        let file = dir.path().join("browser.deleting-11");
        std::fs::write(&file, "x").unwrap();
        assert!(remove_tombstone(&file).is_err());
    }

    #[test]
    fn no_environment_means_the_folder_goes() {
        assert_eq!(clear_plan(false, false, false), ClearPlan::DeleteFolder);
    }

    #[test]
    fn a_view_still_being_made_is_waited_for() {
        assert_eq!(clear_plan(false, true, true), ClearPlan::Wait);
    }

    #[test]
    fn an_environment_without_a_view_clears_through_a_throwaway_never_deleting() {
        assert_eq!(clear_plan(false, false, true), ClearPlan::Throwaway);
    }
}
