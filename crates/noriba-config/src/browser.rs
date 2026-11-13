//! In-app web browser settings (`[browser]` in settings.toml, Issue #169).

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Where a clicked http(s) link opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OpenLinksIn {
    /// The in-app browser (the default).
    #[default]
    Noriba,
    /// The OS default browser.
    System,
}

impl OpenLinksIn {
    fn id(self) -> &'static str {
        match self {
            Self::Noriba => "noriba",
            Self::System => "system",
        }
    }

    fn from_id(raw: &str) -> Option<Self> {
        match raw {
            "noriba" => Some(Self::Noriba),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

// Lenient string serde: an unknown value falls back to the default with a
// warning instead of failing the whole file (which would quarantine
// settings.toml and reset every setting).
impl Serialize for OpenLinksIn {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

impl<'de> Deserialize<'de> for OpenLinksIn {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(d)?;
        Ok(Self::from_id(&raw).unwrap_or_else(|| {
            tracing::warn!(value = %raw, "unknown [browser] open_links_in; using the default");
            Self::default()
        }))
    }
}

/// `[browser]` table of settings.toml.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserSettings {
    pub open_links_in: OpenLinksIn,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingsState;

    #[test]
    fn browser_section_defaults_to_noriba_and_round_trips() {
        let s: SettingsState = toml::from_str("").unwrap();
        assert_eq!(s.browser.open_links_in, OpenLinksIn::Noriba);
        let s: SettingsState = toml::from_str("[browser]\nopen_links_in = \"system\"\n").unwrap();
        assert_eq!(s.browser.open_links_in, OpenLinksIn::System);
        let back = toml::to_string(&s).unwrap();
        assert!(back.contains("open_links_in = \"system\""), "{back}");
    }

    #[test]
    fn unknown_open_links_in_falls_back_to_noriba_without_failing_the_file() {
        let s: SettingsState =
            toml::from_str("[browser]\nopen_links_in = \"firefox\"\n[sidebar]\nmotion = false\n")
                .unwrap();
        assert_eq!(s.browser.open_links_in, OpenLinksIn::Noriba);
        assert!(!s.sidebar.motion);
    }
}
