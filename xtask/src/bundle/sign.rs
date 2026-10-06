//! Builds the `.app` directory, signs it and verifies the signature
//! (spec §1.2 steps 3-7). `cargo build` is not run here, so tests can
//! assemble a bundle around a small stand-in executable.

#[cfg(target_os = "macos")]
use std::path::Path;

#[cfg(target_os = "macos")]
use crate::exec::{Cmd, run};

/// Whether `codesign -d --verbose=2` output shows the hardened runtime
/// (`flags=0x10002(adhoc,runtime)`).
pub fn codesign_flags_have_runtime(display: &str) -> bool {
    display.lines().any(|line| {
        line.split_whitespace()
            .find_map(|w| w.strip_prefix("flags="))
            .and_then(|f| f.split_once('('))
            .is_some_and(|(_, names)| {
                names
                    .trim_end_matches(')')
                    .split(',')
                    .any(|n| n == "runtime")
            })
    })
}

/// Run a short external tool; a non-zero exit is an error carrying its
/// output (stdout and stderr are combined by `exec::run`).
#[cfg(target_os = "macos")]
pub fn tool(cmd: Cmd) -> Result<String, String> {
    let shown = cmd.display();
    let out = run(&cmd.timeout(std::time::Duration::from_secs(120)))
        .map_err(|e| format!("{shown}: {e}"))?;
    if out.exit.success() {
        Ok(out.text)
    } else {
        Err(format!("{shown} failed ({:?}):\n{}", out.exit, out.text))
    }
}

#[cfg(target_os = "macos")]
pub struct AssembleInput<'a> {
    pub binary: &'a Path,
    pub icon_png: &'a Path,
    pub version: &'a str,
    pub identity: &'a str,
}

/// Create `app` (which must not exist), sign it with the hardened runtime
/// and verify the signature.
#[cfg(target_os = "macos")]
pub fn assemble(input: &AssembleInput, app: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    if app.exists() {
        return Err(format!("{} already exists", app.display()));
    }
    let io = |what: &str, e: std::io::Error| format!("{what}: {e}");
    let macos = app.join("Contents").join("MacOS");
    let resources = app.join("Contents").join("Resources");
    std::fs::create_dir_all(&macos).map_err(|e| io("create Contents/MacOS", e))?;
    std::fs::create_dir_all(&resources).map_err(|e| io("create Contents/Resources", e))?;

    let exe = macos.join("noriba");
    std::fs::copy(input.binary, &exe).map_err(|e| io("copy the executable", e))?;
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| io("chmod the executable", e))?;

    let plist = super::plist::info_plist(&super::plist::bundle_version(input.version));
    std::fs::write(app.join("Contents").join("Info.plist"), plist)
        .map_err(|e| io("write Info.plist", e))?;

    let work = tempfile::tempdir().map_err(|e| io("create the iconset dir", e))?;
    super::icon::make_icns(input.icon_png, &resources.join("noriba.icns"), work.path())?;

    tool(
        Cmd::new("codesign")
            .args(["--force", "--sign", input.identity, "--options", "runtime"])
            .arg(app.to_string_lossy()),
    )?;
    verify(app)
}

/// Whether the signature carries any entitlements (spec §1.4: none).
/// Uses the XML form; the default output format has no `<key>` markers.
#[cfg(target_os = "macos")]
pub fn has_entitlements(app: &Path) -> Result<bool, String> {
    let out = tool(
        Cmd::new("codesign")
            .args(["-d", "--entitlements", "-", "--xml"])
            .arg(app.to_string_lossy()),
    )?;
    Ok(out.contains("<key>"))
}

/// `codesign --verify --strict` passes and the hardened runtime is on.
#[cfg(target_os = "macos")]
pub fn verify(app: &Path) -> Result<(), String> {
    tool(
        Cmd::new("codesign")
            .args(["--verify", "--strict"])
            .arg(app.to_string_lossy()),
    )?;
    let display = tool(
        Cmd::new("codesign")
            .args(["-d", "--verbose=2"])
            .arg(app.to_string_lossy()),
    )?;
    if !codesign_flags_have_runtime(&display) {
        return Err(format!(
            "{} is signed without the hardened runtime:\n{display}",
            app.display()
        ));
    }
    if has_entitlements(app)? {
        return Err(format!("{} is signed with entitlements", app.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_flag_is_read_from_codesign_display_output() {
        let adhoc = "Identifier=rocks.tably.noriba\nCodeDirectory v=20500 size=264 flags=0x10002(adhoc,runtime) hashes=2+3 location=embedded\n";
        assert!(codesign_flags_have_runtime(adhoc));
        let plain =
            "CodeDirectory v=20400 size=264 flags=0x2(adhoc) hashes=2+3 location=embedded\n";
        assert!(!codesign_flags_have_runtime(plain));
        assert!(!codesign_flags_have_runtime("no such line"));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn assemble_builds_a_signed_hardened_bundle() {
        // A space in the path proves nothing goes through a shell.
        let dir = tempfile::Builder::new()
            .prefix("noriba bundle ")
            .tempdir()
            .unwrap();
        let app = dir.path().join("out dir").join("noriba.app");
        std::fs::create_dir_all(app.parent().unwrap()).unwrap();
        let icon = crate::repo_root().join("crates/noriba-gui/assets/noriba-1024.png");
        // Any Mach-O works as the stand-in; codesign replaces Apple's signature.
        let input = AssembleInput {
            binary: std::path::Path::new("/usr/bin/true"),
            icon_png: &icon,
            version: "0.4.24",
            identity: "-",
        };
        assemble(&input, &app).unwrap();

        let exe = app.join("Contents/MacOS/noriba");
        assert!(exe.is_file());
        use std::os::unix::fs::PermissionsExt;
        assert_ne!(
            std::fs::metadata(&exe).unwrap().permissions().mode() & 0o111,
            0
        );
        assert!(app.join("Contents/Resources/noriba.icns").is_file());
        let plist = std::fs::read_to_string(app.join("Contents/Info.plist")).unwrap();
        assert!(plist.contains("<string>rocks.tably.noriba</string>"));
        verify(&app).unwrap();
        let display = tool(
            Cmd::new("codesign")
                .args(["-d", "--verbose=2"])
                .arg(app.to_string_lossy()),
        )
        .unwrap();
        assert!(
            display.contains("Identifier=rocks.tably.noriba"),
            "{display}"
        );
        assert!(codesign_flags_have_runtime(&display), "{display}");
        // No entitlements are attached (spec §1.4).
        assert!(!has_entitlements(&app).unwrap());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn entitlement_check_detects_an_entitled_bundle() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("noriba.app");
        let icon = crate::repo_root().join("crates/noriba-gui/assets/noriba-1024.png");
        let input = AssembleInput {
            binary: std::path::Path::new("/usr/bin/true"),
            icon_png: &icon,
            version: "0.4.24",
            identity: "-",
        };
        assemble(&input, &app).unwrap();
        assert!(!has_entitlements(&app).unwrap());

        let plist = dir.path().join("ents.plist");
        std::fs::write(
            &plist,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
             <key>com.apple.security.get-task-allow</key><true/></dict></plist>\n",
        )
        .unwrap();
        tool(
            Cmd::new("codesign")
                .args([
                    "--force",
                    "--sign",
                    "-",
                    "--options",
                    "runtime",
                    "--entitlements",
                ])
                .arg(plist.to_string_lossy())
                .arg(app.to_string_lossy()),
        )
        .unwrap();
        // The check must be able to fail, and verify must reject it.
        assert!(has_entitlements(&app).unwrap());
        assert!(verify(&app).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn assemble_refuses_an_existing_destination() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("noriba.app");
        std::fs::create_dir_all(&app).unwrap();
        let icon = crate::repo_root().join("crates/noriba-gui/assets/noriba-1024.png");
        let input = AssembleInput {
            binary: std::path::Path::new("/usr/bin/true"),
            icon_png: &icon,
            version: "0.4.24",
            identity: "-",
        };
        assert!(assemble(&input, &app).is_err());
    }
}
