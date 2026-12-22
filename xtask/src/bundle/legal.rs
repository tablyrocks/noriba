//! The legal files both bundles ship, and the freshness rule that runs before a
//! bundle is built (#363).

use std::path::Path;

use crate::notices;

/// Committed at the repository root; copied into every bundle.
pub const LEGAL_FILES: [&str; 3] = ["LICENSE", "NOTICE", "THIRD-PARTY-NOTICES.md"];

/// Copy `LEGAL_FILES` from `root` into `dest` byte for byte.
pub fn copy_legal_files(root: &Path, dest: &Path) -> Result<(), String> {
    for name in LEGAL_FILES {
        let from = root.join(name);
        std::fs::copy(&from, dest.join(name))
            .map_err(|e| format!("copy {}: {e}", from.display()))?;
    }
    Ok(())
}

/// A bundle is refused for stale notices only where cargo-about can tell: a PC
/// without it packs the committed file as it is.
pub fn notices_gate_for_bundle(
    about_available: bool,
    fresh: Result<(), String>,
) -> Result<(), String> {
    if about_available { fresh } else { Ok(()) }
}

/// Run before building a bundle (spec 5.6). A cargo-about of another version
/// counts as installed, so it fails here instead of skipping the check.
pub fn require_fresh_notices(root: &Path) -> Result<(), String> {
    let available = notices::about_available(root);
    let fresh = if available {
        notices::check_fresh(root)
    } else {
        println!("bundle: cargo-about is not installed; skipped the notices freshness check");
        Ok(())
    };
    notices_gate_for_bundle(available, fresh)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTENTS: [&[u8]; 3] = [
        b"license\r\nline\r\n",
        b"notice\nline\n",
        b"third\r\nparty\n",
    ];

    fn root_with_legal_files() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for (name, bytes) in LEGAL_FILES.iter().zip(CONTENTS) {
            std::fs::write(root.path().join(name), bytes).unwrap();
        }
        root
    }

    #[test]
    fn the_three_files_are_copied_byte_for_byte() {
        let root = root_with_legal_files();
        let dest = tempfile::tempdir().unwrap();
        copy_legal_files(root.path(), dest.path()).unwrap();
        for (name, bytes) in LEGAL_FILES.iter().zip(CONTENTS) {
            assert_eq!(
                std::fs::read(dest.path().join(name)).unwrap(),
                bytes,
                "{name}"
            );
        }
    }

    #[test]
    fn a_missing_file_is_an_error_that_names_it() {
        for missing in LEGAL_FILES {
            let root = root_with_legal_files();
            std::fs::remove_file(root.path().join(missing)).unwrap();
            let dest = tempfile::tempdir().unwrap();
            let err = copy_legal_files(root.path(), dest.path()).unwrap_err();
            assert!(err.contains(missing), "{err}");
        }
    }

    #[test]
    fn stale_notices_stop_a_bundle_only_when_cargo_about_is_there() {
        let stale = || Err("stale".to_string());
        assert_eq!(notices_gate_for_bundle(true, Ok(())), Ok(()));
        assert_eq!(notices_gate_for_bundle(true, stale()), stale());
        assert_eq!(notices_gate_for_bundle(false, stale()), Ok(()));
        assert_eq!(notices_gate_for_bundle(false, Ok(())), Ok(()));
    }
}
