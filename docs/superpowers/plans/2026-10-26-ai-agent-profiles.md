# AI Agent Profiles & Auto-Detection Implementation Plan

> 2026-10-27: この機能は v0.5.24 (#127) で撤回された。設計書 [`2026-10-27-noriba-issue127-remove-agent-profiles-design.md`](../specs/2026-10-27-noriba-issue127-remove-agent-profiles-design.md) を参照。

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Transform noriba into an AI-native terminal by auto-detecting installed shells and AI agents (Claude Code, Antigravity CLI, Codex CLI), generating combination profiles (e.g. `Claude Code (PowerShell 7)`), and enabling 1-keystroke launch from the new terminal picker.

**Architecture:**
- `noriba-config`: Define `Profile` struct with optional UUID, shell choice, command, and args. Extend `SettingsState` and `PersistedTerminalSpec`.
- `noriba-gui::detect`: Non-blocking, probe-seamed auto-detection engine with platform-specific probes for Windows (PS7, PS5, WSL distros) and macOS (LoginShell), scanning for `claude`, `agy`, and `codex`.
- `noriba-gui::state`: Replace hardcoded shell picker with profile-driven picker, supporting 1-9 direct hotkeys, scanning state indicator, and `R` key for re-detection.
- `noriba-gui::app`: Assemble `PtySpec` to launch commands inside their respective shells, leveraging existing `exit_reap` for automatic session close on exit code 0.

**Tech Stack:** Rust (MSRV 1.98.1), `portable-pty` / `noriba-pty`, `serde`, `uuid`, `windows-rs`.

**Spec:** [`docs/superpowers/specs/2026-10-26-ai-agent-profiles-design.md`](../specs/2026-10-26-ai-agent-profiles-design.md)

## Global Constraints

- Pinned toolchain: Rust 1.98.1, `windows =0.62.2`
- English only for comments, single-line Git commit messages, and PRs
- File size guideline: maintain ~1,000 lines per file (Directive 4)
- Cross-platform rigor: compile and pass `cargo check-win` and `cargo check-mac` with zero warnings (Directive 5)
- UI thread non-blocking model: all shell/agent detection I/O must run on background worker threads via `WakeFn` (`WM_NORIBA_WAKE`)

---

### Task 1: Profile Schema & Workspace State Extension (`noriba-config`)

**Files:**
- Create: `crates/noriba-config/src/profile.rs`
- Modify: `crates/noriba-config/src/lib.rs`
- Modify: `crates/noriba-config/src/settings.rs`
- Modify: `crates/noriba-config/src/workspace.rs`
- Test: `crates/noriba-config/tests/profile_tests.rs`

**Interfaces:**
- Produces: `noriba_config::Profile` struct, `SettingsState.profiles: Vec<Profile>`, `PersistedTerminalSpec.profile_id: Option<Uuid>`, `PersistedTerminalSpec.command: Option<String>`.

- [ ] **Step 1: Write failing tests for Profile serialization and defaults**

```rust
// crates/noriba-config/tests/profile_tests.rs
use noriba_config::{Profile, SettingsState, PersistedShellChoice};
use uuid::Uuid;

#[test]
fn test_profile_deserialization_generates_uuid_if_missing() {
    let toml_str = r#"
        name = "Claude Code (PowerShell 7)"
        shell = { kind = "power_shell7" }
        command = "claude"
    "#;
    let profile: Profile = toml::from_str(toml_str).expect("should deserialize profile");
    assert_eq!(profile.name, "Claude Code (PowerShell 7)");
    assert_eq!(profile.shell, PersistedShellChoice::PowerShell7);
    assert_eq!(profile.command.as_deref(), Some("claude"));
    assert!(!profile.id.is_nil());
}

#[test]
fn test_settings_state_with_profiles_roundtrip() {
    let mut settings = SettingsState::default();
    let profile = Profile {
        id: Uuid::new_v4(),
        name: "Antigravity CLI (WSL: Ubuntu)".to_string(),
        shell: PersistedShellChoice::Wsl { distro: Some("Ubuntu".to_string()) },
        command: Some("agy".to_string()),
        args: vec![],
    };
    settings.profiles.push(profile);

    let serialized = toml::to_string(&settings).expect("serialize settings");
    let deserialized: SettingsState = toml::from_str(&serialized).expect("deserialize settings");
    assert_eq!(deserialized.profiles.len(), 1);
    assert_eq!(deserialized.profiles[0].name, "Antigravity CLI (WSL: Ubuntu)");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p noriba-config --test profile_tests`
Expected: FAIL (Profile not found / does not compile)

- [ ] **Step 3: Implement Profile struct in noriba-config**

Create `crates/noriba-config/src/profile.rs`:
```rust
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use crate::workspace::PersistedShellChoice;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default = "Uuid::new_v4")]
    pub id: Uuid,
    pub name: String,
    pub shell: PersistedShellChoice,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
}

impl Profile {
    pub fn new_plain_shell(name: impl Into<String>, shell: PersistedShellChoice) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            shell,
            command: None,
            args: Vec::new(),
        }
    }

    pub fn new_agent(
        name: impl Into<String>,
        shell: PersistedShellChoice,
        command: impl Into<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            shell,
            command: Some(command.into()),
            args: Vec::new(),
        }
    }
}
```

Expose `profile` in `crates/noriba-config/src/lib.rs`:
```rust
pub mod profile;
pub use profile::Profile;
```

Update `crates/noriba-config/src/settings.rs`:
Add `#[serde(default)] pub profiles: Vec<crate::profile::Profile>,` to `SettingsState`.

Update `crates/noriba-config/src/workspace.rs`:
Add `#[serde(default, skip_serializing_if = "Option::is_none")] pub profile_id: Option<Uuid>,` and
`#[serde(default, skip_serializing_if = "Option::is_none")] pub command: Option<String>,` to `PersistedTerminalSpec`.

- [ ] **Step 4: Run tests and cross-platform check**

Run: `cargo test -p noriba-config`
Run: `cargo check-win`
Run: `cargo check-mac`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-config/
git commit -m "feat(config): add profile schema and extend settings state"
```

---

### Task 2: Auto-Detection Engine with Hermetic Probes (`noriba-gui::detect`)

**Files:**
- Create: `crates/noriba-gui/src/detect/probe.rs`
- Create: `crates/noriba-gui/src/detect/windows.rs`
- Create: `crates/noriba-gui/src/detect/macos.rs`
- Create: `crates/noriba-gui/src/detect/mod.rs`
- Modify: `crates/noriba-gui/src/lib.rs`
- Test: `crates/noriba-gui/tests/detect_tests.rs`

**Interfaces:**
- Consumes: `noriba_config::Profile`, `PersistedShellChoice`.
- Produces: `pub fn detect_profiles_with_probe(probe: &impl DetectionProbe) -> Vec<Profile>`, `pub fn merge_detected_profiles(existing: &[Profile], detected: Vec<Profile>) -> Vec<Profile>`.

- [ ] **Step 1: Write failing tests for profile detection synthesis and merging**

```rust
// crates/noriba-gui/tests/detect_tests.rs
use noriba_config::{PersistedShellChoice, Profile};
use noriba_gui::detect::{detect_profiles_with_probe, merge_detected_profiles, MockDetectionProbe};

#[test]
fn test_detect_profiles_order_and_naming() {
    let mut probe = MockDetectionProbe::default();
    probe.has_pwsh7 = true;
    probe.wsl_distros = vec!["Ubuntu".to_string()];
    probe.installed_agents_win = vec!["claude".to_string(), "agy".to_string()];
    probe.installed_agents_wsl.insert("Ubuntu".to_string(), vec!["agy".to_string()]);

    let profiles = detect_profiles_with_probe(&probe);
    let names: Vec<&str> = profiles.iter().map(|p| p.name.as_str()).collect();

    assert_eq!(names, vec![
        "Claude Code (PowerShell 7)",
        "Antigravity CLI (PowerShell 7)",
        "Antigravity CLI (WSL: Ubuntu)",
        "PowerShell 7",
        "WSL: Ubuntu",
    ]);
}

#[test]
fn test_merge_detected_profiles_preserves_custom_and_appends_new() {
    let custom = Profile::new_agent("My Custom Agent", PersistedShellChoice::PowerShell7, "my-agent");
    let existing = vec![custom.clone()];
    let detected = vec![
        Profile::new_agent("Claude Code (PowerShell 7)", PersistedShellChoice::PowerShell7, "claude"),
    ];

    let merged = merge_detected_profiles(&existing, detected);
    assert_eq!(merged.len(), 2);
    assert_eq!(merged[0].name, "My Custom Agent");
    assert_eq!(merged[1].name, "Claude Code (PowerShell 7)");
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p noriba-gui --test detect_tests`
Expected: FAIL (modules not found)

- [ ] **Step 3: Implement DetectionProbe, platform probes, and synthesis**

Implement `crates/noriba-gui/src/detect/probe.rs`:
Define `DetectionProbe` trait with methods:
- `fn has_powershell7(&self) -> bool`
- `fn has_powershell5(&self) -> bool`
- `fn wsl_distros(&self) -> Vec<String>`
- `fn has_agent_on_host(&self, command: &str) -> bool`
- `fn has_agent_in_wsl(&self, distro: &str, command: &str) -> bool`
- `fn has_login_shell(&self) -> bool`
- Provide `MockDetectionProbe` for tests.

Implement `crates/noriba-gui/src/detect/windows.rs`:
- Real probe reading `%PATH%`, registry/standard folders, and running `wsl.exe -l -q` with timeout and UTF-16LE decoding.

Implement `crates/noriba-gui/src/detect/macos.rs`:
- Real probe reading `$PATH` and login shell.

Implement `crates/noriba-gui/src/detect/mod.rs`:
- Map known agent commands (`claude` -> `"Claude Code"`, `agy` -> `"Antigravity CLI"`, `codex` -> `"Codex CLI"`).
- Generate agent profiles first (in canonical agent order), then plain shells.
- `merge_detected_profiles` checks for duplicate combinations (by `shell` + `command`) and appends only new ones.

- [ ] **Step 4: Run tests and cross-platform verification**

Run: `cargo test -p noriba-gui --test detect_tests`
Run: `cargo check-win`
Run: `cargo check-mac`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/
git commit -m "feat(gui): implement hermetic profile detection engine"
```

---

### Task 3: Background Detection Worker & App Integration (`noriba-gui`)

**Files:**
- Modify: `crates/noriba-gui/src/app.rs`
- Modify: `crates/noriba-gui/src/state/mod.rs`
- Test: `crates/noriba-gui/tests/detect_worker_tests.rs`

**Interfaces:**
- Consumes: `detect::detect_profiles_with_probe`, `detect::merge_detected_profiles`, `WakeFn`.
- Produces: `App::trigger_profile_detection(&mut self, is_redetect: bool)`, `state.detecting_profiles: bool`.

- [ ] **Step 1: Write test for asynchronous detection completion and state update**

```rust
// crates/noriba-gui/tests/detect_worker_tests.rs
use noriba_gui::state::AppState;

#[test]
fn test_app_state_detection_flag_transitions() {
    let mut state = AppState::test_fixture();
    assert!(!state.detecting_profiles);
    state.detecting_profiles = true;
    assert!(state.detecting_profiles);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p noriba-gui --test detect_worker_tests`
Expected: FAIL (`detecting_profiles` does not exist)

- [ ] **Step 3: Implement background detection dispatch in App**

In `crates/noriba-gui/src/state/mod.rs`:
Add `pub detecting_profiles: bool` to `AppState`.

In `crates/noriba-gui/src/app.rs` (or modular split):
- On startup, if `settings.profiles.is_empty()`, set `state.detecting_profiles = true` and spawn thread.
- Thread runs `detect::detect_profiles_with_probe(&RealProbe)`, sends result via mpsc channel, and triggers `wake_fn()`.
- On wake, UI checks mpsc receiver. If profiles arrived:
  - `state.detecting_profiles = false;`
  - Merge profiles into `settings.profiles`.
  - Save `settings.toml`.
  - Refresh active picker candidates if the picker modal is currently open.

- [ ] **Step 4: Run tests and verify cross-platform builds**

Run: `cargo test -p noriba-gui --test detect_worker_tests`
Run: `cargo check-win`
Run: `cargo check-mac`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/
git commit -m "feat(gui): integrate background profile detection worker"
```

---

### Task 4: Profile-Driven Shell Picker Modal & Key Navigation

**Files:**
- Modify: `crates/noriba-gui/src/state/shell_choice/picker.rs`
- Modify: `crates/noriba-gui/src/state/modal/mod.rs`
- Modify: `crates/noriba-gui/src/app/modal_ops.rs`
- Test: `crates/noriba-gui/tests/picker_profile_tests.rs`

**Interfaces:**
- Consumes: `SettingsState.profiles`, `state.detecting_profiles`.
- Produces: Dynamic picker entries mapped from `Profile`, handling `1`..=`9`, arrows+Enter, `R` (re-detect), and scanning indicator.

- [ ] **Step 1: Write failing tests for profile picker keybindings and scanning display**

```rust
// crates/noriba-gui/tests/picker_profile_tests.rs
use noriba_config::{PersistedShellChoice, Profile};
use noriba_gui::state::shell_choice::picker::{profile_picker_entries, ProfilePickerEntry};

#[test]
fn test_profile_picker_assigns_mnemonics_1_to_9() {
    let profiles = vec![
        Profile::new_agent("Claude Code (PowerShell 7)", PersistedShellChoice::PowerShell7, "claude"),
        Profile::new_agent("Antigravity CLI (WSL: Ubuntu)", PersistedShellChoice::Wsl { distro: Some("Ubuntu".to_string()) }, "agy"),
        Profile::new_plain_shell("PowerShell 7", PersistedShellChoice::PowerShell7),
    ];

    let entries = profile_picker_entries(&profiles);
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].mnemonic_digit, Some(0x31)); // '1'
    assert_eq!(entries[1].mnemonic_digit, Some(0x32)); // '2'
    assert_eq!(entries[2].mnemonic_digit, Some(0x33)); // '3'
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p noriba-gui --test picker_profile_tests`
Expected: FAIL (function not found)

- [ ] **Step 3: Implement profile_picker_entries and modal key handling**

Update `crates/noriba-gui/src/state/shell_choice/picker.rs`:
- Define `ProfilePickerEntry`: includes profile reference/clone, label, optional mnemonic key (0x31..=0x39 for first 9 entries).
- Add `R` key dispatch in `modal_ops.rs` to call `app.trigger_profile_detection(true)`.
- If `state.detecting_profiles` is true, render `"Detecting available shells & agents..."` in the modal body.
- When a profile is picked, return the selected `Profile`.

- [ ] **Step 4: Run tests and cross-platform check**

Run: `cargo test -p noriba-gui --test picker_profile_tests`
Run: `cargo check-win`
Run: `cargo check-mac`
Expected: PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/
git commit -m "feat(gui): modernize shell picker to profile-driven picker"
```

---

### Task 5: PTY Launch Command Assembly & Automatic Exit Lifecycle Verification

**Files:**
- Modify: `crates/noriba-gui/src/app/terminal_ops.rs`
- Modify: `crates/noriba-gui/src/session.rs`
- Test: `crates/noriba-gui/tests/profile_launch_tests.rs`

**Interfaces:**
- Consumes: Selected `Profile`.
- Produces: `PtySpec` launched via `noriba-pty` with shell command wrapping.

- [ ] **Step 1: Write test for PtySpec command assembly from Profile**

```rust
// crates/noriba-gui/tests/profile_launch_tests.rs
use noriba_config::{PersistedShellChoice, Profile};
use noriba_gui::app::terminal_ops::build_pty_spec_for_profile;

#[test]
fn test_build_pty_spec_for_pwsh7_with_command() {
    let profile = Profile::new_agent("Claude Code (PowerShell 7)", PersistedShellChoice::PowerShell7, "claude");
    let spec = build_pty_spec_for_profile(&profile, 80, 24, None);
    
    // Checks that pwsh.exe is invoked with -NoLogo and -Command "claude"
    let args: Vec<String> = spec.args.iter().map(|s| s.to_string_lossy().to_string()).collect();
    assert!(args.contains(&"-NoLogo".to_string()));
    assert!(args.contains(&"-Command".to_string()));
    assert!(args.contains(&"claude".to_string()));
}

#[test]
fn test_build_pty_spec_for_wsl_with_command() {
    let profile = Profile::new_agent(
        "Antigravity CLI (WSL: Ubuntu)",
        PersistedShellChoice::Wsl { distro: Some("Ubuntu".to_string()) },
        "agy",
    );
    let spec = build_pty_spec_for_profile(&profile, 80, 24, None);
    let args: Vec<String> = spec.args.iter().map(|s| s.to_string_lossy().to_string()).collect();
    assert_eq!(args, vec!["-d", "Ubuntu", "--", "agy"]);
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test -p noriba-gui --test profile_launch_tests`
Expected: FAIL (`build_pty_spec_for_profile` not found)

- [ ] **Step 3: Implement PtySpec construction for profiles**

In `crates/noriba-gui/src/app/terminal_ops.rs`:
- Implement `build_pty_spec_for_profile`:
  - PS7: `pwsh.exe -NoLogo [-Command <cmd>]`
  - PS5: `powershell.exe -NoLogo [-Command <cmd>]`
  - WSL: `wsl.exe -d <distro> [-- <cmd>]`
  - macOS: `$SHELL -l [-c <cmd>]`
- Connect terminal spawn to pass profile's command.
- Verify `exit_reap` closes terminal automatically when child process exits with 0.

- [ ] **Step 4: Run full workspace tests and cross-platform verification**

Run: `cargo test --workspace`
Run: `cargo check-win`
Run: `cargo check-mac`
Expected: ALL PASS with 0 warnings.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/
git commit -m "feat(gui): assemble pty command for profile launch and verify lifecycle"
```
