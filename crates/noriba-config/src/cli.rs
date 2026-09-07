use crate::schema::{Config, ShellKind};

/// CLI-supplied overrides. Each field is `None` when the user did not pass
/// the corresponding flag, so `apply_cli` can distinguish "not specified"
/// from "explicitly set to the default value".
#[derive(Debug, Clone, Default)]
pub struct CliOverrides {
    pub font_family: Option<String>,
    pub font_size: Option<f32>,
    pub shell_kind: Option<ShellKind>,
    /// Only meaningful when `shell_kind` is `Wsl`; the parser can supply it
    /// alongside any shell choice and `apply_cli` will store it, but the GUI
    /// layer only reaches for it when spawning WSL.
    pub distribution: Option<String>,
    pub cols: Option<u16>,
    pub rows: Option<u16>,
    pub zoom_factor: Option<f32>,
}

impl Config {
    /// Overlay CLI flags on top of the loaded config. Only fields the user
    /// explicitly passed are touched; everything else keeps whatever the
    /// config file (or default) already had.
    pub fn apply_cli(&mut self, cli: &CliOverrides) {
        if let Some(ref family) = cli.font_family {
            self.font.family = family.clone();
        }
        if let Some(size) = cli.font_size {
            self.font.size = size;
        }
        if let Some(kind) = cli.shell_kind {
            self.shell.kind = kind;
        }
        if let Some(ref d) = cli.distribution {
            self.shell.distribution = Some(d.clone());
        }
        if let Some(cols) = cli.cols {
            self.grid.cols = cols;
        }
        if let Some(rows) = cli.rows {
            self.grid.rows = rows;
        }
        if let Some(zoom) = cli.zoom_factor {
            self.zoom.factor = zoom;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_overrides_leave_config_unchanged() {
        let mut cfg = Config::default();
        let baseline = cfg.clone();
        cfg.apply_cli(&CliOverrides::default());
        assert_eq!(cfg, baseline);
    }

    #[test]
    fn font_family_override_replaces_the_family() {
        let mut cfg = Config::default();
        cfg.apply_cli(&CliOverrides {
            font_family: Some("JetBrains Mono".into()),
            ..CliOverrides::default()
        });
        assert_eq!(cfg.font.family, "JetBrains Mono");
        assert_eq!(cfg.font.size, 14.0); // untouched
    }

    #[test]
    fn font_size_override_replaces_the_size() {
        let mut cfg = Config::default();
        cfg.apply_cli(&CliOverrides {
            font_size: Some(20.0),
            ..CliOverrides::default()
        });
        assert_eq!(cfg.font.size, 20.0);
        assert_eq!(cfg.font.family, "Cascadia Mono"); // untouched
    }

    #[test]
    fn shell_kind_and_distribution_override_flow_through() {
        let mut cfg = Config::default();
        cfg.apply_cli(&CliOverrides {
            shell_kind: Some(ShellKind::Wsl),
            distribution: Some("Debian".into()),
            ..CliOverrides::default()
        });
        assert_eq!(cfg.shell.kind, ShellKind::Wsl);
        assert_eq!(cfg.shell.distribution.as_deref(), Some("Debian"));
    }

    #[test]
    fn cli_wins_over_config_file_values() {
        // Simulate a config file that set a non-default family, then a CLI
        // flag that overrides it — the CLI must take precedence.
        let mut cfg = Config::default();
        cfg.font.family = "From Config File".into();
        cfg.apply_cli(&CliOverrides {
            font_family: Some("From CLI".into()),
            ..CliOverrides::default()
        });
        assert_eq!(cfg.font.family, "From CLI");
    }

    #[test]
    fn distribution_override_alone_does_not_change_shell_kind() {
        // Passing --distribution without --shell should leave the shell kind
        // decision to the config file; only the distribution string moves.
        let mut cfg = Config::default();
        cfg.shell.kind = ShellKind::PowerShell5;
        cfg.apply_cli(&CliOverrides {
            distribution: Some("Ubuntu".into()),
            ..CliOverrides::default()
        });
        assert_eq!(cfg.shell.kind, ShellKind::PowerShell5);
        assert_eq!(cfg.shell.distribution.as_deref(), Some("Ubuntu"));
    }

    #[test]
    fn cols_and_rows_overrides_replace_grid() {
        let mut cfg = Config::default();
        cfg.apply_cli(&CliOverrides {
            cols: Some(120),
            rows: Some(40),
            ..CliOverrides::default()
        });
        assert_eq!(cfg.grid.cols, 120);
        assert_eq!(cfg.grid.rows, 40);
    }

    #[test]
    fn zoom_factor_override_replaces_zoom() {
        let mut cfg = Config::default();
        cfg.apply_cli(&CliOverrides {
            zoom_factor: Some(1.5),
            ..CliOverrides::default()
        });
        assert_eq!(cfg.zoom.factor, 1.5);
    }
}
