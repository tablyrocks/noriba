//! Third-party notices: the hand-written list of bundled assets and the assembly of
//! `THIRD-PARTY-NOTICES.md` (#363).

mod about;
mod assets;
mod render;

use std::path::Path;

pub use about::{
    CARGO_ABOUT_VERSION, about_available, check_about_version, check_fresh, generate, write,
};
pub use assets::{Asset, AssetList, parse_assets, validate_assets};
pub use render::render;

#[derive(Debug, PartialEq, Eq)]
enum Mode {
    Write,
    Check,
}

fn parse_mode(args: &[String]) -> Result<Mode, String> {
    match args {
        [] => Ok(Mode::Write),
        [a] if a == "--check" => Ok(Mode::Check),
        _ => Err("usage: cargo xtask notices [--check]".to_string()),
    }
}

/// `cargo xtask notices [--check]`: a failed check is exit code 1.
pub fn command(root: &Path, args: &[String]) -> Result<u8, String> {
    match parse_mode(args)? {
        Mode::Write => write(root).map(|()| 0),
        Mode::Check => Ok(match check_fresh(root) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("{e}");
                1
            }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_command_arguments() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_mode(&args(&[])), Ok(Mode::Write));
        assert_eq!(parse_mode(&args(&["--check"])), Ok(Mode::Check));
        for bad in [&["--chek"][..], &["--check", "--check"], &["x"]] {
            let err = parse_mode(&args(bad)).unwrap_err();
            assert!(err.contains("cargo xtask notices [--check]"), "{err}");
        }
    }
}
