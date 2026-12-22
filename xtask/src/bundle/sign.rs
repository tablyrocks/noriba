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
/// File name of the viewer CLI next to the GUI in `Contents/MacOS`
/// (spec §6.1: the GUI adds its own folder to the shells' `PATH`).
pub const CLI_NAME: &str = "noriba-cli";

#[cfg(target_os = "macos")]
/// Code-signing identifier of the bundled CLI (a bare Mach-O has no
/// Info.plist, so codesign would otherwise use the file name).
pub const CLI_IDENTIFIER: &str = "rocks.tably.noriba-cli";

#[cfg(target_os = "macos")]
pub struct AssembleInput<'a> {
    pub binary: &'a Path,
    pub cli_binary: &'a Path,
    pub icon_png: &'a Path,
    pub version: &'a str,
    pub identity: &'a str,
    /// The repository root, which holds the legal files (#363).
    pub legal_root: &'a Path,
}

/// Create `app` (which must not exist), sign it with the hardened runtime
/// and verify the signature.
#[cfg(target_os = "macos")]
pub fn assemble(input: &AssembleInput, app: &Path) -> Result<(), String> {
    lay_out(input, app)?;

    // No `--deep` (mac.6): the nested CLI is signed first, then the app,
    // whose seal covers the already-signed CLI.
    tool(
        Cmd::new("codesign")
            .args(["--force", "--sign", input.identity, "--options", "runtime"])
            .args(["--identifier", CLI_IDENTIFIER])
            .arg(cli_path(app).to_string_lossy()),
    )?;
    tool(
        Cmd::new("codesign")
            .args(["--force", "--sign", input.identity, "--options", "runtime"])
            .arg(app.to_string_lossy()),
    )?;
    verify(app)
}

/// Everything `app` holds before it is signed, so the signature covers it.
#[cfg(target_os = "macos")]
fn lay_out(input: &AssembleInput, app: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    if app.exists() {
        return Err(format!("{} already exists", app.display()));
    }
    let io = |what: &str, e: std::io::Error| format!("{what}: {e}");
    let macos = app.join("Contents").join("MacOS");
    let resources = app.join("Contents").join("Resources");
    std::fs::create_dir_all(&macos).map_err(|e| io("create Contents/MacOS", e))?;
    std::fs::create_dir_all(&resources).map_err(|e| io("create Contents/Resources", e))?;

    for (from, name) in [(input.binary, "noriba"), (input.cli_binary, CLI_NAME)] {
        let exe = macos.join(name);
        std::fs::copy(from, &exe).map_err(|e| io(&format!("copy {name}"), e))?;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| io(&format!("chmod {name}"), e))?;
    }

    let plist = super::plist::info_plist(&super::plist::bundle_version(input.version));
    std::fs::write(app.join("Contents").join("Info.plist"), plist)
        .map_err(|e| io("write Info.plist", e))?;
    super::legal::copy_legal_files(input.legal_root, &resources)?;

    let work = tempfile::tempdir().map_err(|e| io("create the iconset dir", e))?;
    super::icon::make_icns(input.icon_png, &resources.join("noriba.icns"), work.path())
}

/// `Contents/MacOS/noriba-cli` inside `app`.
#[cfg(target_os = "macos")]
pub fn cli_path(app: &Path) -> std::path::PathBuf {
    app.join("Contents").join("MacOS").join(CLI_NAME)
}

/// Whether the signature of `code` (the app or a bare executable) carries
/// any entitlements (spec §1.4: none). Uses the XML form; the default
/// output format has no `<key>` markers.
#[cfg(target_os = "macos")]
pub fn has_entitlements(code: &Path) -> Result<bool, String> {
    let out = tool(
        Cmd::new("codesign")
            .args(["-d", "--entitlements", "-", "--xml"])
            .arg(code.to_string_lossy()),
    )?;
    Ok(out.contains("<key>"))
}

/// `codesign --verify --strict` passes for the app (which also checks the
/// nested CLI), and both the app and its CLI have the hardened runtime and
/// no entitlements.
#[cfg(target_os = "macos")]
pub fn verify(app: &Path) -> Result<(), String> {
    tool(
        Cmd::new("codesign")
            .args(["--verify", "--strict"])
            .arg(app.to_string_lossy()),
    )?;
    for code in [app.to_path_buf(), cli_path(app)] {
        let display = tool(
            Cmd::new("codesign")
                .args(["-d", "--verbose=2"])
                .arg(code.to_string_lossy()),
        )?;
        if !codesign_flags_have_runtime(&display) {
            return Err(format!(
                "{} is signed without the hardened runtime:\n{display}",
                code.display()
            ));
        }
        if has_entitlements(&code)? {
            return Err(format!("{} is signed with entitlements", code.display()));
        }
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

    /// A runnable arm64 stand-in for `noriba-cli`, compiled into `dir`:
    /// prints a version line and exits 0 for `--version`, exits 3 for
    /// anything else. (A copied system binary is arm64e and is killed once
    /// re-signed ad-hoc, so it cannot stand in for a program that runs;
    /// `cc` is always present because Rust links with it on macOS.)
    #[cfg(target_os = "macos")]
    fn cli_stand_in(dir: &Path) -> std::path::PathBuf {
        let src = dir.join("cli.c");
        std::fs::write(
            &src,
            "#include <stdio.h>\n#include <string.h>\n\
             int main(int c, char **v) {\n\
             if (c == 2 && strcmp(v[1], \"--version\") == 0) { puts(\"noriba-cli stand-in\"); return 0; }\n\
             return 3; }\n",
        )
        .unwrap();
        let exe = dir.join("cli-stand-in");
        tool(
            Cmd::new("cc")
                .arg("-o")
                .arg(exe.to_string_lossy())
                .arg(src.to_string_lossy()),
        )
        .unwrap();
        exe
    }

    #[cfg(target_os = "macos")]
    fn icon() -> std::path::PathBuf {
        crate::repo_root().join("crates/noriba-gui/assets/noriba-1024.png")
    }

    // Any Mach-O works as the GUI stand-in (it is never run); codesign
    // replaces Apple's signature.
    #[cfg(target_os = "macos")]
    fn input<'a>(icon: &'a Path, cli: &'a Path) -> AssembleInput<'a> {
        AssembleInput {
            binary: Path::new("/usr/bin/true"),
            cli_binary: cli,
            icon_png: icon,
            version: "0.4.24",
            identity: "-",
            legal_root: Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap(),
        }
    }

    #[cfg(target_os = "macos")]
    fn display(code: &Path) -> String {
        tool(
            Cmd::new("codesign")
                .args(["-d", "--verbose=2"])
                .arg(code.to_string_lossy()),
        )
        .unwrap()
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
        let icon = icon();
        let cli = cli_stand_in(dir.path());
        assemble(&input(&icon, &cli), &app).unwrap();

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
        let shown = display(&app);
        assert!(shown.contains("Identifier=rocks.tably.noriba\n"), "{shown}");
        assert!(codesign_flags_have_runtime(&shown), "{shown}");
        // No entitlements are attached (spec §1.4).
        assert!(!has_entitlements(&app).unwrap());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn assemble_ships_a_signed_runnable_cli_next_to_the_app() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("noriba.app");
        let icon = icon();
        let cli = cli_stand_in(dir.path());
        assemble(&input(&icon, &cli), &app).unwrap();

        let bundled = cli_path(&app);
        assert_eq!(bundled, app.join("Contents/MacOS/noriba-cli"));
        // The CLI is its own signed code object: hardened runtime, its own
        // identifier, no entitlements; the app's strict verify covers it.
        let shown = display(&bundled);
        assert!(
            shown.contains(&format!("Identifier={CLI_IDENTIFIER}\n")),
            "{shown}"
        );
        assert!(codesign_flags_have_runtime(&shown), "{shown}");
        assert!(!has_entitlements(&bundled).unwrap());
        tool(
            Cmd::new("codesign")
                .args(["--verify", "--strict"])
                .arg(bundled.to_string_lossy()),
        )
        .unwrap();
        // It still runs under the hardened runtime after signing.
        let out = std::process::Command::new(&bundled)
            .arg("--version")
            .output()
            .unwrap();
        assert!(out.status.success(), "{:?}", out.status);
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "noriba-cli stand-in\n"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn verify_rejects_a_replaced_or_entitled_cli() {
        let dir = tempfile::tempdir().unwrap();
        let icon = icon();
        let cli = cli_stand_in(dir.path());

        // A CLI replaced after signing (the stand-in is only linker-signed)
        // breaks the app's seal: the strict `codesign --verify` rejects it.
        let app = dir.path().join("a").join("noriba.app");
        std::fs::create_dir_all(app.parent().unwrap()).unwrap();
        assemble(&input(&icon, &cli), &app).unwrap();
        std::fs::remove_file(cli_path(&app)).unwrap();
        std::fs::copy(&cli, cli_path(&app)).unwrap();
        let err = verify(&app).unwrap_err();
        assert!(
            err.starts_with("codesign --verify --strict") && err.contains(" failed ("),
            "rejected by the seal check: {err}"
        );

        // A CLI re-signed with entitlements (and the app re-sealed around
        // it) passes the strict verify but is still rejected.
        let app = dir.path().join("b").join("noriba.app");
        std::fs::create_dir_all(app.parent().unwrap()).unwrap();
        assemble(&input(&icon, &cli), &app).unwrap();
        let plist = dir.path().join("ents.plist");
        std::fs::write(&plist, ENTITLEMENTS).unwrap();
        sign_with_entitlements(&plist, &cli_path(&app));
        tool(
            Cmd::new("codesign")
                .args(["--force", "--sign", "-", "--options", "runtime"])
                .arg(app.to_string_lossy()),
        )
        .unwrap();
        assert!(has_entitlements(&cli_path(&app)).unwrap());
        assert!(!has_entitlements(&app).unwrap());
        assert_eq!(
            verify(&app).unwrap_err(),
            format!("{} is signed with entitlements", cli_path(&app).display()),
            "rejected by the entitlement check"
        );
    }

    #[cfg(target_os = "macos")]
    const ENTITLEMENTS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<plist version=\"1.0\"><dict>\
         <key>com.apple.security.get-task-allow</key><true/></dict></plist>\n";

    #[cfg(target_os = "macos")]
    fn sign_with_entitlements(plist: &Path, code: &Path) {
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
                .arg(code.to_string_lossy()),
        )
        .unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn entitlement_check_detects_an_entitled_bundle() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("noriba.app");
        let icon = icon();
        let cli = cli_stand_in(dir.path());
        assemble(&input(&icon, &cli), &app).unwrap();
        assert!(!has_entitlements(&app).unwrap());

        let plist = dir.path().join("ents.plist");
        std::fs::write(&plist, ENTITLEMENTS).unwrap();
        sign_with_entitlements(&plist, &app);
        // The check must be able to fail, and verify must reject it.
        assert!(has_entitlements(&app).unwrap());
        assert!(verify(&app).is_err());
    }

    /// Checked before signing: what is laid out is what the signature covers.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_unsigned_bundle_ships_the_legal_files_in_resources() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("noriba.app");
        let icon = icon();
        let input = input(&icon, Path::new("/usr/bin/true"));
        lay_out(&input, &app).unwrap();
        for name in crate::bundle::legal::LEGAL_FILES {
            assert_eq!(
                std::fs::read(app.join("Contents/Resources").join(name)).unwrap(),
                std::fs::read(input.legal_root.join(name)).unwrap(),
                "{name}"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn assemble_refuses_an_existing_destination() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path().join("noriba.app");
        std::fs::create_dir_all(&app).unwrap();
        let icon = icon();
        let cli = Path::new("/usr/bin/true");
        assert!(assemble(&input(&icon, cli), &app).is_err());
    }
}
