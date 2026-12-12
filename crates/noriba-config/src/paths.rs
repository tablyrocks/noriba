use std::path::PathBuf;

/// Pure resolver: `<base>/noriba`, falling back to `./noriba` when the
/// platform directory is unknown (e.g. sandboxed CI).
pub fn config_dir_from(base: Option<PathBuf>) -> PathBuf {
    base.unwrap_or_else(|| PathBuf::from(".")).join("noriba")
}

/// The environment variable naming a development profile folder (see `dev_profile`).
pub const DEV_PROFILE_ENV: &str = "NORIBA_DEV_PROFILE";

/// Debug builds only: the absolute folder named by `NORIBA_DEV_PROFILE`. A development build given one keeps every
/// per-user file under it (`config/`, `local/`) and names its credentials apart, so it can run beside an installed
/// noriba without reading or writing that noriba's data. Release builds ignore the variable.
pub fn dev_profile() -> Option<PathBuf> {
    dev_profile_from(std::env::var_os(DEV_PROFILE_ENV), cfg!(debug_assertions))
}

/// Pure resolver of `dev_profile`: only a debug build, and only a non-empty absolute path (a relative one would
/// depend on the directory noriba was started from).
pub fn dev_profile_from(value: Option<std::ffi::OsString>, debug: bool) -> Option<PathBuf> {
    if !debug {
        return None;
    }
    let path = PathBuf::from(value?);
    path.is_absolute().then_some(path)
}

/// Resolve the user-global directory that hosts `config.toml`,
/// `workspace.toml`, and `settings.toml`: `%APPDATA%\noriba`
/// (FOLDERID_RoamingAppData) on Windows, `~/Library/Application
/// Support/noriba` on macOS, or `<dev profile>/config/noriba`.
pub fn config_dir() -> PathBuf {
    config_dir_in(dev_profile(), dirs::config_dir())
}

/// Pure resolver of `config_dir`: a dev profile wins over the platform folder.
pub fn config_dir_in(profile: Option<PathBuf>, platform: Option<PathBuf>) -> PathBuf {
    config_dir_from(profile.map(|p| p.join("config")).or(platform))
}

/// The per-user local data folder noriba keeps its own `noriba/` folder in (ConPTY host, WebView2 profiles, shell
/// integration hooks): `%LOCALAPPDATA%` (FOLDERID_LocalAppData) on Windows, `~/Library/Application Support` on
/// macOS, or `<dev profile>/local`.
pub fn data_local_dir() -> Option<PathBuf> {
    data_local_dir_in(dev_profile(), dirs::data_local_dir())
}

/// Pure resolver of `data_local_dir`: a dev profile wins over the platform folder.
pub fn data_local_dir_in(profile: Option<PathBuf>, platform: Option<PathBuf>) -> Option<PathBuf> {
    profile.map(|p| p.join("local")).or(platform)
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

    #[test]
    fn a_dev_profile_is_taken_only_in_a_debug_build_and_only_as_an_absolute_path() {
        let abs = std::env::temp_dir().join("noriba-dev");
        assert_eq!(
            dev_profile_from(Some(abs.clone().into_os_string()), true),
            Some(abs.clone())
        );
        assert_eq!(
            dev_profile_from(Some(abs.into_os_string()), false),
            None,
            "release builds ignore it"
        );
        assert_eq!(dev_profile_from(None, true), None);
        assert_eq!(dev_profile_from(Some("".into()), true), None);
        assert_eq!(dev_profile_from(Some("relative".into()), true), None);
    }

    #[test]
    fn a_dev_profile_holds_the_config_and_local_folders() {
        let profile = std::env::temp_dir().join("noriba-dev");
        assert_eq!(
            config_dir_in(Some(profile.clone()), None),
            profile.join("config").join("noriba")
        );
        assert_eq!(
            data_local_dir_in(Some(profile.clone()), None),
            Some(profile.join("local"))
        );
        let base = PathBuf::from(r"C:\Users\test\AppData\Local");
        assert_eq!(
            data_local_dir_in(None, Some(base.clone())),
            Some(base.clone())
        );
        assert_eq!(config_dir_in(None, Some(base.clone())), base.join("noriba"));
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
