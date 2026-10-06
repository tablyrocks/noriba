//! Installing `target/bundle/noriba.app` into `/Applications` (spec §3).

/// Whether a process is running the executable at `exe`, compared by its
/// canonical path (`proc_pidpath` reports resolved paths). A `cargo run`
/// noriba has a different path and does not count.
#[cfg(target_os = "macos")]
pub fn is_running_from(exe: &std::path::Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(want) = std::fs::canonicalize(exe) else {
        return false;
    };
    // SAFETY: a null buffer asks only for the current number of pids.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    if count <= 0 {
        return false;
    }
    let mut pids = vec![0 as libc::c_int; count as usize + 64];
    let bytes = (pids.len() * std::mem::size_of::<libc::c_int>()) as libc::c_int;
    // SAFETY: `pids` has room for `bytes` bytes; the call returns how many
    // pids it wrote.
    let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    if n <= 0 {
        return false;
    }
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    pids[..(n as usize).min(pids.len())].iter().any(|&pid| {
        // SAFETY: `buf` is PROC_PIDPATHINFO_MAXSIZE bytes long.
        let len = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
        len > 0 && std::path::Path::new(std::ffi::OsStr::from_bytes(&buf[..len as usize])) == want
    })
}

/// Remove a file, a directory tree, or a symlink (never its target).
/// A missing path is not an error.
pub fn remove_path(p: &std::path::Path) -> std::io::Result<()> {
    match std::fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
        Ok(m) if m.is_dir() => std::fs::remove_dir_all(p),
        Ok(_) => std::fs::remove_file(p),
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_os = "macos")]
    #[test]
    fn running_check_finds_this_test_process_only() {
        let me = std::env::current_exe().unwrap();
        assert!(super::is_running_from(&me));
        assert!(!super::is_running_from(std::path::Path::new(
            "/nonexistent/noriba.app/Contents/MacOS/noriba"
        )));
    }
}
