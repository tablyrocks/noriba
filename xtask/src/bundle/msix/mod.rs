//! MSIX packaging pieces of `cargo xtask bundle` (#399).

pub mod cert;
pub mod install;
pub mod manifest;
pub mod sdk;

#[cfg(any(windows, test))]
use std::path::{Path, PathBuf};

#[cfg(any(windows, test))]
use super::BUNDLE_DIR;
#[cfg(windows)]
use super::{BundleOptions, legal, plist};
#[cfg(windows)]
use crate::exec::{Cmd, run};

/// Name of the signing certificate's public half next to the package.
#[cfg(windows)]
const CER_NAME: &str = "noriba-msix-signing.cer";

/// Refuse `--install` while the package runs or its certificate is untrusted.
/// Running is checked first: `Add-AppxPackage` fails on a running package
/// whatever the trust (spec 5.1 step 10).
pub fn install_gate(running: bool, trusted: bool, trust_cmd: &str) -> Result<(), String> {
    if running {
        return Err("noriba (MSIX) is running; quit noriba and run again".to_string());
    }
    if !trusted {
        return Err(format!(
            "the signing certificate is not trusted on this PC; run this in an administrator PowerShell, then run again:\n  {trust_cmd}"
        ));
    }
    Ok(())
}

/// `BUNDLE_DIR` under `root`, joined component by component so every path the
/// driver prints has the host's separator and no mixed `target/bundle` style.
#[cfg(any(windows, test))]
fn bundle_dir(root: &Path) -> PathBuf {
    BUNDLE_DIR
        .split('/')
        .fold(root.to_path_buf(), |dir, part| dir.join(part))
}

/// What a plain `bundle` prints when the certificate is not trusted: the reason
/// and the command. With `--install` it is `None`, because `install_gate`
/// refuses with the same command and printing it here too would show it twice.
#[cfg(any(windows, test))]
fn untrusted_notice(trusted: bool, install: bool, trust_cmd: &str) -> Option<String> {
    if trusted || install {
        return None;
    }
    Some(format!(
        "bundle: the signing certificate is not trusted on this PC; to trust it, run this in an administrator PowerShell:\n  {trust_cmd}"
    ))
}

/// `0.14.0.0` becomes `noriba-0.14.0-x64.msix`.
pub fn msix_file_name(version4: &str) -> String {
    let parts: Vec<&str> = version4.split('.').collect();
    let version = if parts.len() == 4 {
        parts[..3].join(".")
    } else {
        version4.to_string()
    };
    format!("noriba-{version}-x64.msix")
}

/// Run an SDK tool; a failure carries its output.
#[cfg(windows)]
fn tool(cmd: Cmd) -> Result<(), String> {
    let out = run(&cmd).map_err(|e| format!("{}: {e}", cmd.program.display()))?;
    if out.exit.success() {
        Ok(())
    } else {
        Err(format!(
            "{} failed ({:?}): {}",
            cmd.program.display(),
            out.exit,
            out.text.trim()
        ))
    }
}

/// Spec 5.1 step 5: a fresh layout with both exes, the logos, the legal files
/// (#363) and the manifest.
#[cfg(windows)]
fn build_layout(root: &Path, layout: &Path, version4: &str, publisher: &str) -> Result<(), String> {
    if layout.exists() {
        std::fs::remove_dir_all(layout).map_err(|e| format!("remove {}: {e}", layout.display()))?;
    }
    let assets = layout.join("Assets");
    std::fs::create_dir_all(&assets).map_err(|e| format!("create {}: {e}", assets.display()))?;
    let release = root.join("target").join("release");
    for exe in ["noriba.exe", "noriba-cli.exe"] {
        let from = release.join(exe);
        std::fs::copy(&from, layout.join(exe))
            .map_err(|e| format!("copy {}: {e}", from.display()))?;
    }
    legal::copy_legal_files(root, layout)?;
    let logos = root.join("crates/noriba-gui/assets/msix");
    let entries = std::fs::read_dir(&logos).map_err(|e| format!("{}: {e}", logos.display()))?;
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("png"))
        {
            std::fs::copy(&path, assets.join(entry.file_name()))
                .map_err(|e| format!("copy {}: {e}", path.display()))?;
        }
    }
    let manifest = manifest::appx_manifest(&manifest::ManifestInput {
        version: version4,
        publisher,
    });
    let target = layout.join("AppxManifest.xml");
    std::fs::write(&target, manifest).map_err(|e| format!("write {}: {e}", target.display()))
}

#[cfg(windows)]
pub fn bundle(root: &Path, opts: &BundleOptions) -> Result<u8, String> {
    match build_msix(root, opts) {
        Ok(code) => Ok(code),
        Err(msg) => {
            eprintln!("bundle: {msg}");
            Ok(1)
        }
    }
}

/// Spec 5.1 steps 1-10 in order; the first failing step ends the run.
#[cfg(windows)]
fn build_msix(root: &Path, opts: &BundleOptions) -> Result<u8, String> {
    // 1. The Windows SDK tools.
    let sdk = sdk::find_sdk()?;
    // Stale notices stop the run before anything is built (#363).
    legal::require_fresh_notices(root)?;
    // 2. The four-part version.
    let version4 = manifest::msix_version(&plist::read_gui_version(root)?)?;
    // 3. The release build (noriba.exe and noriba-cli.exe).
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
    // 4. The signing certificate (spec 5.4).
    let cert = cert::resolve(opts.sign.as_deref())?;
    // 5. The layout.
    let dir = bundle_dir(root);
    let layout = dir.join("msix");
    std::fs::create_dir_all(&dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
    build_layout(root, &layout, &version4, &cert.subject)?;
    // 6. Pack.
    let msix: PathBuf = dir.join(msix_file_name(&version4));
    tool(
        Cmd::new(&sdk.makeappx)
            .args(["pack", "/o", "/d"])
            .arg(layout.display().to_string())
            .arg("/p")
            .arg(msix.display().to_string()),
    )?;
    // 7. Sign with the certificate in CurrentUser\My.
    tool(
        Cmd::new(&sdk.signtool)
            .args(["sign", "/fd", "SHA256", "/sha1"])
            .arg(&cert.thumbprint)
            .args(["/s", "My"])
            .arg(msix.display().to_string()),
    )?;
    // 8. Export the public certificate only.
    let cer = dir.join(CER_NAME);
    cert::export_cer(&cert, &cer)?;
    // 9. Is it trusted for sideloading?
    let trusted = cert::is_trusted(&cert)?;
    let trust_cmd = cert::trust_command(&cer);
    println!("bundle: {}", msix.display());
    if let Some(notice) = untrusted_notice(trusted, opts.install, &trust_cmd) {
        println!("{notice}");
    }
    // 10. Sideload on request.
    if opts.install {
        let running = install::package_running()
            .map_err(|e| format!("cannot tell whether noriba (MSIX) is running: {e}"))?;
        install_gate(running, trusted, &trust_cmd)?;
        install::add_package(&msix)?;
        println!("bundle: installed {}", manifest::IDENTITY_NAME);
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_is_refused_while_the_package_runs() {
        let e = install_gate(true, true, "cmd").unwrap_err();
        assert!(e.contains("quit noriba"), "{e}");
    }

    #[test]
    fn install_is_refused_until_the_certificate_is_trusted() {
        let e = install_gate(false, false, "Import-Certificate ...").unwrap_err();
        assert!(e.contains("Import-Certificate ..."), "{e}");
    }

    #[test]
    fn install_goes_ahead_when_stopped_and_trusted() {
        assert!(install_gate(false, true, "x").is_ok());
    }

    #[test]
    fn running_is_checked_before_trust() {
        let e = install_gate(true, false, "cmd").unwrap_err();
        assert!(e.contains("quit noriba"), "{e}");
    }

    /// A plain `bundle` prints the trust command; with `--install` the
    /// `install_gate` error carries it, so printing it earlier would show it twice.
    #[test]
    fn the_trust_command_is_printed_once() {
        let plain = untrusted_notice(false, false, "TRUST-CMD").unwrap();
        assert_eq!(plain.matches("TRUST-CMD").count(), 1, "{plain}");
        assert!(plain.contains("not trusted"), "{plain}");
        assert_eq!(untrusted_notice(false, true, "TRUST-CMD"), None);
        assert_eq!(untrusted_notice(true, false, "TRUST-CMD"), None);
        assert_eq!(untrusted_notice(true, true, "TRUST-CMD"), None);
        let gate = install_gate(false, false, "TRUST-CMD").unwrap_err();
        assert_eq!(gate.matches("TRUST-CMD").count(), 1, "{gate}");
    }

    /// The layout root, beside noriba.exe, gets the legal files (#363).
    #[cfg(windows)]
    #[test]
    fn the_layout_ships_the_legal_files_beside_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let release = root.join("target").join("release");
        std::fs::create_dir_all(&release).unwrap();
        for exe in ["noriba.exe", "noriba-cli.exe"] {
            std::fs::write(release.join(exe), exe).unwrap();
        }
        std::fs::create_dir_all(root.join("crates/noriba-gui/assets/msix")).unwrap();
        for name in crate::bundle::legal::LEGAL_FILES {
            std::fs::write(root.join(name), name).unwrap();
        }
        let layout = root.join("layout");
        build_layout(root, &layout, "1.2.3.0", "CN=test").unwrap();
        assert!(layout.join("noriba.exe").is_file());
        for name in crate::bundle::legal::LEGAL_FILES {
            let shipped = std::fs::read_to_string(layout.join(name)).unwrap_or_default();
            assert_eq!(shipped, name, "{name}");
        }
    }

    /// The paths the driver prints share the host's separator.
    #[test]
    fn the_bundle_dir_uses_one_separator_style() {
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            bundle_dir(Path::new("ROOT")).display().to_string(),
            format!("ROOT{sep}target{sep}bundle")
        );
    }

    #[test]
    fn file_name_drops_the_fourth_part() {
        assert_eq!(msix_file_name("0.14.0.0"), "noriba-0.14.0-x64.msix");
    }
}
