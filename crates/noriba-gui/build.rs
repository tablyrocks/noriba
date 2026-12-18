fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/noriba.ico");
        // #399: the firewall prompt and Task Manager show these, not the crate name.
        res.set("FileDescription", "noriba");
        res.set("ProductName", "noriba");
        if let Err(e) = res.compile() {
            eprintln!("cargo:warning=Failed to compile Windows resources: {}", e);
        }
    }

    // v0.4.8: emit RUSTC_VERSION for compile-time embed in crash reports.
    let output = std::process::Command::new(std::env::var_os("RUSTC").unwrap_or("rustc".into()))
        .arg("--version")
        .output();
    let version = output
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| "unknown".to_string());
    println!("cargo:rustc-env=RUSTC_VERSION={}", version);
    println!("cargo:rerun-if-env-changed=RUSTC");

    // v0.4.24: the commit shown in the About dialog (spec §4.3).
    emit_git_commit();
    println!("cargo:rerun-if-changed=build.rs");
}

/// Emit `NORIBA_GIT_COMMIT` (short HEAD hash) and watch the files that move
/// when HEAD moves. Nothing is emitted outside a git checkout, and only
/// files that exist are watched (a missing watched file makes cargo rerun
/// this script on every build). `--git-path` resolves worktrees too.
///
/// `logs/HEAD` is watched as well: after `git gc` / `pack-refs` removes the
/// loose `refs/heads/<branch>`, the next commit recreates it without touching
/// `HEAD` or `packed-refs`, so those alone would leave the commit stale. The
/// reflog is appended on every commit / checkout / reset / rebase.
fn emit_git_commit() {
    let git = |args: &[&str]| -> Option<String> {
        let out = std::process::Command::new("git").args(args).output().ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8(out.stdout).ok()?.trim().to_string();
        (!text.is_empty()).then_some(text)
    };
    let Some(commit) = git(&["rev-parse", "--short", "HEAD"]) else {
        return;
    };
    println!("cargo:rustc-env=NORIBA_GIT_COMMIT={commit}");
    let mut watched = vec![
        "HEAD".to_string(),
        "packed-refs".to_string(),
        "logs/HEAD".to_string(),
    ];
    if let Some(head_ref) = git(&["symbolic-ref", "-q", "HEAD"]) {
        watched.push(head_ref);
    }
    for name in watched {
        if let Some(path) = git(&["rev-parse", "--git-path", &name])
            && std::path::Path::new(&path).exists()
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
}
