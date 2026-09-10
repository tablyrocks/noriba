use std::path::{Path, PathBuf};

use crate::schema::{CURRENT_SCHEMA_VERSION, Config};

/// Default config file location: `%APPDATA%\noriba\config.toml`. When
/// `APPDATA` is not set (extremely rare on Windows) we fall back to a
/// relative path so the process still starts.
pub fn default_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("noriba").join("config.toml")
}

impl Config {
    /// Load from `default_path()`, silently returning defaults when the file
    /// is missing and logging a warning + returning defaults on every other
    /// failure. The signature deliberately never surfaces an error because
    /// a broken config file must not stop the user from opening a terminal.
    pub fn load_or_default() -> Self {
        Self::load_from(&default_path())
    }

    /// Same as `load_or_default` but takes an explicit path, so tests can
    /// point at a tempfile without touching `%APPDATA%`.
    pub fn load_from(path: &Path) -> Self {
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // Missing config is the normal first-run state; stay quiet.
                return Self::default();
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "failed to read config; using defaults");
                return Self::default();
            }
        };
        match toml::from_str::<Config>(&text) {
            Ok(config) => {
                if config.schema_version != CURRENT_SCHEMA_VERSION {
                    tracing::warn!(
                        path = %path.display(),
                        found = config.schema_version,
                        expected = CURRENT_SCHEMA_VERSION,
                        "config schema_version mismatch; using defaults"
                    );
                    return Self::default();
                }
                config
            }
            Err(e) => {
                tracing::warn!(path = %path.display(), error = %e, "failed to parse config; using defaults");
                Self::default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::NamedTempFile;

    fn write_temp(contents: &str) -> NamedTempFile {
        let mut f = NamedTempFile::new().unwrap();
        f.write_all(contents.as_bytes()).unwrap();
        f
    }

    #[test]
    fn missing_file_returns_defaults_without_warning() {
        // Point at a path that definitely does not exist. `load_from` must
        // succeed and return the default config.
        let missing = std::env::temp_dir().join("noriba-config-does-not-exist-42.toml");
        let _ = std::fs::remove_file(&missing);
        let cfg = Config::load_from(&missing);
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn valid_config_is_returned_verbatim() {
        let text = r#"
            schema_version = 1

            [font]
            family = "JetBrains Mono"
            size = 16.5

            [shell]
            kind = "wsl"
            distribution = "Ubuntu"
        "#;
        let f = write_temp(text);
        let cfg = Config::load_from(f.path());
        assert_eq!(cfg.font.family, "JetBrains Mono");
        assert_eq!(cfg.font.size, 16.5);
        // Fields not mentioned in TOML fall back to their per-field default.
        assert_eq!(cfg.scrollback.lines, 10_000);
    }

    #[test]
    fn broken_toml_falls_back_to_defaults() {
        let f = write_temp("this is definitely not = valid ][ toml");
        let cfg = Config::load_from(f.path());
        assert_eq!(cfg, Config::default());
    }

    #[test]
    fn wrong_schema_version_falls_back_to_defaults() {
        // A future `schema_version = 2` file must NOT be silently applied to
        // a build that only understands version 1.
        let text = r#"
            schema_version = 999

            [font]
            family = "Nonexistent Font"
        "#;
        let f = write_temp(text);
        let cfg = Config::load_from(f.path());
        assert_eq!(cfg, Config::default());
        assert_eq!(cfg.font.family, "Cascadia Mono");
    }

    #[test]
    fn default_path_ends_with_noriba_config_toml() {
        let p = default_path();
        let tail: PathBuf = p.iter().rev().take(2).collect::<PathBuf>();
        // We can't assert on APPDATA's actual value here (varies per host),
        // but the last two segments are stable across environments.
        let tail_str = tail.to_string_lossy();
        assert!(tail_str.contains("config.toml"));
        assert!(tail_str.contains("noriba"));
    }
}
