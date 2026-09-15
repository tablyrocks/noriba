# noriba v0.3.1 P4 Persist Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship v0.3.1 = P4 Persist — v0.3.0 の in-memory only な複数セッション統合 UI を workspace TOML 永続化層で拡張し、再起動で Project + TerminalSpec (shell/name/cwd スロット) + 選択された UI state (sidebar_width / active_project / active_terminal / expanded_projects) が復元される状態にする。

**Architecture:** `noriba-config` に `workspace.rs` (WorkspaceState 型 + serde) + `workspace_io.rs` (default path + load with broken 退避 + save_atomic with temp+rename) を追加。gui 側は `noriba-gui/src/state/persist.rs` に `SaveHandle` (background thread + `mpsc<SaveMsg>` + 500ms debounce loop) と `AppState ⇄ WorkspaceState` 変換 adapter を置く。App state の全 mutation site に `mark_dirty()` を差し込み、mutation 発生 → deep-clone → mpsc send → save thread が 500ms 沈黙で `save_atomic` 実行 (`fs::write(tmp) + fs::rename(target)`)。起動時 `App::new` で workspace load → Some なら全 shell 自動 spawn (partial failure は skip+mark_dirty)、None なら first-run で `AppState::seeded()` + `--shell` から 1 terminal。WM_CLOSE handler で `flush_and_join` (500ms deadline で ack + thread join)。

**Tech Stack:** Rust 1.98.1 (pinned)、`windows` crate `=0.62.2` (pinned)、workspace edition 2024 / resolver 3、`serde` / `toml` (workspace deps)、`uuid` (v4 features + `serde` feature 追加)、`tempfile` (test utility、noriba-config で既存 regular dep)、`tracing` (log)、`std::sync::mpsc` + `std::thread` (background save)。

**Spec:** [`docs/superpowers/specs/2026-09-15-noriba-ui-reset-p4-persist-design.md`](../specs/2026-09-15-noriba-ui-reset-p4-persist-design.md) — plan は spec §2 (Discovery 決定) / §3-6 (Architecture / Schema / Save / Restore) / §7 (Failure modes) を実装単位に分割する。executors は spec と本 plan を両方読むこと。

## Global Constraints

Copied verbatim from the spec and CLAUDE.md. Every task's requirements implicitly include this section.

- **Target OS:** Windows 10 22H2 / Windows 11 のみ。`windows` crate code は `#[cfg(target_os = "windows")]` gate。
- **Rust toolchain:** 1.98.1 pinned via `rust-toolchain.toml`; do not bump.
- **`windows` crate:** `=0.62.2` pinned in workspace deps; do not bump.
- **Workspace edition:** 2024, `resolver = "3"`.
- **Comments:** English only (CLAUDE.md).
- **Commit messages:** English, one-line (CLAUDE.md).
- **File path:** `%APPDATA%\noriba\workspace.toml` (spec §3.4)、APPDATA 未定義時 fallback は `.\noriba\workspace.toml` (既存 `config.toml` と同 pattern)。
- **Atomicity:** save は `fs::write(<tmp>) + fs::rename(<tmp>, <target>)` (spec §5.3)、tmp 名は `workspace.toml.tmp.<pid>`。
- **Broken 退避命名:** `workspace.toml.broken.<UTC-basic-ISO>` (例: `workspace.toml.broken.20260915T143000Z`、秒精度、既存 `.broken.*` は消さない — spec §7.1)。
- **Debounce:** 500ms + on-close flush (spec §2.3、§5.1)。
- **Log verbosity:** first-run (workspace.toml missing) は silent、broken/save fail は WARN、success save は silent、restore 完了は INFO 1 回のみ (spec §7.4)。
- **UUID version:** v4 のまま (v0.3.0 で seed 済、bump 理由なし — spec §9 Non-goal 11)。
- **Persist scope:** projects + TerminalSpec + sidebar_width + active_project + active_terminal + expanded_projects のみ (spec §2.2)、`preview_scroll_offset` / `preview_visible_count` / `hover_widget` / `focused_widget` は保存しない。
- **`--shell` 相互作用:** workspace 存在時は warn+ignore (spec §6.3 テーブル)。
- **Session exit UX:** shell 終了 → TerminalSpec 削除 → workspace.toml 同期 (spec §2.4、Q4 決定)。
- **Non-goals (spec §9):** Project CRUD UI (P5)、cwd 実追跡 (P5)、Session crash reconnect UI、multi-workspace、multi-instance conflict resolution、partial parse、cloud sync、undo/redo、GUI 編集 UI、自動 backup。
- **Branch (spec §11.1):** `feature/ui-reset-p4-persist` 単一 branch。各 Task 独立 commit、TDD 順序 (test → run to fail → implement → run to pass → commit)。ローカル merge → main は洋一郎さん明示指示待ち、push は絶対的 に明示指示待ち。
- **Safety:** `--no-verify` / `--force` / `git reset --hard` / `git checkout .` / `git clean -f` は洋一郎さん明示指示のみ。

## Setup (prerequisite before Task 1)

- `git switch -c feature/ui-reset-p4-persist` from current `main` (v0.3.0 tag + `79a7fee docs: draft v0.3.1 P4 persist design spec`)
- `git status` clean を確認
- `cargo build --release --workspace` が現状 branch 上で通ることを sanity check

## File Structure

各 Task が作成 or 変更するファイルの responsibility map。

- **`crates/noriba-config/Cargo.toml`** — uuid crate 追加 (Task 1 で `features = ["v4", "serde"]`)
- **`crates/noriba-gui/Cargo.toml`** — uuid feature 拡張 (Task 1 で `features` に `"serde"` 追加)
- **`crates/noriba-config/src/lib.rs`** — `pub mod workspace;` + `pub mod workspace_io;` 追加 (Task 1, Task 2)
- **`crates/noriba-config/src/workspace.rs`** ⭐ 新規 — `WorkspaceState` + `PersistedProject` + `PersistedTerminalSpec` + `PersistedShellChoice` + `CURRENT_WORKSPACE_SCHEMA_VERSION` + inline unit tests (Task 1)
- **`crates/noriba-config/src/workspace_io.rs`** ⭐ 新規 — `WorkspacePath` + `default_workspace_path()` + `load()` + `save_atomic()` + broken 退避 + inline unit tests using `tempfile` (Task 2)
- **`crates/noriba-gui/src/state/ids.rs`** — `from_uuid` / `into_uuid` API 追加 (Task 3)
- **`crates/noriba-gui/src/state/persist.rs`** ⭐ 新規 — `SaveHandle` + `SaveMsg` + `run_save_loop` + `WorkspaceState::from_app_state` + `AppState::from_workspace` + `ShellChoice` ↔ `PersistedShellChoice` 変換 + `Project`/`TerminalSpec` ↔ `Persisted*` 変換 + inline unit tests (Task 3)
- **`crates/noriba-gui/src/state/mod.rs`** — `pub mod persist;` 追加 (Task 3)
- **`crates/noriba-gui/src/app.rs`** — `App` struct に `save: Option<SaveHandle>` field 追加、`mark_dirty()` method 追加、全 mutation site 呼び出し追加 (Task 4)、`App::new` の restore/first-run 分岐 (Task 5)
- **`crates/noriba-gui/src/main.rs`** — CLI parse → workspace load → `App::new` に渡す + `--shell` warn+ignore (Task 5)
- **`crates/noriba-gui/src/window.rs`** — WM_CLOSE handler に `flush_and_join` 追加 (Task 6)
- **`docs/manual-qa-v0.3.1.md`** ⭐ 新規 — v0.3.0 template + 9 Persist 追加 section (Task 7)

依存グラフ (invariant 維持):
- noriba-config は windows crate ゼロ依存を維持
- noriba-gui (bin, Windows-only) が noriba-config::workspace_io を呼ぶ

---

### Task 1: Workspace schema (`noriba-config/src/workspace.rs`)

**Files:**
- Modify: `crates/noriba-config/Cargo.toml` (add `uuid` dep with v4 + serde features)
- Modify: `crates/noriba-config/src/lib.rs` (add `pub mod workspace;`)
- Create: `crates/noriba-config/src/workspace.rs` (schema + inline tests)

**Interfaces:**
- Consumes: `serde` / `toml` / `uuid` (workspace deps + new uuid features).
- Produces: `WorkspaceState`, `PersistedProject`, `PersistedTerminalSpec`, `PersistedShellChoice`, `CURRENT_WORKSPACE_SCHEMA_VERSION: u32 = 1`. These are the types Task 2 (I/O) and Task 3 (adapter) consume.

- [ ] **Step 1: Enable uuid crate in noriba-config**

Edit `crates/noriba-config/Cargo.toml`, add under `[dependencies]`:

```toml
uuid = { version = "1", features = ["v4", "serde"] }
```

Also edit `crates/noriba-gui/Cargo.toml` to extend the existing uuid features from `["v4"]` to `["v4", "serde"]` (Task 3 adapter needs Uuid serde on gui side too):

```toml
uuid = { version = "1", features = ["v4", "serde"] }
```

- [ ] **Step 2: Register the module**

Edit `crates/noriba-config/src/lib.rs`, add near existing `pub mod` declarations:

```rust
pub mod workspace;
```

- [ ] **Step 3: Write the failing tests first (TDD)**

Create `crates/noriba-config/src/workspace.rs` with only the tests block first (no types yet), so we see a compile failure:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> WorkspaceState {
        WorkspaceState {
            schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
            sidebar_width: 288.0,
            active_project: Some(uuid::uuid!("01937a1b-3fe2-7000-8000-abcdef012345")),
            active_terminal: Some(uuid::uuid!("01937a1b-3fe2-7001-8000-000000000001")),
            expanded_projects: vec![uuid::uuid!("01937a1b-3fe2-7000-8000-abcdef012345")],
            projects: vec![PersistedProject {
                id: uuid::uuid!("01937a1b-3fe2-7000-8000-abcdef012345"),
                name: "General".into(),
                is_default: true,
                terminals: vec![PersistedTerminalSpec {
                    id: uuid::uuid!("01937a1b-3fe2-7001-8000-000000000001"),
                    name: "wsl".into(),
                    cwd: None,
                    shell: PersistedShellChoice::Wsl { distro: Some("Ubuntu".into()) },
                }],
            }],
        }
    }

    #[test]
    fn serde_round_trip() {
        let original = sample();
        let text = toml::to_string_pretty(&original).unwrap();
        let parsed: WorkspaceState = toml::from_str(&text).unwrap();
        assert_eq!(original, parsed);
    }

    #[test]
    fn broken_toml_fails_parse() {
        let bad = "this is definitely not = valid ][ toml";
        let result: Result<WorkspaceState, _> = toml::from_str(bad);
        assert!(result.is_err());
    }

    #[test]
    fn shell_choice_all_variants_round_trip() {
        for shell in [
            PersistedShellChoice::PowerShell5,
            PersistedShellChoice::PowerShell7,
            PersistedShellChoice::Wsl { distro: None },
            PersistedShellChoice::Wsl { distro: Some("Ubuntu".into()) },
        ] {
            let text = toml::to_string(&shell).unwrap();
            let parsed: PersistedShellChoice = toml::from_str(&text).unwrap();
            assert_eq!(shell, parsed);
        }
    }

    #[test]
    fn expanded_projects_serializes_as_array_of_strings() {
        let ws = sample();
        let text = toml::to_string(&ws).unwrap();
        assert!(text.contains(r#"expanded_projects = ["01937a1b-3fe2-7000-8000-abcdef012345"]"#));
    }

    #[test]
    fn cwd_defaults_to_none_when_missing() {
        // Ensure `#[serde(default)]` on cwd works: TOML without cwd parses to None.
        let text = r#"
schema_version = 1
sidebar_width = 288.0
expanded_projects = []

[[projects]]
id = "01937a1b-3fe2-7000-8000-abcdef012345"
name = "General"
is_default = true

[[projects.terminals]]
id = "01937a1b-3fe2-7001-8000-000000000001"
name = "wsl"

[projects.terminals.shell]
kind = "wsl"
"#;
        let ws: WorkspaceState = toml::from_str(text).unwrap();
        assert_eq!(ws.projects[0].terminals[0].cwd, None);
        assert!(matches!(ws.projects[0].terminals[0].shell, PersistedShellChoice::Wsl { distro: None }));
    }
}
```

- [ ] **Step 4: Run tests to verify they fail**

Run: `cargo test -p noriba-config workspace`
Expected: FAIL — every symbol (`WorkspaceState`, `PersistedProject`, etc.) is undefined.

- [ ] **Step 5: Write the minimal implementation**

Prepend the following above the `#[cfg(test)] mod tests` block in `crates/noriba-config/src/workspace.rs`:

```rust
//! Workspace state persistence schema (spec §4).
//!
//! Serialized to `%APPDATA%\noriba\workspace.toml` with round-trip stability
//! (HashSets sorted to Vec, Uuids as strings, ShellChoice as internally-tagged
//! enum). Types here are pure data; I/O lives in [`crate::workspace_io`].

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CURRENT_WORKSPACE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceState {
    pub schema_version: u32,
    pub sidebar_width: f32,
    #[serde(default)]
    pub active_project: Option<Uuid>,
    #[serde(default)]
    pub active_terminal: Option<Uuid>,
    #[serde(default)]
    pub expanded_projects: Vec<Uuid>,
    #[serde(default)]
    pub projects: Vec<PersistedProject>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedProject {
    pub id: Uuid,
    pub name: String,
    pub is_default: bool,
    #[serde(default)]
    pub terminals: Vec<PersistedTerminalSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedTerminalSpec {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    pub shell: PersistedShellChoice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PersistedShellChoice {
    PowerShell5,
    PowerShell7,
    Wsl {
        #[serde(default)]
        distro: Option<String>,
    },
}
```

- [ ] **Step 6: Run tests to verify they pass**

Run: `cargo test -p noriba-config workspace`
Expected: PASS (5 tests: serde_round_trip, broken_toml_fails_parse, shell_choice_all_variants_round_trip, expanded_projects_serializes_as_array_of_strings, cwd_defaults_to_none_when_missing).

- [ ] **Step 7: Full workspace build + clippy sanity**

Run: `cargo build --workspace` — clean.
Run: `cargo clippy --workspace --all-targets -- -D warnings` — clean.

- [ ] **Step 8: Commit**

```bash
git add crates/noriba-config/Cargo.toml crates/noriba-gui/Cargo.toml \
        crates/noriba-config/src/lib.rs crates/noriba-config/src/workspace.rs
git commit -m "feat(config): add workspace schema types (WorkspaceState v1)"
```

---

### Task 2: Workspace I/O (`noriba-config/src/workspace_io.rs`)

**Files:**
- Modify: `crates/noriba-config/src/lib.rs` (add `pub mod workspace_io;`)
- Create: `crates/noriba-config/src/workspace_io.rs` (path + load + save_atomic + broken 退避 + inline tests)

**Interfaces:**
- Consumes: `crate::workspace::{WorkspaceState, CURRENT_WORKSPACE_SCHEMA_VERSION}` (from Task 1).
- Produces:
  - `pub struct WorkspacePath { pub file: PathBuf }` + `pub fn default_workspace_path() -> PathBuf` + `impl WorkspacePath { pub fn default() -> Self; }`
  - `pub fn load(path: &WorkspacePath) -> Option<WorkspaceState>` — None on missing/broken/mismatch, side effect: broken 退避
  - `pub fn save_atomic(path: &WorkspacePath, state: &WorkspaceState) -> std::io::Result<()>`
- Task 3 (persist adapter) consumes these.

- [ ] **Step 1: Register the module**

Edit `crates/noriba-config/src/lib.rs`, add:

```rust
pub mod workspace_io;
```

- [ ] **Step 2: Write the failing tests first (TDD)**

Create `crates/noriba-config/src/workspace_io.rs` with only the tests block first:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::{CURRENT_WORKSPACE_SCHEMA_VERSION, WorkspaceState};
    use std::fs;
    use tempfile::TempDir;

    fn empty_state() -> WorkspaceState {
        WorkspaceState {
            schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
            sidebar_width: 288.0,
            active_project: None,
            active_terminal: None,
            expanded_projects: vec![],
            projects: vec![],
        }
    }

    fn tmp_workspace_path() -> (TempDir, WorkspacePath) {
        let dir = TempDir::new().unwrap();
        let path = WorkspacePath { file: dir.path().join("workspace.toml") };
        (dir, path)
    }

    #[test]
    fn load_missing_returns_none_without_warning() {
        let (_dir, path) = tmp_workspace_path();
        assert!(load(&path).is_none());
    }

    #[test]
    fn save_creates_parent_dir_and_file() {
        let dir = TempDir::new().unwrap();
        let deep = dir.path().join("subdir").join("workspace.toml");
        let path = WorkspacePath { file: deep.clone() };
        save_atomic(&path, &empty_state()).unwrap();
        assert!(deep.exists());
    }

    #[test]
    fn save_then_load_round_trips() {
        let (_dir, path) = tmp_workspace_path();
        let original = empty_state();
        save_atomic(&path, &original).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded, original);
    }

    #[test]
    fn broken_toml_is_quarantined_and_load_returns_none() {
        let (dir, path) = tmp_workspace_path();
        fs::write(&path.file, "this is definitely not = valid ][ toml").unwrap();
        let result = load(&path);
        assert!(result.is_none());
        // Original file gone; a .broken.<timestamp> sibling appears.
        assert!(!path.file.exists(), "broken file should have been renamed");
        let siblings: Vec<_> = fs::read_dir(dir.path()).unwrap().collect::<Result<_, _>>().unwrap();
        assert!(
            siblings.iter().any(|e| {
                e.file_name().to_string_lossy().starts_with("workspace.toml.broken.")
            }),
            "expected a workspace.toml.broken.<ts> sibling; got {:?}",
            siblings.iter().map(|e| e.file_name()).collect::<Vec<_>>(),
        );
    }

    #[test]
    fn schema_mismatch_is_quarantined_and_load_returns_none() {
        let (_dir, path) = tmp_workspace_path();
        let text = "schema_version = 999\nsidebar_width = 200.0\nexpanded_projects = []\nprojects = []\n";
        fs::write(&path.file, text).unwrap();
        assert!(load(&path).is_none());
        assert!(!path.file.exists());
    }

    #[test]
    fn atomic_write_leaves_no_tmp_file_on_success() {
        let (dir, path) = tmp_workspace_path();
        save_atomic(&path, &empty_state()).unwrap();
        let tmp_leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .filter(|n| n.to_string_lossy().starts_with("workspace.toml.tmp."))
            .collect();
        assert!(tmp_leftovers.is_empty(), "no .tmp file should remain: {tmp_leftovers:?}");
    }

    #[test]
    fn default_workspace_path_ends_with_noriba_workspace_toml() {
        let p = default_workspace_path();
        let tail: PathBuf = p.iter().rev().take(2).collect::<PathBuf>();
        let tail_str = tail.to_string_lossy();
        assert!(tail_str.contains("workspace.toml"), "got {p:?}");
        assert!(tail_str.contains("noriba"), "got {p:?}");
    }
}
```

- [ ] **Step 3: Run tests to verify they fail**

Run: `cargo test -p noriba-config workspace_io`
Expected: FAIL — `load` / `save_atomic` / `WorkspacePath` / `default_workspace_path` undefined.

- [ ] **Step 4: Write the minimal implementation**

Prepend the following above the `#[cfg(test)] mod tests` block:

```rust
//! Workspace I/O (spec §5.3, §7). Path resolution + atomic write + graceful
//! load with broken-file quarantine. Pure Rust — no windows crate dep.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::workspace::{CURRENT_WORKSPACE_SCHEMA_VERSION, WorkspaceState};

#[derive(Debug, Clone)]
pub struct WorkspacePath {
    pub file: PathBuf,
}

impl WorkspacePath {
    pub fn default() -> Self {
        Self { file: default_workspace_path() }
    }
}

/// Default: `%APPDATA%\noriba\workspace.toml`. Falls back to `.\noriba\workspace.toml`
/// when APPDATA is unset (matches `default_path()` for config.toml).
pub fn default_workspace_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("noriba").join("workspace.toml")
}

/// Load the workspace. Returns `None` for:
/// - file not found (silent, first-run mode);
/// - I/O error, TOML parse error, schema_version mismatch, semantic invalid
///   (WARN log, side effect: quarantine as `<path>.broken.<UTC-ISO>`).
///
/// The signature deliberately never surfaces an error because a broken workspace
/// must not stop the user from opening a terminal — first-run mode is a valid
/// recovery.
pub fn load(path: &WorkspacePath) -> Option<WorkspaceState> {
    let text = match std::fs::read_to_string(&path.file) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            // First-run is silent; no log noise for the normal empty state.
            return None;
        }
        Err(e) => {
            tracing::warn!(path = %path.file.display(), error = %e, "failed to read workspace; using defaults");
            return None;
        }
    };
    match toml::from_str::<WorkspaceState>(&text) {
        Ok(ws) if ws.schema_version == CURRENT_WORKSPACE_SCHEMA_VERSION => Some(ws),
        Ok(ws) => {
            tracing::warn!(
                path = %path.file.display(),
                found = ws.schema_version,
                expected = CURRENT_WORKSPACE_SCHEMA_VERSION,
                "workspace schema_version mismatch; quarantining and using defaults",
            );
            quarantine_broken(&path.file);
            None
        }
        Err(e) => {
            tracing::warn!(path = %path.file.display(), error = %e, "failed to parse workspace; quarantining and using defaults");
            quarantine_broken(&path.file);
            None
        }
    }
}

/// Atomic write: `write(<tmp>)` + `rename(<tmp>, <target>)`. Creates parent
/// dirs as needed. Errors bubble up to the caller (the save thread logs +
/// preserves `latest` for retry).
pub fn save_atomic(path: &WorkspacePath, state: &WorkspaceState) -> io::Result<()> {
    let target = &path.file;
    let parent = target.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "workspace path has no parent")
    })?;
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!("workspace.toml.tmp.{}", std::process::id()));
    let text = toml::to_string_pretty(state)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    // Write via std::fs::File so a partial write leaves the .tmp visible (which
    // the next rename overwrites). std::fs::write would also work; we use the
    // File form to be explicit about flush semantics.
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
    }
    // atomic on Windows (ReplaceFileW) and POSIX
    match std::fs::rename(&tmp, target) {
        Ok(()) => Ok(()),
        Err(e) => {
            // best-effort cleanup so tmp files don't accumulate
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

fn quarantine_broken(target: &Path) {
    let ts = utc_basic_iso_now();
    let quarantined = target.with_file_name(format!(
        "{}.broken.{}",
        target.file_name().unwrap().to_string_lossy(),
        ts,
    ));
    if let Err(e) = std::fs::rename(target, &quarantined) {
        tracing::warn!(
            path = %target.display(),
            error = %e,
            "failed to quarantine broken workspace file",
        );
    }
}

fn utc_basic_iso_now() -> String {
    // "20260915T143000Z" — UTC basic ISO 8601, second precision. Hand-rolled
    // to avoid pulling chrono/time just for a timestamp string.
    let dur = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs() as i64;
    let (y, m, d, hh, mm, ss) = ymd_hms_from_unix_secs(secs);
    format!("{:04}{:02}{:02}T{:02}{:02}{:02}Z", y, m, d, hh, mm, ss)
}

fn ymd_hms_from_unix_secs(secs: i64) -> (i32, u32, u32, u32, u32, u32) {
    // Civil-from-days algorithm (Howard Hinnant, public domain). Handles
    // negative secs gracefully via Euclidean division, but this project only
    // needs post-1970 timestamps.
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let hh = (secs_of_day / 3600) as u32;
    let mm = ((secs_of_day % 3600) / 60) as u32;
    let ss = (secs_of_day % 60) as u32;
    // Days since 1970-01-01 → (y, m, d)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i32 + era as i32 * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d, hh, mm, ss)
}
```

- [ ] **Step 5: Run tests to verify they pass**

Run: `cargo test -p noriba-config workspace_io`
Expected: PASS (7 tests).

- [ ] **Step 6: Full workspace build + clippy**

Run: `cargo build --workspace` — clean.
Run: `cargo clippy --workspace --all-targets -- -D warnings` — clean. Any nit like `ymd_hms_from_unix_secs`'s naming or the `let y = if ...` shadow will be caught here; fix inline.

- [ ] **Step 7: Commit**

```bash
git add crates/noriba-config/src/lib.rs crates/noriba-config/src/workspace_io.rs
git commit -m "feat(config): add workspace I/O with atomic save and broken quarantine"
```

---

### Task 3: Persist adapter (`noriba-gui/src/state/persist.rs`)

**Files:**
- Modify: `crates/noriba-gui/src/state/ids.rs` (add `from_uuid` / `into_uuid` API to `ProjectId` and `TerminalId`)
- Modify: `crates/noriba-gui/src/state/mod.rs` (add `pub mod persist;`)
- Create: `crates/noriba-gui/src/state/persist.rs` (SaveHandle + adapter + tests)

**Interfaces:**
- Consumes: `noriba_config::workspace::{WorkspaceState, PersistedProject, PersistedTerminalSpec, PersistedShellChoice, CURRENT_WORKSPACE_SCHEMA_VERSION}` (Task 1), `noriba_config::workspace_io::{WorkspacePath, save_atomic}` (Task 2), local `AppState` / `Project` / `TerminalSpec` / `ShellChoice` / `ProjectId` / `TerminalId`.
- Produces:
  - `pub struct SaveHandle` with `pub fn spawn(path: WorkspacePath) -> Self`, `pub fn mark_dirty(&self, snapshot: WorkspaceState)`, `pub fn flush_and_join(self)`.
  - `WorkspaceState::from_app_state(state: &AppState) -> WorkspaceState` (impl block for the foreign type via new-type wrapper if orphan rule bites, or a free function `pub fn snapshot(state: &AppState) -> WorkspaceState`). Prefer the free function to avoid orphan-rule contortions.
  - `AppState::from_workspace(ws: &WorkspaceState) -> AppState` (this IS in-crate so impl block on AppState is fine).
  - `ProjectId::from_uuid(u: Uuid) -> Self` / `ProjectId::into_uuid(self) -> Uuid` (same for `TerminalId`).
- Task 4 (App integration) consumes `SaveHandle` + `snapshot(&AppState)` + `AppState::from_workspace`.

- [ ] **Step 1: Extend the ID API**

Edit `crates/noriba-gui/src/state/ids.rs`, add to both `ProjectId` and `TerminalId`:

```rust
impl ProjectId {
    pub fn from_uuid(u: Uuid) -> Self { Self(u) }
    pub fn into_uuid(self) -> Uuid { self.0 }
}

impl TerminalId {
    pub fn from_uuid(u: Uuid) -> Self { Self(u) }
    pub fn into_uuid(self) -> Uuid { self.0 }
}
```

Also extend the existing tests in that file:

```rust
    #[test]
    fn round_trip_through_uuid() {
        let orig = ProjectId::new();
        let round = ProjectId::from_uuid(orig.into_uuid());
        assert_eq!(orig, round);
    }
```

Run: `cargo test -p noriba-gui state::ids` — PASS (new test + existing).

- [ ] **Step 2: Register the persist module**

Edit `crates/noriba-gui/src/state/mod.rs`, add:

```rust
pub mod persist;
```

- [ ] **Step 3: Write the failing tests first (TDD)**

Create `crates/noriba-gui/src/state/persist.rs` with only the tests block first:

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::app_state::AppState;
    use crate::state::ids::{ProjectId, TerminalId};
    use crate::state::project::{Project, TerminalSpec};
    use crate::state::shell_choice::ShellChoice;
    use noriba_config::workspace::CURRENT_WORKSPACE_SCHEMA_VERSION;
    use std::path::PathBuf;
    use std::time::Duration;
    use tempfile::TempDir;

    fn seeded_with_one_wsl() -> AppState {
        let (mut state, pid) = AppState::seeded();
        let tid = TerminalId::new();
        let spec = TerminalSpec {
            id: tid,
            shell: ShellChoice::Wsl { distro: Some("Ubuntu".into()) },
            name: "wsl".into(),
            cwd: None,
        };
        state.projects.iter_mut().find(|p| p.id == pid).unwrap().terminals.push(spec);
        state.active_terminal = Some(tid);
        state
    }

    #[test]
    fn snapshot_captures_persisted_fields() {
        let state = seeded_with_one_wsl();
        let ws = snapshot(&state);
        assert_eq!(ws.schema_version, CURRENT_WORKSPACE_SCHEMA_VERSION);
        assert_eq!(ws.sidebar_width, AppState::SIDEBAR_INITIAL_PX);
        assert_eq!(ws.projects.len(), 1);
        assert_eq!(ws.projects[0].name, "General");
        assert!(ws.projects[0].is_default);
        assert_eq!(ws.projects[0].terminals.len(), 1);
        assert_eq!(ws.projects[0].terminals[0].name, "wsl");
        assert_eq!(ws.projects[0].terminals[0].cwd, None);
        assert!(matches!(
            ws.projects[0].terminals[0].shell,
            noriba_config::workspace::PersistedShellChoice::Wsl { distro: Some(ref d) } if d == "Ubuntu"
        ));
    }

    #[test]
    fn expanded_projects_are_sorted_in_snapshot() {
        // Insert projects in reverse order, confirm snapshot Vec is sorted by Uuid bytes.
        let (mut state, _) = AppState::seeded();
        let extra_ids = [ProjectId::new(), ProjectId::new(), ProjectId::new()];
        for id in extra_ids {
            state.projects.push(Project {
                id,
                name: format!("p-{}", id.into_uuid()),
                is_default: false,
                terminals: vec![],
            });
            state.expanded_projects.insert(id);
        }
        let ws = snapshot(&state);
        let mut sorted = ws.expanded_projects.clone();
        sorted.sort();
        assert_eq!(ws.expanded_projects, sorted);
    }

    #[test]
    fn snapshot_then_from_workspace_round_trips() {
        let orig = seeded_with_one_wsl();
        let ws = snapshot(&orig);
        let round = AppState::from_workspace(&ws);
        assert_eq!(round.projects.len(), orig.projects.len());
        assert_eq!(round.sidebar_width, orig.sidebar_width);
        assert_eq!(round.active_project, orig.active_project);
        assert_eq!(round.active_terminal, orig.active_terminal);
        assert_eq!(round.expanded_projects, orig.expanded_projects);
        // Ephemeral / derived fields reset to defaults on restore
        assert_eq!(round.preview_scroll_offset, 0);
        assert_eq!(round.preview_visible_count, 0);
        assert!(round.hover_widget.is_none());
    }

    #[test]
    fn save_thread_writes_after_debounce() {
        let dir = TempDir::new().unwrap();
        let path = noriba_config::workspace_io::WorkspacePath {
            file: dir.path().join("workspace.toml"),
        };
        let handle = SaveHandle::spawn(path.clone());
        handle.mark_dirty(snapshot(&seeded_with_one_wsl()));
        // 500ms debounce + generous slack for CI
        std::thread::sleep(Duration::from_millis(900));
        assert!(path.file.exists(), "workspace.toml should have been written");
        handle.flush_and_join();
    }

    #[test]
    fn coalesces_burst_of_marks() {
        let dir = TempDir::new().unwrap();
        let path = noriba_config::workspace_io::WorkspacePath {
            file: dir.path().join("workspace.toml"),
        };
        let handle = SaveHandle::spawn(path.clone());
        // 20 marks in rapid succession → still only 1 write after the last one
        // stops resetting the debounce timer.
        for _ in 0..20 {
            handle.mark_dirty(snapshot(&seeded_with_one_wsl()));
            std::thread::sleep(Duration::from_millis(20));  // < 500ms debounce
        }
        std::thread::sleep(Duration::from_millis(900));
        let mtime_1 = std::fs::metadata(&path.file).unwrap().modified().unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let mtime_2 = std::fs::metadata(&path.file).unwrap().modified().unwrap();
        // File written once, mtime stable across a second look after the burst.
        assert_eq!(mtime_1, mtime_2);
        handle.flush_and_join();
    }

    #[test]
    fn flush_and_join_writes_pending_snapshot_synchronously() {
        let dir = TempDir::new().unwrap();
        let path = noriba_config::workspace_io::WorkspacePath {
            file: dir.path().join("workspace.toml"),
        };
        let handle = SaveHandle::spawn(path.clone());
        handle.mark_dirty(snapshot(&seeded_with_one_wsl()));
        // Do NOT sleep: flush_and_join must persist the pending snapshot before
        // returning, even though the debounce timer has not fired.
        handle.flush_and_join();
        assert!(path.file.exists(), "flush_and_join should have written before returning");
    }
}
```

- [ ] **Step 4: Run tests to verify they fail**

Run: `cargo test -p noriba-gui state::persist`
Expected: FAIL — `SaveHandle` / `snapshot` / `AppState::from_workspace` undefined.

- [ ] **Step 5: Write the minimal implementation**

Prepend the following above the `#[cfg(test)] mod tests` block in `crates/noriba-gui/src/state/persist.rs`:

```rust
//! Workspace persistence adapter (spec §5). Bridges `AppState` (runtime UI
//! state) and `WorkspaceState` (serialized schema), plus a background save
//! thread that debounces mutations at 500ms.

use std::collections::HashSet;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use noriba_config::workspace::{
    CURRENT_WORKSPACE_SCHEMA_VERSION, PersistedProject, PersistedShellChoice,
    PersistedTerminalSpec, WorkspaceState,
};
use noriba_config::workspace_io::{WorkspacePath, save_atomic};

use crate::state::app_state::AppState;
use crate::state::ids::{ProjectId, TerminalId};
use crate::state::project::{Project, TerminalSpec};
use crate::state::shell_choice::ShellChoice;
use crate::widget_id::WidgetId;

// ─── AppState → WorkspaceState ──────────────────────────────────────────

pub fn snapshot(state: &AppState) -> WorkspaceState {
    let mut expanded: Vec<uuid::Uuid> = state
        .expanded_projects
        .iter()
        .map(|p| p.into_uuid())
        .collect();
    expanded.sort();  // stable TOML output (spec §4.3)
    WorkspaceState {
        schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
        sidebar_width: state.sidebar_width,
        active_project: state.active_project.map(|p| p.into_uuid()),
        active_terminal: state.active_terminal.map(|t| t.into_uuid()),
        expanded_projects: expanded,
        projects: state.projects.iter().map(persisted_project).collect(),
    }
}

fn persisted_project(p: &Project) -> PersistedProject {
    PersistedProject {
        id: p.id.into_uuid(),
        name: p.name.clone(),
        is_default: p.is_default,
        terminals: p.terminals.iter().map(persisted_terminal).collect(),
    }
}

fn persisted_terminal(t: &TerminalSpec) -> PersistedTerminalSpec {
    PersistedTerminalSpec {
        id: t.id.into_uuid(),
        name: t.name.clone(),
        cwd: t.cwd.clone(),
        shell: persisted_shell(&t.shell),
    }
}

fn persisted_shell(s: &ShellChoice) -> PersistedShellChoice {
    match s {
        ShellChoice::PowerShell5 => PersistedShellChoice::PowerShell5,
        ShellChoice::PowerShell7 => PersistedShellChoice::PowerShell7,
        ShellChoice::Wsl { distro } => PersistedShellChoice::Wsl { distro: distro.clone() },
    }
}

// ─── WorkspaceState → AppState ──────────────────────────────────────────

impl AppState {
    pub fn from_workspace(ws: &WorkspaceState) -> Self {
        let projects: Vec<Project> = ws.projects.iter().map(project_from_persisted).collect();
        let expanded_projects: HashSet<ProjectId> = ws
            .expanded_projects
            .iter()
            .copied()
            .map(ProjectId::from_uuid)
            .collect();
        Self {
            projects,
            active_project: ws.active_project.map(ProjectId::from_uuid),
            active_terminal: ws.active_terminal.map(TerminalId::from_uuid),
            sidebar_width: ws.sidebar_width,
            expanded_projects,
            preview_scroll_offset: 0,       // ensure_preview_visible が active_terminal から派生
            preview_visible_count: 0,       // build_widget_tree が 1 frame 目で更新
            hover_widget: None,
            focused_widget: WidgetId::MainTerminal,  // spec §5.4 固定
        }
    }
}

fn project_from_persisted(p: &PersistedProject) -> Project {
    Project {
        id: ProjectId::from_uuid(p.id),
        name: p.name.clone(),
        is_default: p.is_default,
        terminals: p.terminals.iter().map(terminal_from_persisted).collect(),
    }
}

fn terminal_from_persisted(t: &PersistedTerminalSpec) -> TerminalSpec {
    TerminalSpec {
        id: TerminalId::from_uuid(t.id),
        name: t.name.clone(),
        cwd: t.cwd.clone(),
        shell: shell_from_persisted(&t.shell),
    }
}

fn shell_from_persisted(s: &PersistedShellChoice) -> ShellChoice {
    match s {
        PersistedShellChoice::PowerShell5 => ShellChoice::PowerShell5,
        PersistedShellChoice::PowerShell7 => ShellChoice::PowerShell7,
        PersistedShellChoice::Wsl { distro } => ShellChoice::Wsl { distro: distro.clone() },
    }
}

// ─── SaveHandle: background debounced save thread ────────────────────────

enum SaveMsg {
    Dirty(WorkspaceState),
    Flush(mpsc::Sender<()>),
    Shutdown,
}

pub struct SaveHandle {
    tx: mpsc::Sender<SaveMsg>,
    thread: Option<JoinHandle<()>>,
}

impl SaveHandle {
    pub fn spawn(path: WorkspacePath) -> Self {
        let (tx, rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("noriba-workspace-save".into())
            .spawn(move || run_save_loop(rx, path))
            .expect("save thread spawn");
        Self { tx, thread: Some(thread) }
    }

    pub fn mark_dirty(&self, snapshot: WorkspaceState) {
        // Ignore send errors: the save thread being gone means shutdown is
        // already underway; another mark_dirty is a no-op in that state.
        let _ = self.tx.send(SaveMsg::Dirty(snapshot));
    }

    /// Consume the handle: send Flush (sync ack, 500ms deadline) then
    /// Shutdown, join the thread. Called from WM_CLOSE (Task 6).
    pub fn flush_and_join(mut self) {
        let (ack_tx, ack_rx) = mpsc::channel();
        if self.tx.send(SaveMsg::Flush(ack_tx)).is_ok() {
            let _ = ack_rx.recv_timeout(Duration::from_millis(500));
        }
        let _ = self.tx.send(SaveMsg::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn run_save_loop(rx: mpsc::Receiver<SaveMsg>, path: WorkspacePath) {
    let debounce = Duration::from_millis(500);
    let idle = Duration::from_secs(3600);
    let mut latest: Option<WorkspaceState> = None;
    let mut last_dirty_at: Option<Instant> = None;

    loop {
        let timeout = match last_dirty_at {
            Some(t) => (t + debounce).saturating_duration_since(Instant::now()),
            None => idle,
        };
        match rx.recv_timeout(timeout) {
            Ok(SaveMsg::Dirty(snap)) => {
                latest = Some(snap);
                last_dirty_at = Some(Instant::now());
            }
            Ok(SaveMsg::Flush(ack)) => {
                if let Some(s) = latest.take() {
                    if let Err(e) = save_atomic(&path, &s) {
                        tracing::warn!(error = %e, "workspace save failed during flush");
                        // Do not restore latest — flush's job is best-effort;
                        // dropping the pending snapshot is acceptable on shutdown.
                    }
                }
                last_dirty_at = None;
                let _ = ack.send(());
            }
            Ok(SaveMsg::Shutdown) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if let Some(s) = latest.take() {
                    if let Err(e) = save_atomic(&path, &s) {
                        tracing::warn!(error = %e, "workspace save failed; will retry on next mark_dirty");
                        // Preserve the snapshot for the next mark_dirty to
                        // replace, or the next timeout to retry.
                        latest = Some(s);
                        continue;  // do not clear last_dirty_at
                    }
                }
                last_dirty_at = None;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}
```

- [ ] **Step 6: Run tests to verify they pass**

Run: `cargo test -p noriba-gui state::persist`
Expected: PASS (6 persist tests, timing-sensitive ones use ~900ms sleep and CI slack).

- [ ] **Step 7: Full workspace build + clippy**

Run: `cargo build --workspace` — clean.
Run: `cargo clippy --workspace --all-targets -- -D warnings` — clean.

- [ ] **Step 8: Commit**

```bash
git add crates/noriba-gui/src/state/ids.rs crates/noriba-gui/src/state/mod.rs \
        crates/noriba-gui/src/state/persist.rs
git commit -m "feat(gui): add persist adapter and background save thread"
```

---

### Task 4: Wire mark_dirty into App mutation sites

**Files:**
- Modify: `crates/noriba-gui/src/app.rs` (add `save: Option<SaveHandle>` field, `mark_dirty()` method, call from every mutation site)

**Interfaces:**
- Consumes: `SaveHandle` (Task 3), `snapshot(&AppState)` (Task 3).
- Produces: `App::mark_dirty()` internal method — private, called from within App methods.
- Task 5 (`App::new`) constructs the `SaveHandle` and stores it into `save`. Task 6 (WM_CLOSE) takes it.

This task focuses ONLY on the mark_dirty plumbing at mutation sites. `App::new` still constructs `save: None` (no save thread yet); Task 5 flips it to `Some(SaveHandle::spawn(...))`. Every `mark_dirty()` call is a no-op while `save` is None (safe pre-Task-5 landing).

- [ ] **Step 1: Add the field and method**

Edit `crates/noriba-gui/src/app.rs`. Find the `pub struct App { ... }` definition and add:

```rust
    // Set by App::new (Task 5). Taken by WM_CLOSE (Task 6). None means either
    // pre-Task-5 landing state or post-shutdown — mark_dirty is a no-op in
    // both cases.
    pub(crate) save: Option<crate::state::persist::SaveHandle>,
```

In `App::new` (wherever the struct is currently constructed), add `save: None` alongside the other fields.

Add a private method:

```rust
impl App {
    fn mark_dirty(&self) {
        if let Some(save) = self.save.as_ref() {
            save.mark_dirty(crate::state::persist::snapshot(&self.state));
        }
    }
}
```

- [ ] **Step 2: Identify mutation sites (audit)**

Grep for `self.state.` mutations in `app.rs`:

```
grep -n 'self\.state\.' crates/noriba-gui/src/app.rs
```

Expected mutation categories (spec §5.2 of persist design):
- `set_active_terminal`, `set_active_project` — via `AppState::set_active_terminal` / `set_active_project`
- `close_terminal` — spec §5.5 lifecycle
- `toggle_expanded`
- Splitter drag: `self.state.sidebar_width = splitter_width_at(...)` (see app.rs:395)
- Terminal spawn: `App::spawn_terminal` and any variant (new project add is P5)
- OSC 0/2 name auto-update loop (render pass, spec §5.6): if `spec.name = latest_title.to_string()` runs, `mark_dirty`

- [ ] **Step 3: Call `self.mark_dirty()` at each mutation site**

For each identified site, add `self.mark_dirty();` on the line immediately after the mutation completes. Grouped mutations (e.g., `set_active_terminal` which does 4 sub-mutations) get exactly one `mark_dirty()` at the end of the containing App method.

Splitter drag is the frequent case: place the `mark_dirty()` inside the drag-position update method (`drag_splitter_to` or whatever it's called at app.rs:390-395); it fires per mouse-move but the debounce absorbs the burst.

OSC 0/2 name update in the render pass: only call `mark_dirty()` when at least one title actually changed this frame (i.e., inside the `if latest_title != spec.name.as_str() && !latest_title.is_empty()` branch).

- [ ] **Step 4: Add a test that mutation triggers save**

Add to `crates/noriba-gui/tests/persist_integration.rs` (or an inline `#[cfg(test)] mod tests` in app.rs if App can be constructed without a Windows event loop — check the existing test patterns in app.rs first):

```rust
// Integration test: mutation → mark_dirty → save thread writes to tempfile.
// If App::new requires a real Direct2D surface (Windows-only), this test is
// gated with `#[cfg(target_os = "windows")]` under `crates/noriba-gui/tests/`.
// If AppState can be exercised directly (no App wrapper needed), prefer the
// pure-Rust unit test approach — this coverage may already be provided by
// Task 3's `save_thread_writes_after_debounce` test, in which case skip
// re-covering here to avoid duplicate seat cost.
```

**Judgment call**: Task 3's `save_thread_writes_after_debounce` already covers the SaveHandle mechanics on any target. If the App-level wiring test would require a real Windows event loop, defer to Manual QA (Task 7 Persist section 2) instead of adding a fragile integration test. Record the judgment in the commit body.

- [ ] **Step 5: Run tests + clippy**

Run: `cargo test --workspace` — all green.
Run: `cargo clippy --workspace --all-targets -- -D warnings` — clean.

- [ ] **Step 6: Commit**

```bash
git add crates/noriba-gui/src/app.rs
git commit -m "feat(gui): wire mark_dirty into App mutation sites"
```

---

### Task 5: Restore/first-run flow in App::new + CLI wiring

**Files:**
- Modify: `crates/noriba-gui/src/app.rs` (`App::new` signature + restore/first-run branch)
- Modify: `crates/noriba-gui/src/main.rs` (workspace load + CLI --shell interaction + pass through to `App::new`)

**Interfaces:**
- Consumes: `AppState::from_workspace` (Task 3), `noriba_config::workspace_io::{WorkspacePath, load}` (Task 2), `SaveHandle::spawn` (Task 3), existing `App::spawn_terminal` / `App::seed_default_project` machinery.
- Produces: `App::new(config, workspace: Option<WorkspaceState>, cli_shell: Option<ShellChoice>) -> Result<App, AppError>` (or the equivalent existing signature extended). Task 6 (WM_CLOSE) reads `app.save`.

- [ ] **Step 1: Extend `App::new` signature**

Update `App::new` to accept `workspace: Option<WorkspaceState>` alongside its existing parameters. Preserve every other parameter.

- [ ] **Step 2: Branch on workspace presence**

Inside `App::new`, before session spawn:

```rust
let (state, sessions, initial_dirty) = match workspace {
    Some(ws) => restore_from_workspace(ws)?,
    None => first_run(cli_shell)?,
};
```

Where `restore_from_workspace` and `first_run` are new private free functions in app.rs.

- [ ] **Step 3: Implement `restore_from_workspace`**

```rust
fn restore_from_workspace(
    ws: WorkspaceState,
) -> Result<(AppState, HashMap<TerminalId, Session>, bool), AppError> {
    let mut state = AppState::from_workspace(&ws);
    let mut sessions = HashMap::new();
    let mut partial_failure = false;

    // Sequential spawn in project.terminals[] order (spec §6.2).
    // Collect failed spec ids to remove them after the walk (mutating state
    // during the iteration is awkward).
    let mut failed: Vec<TerminalId> = Vec::new();
    for project in &state.projects {
        for spec in &project.terminals {
            let pty_spec = pty_spec_for(spec);
            match spawn_session(&pty_spec) {
                Ok(session) => { sessions.insert(spec.id, session); }
                Err(e) => {
                    tracing::warn!(
                        terminal_id = %spec.id.into_uuid(),
                        shell = ?spec.shell,
                        error = %e,
                        "restore: failed to spawn shell for persisted terminal; skipping"
                    );
                    failed.push(spec.id);
                    partial_failure = true;
                }
            }
        }
    }
    // Remove failed specs from AppState (workspace.toml will be re-saved
    // by the initial mark_dirty below).
    for tid in failed {
        state.close_terminal(tid);
    }

    // ensure_preview_visible for the restored active_terminal
    if let Some(tid) = state.active_terminal {
        state.ensure_preview_visible(tid);
    }

    let session_count: usize = state.projects.iter().map(|p| p.terminals.len()).sum();
    tracing::info!(projects = state.projects.len(), sessions = session_count, "workspace restored");

    Ok((state, sessions, partial_failure))
}
```

Where `pty_spec_for` and `spawn_session` are existing helpers (or thin new wrappers over what `App::spawn_terminal` does today); if a wrapper is needed, extract it cleanly with a one-line comment naming Task 5 as the extraction reason.

- [ ] **Step 4: Implement `first_run`**

```rust
fn first_run(
    cli_shell: Option<ShellChoice>,
) -> Result<(AppState, HashMap<TerminalId, Session>, bool), AppError> {
    let (mut state, pid) = AppState::seeded();
    let shell = cli_shell.unwrap_or_else(default_first_run_shell);
    let spec = TerminalSpec {
        id: TerminalId::new(),
        shell,
        name: String::new(),  // OSC 0/2 will fill it
        cwd: None,
    };
    let pty_spec = pty_spec_for(&spec);
    let session = spawn_session(&pty_spec)?;
    let tid = spec.id;
    state.projects.iter_mut().find(|p| p.id == pid).unwrap().terminals.push(spec);
    state.active_terminal = Some(tid);
    let mut sessions = HashMap::new();
    sessions.insert(tid, session);
    Ok((state, sessions, true))  // initial dirty = true so first save fires
}
```

- [ ] **Step 5: Wire SaveHandle into App::new tail**

After the branch runs:

```rust
let save = SaveHandle::spawn(WorkspacePath::default());
let mut app = App { state, sessions, save: Some(save), /* ... other fields ... */ };
if initial_dirty {
    app.mark_dirty();
}
Ok(app)
```

- [ ] **Step 6: Update main.rs**

Edit `crates/noriba-gui/src/main.rs`:

```rust
// After Config::load_or_default() and CLI parse:
let workspace = noriba_config::workspace_io::load(&noriba_config::workspace_io::WorkspacePath::default());

// --shell interaction (spec §6.3):
let cli_shell = if workspace.is_some() && cli.shell.is_some() {
    tracing::warn!(
        "workspace restored from %APPDATA%\\noriba\\workspace.toml; --shell {:?} ignored",
        cli.shell,
    );
    None  // ignore --shell when restoring
} else {
    cli.shell
};

let app = App::new(config, workspace, cli_shell)?;
```

- [ ] **Step 7: Manual smoke test** (Windows only, non-automated)

Since this task changes startup semantics, run once to sanity-check:

```
cargo run -p noriba-gui -- --shell wsl
```

Confirm:
- First run: window opens with 1 WSL terminal (as before v0.3.0).
- Close with ✕.
- Run again with same command: warn log about "--shell ignored", 1 WSL terminal restored from workspace.toml.

If the smoke run fails, iterate; do not commit a broken startup path.

- [ ] **Step 8: Run tests + clippy**

Run: `cargo test --workspace` — green.
Run: `cargo clippy --workspace --all-targets -- -D warnings` — clean.

- [ ] **Step 9: Commit**

```bash
git add crates/noriba-gui/src/app.rs crates/noriba-gui/src/main.rs
git commit -m "feat(gui): App::new restore/first-run branch and --shell CLI wiring"
```

---

### Task 6: WM_CLOSE flush_and_join

**Files:**
- Modify: `crates/noriba-gui/src/window.rs` (WM_CLOSE handler adds `flush_and_join` before `PostQuitMessage`)

**Interfaces:**
- Consumes: `App.save: Option<SaveHandle>` (Task 4), `SaveHandle::flush_and_join(self)` (Task 3).
- Produces: no external interface change.

- [ ] **Step 1: Locate the current WM_CLOSE handler**

Grep to confirm the current shape (v0.3.0 pristine):

```
grep -n 'WM_CLOSE' crates/noriba-gui/src/window.rs
```

Expected (from v0.3.0 tag):

```rust
WM_CLOSE => {
    call_handler(DispatchOp::Close);
    PostQuitMessage(0);
    LRESULT(0)
}
```

- [ ] **Step 2: Add flush_and_join**

Modify the WM_CLOSE arm to take the SaveHandle out of App and flush before quitting:

```rust
WM_CLOSE => {
    call_handler(DispatchOp::Close);
    // Take ownership out of App; flush_and_join sends Flush (500ms ack
    // deadline) + Shutdown and joins the save thread with a bounded
    // wait so shutdown never hangs.
    if let Some(save) = self.app.save.take() {
        save.flush_and_join();
    }
    PostQuitMessage(0);
    LRESULT(0)
}
```

The exact path to reach `self.app.save` depends on the handler's `self` type (it's the wnd_proc's `WindowHandler` per the existing `call_handler(...)` pattern). If `self.app` isn't the accessor name in this codebase, adapt to whatever `call_handler` reaches — the goal is: from inside the WM_CLOSE arm, mutate the App instance's `save: Option<SaveHandle>`.

- [ ] **Step 3: Build + run tests**

Run: `cargo build --release -p noriba-gui` — clean.
Run: `cargo test --workspace` — green (no new tests here; this is covered by Manual QA Persist section 6 and by Task 3's `flush_and_join_writes_pending_snapshot_synchronously` unit test).
Run: `cargo clippy --workspace --all-targets -- -D warnings` — clean.

- [ ] **Step 4: Manual smoke** (Windows)

```
cargo run -p noriba-gui
```

- Open, resize splitter, close with ✕.
- Inspect `%APPDATA%\noriba\workspace.toml` — should be present with the new `sidebar_width` reflecting the resize.
- Task Manager kill (do NOT click ✕) and check: last mark_dirty within 500ms is expected to be lost — this is the documented tradeoff, not a bug.

- [ ] **Step 5: Commit**

```bash
git add crates/noriba-gui/src/window.rs
git commit -m "feat(gui): flush workspace save on WM_CLOSE before PostQuitMessage"
```

---

### Task 7: Manual QA v0.3.1

**Files:**
- Create: `docs/manual-qa-v0.3.1.md`

**Interfaces:**
- Consumes: existing `docs/manual-qa-v0.3.0.md` (template), the assembled feature branch tip.
- Produces: `docs/manual-qa-v0.3.1.md` — QA gate for merge + tag decision.

- [ ] **Step 1: Copy the v0.3.0 template**

```bash
cp docs/manual-qa-v0.3.0.md docs/manual-qa-v0.3.1.md
```

Update at the top of the new file: title from `v0.3.0` to `v0.3.1`, commit reference to the feature branch's tip, environment metadata to today's date.

- [ ] **Step 2: Re-run every functional section**

Walk through all 12 sections of the v0.3.0 QA doc. Each section that passed in v0.3.0 must pass identically here — this is the "no visible regression" evidence.

For each section, tick the checkbox and write a one-line result. If any section fails, stop and escalate: the persist wiring introduced a functional regression.

- [ ] **Step 3: Add the 9 Persist QA sections**

Append to `docs/manual-qa-v0.3.1.md`:

```markdown
## Persist QA (v0.3.1 addendum)

### Persist section 1 — Basic round-trip
- [ ] 起動 → 何もせず ✕ → workspace.toml が生成される
- [ ] 再起動 → state 完全一致 (projects, active, sidebar_width, expanded)

### Persist section 2 — Terminal spawn triggers save
- [ ] 起動 → [+ WSL] クリック → 500ms 待ち → workspace.toml に新 terminal が反映
- [ ] Terminal を追加で 2 個 spawn → 3 terminals が workspace.toml に

### Persist section 3 — Splitter drag debounce
- [ ] Splitter を左右にドラッグ → drag 中は workspace.toml 変化なし
- [ ] Drag 終了 500ms 後に sidebar_width が新値に更新

### Persist section 4 — Shell exit removes spec
- [ ] Shell 内で `exit` 入力 → preview card 消える → workspace.toml から該当 spec 消滅

### Persist section 5 — Broken workspace.toml quarantine
- [ ] `workspace.toml` を手動で壊す (`this is not valid toml`)
- [ ] 起動 → app 立ち上がる (Default project + 1 terminal で first-run 相当)
- [ ] `workspace.toml.broken.<UTC-ISO>` が同 dir に作られている

### Persist section 6 — Task Manager kill loss window
- [ ] Splitter drag 直後 (< 500ms) に Task Manager から noriba.exe を kill
- [ ] 再起動 → sidebar_width が drag 前の値に (最大 500ms 分 loss を確認)

### Persist section 7 — Multi-instance Last-Write-Wins
- [ ] noriba を 2 プロセス同時起動
- [ ] 片方で terminal 追加、もう片方で splitter drag、両方 ✕
- [ ] 再起動 → 最後に ✕ を押した方の state が残る (Last-Write-Wins 確認、Non-goal だが挙動明示)

### Persist section 8 — --shell CLI interaction
- [ ] workspace.toml あり + `cargo run -p noriba-gui -- --shell wsl` 起動
- [ ] 起動 log に "workspace restored ... --shell ... ignored" WARN が出る
- [ ] Restore のみ (追加 terminal spawn なし)

### Persist section 9 — Partial spawn failure
- [ ] WSL 未インストール環境で workspace.toml に WSL spec を保存 (別マシンからコピー、または手動編集)
- [ ] 起動 → app 立ち上がる (WSL spec skip + warn log)
- [ ] workspace.toml から WSL spec が消える (500ms 後 save)
```

- [ ] **Step 4: Run through the Persist sections manually**

Execute each Persist section on Windows and record the result. If any fails, stop and iterate — do not commit a QA doc claiming green on failures.

- [ ] **Step 5: Add v0.3.1 completion checklist**

Append at the bottom:

```markdown
## v0.3.1 completion checklist (spec §11.2)

- [ ] All 12 functional sections green (no regression from v0.3.0)
- [ ] All 9 Persist sections green
- [ ] `cargo test --workspace` green
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` green
- [ ] workspace.toml exists and round-trips across restart
- [ ] Broken file quarantine verified
```

- [ ] **Step 6: Commit**

```bash
git add docs/manual-qa-v0.3.1.md
git commit -m "docs: v0.3.1 manual QA — functional regression + 9 Persist sections"
```

---

## Merge + Tag (post-Task-7, requires user approval per CLAUDE.md)

**Do not perform without explicit user approval.** Skill's controller stops here and asks the user to confirm the merge + tag steps.

- [ ] Confirm QA green (all boxes ticked in `docs/manual-qa-v0.3.1.md` completion checklist)
- [ ] `git switch main && git status` clean
- [ ] `git merge --no-ff feature/ui-reset-p4-persist -m "Merge branch 'feature/ui-reset-p4-persist' — P4 Persist complete (v0.3.1)"`
- [ ] Rebuild + test at merge tip: `cargo build --release --workspace && cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
- [ ] Annotated tag with improvement index (v0.2.2 / v0.3.0 pattern):

```bash
git tag -a v0.3.1 -m "$(cat <<'EOF'
v0.3.1 — P4 Persist

Same visible product as v0.3.0, workspace state now persists to
%APPDATA%\noriba\workspace.toml with debounced saves + graceful restore.

Highlights:
- Workspace schema v1 (WorkspaceState + PersistedProject/TerminalSpec/ShellChoice)
- Background save thread with 500ms debounce + on-close flush + atomic write
- Full auto-restore of projects, TerminalSpecs, sidebar_width, active_project/terminal, expanded_projects
- --shell warn+ignore when workspace exists
- Broken workspace.toml → .broken.<UTC-ISO> quarantine + first-run mode

Spec: docs/superpowers/specs/2026-09-15-noriba-ui-reset-p4-persist-design.md
Plan: docs/superpowers/plans/2026-09-15-noriba-ui-reset-p4-persist.md
Manual QA: docs/manual-qa-v0.3.1.md
EOF
)"
```

- [ ] Report to user; do NOT push. Await explicit "push" request per CLAUDE.md.

---

## Self-review (post-authoring pass)

Ran per the writing-plans skill's Self-Review checklist:

**1. Spec coverage:**

- spec §1 (goal + why P4 first) → Header + Global Constraints ✅
- spec §2.1〜§2.8 (Q1〜Q7 + Approach decisions) → Global Constraints + Task 5 (restore full-auto), Task 3 (SaveHandle debounce), Task 5 (--shell warn+ignore), Task 4 (mark_dirty on close_terminal for session exit), Task 1 (cwd None default), Task 2 (broken quarantine), Task 1/2 (noriba-config placement), Task 3 (background thread approach) ✅
- spec §3 (Architecture) → Task 1/2/3 file structure ✅
- spec §4 (TOML schema) → Task 1 full implementation ✅
- spec §5 (Save mechanics) → Task 2 (save_atomic), Task 3 (SaveHandle + run_save_loop), Task 4 (mark_dirty call sites), Task 6 (WM_CLOSE flush_and_join) ✅
- spec §6 (Restore + first-run + CLI) → Task 5 (App::new + main.rs) ✅
- spec §7 (Failure modes) → Task 2 (load/save_atomic error paths, quarantine), Task 3 (save thread retry policy), Task 5 (partial spawn failure), Task 7 Persist section 5 (broken) + section 6 (kill window) + section 7 (multi-instance) ✅
- spec §8 (Testing strategy) → Task 1 unit tests, Task 2 unit tests + tempfile, Task 3 unit + thread tests, Task 7 Manual QA ✅
- spec §9 (Non-goals) → Global Constraints ✅
- spec §10 (P5 handoff) → 影響なし (P5 は本 plan の scope 外、cwd/CRUD が来た時に mark_dirty 呼び出し追加すればよい形の adapter 設計) ✅
- spec §11 (Rollout) → Setup + Merge + Tag section ✅

**2. Placeholder scan:**

- Task 4 Step 4 に「judgment call」があるが、これは executor に選択を委ねる合理的判断 (どちらを選んでもよく、両方 concrete、選択根拠明記) — placeholder ではない ✅
- Task 5 Step 3 の `pty_spec_for` / `spawn_session` は「existing helpers, or thin new wrappers」と書いてある — Task 5 の Step 3 が既存 App コード読了時に「wrapper 必要か直接呼べるか」を判断する余地。executor はどちらでも実装可能、code shape は明示 ✅
- 他は placeholder なし ✅

**3. Type consistency:**

- `SaveHandle` / `SaveMsg` / `snapshot()` / `WorkspaceState::from_app_state` の signature は Task 3 定義 → Task 4/5/6 で使用、同一形式 ✅
- `ProjectId::from_uuid` / `into_uuid` は Task 3 追加 → Task 3 内 (snapshot / AppState::from_workspace) で使用 ✅
- `WorkspacePath` / `default_workspace_path` / `load` / `save_atomic` は Task 2 定義 → Task 3 (run_save_loop) + Task 5 (main.rs) で使用 ✅
- `PersistedShellChoice::Wsl { distro: Option<String> }` は Task 1 定義 → Task 3 shell_from_persisted / persisted_shell で consistent ✅
- File paths (`crates/noriba-config/src/workspace.rs` 等) 全 Task で一致 ✅

---

## Execution Handoff

Plan complete and saved to `docs/superpowers/plans/2026-09-15-noriba-ui-reset-p4-persist.md`. Two execution options:

1. **Subagent-Driven (recommended)** — dispatch a fresh subagent per task, review between tasks, fast iteration. Uses `superpowers:subagent-driven-development`.
2. **Inline Execution** — execute tasks in this session using `superpowers:executing-plans`, batch execution with checkpoints.

Which approach?
