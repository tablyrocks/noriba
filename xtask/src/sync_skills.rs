use std::path::Path;

/// Synchronize `.agents/skills/*` into `.claude/skills/*` and `.codex/skills/*`
/// using directory links (junctions on Windows, symlinks on Unix).
pub fn sync_skills(root: &Path) -> Result<u8, String> {
    let source_base = root.join(".agents").join("skills");
    if !source_base.is_dir() {
        return Err(format!(
            "source skills directory not found: {}",
            source_base.display()
        ));
    }

    let claude_base = root.join(".claude").join("skills");
    let codex_base = root.join(".codex").join("skills");

    std::fs::create_dir_all(&claude_base)
        .map_err(|e| format!("failed to create .claude/skills: {e}"))?;
    std::fs::create_dir_all(&codex_base)
        .map_err(|e| format!("failed to create .codex/skills: {e}"))?;

    let entries = std::fs::read_dir(&source_base)
        .map_err(|e| format!("failed to read .agents/skills: {e}"))?;

    let mut linked_count = 0;

    for entry in entries {
        let entry = entry.map_err(|e| format!("failed reading entry: {e}"))?;
        let path = entry.path();
        if path.is_dir() {
            let skill_name = match path.file_name() {
                Some(name) => name,
                None => continue,
            };

            let claude_target = claude_base.join(skill_name);
            let codex_target = codex_base.join(skill_name);

            link_skill_dir(&path, &claude_target)?;
            link_skill_dir(&path, &codex_target)?;
            linked_count += 1;
        }
    }

    println!(
        "sync-skills: linked {linked_count} skills from .agents/skills to .claude/skills and .codex/skills, ok"
    );
    Ok(0)
}

fn link_skill_dir(source: &Path, destination: &Path) -> Result<(), String> {
    if destination.exists() {
        return Ok(());
    }

    #[cfg(target_os = "windows")]
    {
        // On Windows, use mklink /J (junction) which does not require elevated/developer privileges.
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(destination)
            .arg(source)
            .status()
            .map_err(|e| format!("failed to run mklink for {}: {e}", destination.display()))?;

        if !status.success() {
            // Fallback: try relative symlink_dir
            if let Err(e) = std::os::windows::fs::symlink_dir(source, destination) {
                return Err(format!(
                    "failed to link {} -> {}: mklink failed and symlink_dir failed: {e}",
                    destination.display(),
                    source.display()
                ));
            }
        }
    }

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(source, destination).map_err(|e| {
            format!(
                "failed to create symlink {} -> {}: {e}",
                destination.display(),
                source.display()
            )
        })?;
    }

    Ok(())
}
