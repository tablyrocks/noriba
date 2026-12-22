use std::path::Path;
use std::process::ExitCode;
use xtask::{
    bundle, manifest, merge, notices, pixel, repo_meta, repo_root, run, screenshot, sync_skills,
};

const USAGE: &str = "usage: cargo xtask qa lint
       cargo xtask qa run [--record <ver>] [--timeout-test <min>] [--timeout-build <min>] [--gates <a,b,...>]
       cargo xtask qa bless
       cargo xtask qa merge <ver> [--since <ref>] [--allow-mixed] [--with-manual]
       cargo xtask qa status <ver> [--allow-mixed] [--with-manual]
       cargo xtask bundle [--install] [--sign <identity | thumbprint>]   (macOS: .app, Windows: .msix)
       cargo xtask sync-skills
       cargo xtask notices [--check]
       cargo xtask screenshot <prepare|launch|clean> [--dir <abs path>] [--force] [--all]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("qa") => qa(&args[1..]),
        Some("sync-skills") => sync_skills::sync_skills(&repo_root()),
        Some("bundle") => bundle::parse_bundle_options(&args[1..])
            .map_err(|e| format!("{e}\n{USAGE}"))
            .and_then(|opts| bundle::bundle(&repo_root(), &opts)),
        Some("notices") => notices::command(&repo_root(), &args[1..]),
        Some("screenshot") => screenshot::parse_options(&args[1..])
            .map_err(|e| format!("{e}\n{USAGE}"))
            .and_then(|opts| screenshot::run(&repo_root(), &opts)),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::from(2)
        }
    }
}

fn qa(args: &[String]) -> Result<u8, String> {
    let root = repo_root();
    match args.first().map(String::as_str) {
        Some("lint") => Ok(lint(&root)),
        Some("run") => run::run(&root, &run::parse_run_options(&args[1..])?),
        Some("bless") => {
            let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
            pixel::bless(
                &root,
                manifest::Os::current(),
                &cargo,
                std::time::Duration::from_secs(40 * 60),
            )
            .map(|()| 0)
        }
        Some("merge") => {
            let ver = version_arg(&args[1..])?;
            let mut since = None;
            let mut allow_mixed = false;
            let mut with_manual = false;
            let mut it = args[2..].iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--since" => since = Some(it.next().ok_or("--since needs a ref")?.clone()),
                    "--allow-mixed" => allow_mixed = true,
                    "--with-manual" => with_manual = true,
                    other => return Err(format!("unknown option `{other}`\n{USAGE}")),
                }
            }
            merge::merge(&root, ver, since.as_deref(), allow_mixed, with_manual)
        }
        Some("status") => {
            let ver = version_arg(&args[1..])?;
            let mut allow_mixed = false;
            let mut with_manual = false;
            for a in &args[2..] {
                match a.as_str() {
                    "--allow-mixed" => allow_mixed = true,
                    "--with-manual" => with_manual = true,
                    _ => return Err(USAGE.to_string()),
                }
            }
            merge::status(&root, ver, allow_mixed, with_manual)
        }
        _ => Err(USAGE.to_string()),
    }
}

fn lint(root: &Path) -> u8 {
    let mut errors: Vec<String> = Vec::new();
    match manifest::load_dir(&root.join("docs").join("qa")) {
        Ok(m) => {
            let lint_errors = manifest::lint(&m);
            if lint_errors.is_empty() {
                println!(
                    "qa lint: {} items in {} files, ok",
                    m.items().count(),
                    m.files.len()
                );
            }
            errors.extend(lint_errors.iter().map(ToString::to_string));
        }
        Err(lint_errors) => errors.extend(lint_errors.iter().map(ToString::to_string)),
    }
    if let Err(e) = repo_meta::check_workspace_manifest(root) {
        errors.push(e);
    }
    for e in &errors {
        eprintln!("{e}");
    }
    if errors.is_empty() { 0 } else { 2 }
}

fn version_arg(args: &[String]) -> Result<&str, String> {
    match args.first() {
        Some(v) if manifest::is_version(v) => Ok(v),
        _ => Err(format!("expected a version like v0.4.16\n{USAGE}")),
    }
}
