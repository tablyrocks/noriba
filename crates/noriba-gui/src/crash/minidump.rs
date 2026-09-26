//! `MiniDumpWriteDump` wrapper for crash reports (v0.4.8, spec §4.3).

use std::path::Path;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Diagnostics::Debug::{
    EXCEPTION_POINTERS, MINIDUMP_EXCEPTION_INFORMATION, MINIDUMP_TYPE, MiniDumpWriteDump,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId,
};

/// Serializes every `MiniDumpWriteDump` call in the process. DbgHelp is
/// single-threaded ("calls from more than one thread to this function will
/// likely result in unexpected behavior or memory corruption", MSDN), and
/// overlapping self-dumps were observed to deadlock — including at process
/// exit — when crash-writer tests ran in parallel.
static DBGHELP_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

const DUMP_FLAGS: MINIDUMP_TYPE = MINIDUMP_TYPE(
    0x0001 // MiniDumpWithDataSegs
    | 0x0004 // MiniDumpWithHandleData
    | 0x1000, // MiniDumpWithThreadInfo
);

pub fn write_minidump(
    path: &Path,
    exception_info: Option<*mut EXCEPTION_POINTERS>,
) -> Result<(), MinidumpError> {
    use std::os::windows::io::AsRawHandle;

    let file = std::fs::File::create(path)?;
    let handle_process = unsafe { GetCurrentProcess() };
    let pid = unsafe { GetCurrentProcessId() };

    // SEH path builds ExceptionInformation; the Rust-panic path passes None.
    let ex_info = exception_info.map(|ptr| MINIDUMP_EXCEPTION_INFORMATION {
        ThreadId: unsafe { GetCurrentThreadId() },
        ExceptionPointers: ptr,
        ClientPointers: false.into(),
    });
    let ex_ptr: Option<*const MINIDUMP_EXCEPTION_INFORMATION> =
        ex_info.as_ref().map(|r| r as *const _);

    let h_file = HANDLE(file.as_raw_handle() as *mut _);

    // A poisoned lock only means an earlier dump panicked; the guarded state
    // is `()`, so it is still safe to proceed and keep crash reporting alive.
    let _dbghelp = DBGHELP_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let ok = unsafe {
        MiniDumpWriteDump(
            handle_process,
            pid,
            h_file,
            DUMP_FLAGS,
            ex_ptr,
            None, // UserStreamParam
            None, // CallbackParam
        )
    };
    if ok.is_ok() {
        Ok(())
    } else {
        // `File::create` above already produced a 0-byte file before this
        // failure; drop it rather than leaving an empty .dmp behind
        // (v0.4.8 final review, M2). Best-effort: ignore removal errors.
        let _ = std::fs::remove_file(path);
        Err(MinidumpError::WriteFailed)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum MinidumpError {
    #[error("failed to create dump file: {0}")]
    Io(#[from] std::io::Error),
    #[error("MiniDumpWriteDump failed")]
    WriteFailed,
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn write_minidump_with_no_exception_produces_mdmp_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("test.dmp");
        write_minidump(&path, None).expect("write_minidump should succeed");
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.len() > 4);
        // MINIDUMP_SIGNATURE 'MDMP' (little-endian 0x504D444D)
        assert_eq!(&bytes[0..4], b"MDMP");
    }
}
