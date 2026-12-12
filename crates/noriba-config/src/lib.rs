//! User-facing configuration for noriba.
//!
//! Loads `<config_dir>/noriba/config.toml` (`%APPDATA%\noriba` on Windows, `~/Library/Application Support/noriba` on macOS) at startup, falls back to sensible
//! defaults when the file is missing or malformed, and lets the GUI layer
//! layer CLI flags on top before the config reaches the rest of the app.
//!
//! The intent is a single source of truth: every runtime knob (font, shell,
//! cursor default, scrollback size, theme palette) is captured here so the
//! renderer and terminal can be built from one struct instead of ad-hoc
//! constructor arguments.
//!
//! ## Error policy
//! `Config::load_or_default` never fails — a missing file is silent, a
//! read / parse / schema mismatch is logged via `tracing::warn!` and the
//! caller receives defaults. A broken config file must never keep a user
//! from a working terminal.

mod cli;
mod color;
pub mod crash_report;
mod loader;
mod schema;
pub mod workspace;
pub mod workspace_io;

pub mod appearance;
pub mod browser;
pub mod color_scheme;
pub mod network;
pub mod passcode_policy;
pub mod paths;
pub mod settings;
pub mod settings_io;

pub use appearance::{AppTheme, AppearanceSettings, ConcreteThemeMode, ThemeConcept, ThemeMode};
pub use browser::{BrowserSettings, OpenLinksIn};
pub use cli::CliOverrides;
pub use color::RgbColor;
pub use color_scheme::{ColorSchemePreset, builtin_color_schemes, find_color_scheme};
pub use loader::default_path;
pub use schema::{
    CURRENT_SCHEMA_VERSION, Config, CursorConfig, FontConfig, GridConfig, ScrollbackConfig,
    SerdeCursorStyle, ShellConfig, ShellKind, ThemeConfig,
};
pub use settings::{
    BellStyle, CursorSettings, FontSettings, KeyboardSettings, OptionAsMeta, TerminalSettings,
    default_font_family,
};
