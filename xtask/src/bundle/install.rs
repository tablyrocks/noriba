//! Installing `target/bundle/noriba.app` into `/Applications` (spec §3).

use std::io;
use std::path::Path;

/// Whether a process is running the executable at `exe`, compared by its
/// canonical path (`proc_pidpath` reports resolved paths). A `cargo run`
/// noriba has a different path and does not count.
#[cfg(target_os = "macos")]
///
/// Fails safe: a missing path is `Ok(false)`, but an existing path that
/// cannot be resolved, or a failing process listing, is an error so the
/// caller refuses instead of assuming "not running".
pub fn is_running_from(exe: &Path) -> Result<bool, String> {
    use std::os::unix::ffi::OsStrExt;
    let want = match std::fs::canonicalize(exe) {
        Ok(p) => p,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("cannot resolve {}: {e}", exe.display())),
    };
    // SAFETY: a null buffer asks only for the current number of pids.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    if count <= 0 {
        return Err("cannot list processes (proc_listallpids failed)".into());
    }
    let mut pids = vec![0 as libc::c_int; count as usize + 64];
    let bytes = (pids.len() * std::mem::size_of::<libc::c_int>()) as libc::c_int;
    // SAFETY: `pids` has room for `bytes` bytes; the call returns how many
    // pids it wrote.
    let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    if n <= 0 {
        return Err("cannot list processes (proc_listallpids failed)".into());
    }
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    Ok(pids[..(n as usize).min(pids.len())].iter().any(|&pid| {
        // SAFETY: `buf` is PROC_PIDPATHINFO_MAXSIZE bytes long.
        let len = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
        len > 0 && std::path::Path::new(std::ffi::OsStr::from_bytes(&buf[..len as usize])) == want
    }))
}

/// Remove a file, a directory tree, or a symlink (never its target).
/// A missing path is not an error.
pub fn remove_path(p: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(p) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
        Ok(_) => std::fs::remove_file(p),
    }
}

pub const APPLICATIONS: &str = "/Applications";
pub const NEW_NAME: &str = ".noriba.app.new";
pub const OLD_NAME: &str = ".noriba.app.old";
#[cfg(target_os = "macos")]
const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

/// What is at `/Applications/noriba.app` now.
pub enum Existing {
    Absent,
    /// The bundle id read from its Info.plist, `None` when unreadable.
    Bundle(Option<String>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum InstallDecision {
    Fresh,
    Replace,
    RefuseRunning,
    RefuseForeign(String),
}

pub fn install_decision(existing: &Existing, running: bool) -> InstallDecision {
    if running {
        return InstallDecision::RefuseRunning;
    }
    match existing {
        Existing::Absent => InstallDecision::Fresh,
        Existing::Bundle(Some(id)) if id == super::plist::BUNDLE_ID => InstallDecision::Replace,
        Existing::Bundle(Some(id)) => InstallDecision::RefuseForeign(id.clone()),
        Existing::Bundle(None) => InstallDecision::RefuseForeign("<unreadable>".into()),
    }
}

/// File operations `replace_bundle` needs, swappable so tests can work in
/// a temp dir and inject failures.
pub trait FsOps {
    fn copy_bundle(&self, src: &Path, dst: &Path) -> io::Result<()>;
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn remove(&self, p: &Path) -> io::Result<()>;
}

fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

/// Undo a previous run that stopped half way (spec §3.1 step 2).
pub fn recover_leftovers(apps: &Path, fs: &dyn FsOps) -> io::Result<()> {
    fs.remove(&apps.join(NEW_NAME))?;
    let old = apps.join(OLD_NAME);
    if exists(&old) {
        let app = apps.join(super::APP_NAME);
        if exists(&app) {
            fs.remove(&old)?;
        } else {
            fs.rename(&old, &app)?;
        }
    }
    Ok(())
}

/// Copy `src` next to the installed app, then swap it in by renames; on
/// a failed swap the previous app is put back (spec §3.1 step 4).
pub fn replace_bundle(src: &Path, apps: &Path, fs: &dyn FsOps) -> Result<(), String> {
    let app = apps.join(super::APP_NAME);
    let new = apps.join(NEW_NAME);
    let old = apps.join(OLD_NAME);
    fs.copy_bundle(src, &new)
        .map_err(|e| format!("copy to {}: {e}", new.display()))?;
    let had_old = exists(&app);
    if had_old && let Err(e) = fs.rename(&app, &old) {
        let _ = fs.remove(&new);
        return Err(format!("move the old app aside: {e}"));
    }
    if let Err(e) = fs.rename(&new, &app) {
        let _ = fs.remove(&new);
        if had_old {
            fs.rename(&old, &app).map_err(|e2| {
                format!(
                    "install failed ({e}) and the old app could not be restored from {}: {e2}",
                    old.display()
                )
            })?;
        }
        return Err(format!("install failed, previous app kept: {e}"));
    }
    if had_old && let Err(e) = fs.remove(&old) {
        eprintln!("bundle: warning: could not remove {}: {e}", old.display());
    }
    Ok(())
}

#[cfg(target_os = "macos")]
pub struct RealFs;

#[cfg(target_os = "macos")]
impl FsOps for RealFs {
    fn copy_bundle(&self, src: &Path, dst: &Path) -> io::Result<()> {
        // `ditto` keeps the code signature and extended attributes.
        super::sign::tool(
            crate::exec::Cmd::new("ditto")
                .arg(src.to_string_lossy().into_owned())
                .arg(dst.to_string_lossy().into_owned()),
        )
        .map(|_| ())
        .map_err(io::Error::other)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }
    fn remove(&self, p: &Path) -> io::Result<()> {
        remove_path(p)
    }
}

#[cfg(target_os = "macos")]
fn read_bundle_id(app: &Path) -> Option<String> {
    let plist = app.join("Contents").join("Info.plist");
    super::sign::tool(
        crate::exec::Cmd::new("plutil")
            .args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"])
            .arg(plist.to_string_lossy().into_owned()),
    )
    .ok()
    .map(|s| s.trim().to_string())
}

/// `cargo xtask bundle --install` after a successful build: returns the
/// process exit code (0 / 1) and prints what happened.
#[cfg(target_os = "macos")]
pub fn install(app: &Path) -> u8 {
    let apps = Path::new(APPLICATIONS);
    let installed = apps.join(super::APP_NAME);
    if let Err(e) = recover_leftovers(apps, &RealFs) {
        eprintln!("bundle: cannot clean up a previous install in {APPLICATIONS}: {e}");
        return 1;
    }
    let existing = if exists(&installed) {
        Existing::Bundle(read_bundle_id(&installed))
    } else {
        Existing::Absent
    };
    let running = match is_running_from(&installed.join("Contents/MacOS/noriba")) {
        Ok(r) => r,
        Err(e) => {
            eprintln!(
                "bundle: cannot tell whether noriba is running from {}: {e}; not installing",
                installed.display()
            );
            return 1;
        }
    };
    match install_decision(&existing, running) {
        InstallDecision::RefuseRunning => {
            eprintln!(
                "bundle: noriba is running from {}; quit it and run again",
                installed.display()
            );
            return 1;
        }
        InstallDecision::RefuseForeign(id) => {
            eprintln!(
                "bundle: {} is not noriba (bundle id {id}); not replacing it",
                installed.display()
            );
            return 1;
        }
        InstallDecision::Fresh | InstallDecision::Replace => {}
    }
    if let Err(e) = replace_bundle(app, apps, &RealFs) {
        eprintln!("bundle: {e}");
        return 1;
    }
    if let Err(e) = super::sign::tool(
        crate::exec::Cmd::new(LSREGISTER)
            .arg("-f")
            .arg(installed.to_string_lossy().into_owned()),
    ) {
        eprintln!("bundle: warning: lsregister failed: {e}");
    }
    println!(
        "bundle: installed {} (launch with `open -a noriba`)",
        installed.display()
    );
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::path::PathBuf;

    /// std-only FsOps for tests: a recursive copy that follows symlinks (copies their targets).
    struct StdFs;
    fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            let to = dst.join(e.file_name());
            if e.file_type()?.is_dir() {
                copy_tree(&e.path(), &to)?;
            } else {
                std::fs::copy(e.path(), to)?;
            }
        }
        Ok(())
    }
    impl FsOps for StdFs {
        fn copy_bundle(&self, src: &Path, dst: &Path) -> std::io::Result<()> {
            copy_tree(src, dst)
        }
        fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            std::fs::rename(from, to)
        }
        fn remove(&self, p: &Path) -> std::io::Result<()> {
            remove_path(p)
        }
    }
    /// Fails the `fail_at`-th rename (1-based).
    struct FailingRename {
        fail_at: usize,
        seen: Cell<usize>,
    }
    impl FsOps for FailingRename {
        fn copy_bundle(&self, src: &Path, dst: &Path) -> std::io::Result<()> {
            copy_tree(src, dst)
        }
        fn rename(&self, from: &Path, to: &Path) -> std::io::Result<()> {
            self.seen.set(self.seen.get() + 1);
            if self.seen.get() == self.fail_at {
                return Err(std::io::Error::other("injected rename failure"));
            }
            std::fs::rename(from, to)
        }
        fn remove(&self, p: &Path) -> std::io::Result<()> {
            remove_path(p)
        }
    }

    fn fake_app(dir: &Path, marker: &str) -> PathBuf {
        let app = dir.join("noriba.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        std::fs::write(app.join("Contents/marker"), marker).unwrap();
        app
    }
    fn marker(app: &Path) -> String {
        std::fs::read_to_string(app.join("Contents/marker")).unwrap()
    }

    #[test]
    fn decision_table() {
        let ours = Existing::Bundle(Some(crate::bundle::plist::BUNDLE_ID.to_string()));
        assert_eq!(
            install_decision(&Existing::Absent, false),
            InstallDecision::Fresh
        );
        assert_eq!(install_decision(&ours, false), InstallDecision::Replace);
        assert_eq!(
            install_decision(&ours, true),
            InstallDecision::RefuseRunning
        );
        assert_eq!(
            install_decision(&Existing::Bundle(Some("com.example.other".into())), false),
            InstallDecision::RefuseForeign("com.example.other".into())
        );
        assert_eq!(
            install_decision(&Existing::Bundle(None), false),
            InstallDecision::RefuseForeign("<unreadable>".into())
        );
    }

    #[test]
    fn replace_bundle_installs_fresh_and_replaces_old() {
        let src_dir = tempfile::tempdir().unwrap();
        let apps = tempfile::tempdir().unwrap();
        let src = fake_app(src_dir.path(), "new");
        replace_bundle(&src, apps.path(), &StdFs).unwrap();
        assert_eq!(marker(&apps.path().join("noriba.app")), "new");

        std::fs::write(src.join("Contents/marker"), "newer").unwrap();
        replace_bundle(&src, apps.path(), &StdFs).unwrap();
        assert_eq!(marker(&apps.path().join("noriba.app")), "newer");
        assert!(!apps.path().join(NEW_NAME).exists());
        assert!(!apps.path().join(OLD_NAME).exists());
    }

    #[test]
    fn failed_second_rename_restores_the_old_app() {
        let src_dir = tempfile::tempdir().unwrap();
        let apps = tempfile::tempdir().unwrap();
        fake_app(apps.path(), "old");
        let src = fake_app(src_dir.path(), "new");
        // rename 1: noriba.app -> .old, rename 2: .new -> noriba.app (fails)
        let fs = FailingRename {
            fail_at: 2,
            seen: Cell::new(0),
        };
        assert!(replace_bundle(&src, apps.path(), &fs).is_err());
        assert_eq!(marker(&apps.path().join("noriba.app")), "old");
        assert!(!apps.path().join(OLD_NAME).exists());
        assert!(!apps.path().join(NEW_NAME).exists());
    }

    #[test]
    fn leftovers_are_cleaned_and_a_stranded_old_app_is_restored() {
        let apps = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(apps.path().join(NEW_NAME)).unwrap();
        let old = apps.path().join(OLD_NAME);
        std::fs::create_dir_all(old.join("Contents")).unwrap();
        std::fs::write(old.join("Contents/marker"), "stranded").unwrap();
        recover_leftovers(apps.path(), &StdFs).unwrap();
        assert!(!apps.path().join(NEW_NAME).exists());
        assert_eq!(marker(&apps.path().join("noriba.app")), "stranded");

        // With noriba.app present, a stale .old is just removed.
        std::fs::create_dir_all(apps.path().join(OLD_NAME)).unwrap();
        recover_leftovers(apps.path(), &StdFs).unwrap();
        assert!(!apps.path().join(OLD_NAME).exists());
        assert_eq!(marker(&apps.path().join("noriba.app")), "stranded");
    }

    #[cfg(unix)]
    #[test]
    fn replace_bundle_replaces_a_symlinked_app_without_touching_its_target() {
        let src_dir = tempfile::tempdir().unwrap();
        let target_dir = tempfile::tempdir().unwrap();
        let apps = tempfile::tempdir().unwrap();
        let linked = fake_app(target_dir.path(), "link target");
        std::os::unix::fs::symlink(&linked, apps.path().join("noriba.app")).unwrap();
        let src = fake_app(src_dir.path(), "new");
        replace_bundle(&src, apps.path(), &StdFs).unwrap();
        assert_eq!(marker(&apps.path().join("noriba.app")), "new");
        assert!(
            !std::fs::symlink_metadata(apps.path().join("noriba.app"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            marker(&linked),
            "link target",
            "the symlink's target must survive"
        );
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn running_check_finds_this_test_process_only() {
        let me = std::env::current_exe().unwrap();
        assert!(super::is_running_from(&me).unwrap());
        assert!(!super::is_running_from(std::path::Path::new("/usr/bin/true")).unwrap());
        assert!(
            !super::is_running_from(std::path::Path::new(
                "/nonexistent/noriba.app/Contents/MacOS/noriba"
            ))
            .unwrap()
        );
    }
}
