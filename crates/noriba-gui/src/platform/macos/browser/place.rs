//! Putting a complete download into the download folder (spec §4
//! [downloads]): the quarantine mark, and a move that never replaces a
//! file. The staged file is marked, then renamed with
//! `renamex_np(RENAME_EXCL)`; where it cannot be renamed into the folder
//! (another volume, a volume without exclusive rename) it is copied under a
//! hidden name that is marked before it holds a byte. Nothing unmarked is
//! ever in the folder and a taken name moves on to the next number.
//! `download.rs` decides when; its tests cover this file.

use std::ffi::CString;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use objc2::runtime::AnyObject;
use objc2_foundation::{NSMutableDictionary, NSString, NSURL, NSURLQuarantinePropertiesKey};

use noriba_viewer::web::WebUrl;
use noriba_viewer::web::download::unique_path;

/// Attempts to win the race for a numbered name.
const PLACE_ATTEMPTS: usize = 16;
/// The longest path (bytes) handed to the file APIs (`PATH_MAX` less the
/// terminator).
pub(super) const MAX_PATH_BYTES: usize = 1023;

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    // LaunchServices' quarantine property keys (`LSQuarantine.h`); CFString
    // is toll-free bridged to NSString.
    static kLSQuarantineAgentNameKey: &'static NSString;
    static kLSQuarantineTypeKey: &'static NSString;
    static kLSQuarantineTypeWebDownload: &'static NSString;
    static kLSQuarantineOriginURLKey: &'static NSString;
}

pub(super) fn leaf(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(super) fn c_path(path: &Path) -> io::Result<CString> {
    let bytes = path.as_os_str().as_bytes();
    if bytes.len() > MAX_PATH_BYTES {
        return Err(io::Error::other("the path is too long"));
    }
    CString::new(bytes).map_err(|_| io::Error::other("the path holds a NUL"))
}

/// `rename(2)` that fails with `AlreadyExists` instead of replacing `to`.
pub(super) fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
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
pub(super) fn marked_copy(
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
/// hard link (which fails when `to` exists) and the old name removed with
/// `remove`. Once the link is made the file has its name: an old name that
/// cannot be removed is a leftover to report, not a failure (the caller
/// must not go on to another name or tell the user nothing was saved).
pub(super) fn rename_in_folder(
    from: &Path,
    to: &Path,
    rename: &impl Fn(&Path, &Path) -> io::Result<()>,
    remove: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<()> {
    match rename(from, to) {
        Err(e) if cannot_rename(&e) => {
            std::fs::hard_link(from, to)?;
            if let Err(e) = remove(from) {
                // Only the kind: the text names the file.
                tracing::warn!(
                    kind = ?e.kind(),
                    "browser: a hidden copy of a saved download was left in the download folder"
                );
            }
            Ok(())
        }
        other => other,
    }
}

/// `std::fs::remove_file` as a plain function of a path.
pub(super) fn remove_file(path: &Path) -> io::Result<()> {
    std::fs::remove_file(path)
}

/// Whether a name is taken in the download folder: by anything, a symbolic
/// link that points nowhere included (`Path::exists` follows the link and
/// would call that name free, again and again).
pub(super) fn name_taken(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Move the complete, already marked file `staged` into `dir` as `name`,
/// or as the first free numbered name. Never replaces a file: a name taken
/// between the look and the move goes on to the next. Where it cannot be
/// renamed into `dir` it is copied there under a hidden name, marked
/// before it holds a byte ([`marked_copy`]), and that copy gets the name.
/// `rename` is `rename_new` (a test gives one that plays another volume).
pub(super) fn place_with(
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
                Some(temp) => rename_in_folder(temp, &target, &rename, remove_file),
                None => match rename(staged, &target) {
                    Err(e) if cannot_rename(&e) => {
                        let temp = marked_copy(dir, staged, &mark)?;
                        let moved = rename_in_folder(&temp, &target, &rename, remove_file);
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
pub(super) fn keep(
    dir: &Path,
    name: &str,
    staged: &Path,
    origin: Option<&str>,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<PathBuf, String> {
    quarantine(staged, origin).map_err(|e| format!("quarantine: {e}"))?;
    place_with(dir, name, staged, name_taken, rename, |p| {
        quarantine(p, origin)
    })
    .map_err(|e| format!("place: {e}"))
}

/// The web URL `url` stands for: itself, or for a `blob:` URL the origin
/// it was made in (`blob:https://host/id` is content of `https://host`).
fn web_url_of(url: &str) -> Option<WebUrl> {
    let inner = match url.get(..5) {
        Some(scheme) if scheme.eq_ignore_ascii_case("blob:") => &url[5..],
        _ => url,
    };
    // What the engine reports: not held to the cap of typed text.
    WebUrl::parse_reporting(inner).ok()
}

/// What a quarantine names as the file's origin: scheme and host of the
/// request it came from (for `blob:` content, of the origin that made it,
/// which may be a frame's and not the page's), or else of the page (for
/// `data:` content). Never more than scheme and host.
pub(crate) fn quarantine_origin(
    request_url: Option<&str>,
    page_url: Option<&str>,
) -> Option<String> {
    [request_url, page_url]
        .into_iter()
        .flatten()
        .find_map(web_url_of)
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
