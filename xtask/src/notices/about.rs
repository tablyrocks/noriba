//! Runs the pinned cargo-about for the crates part of the notices, and writes or checks
//! `THIRD-PARTY-NOTICES.md`.

use std::io::ErrorKind;
use std::path::Path;

use crate::exec::{self, Cmd, Exit, Output};

use super::assets::{parse_assets, validate_assets};
use super::render::render;

/// Another version may format differently, which would break the byte comparison.
pub const CARGO_ABOUT_VERSION: &str = "0.9.3";

const ASSETS: &str = "xtask/notices/assets.toml";
const TEMPLATE: &str = "xtask/notices/about.hbs";
const NOTICES: &str = "THIRD-PARTY-NOTICES.md";

/// cargo-about builds its binary only with the `cli` feature.
fn install_about() -> String {
    format!("cargo install --locked cargo-about@{CARGO_ABOUT_VERSION} --features cli")
}

fn missing_tool() -> String {
    format!(
        "cargo-about is not installed: run `{}` and `cargo install --locked cargo-deny`",
        install_about()
    )
}

/// Accept exactly the pinned version in the output of `cargo about --version`.
pub fn check_about_version(version_output: &str) -> Result<(), String> {
    let found = version_output.trim();
    if found == format!("cargo-about {CARGO_ABOUT_VERSION}") {
        return Ok(());
    }
    Err(format!(
        "cargo-about {CARGO_ABOUT_VERSION} is required, found {found:?}: run `{}`",
        install_about()
    ))
}

/// Whether that run shows cargo-about is not installed (a wrong version is installed).
fn is_missing(result: &std::io::Result<Output>) -> bool {
    match result {
        Err(e) => e.kind() == ErrorKind::NotFound,
        Ok(out) => !out.exit.success() && out.text.contains("no such command"),
    }
}

/// Judge the run of `cargo about --version`; cargo itself reports a missing subcommand.
fn check_version_run(result: std::io::Result<Output>) -> Result<(), String> {
    if is_missing(&result) {
        return Err(missing_tool());
    }
    match result {
        Err(e) => Err(format!("cargo about --version: {e}")),
        Ok(out) if out.exit.success() => check_about_version(&out.text),
        Ok(out) => Err(format!("cargo about --version failed: {}", out.text.trim())),
    }
}

/// Judge the run of `cargo about generate`. A clarification that no longer matches its
/// file only logs a warning: cargo-about then uses the canonical text and exits 0.
fn check_generate_run(out: &Output) -> Result<(), String> {
    let text = out.text.trim();
    match out.exit {
        Exit::TimedOut => Err(format!("cargo about generate timed out:\n{text}")),
        _ if !out.exit.success() => Err(format!("cargo about generate failed:\n{text}")),
        // The level names are wrapped in colour codes, so match the bare words.
        _ if text.contains("WARN") || text.contains("ERROR") => Err(format!(
            "cargo about generate logged a problem; a clarification in about.toml may need \
             updating:\n{text}"
        )),
        _ => Ok(()),
    }
}

fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())
}

fn about_cmd(root: &Path) -> Cmd {
    Cmd::new(cargo()).arg("about").cwd(root)
}

/// Whether cargo-about is installed, in whatever version.
pub fn about_available(root: &Path) -> bool {
    !is_missing(&exec::run(&about_cmd(root).arg("--version")))
}

/// The crates part of the notices, from the dependencies of `noriba-gui`.
fn crates_part(root: &Path) -> Result<String, String> {
    let about = || about_cmd(root);
    check_version_run(exec::run(&about().arg("--version")))?;
    // The runner merges stderr into stdout, so the document goes through a file to
    // keep warnings out of it.
    let dir = tempfile::tempdir().map_err(|e| format!("temporary folder: {e}"))?;
    let file = dir.path().join("crates.md");
    let cmd = about()
        .args(["generate", "--locked", "--fail"])
        // cargo-about looks for its config beside the manifest, not in `root`.
        .args(["--config", "about.toml"])
        .args(["--manifest-path", "crates/noriba-gui/Cargo.toml"])
        .arg("--output-file")
        .arg(file.to_string_lossy())
        .arg(TEMPLATE);
    let out = exec::run(&cmd).map_err(|e| format!("cargo about generate: {e}"))?;
    check_generate_run(&out)?;
    std::fs::read_to_string(&file).map_err(|e| format!("cargo about output: {e}"))
}

/// Add the validated bundled assets under `root` to the crates part.
fn assemble(crates_part: &str, root: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(root.join(ASSETS)).map_err(|e| format!("{ASSETS}: {e}"))?;
    let list = parse_assets(&text)?;
    let problems = validate_assets(&list, root);
    if !problems.is_empty() {
        return Err(format!("{ASSETS}:\n{}", problems.join("\n")));
    }
    render(crates_part, &list, root)
}

/// The full notices text.
pub fn generate(root: &Path) -> Result<String, String> {
    assemble(&crates_part(root)?, root)
}

fn compare(expected: &str, actual: Option<&[u8]>) -> Result<(), String> {
    let state = match actual {
        Some(bytes) if bytes == expected.as_bytes() => return Ok(()),
        Some(_) => "out of date",
        None => "missing",
    };
    Err(format!(
        "{NOTICES} is {state}: run `cargo xtask notices` and commit it"
    ))
}

/// Fail unless the committed notices equal what would be generated now.
pub fn check_fresh(root: &Path) -> Result<(), String> {
    let expected = generate(root)?;
    let actual = match std::fs::read(root.join(NOTICES)) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{NOTICES}: {e}")),
    };
    compare(&expected, actual.as_deref())
}

/// Generate and write `THIRD-PARTY-NOTICES.md`.
pub fn write(root: &Path) -> Result<(), String> {
    let text = generate(root)?;
    std::fs::write(root.join(NOTICES), text).map_err(|e| format!("{NOTICES}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(exit: Exit, text: &str) -> std::io::Result<Output> {
        Ok(Output {
            exit,
            text: text.into(),
        })
    }

    #[test]
    fn accepts_only_the_pinned_version() {
        assert_eq!(check_about_version("cargo-about 0.9.3"), Ok(()));
        assert_eq!(check_about_version("cargo-about 0.9.3\r\n"), Ok(()));
        for other in [
            "cargo-about 0.9.2",
            "cargo-about 0.10.0",
            "cargo-about 0.9.30",
            "cargo-about 0.9.3 (abc)",
            "garbage",
            "",
        ] {
            let err = check_about_version(other).unwrap_err();
            assert!(
                err.contains("cargo install --locked cargo-about@0.9.3 --features cli"),
                "{err}"
            );
        }
    }

    #[test]
    fn a_missing_tool_names_both_install_commands() {
        let spawn = Err(std::io::Error::from(std::io::ErrorKind::NotFound));
        let no_subcommand = output(Exit::Code(101), "error: no such command: `about`\n");
        for result in [spawn, no_subcommand] {
            let err = check_version_run(result).unwrap_err();
            assert!(err.contains("not installed"), "{err}");
            assert!(
                err.contains("cargo install --locked cargo-about@0.9.3 --features cli"),
                "{err}"
            );
            assert!(err.contains("cargo install --locked cargo-deny"), "{err}");
        }
    }

    #[test]
    fn only_an_absent_cargo_about_counts_as_missing() {
        let spawn = Err(std::io::Error::from(std::io::ErrorKind::NotFound));
        let no_subcommand = output(Exit::Code(101), "error: no such command: `about`\n");
        for result in [spawn, no_subcommand] {
            assert!(is_missing(&result));
        }
        for result in [
            output(Exit::Code(0), "cargo-about 0.9.3\n"),
            output(Exit::Code(0), "cargo-about 0.9.2\n"),
            output(Exit::Code(1), "boom\n"),
            Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied)),
        ] {
            assert!(!is_missing(&result));
        }
    }

    #[test]
    fn a_failing_version_run_shows_its_output() {
        let err = check_version_run(output(Exit::Code(1), "boom\n")).unwrap_err();
        assert!(err.contains("boom"), "{err}");
        assert_eq!(
            check_version_run(output(Exit::Code(0), "cargo-about 0.9.3\n")),
            Ok(())
        );
    }

    /// Measured with cargo-about 0.9.3 and a wrong checksum: the exit code is still 0.
    const MISMATCH: &str = "2026-12-22T04:32:49.3743565Z [\x1b[33mWARN\x1b[0m] failed to \
        validate all files specified in clarification for crate comrak 0.55.0: checksum \
        mismatch, expected '0000000053ce5d83e07331ffc423051908b062787d148193b8927d50d9873bd5'\
        \x1b[0m\n";

    fn judged(exit: Exit, text: &str) -> Result<(), String> {
        check_generate_run(&Output {
            exit,
            text: text.into(),
        })
    }

    #[test]
    fn a_clean_generate_run_passes() {
        assert_eq!(judged(Exit::Code(0), ""), Ok(()));
    }

    #[test]
    fn a_successful_run_that_logged_a_warning_or_error_fails() {
        for text in [MISMATCH, "2026 [\x1b[31mERROR\x1b[0m] bad\n"] {
            let err = judged(Exit::Code(0), text).unwrap_err();
            assert!(err.contains(text.trim()), "{err}");
            assert!(err.contains("clarification in about.toml"), "{err}");
        }
    }

    #[test]
    fn a_failed_generate_run_shows_its_output() {
        let err = judged(Exit::Code(1), "boom\n").unwrap_err();
        assert_eq!(err, "cargo about generate failed:\nboom");
    }

    #[test]
    fn a_timed_out_generate_run_says_so() {
        let err = judged(Exit::TimedOut, "partial\n").unwrap_err();
        assert!(err.contains("timed out"), "{err}");
        assert!(err.contains("partial"), "{err}");
    }

    #[test]
    fn compare_is_byte_for_byte() {
        assert_eq!(compare("a\nb\n", Some(b"a\nb\n")), Ok(()));
        let stale =
            "THIRD-PARTY-NOTICES.md is out of date: run `cargo xtask notices` and commit it";
        assert_eq!(compare("a\n", Some(b"b\n")), Err(stale.to_string()));
        assert_eq!(compare("a\n", Some(b"a\r\n")), Err(stale.to_string()));
    }

    #[test]
    fn compare_reports_a_missing_file() {
        assert_eq!(
            compare("a\n", None),
            Err(
                "THIRD-PARTY-NOTICES.md is missing: run `cargo xtask notices` and commit it"
                    .to_string()
            )
        );
    }

    #[test]
    fn generation_needs_a_valid_asset_list() {
        let dir = tempfile::tempdir().unwrap();
        let err = assemble("crates", dir.path()).unwrap_err();
        assert!(err.contains("assets.toml"), "{err}");
        let list = dir.path().join(ASSETS);
        std::fs::create_dir_all(list.parent().unwrap()).unwrap();
        let asset = |name: &str| {
            format!(
                "[[asset]]\nname = \"{name}\"\nversion = \"1\"\nsource = \"s\"\n\
                 license = \"GPL-3.0\"\nlicense_files = [\"none\"]\nships_in = [\"windows\"]\n"
            )
        };
        std::fs::write(
            &list,
            format!("allow = []\n{}{}", asset("one"), asset("two")),
        )
        .unwrap();
        let err = assemble("crates", dir.path()).unwrap_err();
        for needle in [
            "asset one: license \"GPL-3.0\"",
            "asset two: license file none",
        ] {
            assert!(err.contains(needle), "{needle:?} not in {err}");
        }
    }
}
