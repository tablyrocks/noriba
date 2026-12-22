//! Windows: every folder is a Known Folder, as in `dirs` 6.0 (ADR 0046).

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Downloads, FOLDERID_LocalAppData, FOLDERID_Profile, FOLDERID_RoamingAppData,
    KNOWN_FOLDER_FLAG, SHGetKnownFolderPath,
};
use windows::core::GUID;

/// The path of a Known Folder, as `dirs-sys` 0.5 asks for it (no flags, no token).
fn known_folder(id: &GUID) -> Option<PathBuf> {
    // SAFETY: `id` is a valid GUID reference; on failure the wrapper returns Err and exposes no pointer.
    let path = unsafe { SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None) }.ok()?;
    // SAFETY: on success `path` is a NUL-terminated UTF-16 string owned by us until freed below.
    let wide = unsafe { path.as_wide() }.to_vec();
    // SAFETY: the shell allocated `path` with CoTaskMemAlloc; it is freed exactly once, after the copy.
    unsafe { CoTaskMemFree(Some(path.0 as *const core::ffi::c_void)) };
    crate::absolute(PathBuf::from(OsString::from_wide(&wide)))
}

/// `FOLDERID_RoamingAppData`.
pub fn config_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_RoamingAppData)
}

/// `FOLDERID_LocalAppData`.
pub fn data_local_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_LocalAppData)
}

/// `FOLDERID_Profile`.
pub fn home_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_Profile)
}

/// `FOLDERID_Downloads`.
pub fn download_dir() -> Option<PathBuf> {
    known_folder(&FOLDERID_Downloads)
}
