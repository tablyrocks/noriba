//! Pixel snapshot gates. Baselines are per machine and live outside the
//! repository (spec §3.5); the existing tools write diff images next to the
//! baseline (`<os>/gui-diff/`, `<os>/gallery-diff/`).

use crate::exec::{self, Cmd};
use crate::gitinfo;
use crate::link::GateStatus;
use crate::manifest::Os;
use crate::run::gate_from_exit;
use crate::timefmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct PixelGate {
    pub name: &'static str,
    pub status: GateStatus,
    pub notes: Vec<String>,
}

/// (gate name, baseline sub-directory)
const GATES: [(&str, &str); 2] = [("pixel-gui", "gui"), ("pixel-gallery", "gallery")];

/// A report note when the render environment (`env.json` written by the
/// gui snapshot) differs from the one the baseline was blessed on: an OS
/// update can change font rasterization everywhere, which reads as a diff
/// in every scene (v0.4.18 spec §3.6). Informational only.
pub fn env_mismatch_note(
    gate: &str,
    baseline: &serde_json::Value,
    current: &serde_json::Value,
) -> Option<String> {
    // A missing key and `"env": null` (blessed without an env.json) both
    // mean "unknown", which never warns.
    let blessed = baseline.get("env").filter(|v| !v.is_null())?;
    (blessed != current).then(|| {
        format!(
            "{gate}: render environment changed since the bless ({blessed} -> {current}); \
             if every scene differs, review the diffs and re-run `cargo xtask qa bless`"
        )
    })
}

fn read_json(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// `<base>/gui-env/` is scratch the gui compare run writes inside the
/// baseline store; it is never a blessed artifact.
fn clear_env_scratch(base: &Path) {
    let _ = fs::remove_dir_all(base.join("gui-env"));
}

/// The env note for the gui gate, read from the scratch `gui-env/env.json`
/// of the compare run against `baseline.json`.
fn gui_env_note(gate: &str, base: &Path) -> Option<String> {
    let baseline = read_json(&base.join("baseline.json"))?;
    let current = read_json(&base.join("gui-env").join("env.json"))?;
    env_mismatch_note(gate, &baseline, &current)
}

/// The `baseline.json` content: commit, time and the render environment the
/// bless run recorded in `<base>/gui/env.json` (`null` when absent).
fn baseline_meta(base: &Path, commit: &str, blessed_at: &str) -> serde_json::Value {
    let env = read_json(&base.join("gui").join("env.json")).unwrap_or(serde_json::Value::Null);
    serde_json::json!({ "commit": commit, "blessed_at": blessed_at, "env": env })
}

pub fn baseline_root(os: Os) -> Result<PathBuf, String> {
    let base = noriba_dirs::data_local_dir().ok_or("no local data directory on this system")?;
    Ok(base.join("noriba-qa").join("baselines").join(os.as_str()))
}

fn compare_cmd(sub: &str, cargo: &str, root: &Path, base: &Path) -> Cmd {
    let dir = base.join(sub);
    match sub {
        "gui" => Cmd::new(cargo)
            .args([
                "test",
                "-p",
                "noriba-gui",
                "--release",
                "--test",
                "pixel_snapshots",
                "--",
                "--ignored",
                "--nocapture",
            ])
            .env("NORIBA_SNAPSHOT_BASELINE", dir.display().to_string()),
        _ => Cmd::new(cargo)
            .args([
                "run",
                "-p",
                "noriba-gallery",
                "--release",
                "--",
                "--compare",
            ])
            .arg(dir.display().to_string()),
    }
    .cwd(root)
}

fn bless_cmd(sub: &str, cargo: &str, root: &Path, base: &Path) -> Cmd {
    let dir = base.join(sub);
    match sub {
        "gui" => Cmd::new(cargo)
            .args([
                "test",
                "-p",
                "noriba-gui",
                "--release",
                "--test",
                "pixel_snapshots",
                "--",
                "--ignored",
                "--nocapture",
            ])
            .env("NORIBA_SNAPSHOT_DIR", dir.display().to_string()),
        _ => Cmd::new(cargo)
            .args([
                "run",
                "-p",
                "noriba-gallery",
                "--release",
                "--",
                "--snapshot",
            ])
            .arg(dir.display().to_string()),
    }
    .cwd(root)
}

pub fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), to)?;
        }
    }
    Ok(())
}

pub fn run_gates(
    root: &Path,
    os: Os,
    cargo: &str,
    out_dir: &Path,
    timeout: Duration,
    want: &dyn Fn(&str) -> bool,
) -> Vec<PixelGate> {
    match baseline_root(os) {
        Ok(base) => compare_with_base(root, &base, cargo, out_dir, timeout, want),
        Err(e) => GATES
            .iter()
            .filter(|(name, _)| want(name))
            .map(|(name, _)| PixelGate {
                name,
                status: GateStatus::Fail,
                notes: vec![format!("{name}: {e}")],
            })
            .collect(),
    }
}

fn compare_with_base(
    root: &Path,
    base: &Path,
    cargo: &str,
    out_dir: &Path,
    timeout: Duration,
    want: &dyn Fn(&str) -> bool,
) -> Vec<PixelGate> {
    let mut gates = Vec::new();
    for (name, sub) in GATES {
        if !want(name) {
            continue;
        }
        if !base.join("baseline.json").exists() || !base.join(sub).is_dir() {
            gates.push(PixelGate {
                name,
                status: GateStatus::NotBlessed,
                notes: vec![format!(
                    "{name}: no baseline at {}; run `cargo xtask qa bless` on a reviewed main",
                    base.display()
                )],
            });
            continue;
        }
        let diff = base.join(format!("{sub}-diff"));
        let _ = fs::remove_dir_all(&diff);
        if sub == "gui" {
            clear_env_scratch(base);
        }
        let mut notes = Vec::new();
        let status = match exec::run(&compare_cmd(sub, cargo, root, base).timeout(timeout)) {
            Ok(out) => {
                let _ = fs::write(out_dir.join("logs").join(format!("{name}.log")), &out.text);
                gate_from_exit(&out.exit)
            }
            Err(e) => {
                notes.push(format!("{name}: {e}"));
                GateStatus::Fail
            }
        };
        if sub == "gui" {
            notes.extend(gui_env_note(name, base));
            clear_env_scratch(base);
        }
        if diff.is_dir() {
            let to = out_dir.join("pixel-diff").join(sub);
            match copy_dir(&diff, &to) {
                Ok(()) => notes.push(format!("{name}: diff images in {}", to.display())),
                Err(e) => notes.push(format!("{name}: could not copy diff images: {e}")),
            }
        }
        gates.push(PixelGate {
            name,
            status,
            notes,
        });
    }
    gates
}

/// Removes the stamp so a bless that fails half-way leaves the baseline
/// not-blessed rather than looking valid over partial data.
fn invalidate_baseline(base: &Path) -> Result<(), String> {
    match fs::remove_file(base.join("baseline.json")) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", base.join("baseline.json").display())),
    }
}

pub fn bless(root: &Path, os: Os, cargo: &str, timeout: Duration) -> Result<(), String> {
    if gitinfo::dirty(root)? {
        return Err(
            "refusing to bless from a dirty working tree (the baseline would not match any commit)"
                .into(),
        );
    }
    let base = baseline_root(os)?;
    invalidate_baseline(&base)?;
    clear_env_scratch(&base);
    for (name, sub) in GATES {
        let dir = base.join(sub);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let out = exec::run(&bless_cmd(sub, cargo, root, &base).timeout(timeout))
            .map_err(|e| format!("{name}: {e}"))?;
        if !out.exit.success() {
            return Err(format!(
                "{name}: snapshot failed ({:?}):\n{}",
                out.exit, out.text
            ));
        }
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_secs();
    let meta = baseline_meta(&base, &gitinfo::head(root)?, &timefmt::iso_utc(now));
    fs::write(base.join("baseline.json"), meta.to_string()).map_err(|e| e.to_string())?;
    println!("blessed pixel baselines in {}", base.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_gates_never_skips_on_macos() {
        let dir = tempfile::tempdir().unwrap();
        let gates = compare_with_base(
            dir.path(),
            dir.path(),
            "cargo-that-does-not-exist",
            dir.path(),
            Duration::from_secs(1),
            &|_| true,
        );
        assert_eq!(gates.len(), 2);
        assert!(gates.iter().all(|g| g.status == GateStatus::NotBlessed));
    }

    #[test]
    fn env_note_only_when_the_render_environment_changed() {
        let blessed = serde_json::json!({ "commit": "abc", "env": { "os": "macOS 26.3 (25D125)", "gpu": "Apple M3" } });
        let same = serde_json::json!({ "os": "macOS 26.3 (25D125)", "gpu": "Apple M3" });
        let newer = serde_json::json!({ "os": "macOS 26.4 (25E50)", "gpu": "Apple M3" });
        assert_eq!(env_mismatch_note("pixel-gui", &blessed, &same), None);
        let note = env_mismatch_note("pixel-gui", &blessed, &newer).expect("note");
        assert!(note.contains("macOS 26.4") && note.contains("cargo xtask qa bless"));
        // An old baseline without "env" never warns.
        assert_eq!(
            env_mismatch_note("pixel-gui", &serde_json::json!({ "commit": "abc" }), &newer),
            None
        );
        // Nor does one blessed without an env.json (`baseline_meta` writes
        // `"env": null`).
        assert_eq!(
            env_mismatch_note(
                "pixel-gui",
                &serde_json::json!({ "commit": "abc", "env": null }),
                &newer
            ),
            None
        );
    }

    #[test]
    fn baseline_meta_records_the_bless_env_and_never_gui_env() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("gui")).unwrap();
        std::fs::write(
            dir.path().join("gui").join("env.json"),
            br#"{"os":"macOS 26.3","gpu":"Apple M3"}"#,
        )
        .unwrap();
        // A stale compare scratch must not leak into the record.
        std::fs::create_dir_all(dir.path().join("gui-env")).unwrap();
        std::fs::write(
            dir.path().join("gui-env").join("env.json"),
            br#"{"os":"stale"}"#,
        )
        .unwrap();
        let meta = baseline_meta(dir.path(), "abc", "2026-10-01T00:00:00Z");
        assert_eq!(meta["env"]["gpu"], "Apple M3");
        assert_eq!(meta["commit"], "abc");
        // No env.json at all (gallery-only / old tool) records null.
        let empty = tempfile::tempdir().unwrap();
        assert!(baseline_meta(empty.path(), "abc", "t")["env"].is_null());
    }

    #[test]
    fn gui_env_scratch_is_compared_then_cleared() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        std::fs::write(
            base.join("baseline.json"),
            br#"{"commit":"abc","env":{"os":"macOS 26.3"}}"#,
        )
        .unwrap();
        std::fs::create_dir_all(base.join("gui-env")).unwrap();
        std::fs::write(
            base.join("gui-env").join("env.json"),
            br#"{"os":"macOS 26.4"}"#,
        )
        .unwrap();
        let note = gui_env_note("pixel-gui", base).expect("note");
        assert!(note.contains("macOS 26.4"));
        clear_env_scratch(base);
        assert!(!base.join("gui-env").exists());
        assert_eq!(gui_env_note("pixel-gui", base), None);
        clear_env_scratch(base); // absent is fine
    }

    #[test]
    fn missing_baseline_is_not_blessed() {
        let dir = tempfile::tempdir().unwrap();
        let gates = compare_with_base(
            dir.path(),
            dir.path(),
            "cargo-that-does-not-exist",
            dir.path(),
            Duration::from_secs(1),
            &|_| true,
        );
        assert!(gates.iter().all(|g| g.status == GateStatus::NotBlessed));
        assert!(gates[0].notes[0].contains("cargo xtask qa bless"));
    }

    #[test]
    fn invalidate_removes_stamp_and_tolerates_absence() {
        let dir = tempfile::tempdir().unwrap();
        invalidate_baseline(dir.path()).unwrap();
        std::fs::write(dir.path().join("baseline.json"), b"{}").unwrap();
        invalidate_baseline(dir.path()).unwrap();
        assert!(!dir.path().join("baseline.json").exists());
    }

    #[test]
    fn copy_dir_copies_nested_files() {
        let src = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(src.path().join("a")).unwrap();
        std::fs::write(src.path().join("a").join("x.bmp"), b"x").unwrap();
        let dst = tempfile::tempdir().unwrap();
        copy_dir(src.path(), &dst.path().join("out")).unwrap();
        assert_eq!(
            std::fs::read(dst.path().join("out").join("a").join("x.bmp")).unwrap(),
            b"x"
        );
    }
}
