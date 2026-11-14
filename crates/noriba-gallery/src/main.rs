//! noriba-gallery bin — widget development sandbox entrypoint.

#[cfg(target_os = "windows")]
use anyhow::Context;
use anyhow::Result;

#[cfg(target_os = "windows")]
fn main() -> Result<()> {
    tracing_subscriber::fmt().init();

    // `--snapshot <out_dir>` / `--compare <baseline_dir>`: offscreen pixel
    // snapshot mode for the mac.1b migration gate (spec §7.2). Neither
    // path opens the Win32 window.
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--snapshot") => {
            let dir = args.get(2).context("--snapshot <out_dir>")?;
            let theme = (args.get(3).map(String::as_str) == Some("--theme"))
                .then(|| args.get(4).map(String::as_str))
                .flatten();
            return noriba_gallery::viewer::snapshot::run_snapshot(
                std::path::Path::new(dir),
                theme,
            );
        }
        Some("--compare") => {
            let dir = args.get(2).context("--compare <baseline_dir>")?;
            let ok = noriba_gallery::viewer::snapshot::run_compare(std::path::Path::new(dir))?;
            std::process::exit(if ok { 0 } else { 1 });
        }
        _ => {}
    }

    tracing::info!("noriba-gallery v{} starting", noriba_gallery::VERSION);
    let palette = match (args.get(1).map(String::as_str), args.get(2)) {
        (Some("--theme"), Some(id)) => {
            let theme = noriba_config::AppTheme::parse(id).ok_or_else(|| {
                anyhow::anyhow!(
                    "unknown theme '{id}': use <concept>-<mode>, e.g. meadow-dark (concepts: sky ocean mountain meadow cute cool pro pop; modes: system light dark)"
                )
            })?;
            let concrete = theme
                .mode
                .resolve(noriba_gallery::tokens::themes::os_appearance_is_dark());
            noriba_gallery::tokens::Palette::for_concrete_theme(theme.concept, concrete)
        }
        (Some("--theme"), None) => anyhow::bail!("--theme <concept>-<mode>"),
        _ => {
            let default_theme = noriba_config::AppTheme::default();
            let concrete = default_theme
                .mode
                .resolve(noriba_gallery::tokens::themes::os_appearance_is_dark());
            noriba_gallery::tokens::Palette::for_concrete_theme(default_theme.concept, concrete)
        }
    };
    noriba_gallery::viewer::window::run(palette)?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn main() -> Result<()> {
    tracing_subscriber::fmt().init();

    // Same offscreen snapshot modes as Windows (v0.4.18); neither opens a window.
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--snapshot") => {
            let dir = args
                .get(2)
                .ok_or_else(|| anyhow::anyhow!("--snapshot <out_dir>"))?;
            let theme = (args.get(3).map(String::as_str) == Some("--theme"))
                .then(|| args.get(4).map(String::as_str))
                .flatten();
            return noriba_gallery::viewer::snapshot::run_snapshot(
                std::path::Path::new(dir),
                theme,
            );
        }
        Some("--compare") => {
            let dir = args
                .get(2)
                .ok_or_else(|| anyhow::anyhow!("--compare <baseline_dir>"))?;
            let ok = noriba_gallery::viewer::snapshot::run_compare(std::path::Path::new(dir))?;
            std::process::exit(if ok { 0 } else { 1 });
        }
        _ => {}
    }

    tracing::info!(
        "noriba-gallery v{} starting (macOS)",
        noriba_gallery::VERSION
    );
    let palette = match (args.get(1).map(String::as_str), args.get(2)) {
        (Some("--theme"), Some(id)) => {
            let theme = noriba_config::AppTheme::parse(id).ok_or_else(|| {
                anyhow::anyhow!(
                    "unknown theme '{id}': use <concept>-<mode>, e.g. meadow-dark (concepts: sky ocean mountain meadow cute cool pro pop; modes: system light dark)"
                )
            })?;
            let concrete = theme
                .mode
                .resolve(noriba_gallery::tokens::themes::os_appearance_is_dark());
            noriba_gallery::tokens::Palette::for_concrete_theme(theme.concept, concrete)
        }
        (Some("--theme"), None) => anyhow::bail!("--theme <concept>-<mode>"),
        _ => {
            let default_theme = noriba_config::AppTheme::default();
            let concrete = default_theme
                .mode
                .resolve(noriba_gallery::tokens::themes::os_appearance_is_dark());
            noriba_gallery::tokens::Palette::for_concrete_theme(default_theme.concept, concrete)
        }
    };
    noriba_gallery::viewer::window_macos::run(palette)?;
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn main() -> Result<()> {
    eprintln!("noriba-gallery is supported on Windows and macOS only.");
    std::process::exit(1);
}
