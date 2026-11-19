//! v0.5.3: the app theme (spec §2).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// The 13 theme concepts, in tile order (spec D1 + 1980s retro concepts + Christmas).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeConcept {
    #[default]
    Sky,
    Ocean,
    Mountain,
    Meadow,
    Cute,
    Cool,
    Pro,
    Pop,
    EightBit,
    GreenCrt,
    AmberCrt,
    MonoCrt,
    Christmas,
}

impl ThemeConcept {
    pub const ALL: [ThemeConcept; 13] = [
        ThemeConcept::Sky,
        ThemeConcept::Ocean,
        ThemeConcept::Mountain,
        ThemeConcept::Meadow,
        ThemeConcept::Cute,
        ThemeConcept::Cool,
        ThemeConcept::Pro,
        ThemeConcept::Pop,
        ThemeConcept::EightBit,
        ThemeConcept::GreenCrt,
        ThemeConcept::AmberCrt,
        ThemeConcept::MonoCrt,
        ThemeConcept::Christmas,
    ];

    /// The value stored in `settings.toml`.
    pub fn id(self) -> &'static str {
        match self {
            ThemeConcept::Sky => "sky",
            ThemeConcept::Ocean => "ocean",
            ThemeConcept::Mountain => "mountain",
            ThemeConcept::Meadow => "meadow",
            ThemeConcept::Cute => "cute",
            ThemeConcept::Cool => "cool",
            ThemeConcept::Pro => "pro",
            ThemeConcept::Pop => "pop",
            ThemeConcept::EightBit => "eightbit",
            ThemeConcept::GreenCrt => "green-crt",
            ThemeConcept::AmberCrt => "amber-crt",
            ThemeConcept::MonoCrt => "mono-crt",
            ThemeConcept::Christmas => "christmas",
        }
    }

    /// The tile label (English only, spec D12).
    pub fn display_name(self) -> &'static str {
        match self {
            ThemeConcept::Sky => "Sky",
            ThemeConcept::Ocean => "Ocean",
            ThemeConcept::Mountain => "Mountain",
            ThemeConcept::Meadow => "Meadow",
            ThemeConcept::Cute => "Cute",
            ThemeConcept::Cool => "Cool",
            ThemeConcept::Pro => "Pro",
            ThemeConcept::Pop => "Pop",
            ThemeConcept::EightBit => "8-Bit",
            ThemeConcept::GreenCrt => "Green CRT",
            ThemeConcept::AmberCrt => "Amber CRT",
            ThemeConcept::MonoCrt => "Mono CRT",
            ThemeConcept::Christmas => "Christmas",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.id() == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ConcreteThemeMode {
    #[default]
    Light,
    Dark,
}

impl ThemeMode {
    pub fn id(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark]
            .into_iter()
            .find(|m| m.id() == id)
    }

    pub fn resolve(self, os_is_dark: bool) -> ConcreteThemeMode {
        match self {
            ThemeMode::System => {
                if os_is_dark {
                    ConcreteThemeMode::Dark
                } else {
                    ConcreteThemeMode::Light
                }
            }
            ThemeMode::Light => ConcreteThemeMode::Light,
            ThemeMode::Dark => ConcreteThemeMode::Dark,
        }
    }
}

/// One of the 26 app themes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct AppTheme {
    pub concept: ThemeConcept,
    pub mode: ThemeMode,
}

impl AppTheme {
    /// `"<concept>-<mode>"`, e.g. `"meadow-dark"` (gallery `--theme`).
    pub fn parse(s: &str) -> Option<Self> {
        let (concept, mode) = s.rsplit_once('-')?;
        Some(Self {
            concept: ThemeConcept::from_id(concept)?,
            mode: ThemeMode::from_id(mode)?,
        })
    }
}

/// `[appearance]` in `settings.toml` (spec §2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub theme: ThemeConcept,
    pub mode: ThemeMode,
}

impl AppearanceSettings {
    pub fn app_theme(&self) -> AppTheme {
        AppTheme {
            concept: self.theme,
            mode: self.mode,
        }
    }
}

// Lenient string serde: an unknown value falls back to the default with a
// warning instead of failing the whole file (which would quarantine
// settings.toml and reset every setting).
impl Serialize for ThemeConcept {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

impl<'de> Deserialize<'de> for ThemeConcept {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Ok(Self::from_id(&raw).unwrap_or_else(|| {
            tracing::warn!(value = %raw, "unknown [appearance] theme; using the default");
            Self::default()
        }))
    }
}

impl Serialize for ThemeMode {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

impl<'de> Deserialize<'de> for ThemeMode {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Ok(Self::from_id(&raw).unwrap_or_else(|| {
            tracing::warn!(value = %raw, "unknown [appearance] mode; using the default");
            Self::default()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsState;

    #[test]
    fn theme_mode_system_and_resolution() {
        assert_eq!(ThemeMode::default(), ThemeMode::System);
        assert_eq!(ThemeMode::from_id("system"), Some(ThemeMode::System));
        assert_eq!(ThemeMode::from_id("light"), Some(ThemeMode::Light));
        assert_eq!(ThemeMode::from_id("dark"), Some(ThemeMode::Dark));

        assert_eq!(ThemeMode::System.resolve(true), ConcreteThemeMode::Dark);
        assert_eq!(ThemeMode::System.resolve(false), ConcreteThemeMode::Light);
        assert_eq!(ThemeMode::Light.resolve(true), ConcreteThemeMode::Light);
        assert_eq!(ThemeMode::Light.resolve(false), ConcreteThemeMode::Light);
        assert_eq!(ThemeMode::Dark.resolve(true), ConcreteThemeMode::Dark);
        assert_eq!(ThemeMode::Dark.resolve(false), ConcreteThemeMode::Dark);
    }

    #[test]
    fn theme_mode_serde_roundtrip_and_lenient_fallback() {
        for (mode, expected_str) in [
            (ThemeMode::System, "\"system\""),
            (ThemeMode::Light, "\"light\""),
            (ThemeMode::Dark, "\"dark\""),
        ] {
            let serialized = serde_json::to_string(&mode).unwrap();
            assert_eq!(serialized, expected_str);
            let deserialized: ThemeMode = serde_json::from_str(&serialized).unwrap();
            assert_eq!(deserialized, mode);
        }

        let fallback: ThemeMode = serde_json::from_str("\"unknown_mode\"").unwrap();
        assert_eq!(fallback, ThemeMode::System);
    }

    #[test]
    fn ids_round_trip_and_the_order_is_fixed() {
        let ids: Vec<&str> = ThemeConcept::ALL.iter().map(|c| c.id()).collect();
        assert_eq!(
            ids,
            [
                "sky",
                "ocean",
                "mountain",
                "meadow",
                "cute",
                "cool",
                "pro",
                "pop",
                "eightbit",
                "green-crt",
                "amber-crt",
                "mono-crt",
                "christmas"
            ]
        );
        for c in ThemeConcept::ALL {
            assert_eq!(ThemeConcept::from_id(c.id()), Some(c));
        }
        assert_eq!(ThemeConcept::Meadow.display_name(), "Meadow");
        assert_eq!(ThemeMode::from_id("dark"), Some(ThemeMode::Dark));
        assert_eq!(ThemeConcept::from_id("Sky"), None, "ids are lower case");
    }

    #[test]
    fn parse_reads_concept_dash_mode() {
        assert_eq!(
            AppTheme::parse("meadow-dark"),
            Some(AppTheme {
                concept: ThemeConcept::Meadow,
                mode: ThemeMode::Dark
            })
        );
        assert_eq!(AppTheme::parse("meadow"), None);
        assert_eq!(AppTheme::parse("meadow-dim"), None);
        assert_eq!(AppTheme::parse("lawn-dark"), None);
    }

    #[test]
    fn default_is_sky_system_and_a_missing_section_uses_it() {
        assert_eq!(
            AppTheme::default(),
            AppTheme {
                concept: ThemeConcept::Sky,
                mode: ThemeMode::System,
            }
        );
        let s: SettingsState = toml::from_str("schema_version = 1\n").unwrap();
        assert_eq!(s.appearance.app_theme(), AppTheme::default());
    }

    #[test]
    fn appearance_round_trips_through_toml() {
        let s = SettingsState {
            appearance: AppearanceSettings {
                theme: ThemeConcept::Pop,
                mode: ThemeMode::Dark,
            },
            ..SettingsState::default()
        };
        let text = toml::to_string(&s).unwrap();
        assert!(text.contains("[appearance]"), "{text}");
        assert!(text.contains("theme = \"pop\""), "{text}");
        assert!(text.contains("mode = \"dark\""), "{text}");
        let back: SettingsState = toml::from_str(&text).unwrap();
        assert_eq!(back.appearance, s.appearance);
    }

    #[test]
    fn unknown_values_fall_back_per_field() {
        let s: SettingsState =
            toml::from_str("schema_version = 1\n[appearance]\ntheme = \"skyy\"\nmode = \"dark\"\n")
                .unwrap();
        assert_eq!(s.appearance.theme, ThemeConcept::Sky);
        assert_eq!(s.appearance.mode, ThemeMode::Dark);
        let s: SettingsState =
            toml::from_str("schema_version = 1\n[appearance]\ntheme = \"cool\"\nmode = \"dim\"\n")
                .unwrap();
        assert_eq!(s.appearance.theme, ThemeConcept::Cool);
        assert_eq!(s.appearance.mode, ThemeMode::System);
    }
}
