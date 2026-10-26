//! The bundled Windows console host (v0.5.23, issue #124).
//!
//! The inbox `conhost.exe` drops every terminal-to-client OSC in its input
//! state machine, so Claude Code's `OSC 7501 ; ?` probe never sees noriba's
//! reply. Windows Terminal's console host (`conpty.dll` + `OpenConsole.exe`,
//! MIT, see `conpty/README.md`) forwards it. The two files are embedded here,
//! written to a version-stamped directory and `conpty.dll` is loaded by full
//! path before the first session: `portable-pty` then calls
//! `LoadLibraryW("conpty.dll")`, which Windows resolves to the already loaded
//! module regardless of directory, and `conpty.dll` starts the
//! `OpenConsole.exe` next to itself (it silently falls back to the inbox host
//! when that file is missing, which is why both are always written together).

use std::ffi::OsString;
use std::fmt;
use std::fs;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW, LoadLibraryW};
use windows::core::{PCWSTR, w};

/// Version of the NuGet package `Microsoft.Windows.Console.ConPTY` the
/// embedded files come from; callers stamp their install directory with it.
pub const HOST_VERSION: &str = "1.25.260930003";

const DLL_NAME: &str = "conpty.dll";
const HOST_NAME: &str = "OpenConsole.exe";

#[cfg(target_arch = "x86_64")]
const DLL_BYTES: &[u8] = include_bytes!("../conpty/x64/conpty.dll");
#[cfg(target_arch = "x86_64")]
const HOST_BYTES: &[u8] = include_bytes!("../conpty/x64/OpenConsole.exe");
#[cfg(target_arch = "aarch64")]
const DLL_BYTES: &[u8] = include_bytes!("../conpty/arm64/conpty.dll");
#[cfg(target_arch = "aarch64")]
const HOST_BYTES: &[u8] = include_bytes!("../conpty/arm64/OpenConsole.exe");
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
compile_error!("the bundled console host is only vendored for x64 and arm64");

/// Why `conpty.dll` could not be loaded from the requested directory.
#[derive(Debug)]
pub enum LoadError {
    /// A `conpty.dll` is already loaded in this process (from this path);
    /// the host cannot change after the first load.
    AlreadyLoaded(PathBuf),
    /// `OpenConsole.exe` is not next to the DLL (this path), so the DLL would
    /// silently start the inbox conhost instead.
    HostMissing(PathBuf),
    /// `LoadLibraryW` failed with this HRESULT.
    Load(u32),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyLoaded(p) => {
                write!(f, "conpty.dll is already loaded from {}", p.display())
            }
            Self::HostMissing(p) => write!(f, "{} is missing", p.display()),
            Self::Load(code) => write!(f, "LoadLibraryW(conpty.dll) failed with {code:#010x}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Why [`install`] failed.
#[derive(Debug)]
pub enum InstallError {
    /// Writing the host files failed.
    Io(io::Error),
    /// The files are in place but the DLL could not be loaded.
    Load(LoadError),
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "writing the console host files failed: {e}"),
            Self::Load(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for InstallError {}

/// Which console host `portable-pty` will use (or is using) in this process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Host {
    /// The bundled host, loaded from this `conpty.dll` with `OpenConsole.exe`
    /// next to it.
    Bundled(PathBuf),
    /// This `conpty.dll` is loaded but `OpenConsole.exe` next to it is gone
    /// (quarantined or deleted), so new sessions silently start on the inbox
    /// conhost until `write_files` restores it.
    HostMissing(PathBuf),
    /// kernel32's `CreatePseudoConsole`, i.e. the inbox `conhost.exe`.
    Inbox,
}

/// Write `conpty.dll` and `OpenConsole.exe` into `dir` unless the files there
/// already equal the embedded bytes. Idempotent and safe to call from several
/// processes at once: each writer renames a private temp file over the
/// target, and a rename that loses the race is accepted when the winner wrote
/// the same bytes.
pub fn write_files(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    write_if_changed(&dir.join(DLL_NAME), DLL_BYTES)?;
    write_if_changed(&dir.join(HOST_NAME), HOST_BYTES)
}

fn write_if_changed(target: &Path, content: &[u8]) -> io::Result<()> {
    if matches!(fs::read(target), Ok(existing) if existing == content) {
        return Ok(());
    }
    let tmp = target.with_file_name(format!(
        "{}.tmp-{}",
        target.file_name().unwrap_or_default().to_string_lossy(),
        std::process::id()
    ));
    fs::write(&tmp, content)?;
    match fs::rename(&tmp, target) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            let _ = fs::remove_file(&tmp);
            match fs::read(target) {
                Ok(existing) if existing == content => Ok(()),
                _ => Err(rename_err),
            }
        }
    }
}

/// Load `<dir>\conpty.dll` by full path and keep it loaded for the life of
/// the process. Once per process: a second call reports the module that is
/// already loaded instead of switching hosts.
pub fn load(dir: &Path) -> Result<PathBuf, LoadError> {
    if let Some(loaded) = loaded_dll_path() {
        return Err(LoadError::AlreadyLoaded(loaded));
    }
    let exe = dir.join(HOST_NAME);
    if !exe.is_file() {
        return Err(LoadError::HostMissing(exe));
    }
    let path = dir.join(DLL_NAME);
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 string that outlives the call.
    let module = unsafe { LoadLibraryW(PCWSTR(wide.as_ptr())) }
        .map_err(|e| LoadError::Load(e.code().0 as u32))?;
    // The module is intentionally never freed: portable-pty resolves the
    // host once per process and keeps calling into it.
    let _ = LOADED.set(module.0 as usize);
    Ok(path)
}

static LOADED: OnceLock<usize> = OnceLock::new();

/// [`write_files`] then [`load`].
pub fn install(dir: &Path) -> Result<PathBuf, InstallError> {
    write_files(dir).map_err(InstallError::Io)?;
    load(dir).map_err(InstallError::Load)
}

/// The host `portable-pty` resolves in this process: [`Host::Bundled`] once a
/// `conpty.dll` is loaded and its `OpenConsole.exe` is still next to it,
/// [`Host::HostMissing`] when that file is gone, [`Host::Inbox`] otherwise.
pub fn active_host() -> Host {
    match loaded_dll_path() {
        Some(path) if path.with_file_name(HOST_NAME).is_file() => Host::Bundled(path),
        Some(path) => Host::HostMissing(path),
        None => Host::Inbox,
    }
}

/// Full path of the `conpty.dll` loaded in this process, if any.
fn loaded_dll_path() -> Option<PathBuf> {
    // SAFETY: a static NUL-terminated name; a missing module is an `Err`.
    let module: HMODULE = unsafe { GetModuleHandleW(w!("conpty.dll")) }.ok()?;
    let mut buf = vec![0u16; 1024];
    // SAFETY: `buf` is a valid writable UTF-16 buffer of the given length.
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
    if len == 0 {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(
        &buf[..len.min(buf.len())],
    )))
}

/// Test seam: install the bundled host once per test process into
/// `<temp>\noriba-conpty-tests\<HOST_VERSION>\` (shared by every test process,
/// never the user's `%LOCALAPPDATA%`) and return that directory. Panics when
/// the bundled host is not the active one afterwards: a test that believes it
/// runs on the bundled host must not pass on the inbox host.
#[doc(hidden)]
pub fn ensure_for_tests() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir()
            .join("noriba-conpty-tests")
            .join(HOST_VERSION);
        let dll = install(&dir).unwrap_or_else(|e| panic!("bundled console host: {e}"));
        assert_eq!(
            active_host(),
            Host::Bundled(dll.clone()),
            "the bundled console host is not the active one"
        );
        dir
    })
}
