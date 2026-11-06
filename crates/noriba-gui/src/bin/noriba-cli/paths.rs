//! Paths given on the command line, made absolute before they reach noriba.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The file argument as noriba must see it. From WSL (`distro` set) the
/// argument is the path the WSL shell typed while `cwd` is the Windows form
/// of that shell's cwd, so an absolute WSL path is translated on its own and
/// a relative one is joined with the Windows cwd — never both
/// (`noriba_viewer::resolve::absolutize`, VIEW-004).
pub(crate) fn resolve_path(arg: &OsString, cwd: &Path, distro: Option<&str>) -> PathBuf {
    match arg.to_str() {
        Some(s) => noriba_viewer::resolve::absolutize(s, cwd, distro),
        None => cwd.join(arg),
    }
}

/// `terminal open --cwd <PATH>` as noriba must see it: resolved like a file
/// argument (`resolve_path`), so a relative path is taken against the CLI's
/// own cwd rather than noriba's, and without the Windows verbatim prefix
/// (`\\?\`), which shells and `wsl.exe --cd` do not all accept.
pub(crate) fn resolve_cwd(arg: &Path, cwd: &Path, distro: Option<&str>) -> PathBuf {
    strip_verbatim(&resolve_path(&arg.as_os_str().to_os_string(), cwd, distro))
}

/// Strip the Windows verbatim prefix (`\\?\` / `\\?\UNC\`); any other path
/// is returned unchanged.
fn strip_verbatim(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        p.to_path_buf()
    }
}

#[cfg(test)]
mod tests {
    use super::{resolve_cwd, strip_verbatim};
    #[cfg(windows)]
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    #[cfg(unix)]
    #[test]
    fn a_relative_cwd_is_joined_with_the_cli_cwd() {
        let cwd = Path::new("/w/proj");
        assert_eq!(
            resolve_cwd(Path::new("sub/dir"), cwd, None),
            Path::new("/w/proj/sub/dir")
        );
        assert_eq!(
            resolve_cwd(Path::new("/abs/dir"), cwd, None),
            Path::new("/abs/dir")
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_relative_cwd_is_joined_with_the_cli_cwd() {
        let cwd = Path::new(r"C:\w\proj");
        assert_eq!(
            resolve_cwd(Path::new(r"sub\dir"), cwd, None),
            Path::new(r"C:\w\proj\sub\dir")
        );
        assert_eq!(
            resolve_cwd(Path::new(r"D:\abs"), cwd, None),
            Path::new(r"D:\abs")
        );
    }

    /// From WSL the cwd is the Windows form of the shell's cwd: a relative
    /// path joins it and an absolute Linux path is translated on its own
    /// (`wsl.exe --cd` accepts both the UNC and the drive form).
    #[cfg(windows)]
    #[test]
    fn a_wsl_cwd_is_translated_once() {
        let home = Path::new(r"\\wsl.localhost\Ubuntu\home\u");
        let d = Some("Ubuntu");
        assert_eq!(
            resolve_cwd(Path::new("../w"), home, d),
            Path::new(r"\\wsl.localhost\Ubuntu\home\u\..\w")
        );
        assert_eq!(
            resolve_cwd(Path::new("/srv/x"), home, d),
            Path::new(r"\\wsl.localhost\Ubuntu\srv\x")
        );
        assert_eq!(
            resolve_cwd(Path::new("/mnt/c/w"), home, d),
            Path::new(r"C:\w")
        );
    }

    /// A verbatim cwd (`\\?\C:\…`) never leaks into the resolved path.
    #[test]
    fn the_verbatim_prefix_is_stripped() {
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\C:\w\a")),
            PathBuf::from(r"C:\w\a")
        );
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\UNC\srv\share\a")),
            PathBuf::from(r"\\srv\share\a")
        );
        assert_eq!(strip_verbatim(Path::new("/a/b")), PathBuf::from("/a/b"));
        #[cfg(windows)]
        assert_eq!(
            resolve_cwd(Path::new("sub"), Path::new(r"\\?\C:\w"), None),
            Path::new(r"C:\w\sub")
        );
    }

    /// v0.5.8: from WSL, `noriba-cli.exe` runs with the Windows form of the
    /// shell's cwd (`\\wsl.localhost\<distro>\…` or `C:\…`) and gets the
    /// argument as the WSL shell typed it. Each case is translated exactly
    /// once (v0.5.4 joined first and translated the joined Windows path
    /// again, sending `\\wsl$\<distro>\\\wsl.localhost\…` to noriba).
    #[cfg(windows)]
    #[test]
    fn wsl_arguments_are_translated_once() {
        use super::resolve_path;
        use std::path::Path;
        let home = Path::new(r"\\wsl.localhost\Ubuntu_24.04\home\yoichiro");
        let mnt = Path::new(r"C:\Users");
        let d = Some("Ubuntu_24.04");
        let r = |arg: &str, cwd: &Path| resolve_path(&OsString::from(arg), cwd, d);
        assert_eq!(
            r("/home/u/x.md", home),
            Path::new(r"\\wsl.localhost\Ubuntu_24.04\home\u\x.md")
        );
        assert_eq!(
            r("x.md", home),
            Path::new(r"\\wsl.localhost\Ubuntu_24.04\home\yoichiro\x.md")
        );
        assert_eq!(
            r("docs/a.md", home),
            Path::new(r"\\wsl.localhost\Ubuntu_24.04\home\yoichiro\docs\a.md")
        );
        assert_eq!(r("x.md", mnt), Path::new(r"C:\Users\x.md"));
        assert_eq!(r("/mnt/c/x.md", home), Path::new(r"C:\x.md"));
    }

    /// Outside WSL the argument is only made absolute against the cwd.
    #[cfg(windows)]
    #[test]
    fn windows_arguments_are_only_made_absolute() {
        use super::resolve_path;
        use std::path::Path;
        let cwd = Path::new(r"C:\w");
        let r = |arg: &str| resolve_path(&OsString::from(arg), cwd, None);
        assert_eq!(r(r"docs\a.md"), Path::new(r"C:\w\docs\a.md"));
        assert_eq!(r(r"D:\x\a.md"), Path::new(r"D:\x\a.md"));
    }
}
