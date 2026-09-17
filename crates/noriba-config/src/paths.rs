use std::path::PathBuf;

/// Resolve the user-global directory that hosts `config.toml`, `workspace.toml`,
/// and `settings.toml`. Returns `%APPDATA%/noriba` on a normal Windows session;
/// falls back to `./noriba` when `APPDATA` is unset (e.g. sandboxed CI).
pub fn config_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("noriba")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    // These two tests mutate the APPDATA env var; run them sequentially by
    // colocating in the same #[test] to avoid inter-thread interference.
    #[test]
    fn config_dir_resolves_appdata_and_falls_back_when_missing() {
        let saved = std::env::var_os("APPDATA");

        unsafe {
            std::env::set_var("APPDATA", r"C:\Users\test\AppData\Roaming");
        }
        let dir = config_dir();
        assert_eq!(
            dir,
            PathBuf::from(r"C:\Users\test\AppData\Roaming").join("noriba"),
            "APPDATA should compose into <appdata>/noriba",
        );

        unsafe {
            std::env::remove_var("APPDATA");
        }
        let fallback = config_dir();
        assert_eq!(
            fallback,
            Path::new(".").join("noriba"),
            "missing APPDATA should fall back to ./noriba",
        );

        // Restore for other tests in the same process.
        match saved {
            Some(v) => unsafe { std::env::set_var("APPDATA", v) },
            None => unsafe { std::env::remove_var("APPDATA") },
        }
    }
}
