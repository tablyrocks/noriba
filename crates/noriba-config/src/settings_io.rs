use crate::paths;
use crate::settings::{CURRENT_SETTINGS_SCHEMA_VERSION, SettingsState};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn default_settings_path() -> PathBuf {
    paths::config_dir().join("settings.toml")
}

pub fn load(path: &Path) -> Option<SettingsState> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        Err(e) => {
            tracing::warn!(?e, "settings_io::load: read failed");
            return None;
        }
    };
    match toml::from_str::<SettingsState>(&text) {
        Ok(state) if state.schema_version == CURRENT_SETTINGS_SCHEMA_VERSION => Some(state),
        Ok(state) => {
            tracing::warn!(
                got = state.schema_version,
                want = CURRENT_SETTINGS_SCHEMA_VERSION,
                "settings_io::load: schema mismatch, quarantining"
            );
            quarantine(path);
            None
        }
        Err(e) => {
            tracing::warn!(?e, "settings_io::load: parse error, quarantining");
            quarantine(path);
            None
        }
    }
}

pub fn save_atomic(path: &Path, state: &SettingsState) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("toml.tmp");
    let text = toml::to_string(state).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    let rename_result = fs::rename(&tmp, path);
    if rename_result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    rename_result
}

fn quarantine(path: &Path) {
    let stamp = utc_basic_iso_from_secs(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0),
    );
    let mut broken = path.as_os_str().to_owned();
    broken.push(format!(".broken.{stamp}"));
    let broken_path = PathBuf::from(broken);
    if let Err(e) = fs::rename(path, &broken_path) {
        tracing::warn!(?e, "settings_io::quarantine: rename failed");
    }
}

fn utc_basic_iso_from_secs(secs: u64) -> String {
    // Mirror workspace_io::utc_basic_iso_from_secs (workspace_io.rs:130-133 range).
    // Format: YYYYMMDDTHHMMSSZ. Hand-rolled to avoid a chrono dependency.
    let days = secs / 86_400;
    let mut sod = (secs % 86_400) as u32;
    let h = sod / 3600;
    sod %= 3600;
    let m = sod / 60;
    let s = sod % 60;

    // Civil-from-days (Howard Hinnant's date algorithms).
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = (if mo <= 2 { y + 1 } else { y }) as i32;

    format!("{y:04}{mo:02}{d:02}T{h:02}{m:02}{s:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{WindowGeometry, WindowShowState};
    use tempfile::TempDir;

    fn sample_state() -> SettingsState {
        SettingsState {
            schema_version: 1,
            window: Some(WindowGeometry {
                normal_x: 100,
                normal_y: 200,
                normal_width: 1200,
                normal_height: 800,
                show_state: WindowShowState::Normal,
            }),
            drag_drop: crate::settings::DragDropSettings::default(),
            last_spawned_shell: None,
            terminal: crate::settings::TerminalSettings::default(),
            shell_integration: crate::settings::ShellIntegrationSettings::default(),
            notification: crate::settings::NotificationSettings::default(),
            power: crate::settings::PowerSettings::default(),
            crash_diagnostics: crate::settings::CrashDiagnosticsSettings::default(),
            keyboard: crate::settings::KeyboardSettings::default(),
            clipboard: crate::settings::ClipboardSettings::default(),
            viewer: crate::settings::ViewerSettings::default(),
            appearance: crate::appearance::AppearanceSettings {
                theme: crate::appearance::ThemeConcept::Ocean,
                mode: crate::appearance::ThemeMode::Dark,
            },
            sidebar: crate::settings::SidebarSettings::default(),
            browser: Default::default(),
            network: Default::default(),
        }
    }

    #[test]
    fn save_and_load_round_trips_state() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.toml");
        save_atomic(&path, &sample_state()).unwrap();
        let loaded = load(&path).expect("loaded state");
        assert_eq!(loaded, sample_state());
    }

    #[test]
    fn load_missing_file_returns_none_silently() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("missing.toml");
        assert!(load(&path).is_none());
    }

    #[test]
    fn load_broken_toml_quarantines_and_returns_none() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, b"this = is = not valid toml").unwrap();
        assert!(load(&path).is_none());
        let entries: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        assert!(
            entries
                .iter()
                .any(|n| n.starts_with("settings.toml.broken.")),
            "expected quarantine sidecar, got {entries:?}"
        );
        assert!(!path.exists(), "quarantined file should be renamed away");
    }

    #[test]
    fn load_wrong_schema_version_quarantines() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path, b"schema_version = 999\n").unwrap();
        assert!(load(&path).is_none());
        let entries: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        assert!(
            entries
                .iter()
                .any(|n| n.starts_with("settings.toml.broken.")),
            "expected quarantine sidecar for schema mismatch"
        );
    }

    #[test]
    fn load_unknown_option_as_meta_quarantines() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(
            &path,
            b"schema_version = 1\n[keyboard]\noption_as_meta = \"sideways\"\n",
        )
        .unwrap();
        assert!(load(&path).is_none());
        assert!(!path.exists(), "quarantined file should be renamed away");
    }

    #[test]
    fn save_atomic_leaves_no_tmp_on_success() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.toml");
        save_atomic(&path, &sample_state()).unwrap();
        let entries: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        assert_eq!(entries, vec!["settings.toml".to_owned()]);
    }

    #[test]
    fn save_atomic_creates_parent_directory() {
        let dir = TempDir::new().unwrap();
        let path = dir
            .path()
            .join("nested")
            .join("noriba")
            .join("settings.toml");
        save_atomic(&path, &sample_state()).unwrap();
        assert!(path.exists());
    }

    #[test]
    fn default_settings_path_ends_with_expected_suffix() {
        let p = default_settings_path();
        let display = p.to_string_lossy().to_lowercase();
        assert!(
            display.ends_with(r"noriba\settings.toml") || display.ends_with("noriba/settings.toml"),
            "unexpected default settings path: {display}"
        );
    }

    #[test]
    fn unknown_appearance_values_fall_back_without_losing_other_settings() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.toml");
        std::fs::write(
            &path,
            "schema_version = 1
[terminal]
color_scheme = \"nord\"
[appearance]
theme = \"skyy\"
mode = \"dim\"
",
        )
        .unwrap();
        let loaded = load(&path).expect("a typo in [appearance] must not quarantine the file");
        assert!(path.exists(), "the file is not renamed to .broken");
        assert_eq!(loaded.terminal.color_scheme, "nord");
        assert_eq!(
            loaded.appearance,
            crate::appearance::AppearanceSettings::default()
        );
    }

    #[test]
    fn wrong_typed_network_values_do_not_quarantine_the_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("settings.toml");
        std::fs::write(
            &path,
            "schema_version = 1
[terminal]
color_scheme = \"nord\"
[network]
peers = [\"home-pc\", 1]
lookup_port = 70000
",
        )
        .unwrap();
        let loaded = load(&path).expect("a typo in [network] must not quarantine the file");
        assert!(path.exists(), "the file is not renamed to .broken");
        assert_eq!(loaded.terminal.color_scheme, "nord");
        assert_eq!(loaded.network.peers, vec!["home-pc".to_string()]);
        assert_eq!(
            loaded.network.lookup_port,
            crate::network::DEFAULT_LOOKUP_PORT
        );
    }
}
