//! `cargo xtask bundle` (v0.5.0-mac.6): builds `target/bundle/noriba.app`
//! and optionally installs it to `/Applications`. See
//! docs/superpowers/specs/2026-10-06-noriba-v0.5.0-mac.6-app-bundle-design.md.

pub mod icon;
pub mod install;
pub mod msix;
pub mod plist;
pub mod sign;

use std::path::Path;

pub const BUNDLE_DIR: &str = "target/bundle";
pub const APP_NAME: &str = "noriba.app";
pub const TMP_NAME: &str = ".noriba.app.tmp";
pub const IDENTITY_ENV: &str = "NORIBA_CODESIGN_IDENTITY";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleOptions {
    pub install: bool,
    pub sign: Option<String>,
}

pub fn parse_bundle_options(args: &[String]) -> Result<BundleOptions, String> {
    let mut opts = BundleOptions {
        install: false,
        sign: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--install" => opts.install = true,
            "--sign" => opts.sign = Some(it.next().ok_or("--sign needs an identity")?.clone()),
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    Ok(opts)
}

/// `--sign`, then `NORIBA_CODESIGN_IDENTITY`, then ad-hoc (`-`); a blank
/// value counts as not given.
pub fn resolve_identity(flag: Option<&str>, env: Option<&str>) -> String {
    [flag, env]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or("-")
        .to_string()
}

/// Rebuilding would delete a bundle that is running from `target/bundle`.
pub fn target_app_blocked(running: bool) -> Option<String> {
    running
        .then(|| format!("noriba is running from {BUNDLE_DIR}/{APP_NAME}; quit it and run again"))
}

#[cfg(not(target_os = "macos"))]
pub fn bundle(_root: &Path, _opts: &BundleOptions) -> Result<u8, String> {
    Err("cargo xtask bundle is macOS only".to_string())
}

#[cfg(target_os = "macos")]
pub fn bundle(root: &Path, opts: &BundleOptions) -> Result<u8, String> {
    match build_bundle(root, opts) {
        Ok(app) => {
            println!("bundle: {}", app.display());
            if opts.install {
                return Ok(install::install(&app));
            }
            Ok(0)
        }
        Err(msg) => {
            eprintln!("bundle: {msg}");
            Ok(1)
        }
    }
}

/// The signed `noriba-cli` inside `app` runs (`--version` exits 0), so a
/// bundle whose CLI the hardened runtime would kill is never installed.
#[cfg(target_os = "macos")]
fn cli_runs(app: &Path) -> Result<(), String> {
    sign::tool(crate::exec::Cmd::new(sign::cli_path(app)).arg("--version")).map(|_| ())
}

#[cfg(target_os = "macos")]
fn build_bundle(root: &Path, opts: &BundleOptions) -> Result<std::path::PathBuf, String> {
    let dir = root.join(BUNDLE_DIR);
    let app = dir.join(APP_NAME);
    let running = install::is_running_from(&app.join("Contents/MacOS/noriba")).map_err(|e| {
        format!(
            "cannot tell whether noriba is running from {}: {e}",
            app.display()
        )
    })?;
    if let Some(msg) = target_app_blocked(running) {
        return Err(msg);
    }
    let version = plist::read_gui_version(root)?;
    let identity = resolve_identity(
        opts.sign.as_deref(),
        std::env::var(IDENTITY_ENV).ok().as_deref(),
    );

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = std::process::Command::new(cargo)
        .args(["build", "--release", "-p", "noriba-gui", "--target-dir"])
        .arg(root.join("target"))
        .current_dir(root)
        .status()
        .map_err(|e| format!("cargo build: {e}"))?;
    if !status.success() {
        return Err(format!("cargo build failed ({status})"));
    }

    let tmp = dir.join(TMP_NAME);
    install::remove_path(&tmp).map_err(|e| format!("remove {}: {e}", tmp.display()))?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    let binary = root.join("target/release/noriba");
    let cli_binary = root.join("target/release").join(sign::CLI_NAME);
    let icon = root.join("crates/noriba-gui/assets/noriba-1024.png");
    let input = sign::AssembleInput {
        binary: &binary,
        cli_binary: &cli_binary,
        icon_png: &icon,
        version: &version,
        identity: &identity,
    };
    if let Err(e) = sign::assemble(&input, &tmp).and_then(|()| cli_runs(&tmp)) {
        let _ = install::remove_path(&tmp);
        return Err(e);
    }
    install::remove_path(&app).map_err(|e| format!("remove {}: {e}", app.display()))?;
    std::fs::rename(&tmp, &app).map_err(|e| format!("rename to {}: {e}", app.display()))?;
    println!(
        "bundle: signed with {}",
        if identity == "-" { "ad-hoc" } else { &identity }
    );
    Ok(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn options_parse_install_and_sign() {
        let o = parse_bundle_options(&s(&["--install", "--sign", "noriba Local"])).unwrap();
        assert!(o.install);
        assert_eq!(o.sign.as_deref(), Some("noriba Local"));
        let o = parse_bundle_options(&[]).unwrap();
        assert!(!o.install);
        assert_eq!(o.sign, None);
    }

    #[test]
    fn options_reject_unknown_and_missing_values() {
        assert!(parse_bundle_options(&s(&["--frobnicate"])).is_err());
        assert!(parse_bundle_options(&s(&["--sign"])).is_err());
    }

    #[test]
    fn identity_prefers_flag_then_env_then_ad_hoc() {
        assert_eq!(resolve_identity(Some("A"), Some("B")), "A");
        assert_eq!(resolve_identity(None, Some("B")), "B");
        assert_eq!(resolve_identity(None, None), "-");
    }

    #[test]
    fn empty_identity_falls_back_to_ad_hoc() {
        assert_eq!(resolve_identity(Some(""), None), "-");
        assert_eq!(resolve_identity(None, Some("  ")), "-");
        assert_eq!(resolve_identity(Some(""), Some("B")), "B");
    }

    #[test]
    fn bundle_refuses_when_target_app_is_running() {
        assert!(target_app_blocked(true).unwrap().contains("quit it"));
        assert_eq!(target_app_blocked(false), None);
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn bundle_is_macos_only_elsewhere() {
        let err = bundle(
            &crate::repo_root(),
            &BundleOptions {
                install: false,
                sign: None,
            },
        )
        .unwrap_err();
        assert!(err.contains("macOS only"), "{err}");
    }
}
