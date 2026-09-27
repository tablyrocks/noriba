use noriba_terminal::CursorStyle;
use serde::{Deserialize, Serialize};

use crate::color::RgbColor;

/// TOML schema version this build understands. Bumped whenever a breaking
/// rename or restructure lands; older files fall back to defaults with a
/// warning rather than being partially applied.
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct GridConfig {
    /// Initial suggested column count for the very first terminal opened
    /// at startup. After that first frame, terminals resize to fit their
    /// container in the P3 composition layout (see
    /// `App::resize_all_project_sessions_to_layout`).
    pub cols: u16,
    /// Initial suggested row count for the very first terminal opened at
    /// startup. Same "hint only" semantics as `cols`.
    pub rows: u16,
}

impl Default for GridConfig {
    fn default() -> Self {
        Self { cols: 80, rows: 24 }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub schema_version: u32,
    pub font: FontConfig,
    pub shell: ShellConfig,
    pub cursor: CursorConfig,
    pub scrollback: ScrollbackConfig,
    pub theme: ThemeConfig,
    pub grid: GridConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            font: FontConfig::default(),
            shell: ShellConfig::default(),
            cursor: CursorConfig::default(),
            scrollback: ScrollbackConfig::default(),
            theme: ThemeConfig::default(),
            grid: GridConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct FontConfig {
    pub family: String,
    pub size: f32,
}

impl Default for FontConfig {
    fn default() -> Self {
        Self {
            family: crate::settings::default_font_family().into(),
            size: 14.0,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct ShellConfig {
    pub kind: ShellKind,
    pub distribution: Option<String>,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            kind: ShellKind::platform_default(),
            distribution: None,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ShellKind {
    /// Windows PowerShell 5.1 — the in-box shell (`powershell.exe`).
    /// Always available on supported Windows targets, so this is the
    /// default. Serde value: `"powershell5"`.
    PowerShell5,
    /// PowerShell 7 (`pwsh.exe`) — cross-platform PowerShell, installed
    /// separately. Resolved via PATH by the PTY spawn; if `pwsh.exe` is
    /// not on PATH the spawn returns an error rather than silently
    /// falling back. Serde value: `"powershell7"`.
    PowerShell7,
    Wsl,
    /// The user's login shell on unix (macOS): resolved at spawn time
    /// from the user database / `$SHELL`, launched with `-l`. The macOS
    /// analogue of how WSL launches the distro's login shell — noriba
    /// never asks the user to pick bash vs zsh. Serde value: `"login"`.
    Login,
}

impl ShellKind {
    /// Shell used when nothing is configured: PowerShell 5 on Windows
    /// (in-box, v0.1.0 default), the login shell elsewhere. Keeps a
    /// missing `config.toml` on macOS from triggering a fallback warning.
    pub fn platform_default() -> Self {
        #[cfg(target_os = "windows")]
        {
            ShellKind::PowerShell5
        }
        #[cfg(not(target_os = "windows"))]
        {
            ShellKind::Login
        }
    }

    /// Exact CLI/serde spelling for this shell kind (e.g. `--shell wsl`).
    /// Exhaustive match: a new `ShellKind` variant must extend this so its
    /// CLI spelling is chosen consciously rather than defaulted.
    pub fn cli_name(self) -> &'static str {
        match self {
            ShellKind::PowerShell5 => "powershell5",
            ShellKind::PowerShell7 => "powershell7",
            ShellKind::Wsl => "wsl",
            ShellKind::Login => "login",
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct CursorConfig {
    pub style: SerdeCursorStyle,
    pub blinking: bool,
}

impl Default for CursorConfig {
    fn default() -> Self {
        Self {
            style: SerdeCursorStyle::Block,
            blinking: true,
        }
    }
}

/// Mirror of `noriba_terminal::CursorStyle` with serde derives. Kept here
/// (rather than deriving on the terminal type) so noriba-terminal stays
/// serde-free and OS-agnostic.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SerdeCursorStyle {
    Block,
    Underscore,
    Bar,
}

impl From<SerdeCursorStyle> for CursorStyle {
    fn from(s: SerdeCursorStyle) -> Self {
        match s {
            SerdeCursorStyle::Block => CursorStyle::Block,
            SerdeCursorStyle::Underscore => CursorStyle::Underscore,
            SerdeCursorStyle::Bar => CursorStyle::Bar,
        }
    }
}

impl From<CursorStyle> for SerdeCursorStyle {
    fn from(s: CursorStyle) -> Self {
        match s {
            CursorStyle::Block => SerdeCursorStyle::Block,
            CursorStyle::Underscore => SerdeCursorStyle::Underscore,
            CursorStyle::Bar => SerdeCursorStyle::Bar,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct ScrollbackConfig {
    pub lines: usize,
}

impl Default for ScrollbackConfig {
    fn default() -> Self {
        Self { lines: 10_000 }
    }
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct ThemeConfig {
    pub default_fg: RgbColor,
    pub default_bg: RgbColor,
    pub palette: [RgbColor; 16],
    /// Background colour painted underneath selected cells. Chosen to sit
    /// comfortably above the default dark background while staying legible
    /// under the foreground palette. Users can override to match a light
    /// theme or to increase contrast.
    pub selection_bg: RgbColor,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        // Xterm-ish default palette mirroring the renderer's built-in
        // ANSI 16 (indices 0-15). Kept in sync with
        // `noriba-render::renderer::ansi_16_palette`.
        Self {
            default_fg: RgbColor(220, 220, 220),
            default_bg: RgbColor(24, 24, 24),
            palette: [
                RgbColor(0, 0, 0),
                RgbColor(170, 0, 0),
                RgbColor(0, 170, 0),
                RgbColor(170, 85, 0),
                RgbColor(0, 0, 170),
                RgbColor(170, 0, 170),
                RgbColor(0, 170, 170),
                RgbColor(170, 170, 170),
                RgbColor(85, 85, 85),
                RgbColor(255, 85, 85),
                RgbColor(85, 255, 85),
                RgbColor(255, 255, 85),
                RgbColor(85, 85, 255),
                RgbColor(255, 85, 255),
                RgbColor(85, 255, 255),
                RgbColor(255, 255, 255),
            ],
            // Muted mid-blue that reads well on the default dark bg
            // (24, 24, 24) without drowning out the foreground palette.
            // Roughly matches the Campbell theme's selection colour.
            selection_bg: RgbColor(58, 91, 143),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_round_trips_through_toml() {
        let original = Config::default();
        let text = toml::to_string(&original).unwrap();
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed, original);
    }

    #[test]
    fn empty_toml_yields_defaults() {
        let parsed: Config = toml::from_str("").unwrap();
        assert_eq!(parsed, Config::default());
    }

    #[test]
    fn partial_toml_fills_missing_fields_with_defaults() {
        let text = r#"
            [font]
            size = 18.0
        "#;
        let parsed: Config = toml::from_str(text).unwrap();
        assert_eq!(parsed.font.size, 18.0);
        // Untouched fields fall back to defaults.
        assert_eq!(parsed.font.family, crate::default_font_family());
        assert_eq!(parsed.scrollback.lines, 10_000);
    }

    #[test]
    fn shell_kind_login_parses_from_toml() {
        let parsed: Config = toml::from_str("[shell]\nkind = \"login\"\n").unwrap();
        assert_eq!(parsed.shell.kind, ShellKind::Login);
    }

    #[test]
    fn cursor_style_deserialises_from_lowercase() {
        for (input, expected) in [
            ("block", SerdeCursorStyle::Block),
            ("underscore", SerdeCursorStyle::Underscore),
            ("bar", SerdeCursorStyle::Bar),
        ] {
            let text = format!(
                r#"
                [cursor]
                style = "{}"
                blinking = false
            "#,
                input
            );
            let parsed: Config = toml::from_str(&text).unwrap();
            assert_eq!(parsed.cursor.style, expected);
            assert!(!parsed.cursor.blinking);
        }
    }

    #[test]
    fn shell_kind_deserialises_from_lowercase() {
        let text = r#"
            [shell]
            kind = "wsl"
            distribution = "Ubuntu"
        "#;
        let parsed: Config = toml::from_str(text).unwrap();
        assert_eq!(parsed.shell.kind, ShellKind::Wsl);
        assert_eq!(parsed.shell.distribution.as_deref(), Some("Ubuntu"));
    }

    #[test]
    fn shell_kind_powershell5_and_7_deserialise_from_lowercase() {
        let text5 = r#"
            [shell]
            kind = "powershell5"
        "#;
        let parsed5: Config = toml::from_str(text5).unwrap();
        assert_eq!(parsed5.shell.kind, ShellKind::PowerShell5);

        let text7 = r#"
            [shell]
            kind = "powershell7"
        "#;
        let parsed7: Config = toml::from_str(text7).unwrap();
        assert_eq!(parsed7.shell.kind, ShellKind::PowerShell7);
    }

    #[test]
    fn shell_config_default_kind_is_platform_default() {
        assert_eq!(ShellConfig::default().kind, ShellKind::platform_default());
    }

    #[test]
    fn shell_kind_cli_name_matches_cli_parse_shell_kind_spellings() {
        // Mirrors crates/noriba-gui/src/cli.rs::parse_shell_kind's match arms
        // (noriba-config cannot depend on noriba-gui, so this pins the
        // spellings both sides agree on instead of calling it directly).
        assert_eq!(ShellKind::PowerShell5.cli_name(), "powershell5");
        assert_eq!(ShellKind::PowerShell7.cli_name(), "powershell7");
        assert_eq!(ShellKind::Wsl.cli_name(), "wsl");
        assert_eq!(ShellKind::Login.cli_name(), "login");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn shell_kind_platform_default_is_powershell5_on_windows() {
        assert_eq!(ShellKind::platform_default(), ShellKind::PowerShell5);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn shell_kind_platform_default_is_login_on_macos() {
        assert_eq!(ShellKind::platform_default(), ShellKind::Login);
    }

    #[test]
    fn shell_kind_legacy_powershell_value_fails_deserialise() {
        // Hard cutover: the old `kind = "powershell"` value no longer
        // deserialises. `Config::load_or_default` catches the failure
        // and falls back to defaults (PowerShell5) with a warning log,
        // so the user still gets a working terminal.
        let text = r#"
            [shell]
            kind = "powershell"
        "#;
        assert!(toml::from_str::<Config>(text).is_err());
    }

    #[test]
    fn theme_palette_reads_16_hex_entries() {
        let mut palette = String::from("palette = [");
        for i in 0..16 {
            palette.push_str(&format!(r##""#{:02x}0000","##, i * 16));
        }
        palette.push(']');
        let text = format!("[theme]\n{}\n", palette);
        let parsed: Config = toml::from_str(&text).unwrap();
        assert_eq!(parsed.theme.palette[0], RgbColor(0x00, 0x00, 0x00));
        assert_eq!(parsed.theme.palette[15], RgbColor(0xf0, 0x00, 0x00));
    }

    #[test]
    fn theme_selection_bg_defaults_and_overrides_from_toml() {
        let default = ThemeConfig::default();
        assert_eq!(default.selection_bg, RgbColor(58, 91, 143));
        let text = r##"
            [theme]
            selection_bg = "#123456"
        "##;
        let parsed: Config = toml::from_str(text).unwrap();
        assert_eq!(parsed.theme.selection_bg, RgbColor(0x12, 0x34, 0x56));
    }

    #[test]
    fn cursor_style_from_serde_maps_to_terminal_enum() {
        assert!(matches!(
            CursorStyle::from(SerdeCursorStyle::Bar),
            CursorStyle::Bar
        ));
        assert!(matches!(
            CursorStyle::from(SerdeCursorStyle::Underscore),
            CursorStyle::Underscore
        ));
        assert!(matches!(
            CursorStyle::from(SerdeCursorStyle::Block),
            CursorStyle::Block
        ));
    }

    #[test]
    fn grid_config_defaults_to_80_by_24() {
        let cfg = Config::default();
        assert_eq!(cfg.grid.cols, 80);
        assert_eq!(cfg.grid.rows, 24);
    }

    #[test]
    fn grid_config_parses_from_toml() {
        let text = r#"
            [grid]
            cols = 120
            rows = 40
        "#;
        let parsed: Config = toml::from_str(text).unwrap();
        assert_eq!(parsed.grid.cols, 120);
        assert_eq!(parsed.grid.rows, 40);
    }
}
