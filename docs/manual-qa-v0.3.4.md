# noriba v0.3.4 Manual QA Checklist

**Scope:** Window geometry (size + position + maximized state) persist across launches via `%APPDATA%\noriba\settings.toml`.

**Build:**

```powershell
cargo build --release -p noriba-gui
```

**Reset state before each fresh scenario:**

```powershell
Remove-Item -ErrorAction SilentlyContinue "$env:APPDATA\noriba\settings.toml"
Remove-Item -ErrorAction SilentlyContinue "$env:APPDATA\noriba\settings.toml.broken.*"
```

**Automated tests must be green first:**

- [OK] `cargo test --workspace` all pass
- [OK] `cargo fmt --all --check` clean
- [OK] `cargo clippy --workspace --all-targets -- -D warnings` clean

---

## Save / restore flow

- [OK] First launch: no `settings.toml` present → window appears at OS default position and default 1280×800 size
- [OK] Resize window (e.g. drag corner to 900×600) → close with ✕ → relaunch → window restores at 900×600
- [OK] Move window (e.g. drag title bar to top-left corner) → close → relaunch → window restores at same position
- [OK] Maximize (Win+Up or double-click title bar) → close → relaunch → window opens maximized
- [OK] Maximized restore preserves pre-max size: maximize → close → relaunch (opens maximized) → un-maximize (Win+Down) → verify size matches pre-max
- [OK] Snap layout (Win+←) → close → relaunch → window opens at the snap-positioned rect
- [OK] Minimize (Win+Down from normal state, or click minimize) → close → relaunch → window opens **NOT minimized** (normal or last maximized, per WPF_RESTORETOMAXIMIZED)
- [OK] Debounced save: perform 5 rapid drag-resize gestures within 500ms → close → check `(Get-Item "$env:APPDATA\noriba\settings.toml").LastWriteTime` — only one write in the burst window

## Multi-monitor / DPI

- [OK] Move window to secondary monitor → close → relaunch → window restores on secondary
- [OK] Move window to secondary → close → physically unplug (or disable) secondary → relaunch → window falls back to primary monitor center at default 1280×800
- [OK] Launch on 100% DPI monitor → move to 150% DPI monitor → close → relaunch → OS-suggested rect for the current monitor applies (existing WM_DPICHANGED path)

## Corruption / edge

- [OK] Manually edit `settings.toml`, break TOML syntax → relaunch → window opens at default; verify quarantine sidecar `settings.toml.broken.<UTC>` appeared and the original was renamed away
- [OK] Manually edit `settings.toml`, set `schema_version = 999` → relaunch → same quarantine + default-launch behavior
- [OK] Read-only `%APPDATA%\noriba\` (revoke write ACL for testing) → app launches, warn log about save failure, no crash. Restore ACL afterwards.

## Regression against workspace.toml

- [OK] Existing project CRUD flows (create/rename/delete) still persist to `workspace.toml`
- [OK] `workspace.toml.broken.<UTC>` quarantine still triggers on broken workspace TOML
- [OK] Closing the app with both `workspace.toml` and `settings.toml` pending flushes → app exits within ~1s, no hang
