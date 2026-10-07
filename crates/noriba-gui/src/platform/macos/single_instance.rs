use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{Seek, SeekFrom, Write};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::io::AsRawFd;
use std::path::PathBuf;

use objc2_foundation::{NSDistributedNotificationCenter, NSString};

use crate::platform::{SingleInstanceGuard, SingleInstanceStatus};

/// Lock file handle. std opens files with `O_CLOEXEC`, so a shell noriba
/// spawns never inherits the lock; the file is never unlinked (unlinking a
/// flocked file lets a later launch lock a fresh inode while the old lock is
/// still held, and both would be primaries).
pub struct SingleInstanceGuardImpl {
    file: std::fs::File,
}

impl Drop for SingleInstanceGuardImpl {
    fn drop(&mut self) {
        // SAFETY: `self.file` has an open, valid file descriptor during the lifetime of this guard.
        unsafe {
            let _ = libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

/// The distributed notification a second instance posts to ask the primary
/// holding `key` to come forward (observed by the primary's view).
pub fn activation_notification_name(key: &str) -> String {
    format!("noriba.single-instance.activate.{key}")
}

/// Second instance: ask the primary to come forward. Only the primary can
/// activate itself under macOS 14+ cooperative activation, and it also
/// unhides / deminiaturizes its window.
pub fn post_activation_request(key: &str) {
    let name = NSString::from_str(&activation_notification_name(key));
    let center = NSDistributedNotificationCenter::defaultCenter();
    // SAFETY: a valid name, no object and no user info.
    unsafe {
        center.postNotificationName_object_userInfo_deliverImmediately(&name, None, None, true);
    }
}

/// The per-user temporary directory launchd assigns
/// (`confstr(_CS_DARWIN_USER_TEMP_DIR)`), which does not follow `$TMPDIR`: a
/// shell that sets `TMPDIR=/tmp` and a Finder launch must lock the same file.
/// Falls back to `std::env::temp_dir()` if `confstr` fails.
pub(crate) fn user_temp_dir() -> PathBuf {
    let mut buf = vec![0u8; 1024];
    // SAFETY: `buf` is writable for `buf.len()` bytes; confstr writes at most
    // that many bytes including the terminating NUL.
    let needed = unsafe {
        libc::confstr(
            libc::_CS_DARWIN_USER_TEMP_DIR,
            buf.as_mut_ptr().cast(),
            buf.len(),
        )
    };
    if needed == 0 || needed > buf.len() {
        return std::env::temp_dir();
    }
    buf.truncate(needed - 1);
    PathBuf::from(OsString::from_vec(buf))
}

/// The lock file for `key`.
#[doc(hidden)]
pub fn lock_path(key: &str) -> PathBuf {
    user_temp_dir().join(format!("noriba-instance-{key}.lock"))
}

pub fn acquire_single_instance_impl(key: &str) -> anyhow::Result<SingleInstanceStatus> {
    let lock_path = lock_path(key);

    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)?;

    // SAFETY: `file` was opened successfully above, so its raw fd is valid.
    let ret = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };

    if ret == 0 {
        // Lock acquired: record PID in lockfile.
        if let Err(e) = file.set_len(0).and_then(|_| {
            file.seek(SeekFrom::Start(0))?;
            writeln!(file, "{}", std::process::id())?;
            file.flush()
        }) {
            tracing::warn!(error = %e, "Failed to write PID to single-instance lockfile");
        }

        Ok(SingleInstanceStatus::Acquired(SingleInstanceGuard {
            _inner: SingleInstanceGuardImpl { file },
        }))
    } else {
        let err = std::io::Error::last_os_error();
        if err.raw_os_error() == Some(libc::EWOULDBLOCK) || err.raw_os_error() == Some(libc::EAGAIN)
        {
            post_activation_request(key);
            Ok(SingleInstanceStatus::AlreadyRunning)
        } else {
            Err(err.into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_macos_single_instance_lifecycle() {
        let test_key = format!("test_key_{}", std::process::id());
        let lock_path = lock_path(&test_key);

        let res1 = acquire_single_instance_impl(&test_key).expect("first acquire succeeds");
        let guard = match res1 {
            SingleInstanceStatus::Acquired(g) => g,
            SingleInstanceStatus::AlreadyRunning => panic!("first acquire should succeed"),
        };
        assert!(lock_path.exists(), "Lockfile should exist while acquired");

        let res2 = acquire_single_instance_impl(&test_key).expect("second check succeeds");
        match res2 {
            SingleInstanceStatus::AlreadyRunning => {}
            SingleInstanceStatus::Acquired(_) => {
                panic!("second acquire should report already running")
            }
        }

        drop(guard);
        assert!(
            lock_path.exists(),
            "Lockfile should remain on disk after drop"
        );

        let res3 = acquire_single_instance_impl(&test_key).expect("third acquire succeeds");
        let guard3 = match res3 {
            SingleInstanceStatus::Acquired(g) => g,
            SingleInstanceStatus::AlreadyRunning => {
                panic!("third acquire after drop should succeed")
            }
        };

        // Clean up test file after test completes
        drop(guard3);
        let _ = std::fs::remove_file(&lock_path);
    }

    #[test]
    fn the_lock_file_lives_in_the_launchd_user_temp_dir() {
        let dir = user_temp_dir();
        assert!(dir.is_absolute() && dir.is_dir(), "{dir:?}");
        assert_eq!(lock_path("k").parent(), Some(dir.as_path()));
    }
}
