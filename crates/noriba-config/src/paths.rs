use std::path::PathBuf;

/// Pure resolver: `<base>/noriba`, falling back to `./noriba` when the
/// platform directory is unknown (e.g. sandboxed CI).
pub fn config_dir_from(base: Option<PathBuf>) -> PathBuf {
    base.unwrap_or_else(|| PathBuf::from(".")).join("noriba")
}

/// Resolve the user-global directory that hosts `config.toml`,
/// `workspace.toml`, and `settings.toml`: `%APPDATA%\noriba`
/// (FOLDERID_RoamingAppData) on Windows, `~/Library/Application
/// Support/noriba` on macOS.
pub fn config_dir() -> PathBuf {
    config_dir_from(dirs::config_dir())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn config_dir_from_joins_noriba_under_base() {
        let base = PathBuf::from(r"C:\Users\test\AppData\Roaming");
        assert_eq!(config_dir_from(Some(base.clone())), base.join("noriba"));
    }

    #[test]
    fn config_dir_from_falls_back_to_cwd_when_base_unknown() {
        assert_eq!(config_dir_from(None), Path::new(".").join("noriba"));
    }

    /// Review Focus #1: upgrading users must keep reading the same
    /// directory. `dirs::config_dir()` (FOLDERID_RoamingAppData) must equal
    /// the `%APPDATA%` value v0.4.11 used, on a normal Windows session.
    #[cfg(target_os = "windows")]
    #[test]
    fn dirs_config_dir_matches_appdata_env() {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            assert_eq!(dirs::config_dir(), Some(PathBuf::from(appdata)));
        }
    }
}
