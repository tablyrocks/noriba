# noriba v0.3.1 — P4 Persist 設計

**対象バージョン:** v0.3.1
**位置づけ:** UI Reset シリーズの P4 = 永続化フェーズ ([ui-reset-design](2026-09-11-noriba-ui-reset-design.md) §7.1)
**Author:** Claude Code brainstorming session, 2026-09-15
**Status:** Draft (未承認)
**依存 spec:**
- [ui-reset-design §7.1](2026-09-11-noriba-ui-reset-design.md) — Phase タイムライン (P4 の scope 概要)、§5.1 (AppState 型定義)、§5.6 (name/cwd 自動追随)
- [design doc §11](2026-09-05-noriba-design.md) — 開発ロードマップ (v0.3.1 = P4)、§9.2 (エラー処理シナリオ)

---

## 1. 目的 & 位置づけ

### 1.1 何をするリリースか

v0.3.0 で「in-memory only」として着地した複数セッション統合 UI に **workspace 永続化層** を載せる。再起動で Project + TerminalSpec (shell + name + last-known cwd スロット) + 選択された UI state (sidebar_width, active, expanded_projects) が復元される。

### 1.2 なぜ P4 が最初の Persist Phase か

- v0.3.0 の shipping UI は完結しているが「毎回起動時に fresh state」= daily use に不便
- Persist は render hot path をほぼ触らない → 現状コードとの相互作用が少なく、リスク低い
- TOML schema は既存 `config.toml` 系の pattern を横展開できる (実装コスト予測しやすい)
- Open Item #6 (Session crash 時 UX) をこの Phase 内で仕様化する ([ui-reset-design §8](2026-09-11-noriba-ui-reset-design.md#8-open-items-別-spike--判断保留))

### 1.3 v0.3.1 完了後の状態

- `%APPDATA%\noriba\workspace.toml` が存在し、app 使用中に随時 (500ms debounce) 更新される
- 起動時に workspace.toml から自動復元、`--shell` フラグは無視 (workspace 存在時)
- shell 終了時は現状 v0.3.0 behavior 維持 (spec 削除 → preview 消去 → workspace.toml 同期)

---

## 2. Discovery で確定した前提 (Brainstorming session 決定事項)

Brainstorming session (2026-09-15) で `AskUserQuestion` を通じて確定した 8 項目。すべて洋一郎さんが推奨案を選ぶ形で確定した。

### 2.1 Restore semantics (Q1)

**Full auto-restore** — 起動時に workspace.toml から全 project + 全 terminal の shell を **即座に自動 spawn** (VS Code の workspace restore 相当)。

- v0.3.0 QA で N=8 terminal がスムーズだった実績から、実用範囲では起動コスト許容範囲
- 「前回の作業の続き」感を最大化

### 2.2 Persist scope (Q2)

**State + selected UI:**

保存対象:
- `projects: Vec<Project>` (name, is_default, terminals[])
- 各 `TerminalSpec` (id, shell, name, cwd)
- `sidebar_width`
- `active_project`
- `active_terminal`
- `expanded_projects`

保存しない (ephemeral / derived):
- `preview_scroll_offset` (Restore 直後に `ensure_preview_visible(active_terminal)` が自然に派生)
- `preview_visible_count` (runtime-derived)
- `hover_widget` / `focused_widget` (ephemeral)

### 2.3 Save timing (Q3)

**500ms debounce + on-close flush.**

- State mutation の最後から 500ms 沈黙で save 発火
- Splitter drag 中は毎 mouse move で dirty になるが debounce で drag 完了後 500ms に 1 回 save
- app close (WM_CLOSE) 時は即座に flush (dirty の残りを Windows kill 前に確実に write)
- Task Manager kill 等で WM_CLOSE 発火しない場合は最大 500ms 分 loss (受容コスト)

### 2.4 Session exit UX (Q4 = Open Item #6 の吸収)

**現状 v0.3.0 behavior 維持** — shell 終了 (自然 exit / crash 問わず) → TerminalSpec 削除 → preview card 消える → workspace.toml も同期。

- spec §5.5 (Terminal ライフサイクル) と一致
- Persist の主目的は「project 構造 + shell/name/cwd スロット」の復元であって「終わった shell を保管する」ことではない
- spec §1.1 で notification toast なし確定なので追加 UI なし

### 2.5 cwd storage in P4 (Q5)

**Schema に slot 用意、常に None を保存。** 真の cwd 追跡は P5 (v0.3.2) の Open Item #1 spike 待ち。

- Restore 時: `cwd = None` → shell のデフォルトディレクトリ (home 等) で起動
- P5 で OSC 7 / PROMPT_COMMAND / タイトル parse のいずれかが選ばれれば、その時点で `Terminal::cwd()` observer が値を埋め、mark_dirty 経由で workspace.toml に反映
- Schema shape を今 (P4) から固定 = forward-compat、P5 で schema_version bump 不要

### 2.6 Failure mode (Q6)

**破損ファイルを `.broken.<UTC-ISO>` へ退避 + defaults 起動 + warn log.**

- Design doc §9.2 の「破損ファイル温存」と一致
- ユーザーは `workspace.toml.broken.20260915T143000Z` を手動復元可能
- silent overwrite せず、data loss を最小化

### 2.7 Crate placement (Q7)

**`noriba-config` に統合。** 新 files: `crates/noriba-config/src/workspace.rs` + `crates/noriba-config/src/workspace_io.rs`。

- 既存 `loader.rs` の graceful fallback / `%APPDATA%\noriba\` / schema_version pattern を横展開
- noriba-config の OS 独立性 (windows crate ゼロ依存) を維持
- 新規 crate 追加より build graph が clean

### 2.8 Approach (Q-Approach)

**Background save thread + dirty flag (mpsc + debounce loop).**

- 専用 thread が 500ms タイマーで dirty snapshot を回収 → save 実行
- App state mutation 時に main thread が deep-clone → WorkspaceState 生成 → mpsc で send
- Save thread は所有 `WorkspaceState` のみ扱い、`AppState` の Mutex 不要 → App::render の hot path 無影響
- OS 独立 (SetTimer 不使用)

---

## 3. Architecture overview

### 3.1 Crate 配置

```
noriba-config/src/
├── lib.rs          既存 (mod workspace; mod workspace_io; 追加のみ)
├── schema.rs       既存 (Config = 設定)
├── loader.rs       既存 (config.toml I/O)
├── cli.rs          既存
├── color.rs        既存
├── workspace.rs    ⭐ 新規 — WorkspaceState 型定義 + serde + schema_version
└── workspace_io.rs ⭐ 新規 — path 解決 + atomic write + graceful load + broken 退避

noriba-gui/src/state/
├── app_state.rs    既存 (mark_dirty 呼び出し追加)
├── ids.rs          既存
├── project.rs      既存 (Serialize/Deserialize derive 追加 or 変換関数)
├── shell_choice.rs 既存 (ShellChoice ⇄ PersistedShellChoice 変換)
├── mod.rs          既存
└── persist.rs      ⭐ 新規 — SaveHandle + background thread + AppState ⇄ WorkspaceState 変換
```

### 3.2 依存関係方向 (invariant 維持)

- `noriba-config` は既存通り何にも依存しない (windows crate ゼロ)
- `noriba-gui` (bin) が `noriba-config::workspace_io` を呼ぶ
- gui 側 = Windows 特化 (thread + mpsc は std だが呼び元は Windows GUI)
- config 側 = 純粋 Rust (thread 内部で使う `mpsc` は std、windows crate なし)

### 3.3 新規 crate 依存

- `uuid` の `serde` feature 有効化 (現在 `v4` のみ) — `Uuid` を TOML string 化
- 他は無し (`serde` / `toml` / `tempfile` は workspace deps に既存)

### 3.4 File path

- 本番: `%APPDATA%\noriba\workspace.toml`
- `%APPDATA%` 未定義時 fallback: `.\noriba\workspace.toml` (既存 `config.toml` と同 pattern)
- 兄弟ファイル: `config.toml` (設定)、`workspace.toml` (state)、`workspace.toml.broken.*` (破損退避)

---

## 4. TOML schema

### 4.1 Rust type 定義 (`crates/noriba-config/src/workspace.rs`)

```rust
use std::path::PathBuf;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const CURRENT_WORKSPACE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceState {
    pub schema_version: u32,
    pub sidebar_width: f32,
    pub active_project: Option<Uuid>,
    pub active_terminal: Option<Uuid>,
    pub expanded_projects: Vec<Uuid>,  // HashSet → sorted Vec for stable TOML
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
    Wsl { distro: Option<String> },
}
```

### 4.2 サンプル出力

```toml
schema_version = 1
sidebar_width = 288.0
active_project = "01937a1b-3fe2-7000-8000-abcdef012345"
active_terminal = "01937a1b-3fe2-7001-8000-000000000001"
expanded_projects = [
    "01937a1b-3fe2-7000-8000-abcdef012345",
]

[[projects]]
id = "01937a1b-3fe2-7000-8000-abcdef012345"
name = "General"
is_default = true

[[projects.terminals]]
id = "01937a1b-3fe2-7001-8000-000000000001"
name = "wsl"

[projects.terminals.shell]
kind = "wsl"
distro = "Ubuntu"

[[projects.terminals]]
id = "01937a1b-3fe2-7002-8000-000000000002"
name = "pwsh"

[projects.terminals.shell]
kind = "power_shell5"
```

### 4.3 判断ポイント

- **Flat vs nested schema**: `projects[i].terminals[j]` の **flat + nested** を採用 (join 不要、削除時に project の terminals から消すだけ、TOML 表現が読みやすい)
- **HashSet → Vec sort**: `expanded_projects` は runtime で `HashSet<ProjectId>`。TOML では順序安定のため **sort して Vec 出力**、load 時に HashSet に戻す
- **UUID 表現**: `uuid` crate の `serde` feature で自動的に `"01937a1b-…"` string 化 (bytes ではなく human-readable string)
- **`ShellChoice` 二重定義**: gui crate の `ShellChoice` (runtime enum) と config crate の `PersistedShellChoice` (serde 版) を **意図的に分離**。gui crate に serde 依存を漏らさない。変換は gui 側の adapter (`state/shell_choice.rs`) で担当
- **`cwd: Option<PathBuf>`**: P4 は常に `None` serialize、P5 で dynamic に `Some(path)`。schema shape は固定
- **`#[serde(default)]` on `terminals` / `cwd`**: 将来的な forward-compat のため missing フィールドはデフォルト値 (`Vec::new` / `None`) で埋める
- **`schema_version = 1`**: `noriba-config::schema::CURRENT_SCHEMA_VERSION` と別モジュール定数として管理 (Config と Workspace は independent に versioning)

### 4.4 AppState ↔ WorkspaceState 変換

```rust
// noriba-gui/src/state/persist.rs
impl WorkspaceState {
    pub fn from_app_state(state: &AppState) -> Self {
        let mut expanded: Vec<Uuid> = state.expanded_projects.iter().map(|p| p.into_uuid()).collect();
        expanded.sort();  // stable TOML output
        Self {
            schema_version: CURRENT_WORKSPACE_SCHEMA_VERSION,
            sidebar_width: state.sidebar_width,
            active_project: state.active_project.map(|p| p.into_uuid()),
            active_terminal: state.active_terminal.map(|t| t.into_uuid()),
            expanded_projects: expanded,
            projects: state.projects.iter().map(PersistedProject::from_runtime).collect(),
        }
    }
}

impl AppState {
    pub fn from_workspace(ws: &WorkspaceState) -> Self {
        let projects: Vec<Project> = ws.projects.iter().map(Project::from_persisted).collect();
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
            preview_scroll_offset: 0,        // ensure_preview_visible が active_terminal から派生
            preview_visible_count: 0,        // build_widget_tree が 1 frame 目で更新
            hover_widget: None,              // ephemeral
            focused_widget: WidgetId::MainTerminal, // spec §5.4 固定
        }
    }
}
```

Note: `ProjectId` / `TerminalId` に `into_uuid()` / `from_uuid(u: Uuid)` API 追加が必要 (現状 `as_u128()` のみ)。

---

## 5. Save mechanics

### 5.1 SaveHandle と background thread

```rust
// noriba-gui/src/state/persist.rs
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use noriba_config::workspace::WorkspaceState;
use noriba_config::workspace_io::{save_atomic, WorkspacePath};

// WorkspacePath は workspace_io.rs で定義される小さな型:
//
//   #[derive(Debug, Clone)]
//   pub struct WorkspacePath { pub file: PathBuf }
//   impl WorkspacePath {
//       pub fn default() -> Self { Self { file: default_workspace_path() } }
//   }
//
// テストが tempfile を指すために `WorkspacePath { file: tmp.path().into() }` を
// 直接構築できるよう、公開フィールドで持つ (config crate の default_path pattern
// と同じ)。

pub struct SaveHandle {
    tx: mpsc::Sender<SaveMsg>,
    thread: Option<JoinHandle<()>>,
}

enum SaveMsg {
    Dirty(WorkspaceState),
    Flush(mpsc::Sender<()>),
    Shutdown,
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
        let _ = self.tx.send(SaveMsg::Dirty(snapshot));
    }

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
                    let _ = save_atomic(&path, &s);  // warn log inside on err
                }
                last_dirty_at = None;
                let _ = ack.send(());
            }
            Ok(SaveMsg::Shutdown) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // 500ms of silence — commit
                if let Some(s) = latest.take() {
                    let _ = save_atomic(&path, &s);
                }
                last_dirty_at = None;
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}
```

### 5.2 App mutation → mark_dirty

```rust
impl App {
    fn mark_dirty(&self) {
        let snap = WorkspaceState::from_app_state(&self.state);
        self.save.mark_dirty(snap);
    }
}
```

呼び出し箇所 (App の state mutation 完了直後):

- `set_active_terminal(tid)`
- `set_active_project(pid)`
- `toggle_expanded(pid)`
- `close_terminal(tid)`
- Splitter drag `sidebar_width` 変更 (mid-drag 毎 mouse move OK、debounce で吸収)
- Terminal spawn (dispatch.rs の NewTerminal 系)
- OSC 0/2 name auto-update loop (spec §5.6) — name 変化検出時
- (P5 追加予定: project add / rename / delete、cwd auto-update)

### 5.3 Atomic write (`save_atomic`)

```rust
// noriba-config/src/workspace_io.rs
pub fn save_atomic(path: &WorkspacePath, state: &WorkspaceState) -> std::io::Result<()> {
    let target = &path.file;
    let parent = target.parent().unwrap();  // WorkspacePath 構築時に保証
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!("workspace.toml.tmp.{}", std::process::id()));
    let text = toml::to_string_pretty(state)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, target)?;
    Ok(())
}
```

エラー時は呼び出し側で `tracing::warn!` + `latest` は `take()` しない (次サイクル retry)。

### 5.4 Shutdown flush (WM_CLOSE handler)

現状 v0.3.0 の `crates/noriba-gui/src/window.rs` の WM_CLOSE handler は `PostQuitMessage(0)` 直呼び。P4 で App に `save: Option<SaveHandle>` フィールドを追加し、shutdown 時に `take()` して所有権を移動して `flush_and_join` を呼ぶ:

```rust
// crates/noriba-gui/src/app.rs
pub struct App {
    // ... 既存フィールド ...
    save: Option<SaveHandle>,  // Some during normal life, None after shutdown flush
}

// crates/noriba-gui/src/window.rs 内 wnd_proc
WM_CLOSE => {
    call_handler(DispatchOp::Close);
    // Take ownership out of App and consume it; flush_and_join sends Flush +
    // Shutdown and joins the save thread with a bounded timeout so shutdown
    // never hangs even if the save thread is stuck.
    if let Some(save) = self.app.save.take() {
        save.flush_and_join();
    }
    PostQuitMessage(0);
    LRESULT(0)
}
```

`SaveHandle::flush_and_join` は最大 500ms 待って ack、その後 shutdown msg + thread join。500ms を超えても呼び出しは返るので shutdown が hang しない。`Option<SaveHandle>` で保持する理由は所有権を消費するメソッド (`flush_and_join(self)`) を呼ぶため。

### 5.5 Coalescing / snapshot コスト

- `mark_dirty` は deep-clone (WorkspaceState is small, N projects × M terminals × few strings + Uuids) → 10-50 μs 程度
- 連続 `mark_dirty` (splitter drag 中の 60 fps × 数秒) → save thread は最新の snapshot だけ保持、古いものは自動 drop
- Debounce timeout 500ms 内に新 mark_dirty が来続ければ save は発火せず、drag 完了後 500ms で 1 回だけ save

---

## 6. Restore + first-run + CLI 相互作用

### 6.1 起動シーケンス

```rust
// crates/noriba-gui/src/main.rs (概略)
fn main() -> Result<()> {
    let cli = CliOverrides::parse();
    let config = Config::load_or_default();
    let workspace = WorkspaceState::load(&WorkspacePath::default());  // Option<WorkspaceState>
    let app = App::new(config, workspace, cli.shell)?;
    run_event_loop(app)
}
```

### 6.2 `App::new` の分岐

**Restore mode (workspace = `Some(ws)`):**

1. `AppState::from_workspace(&ws)` — projects / sidebar_width / active_project / active_terminal / expanded_projects を丸ごと復元
2. `ws.projects[i].terminals[j]` の作成順 (spec §1.3) で **sequential ConPTY spawn** ループ
   - `PtySpec { shell: convert(spec.shell), cwd: spec.cwd.clone(), name: spec.name.clone(), ... }`
   - `spawn_session(&pty_spec)` が Ok なら `sessions.insert(spec.id, session)`
   - Err (shell 未インストール、WSL 未セットアップ等) なら `warn!` + AppState の該当 project.terminals から remove + `mark_dirty` (workspace.toml から次 save で消える)
3. Spawn 完了後、`state.ensure_preview_visible(state.active_terminal)` で preview_scroll_offset を派生 (0 → active card が見える位置に調整)
4. `--shell` 指定あり → `warn!("workspace restored, --shell ignored")` (追加 spawn なし、restore を優先)
5. 全 spec spawn 完了して partial failure ゼロなら mark_dirty は不要 (state 変更なし)。partial failure あれば mark_dirty は既に発火済み

**First-run mode (workspace = `None`):**

1. `AppState::seeded()` (既存) で Default project "General" seed
2. `cli.shell.unwrap_or(default_shell)` で 1 terminal spawn
3. Default project.terminals に spec 追加、`sessions.insert`、`active_terminal = Some(spec.id)`
4. `mark_dirty()` → 500ms 後に workspace.toml が誕生 (最初の save)

### 6.3 CLI `--shell` 相互作用まとめ

| workspace | `--shell` | 挙動 |
|---|---|---|
| None | None | first-run: Default project + default shell の 1 terminal |
| None | Some(kind) | first-run: Default project + 指定 shell の 1 terminal |
| Some(ws) | None | restore のみ、追加 spawn なし |
| Some(ws) | Some(kind) | restore のみ + `warn!` で「--shell 無視」告知 |

理由: (a) 意図せず default 起動オプションで --shell を渡す case を保護、(b) restore の予測可能性、(c) 追加 spawn したければ app 内 `[+ WSL/PS5/PS7]` ボタン明示。

### 6.4 Restore error handling

- Spec parse OK だが個別 ConPTY spawn 失敗 → その spec だけ skip + warn log + AppState から remove + `mark_dirty`
- 全 spec spawn 失敗 → AppState は「Default project (General、terminals=空)」相当、active = None → user は `[+ WSL]` 等で仕切り直し可能
- app 自体は常に起動する (docs で「shell 失敗時は起動継続」約束)

### 6.5 preview_scroll_offset の復元 (Q2 で保存対象から除外した理由)

- 保存しない
- Restore 直後に `state.ensure_preview_visible(state.active_terminal)` を呼ぶ → active card が視野内に入るよう offset 派生
- これで「保存した active_terminal を復元」+「active card が確実に見える」の 2 つが両立、preview_scroll_offset 自体を保存する必要なし

---

## 7. Failure modes

### 7.1 Read path (load 時) 挙動テーブル

| Situation | Behavior | Log level |
|---|---|---|
| File not found | first-run mode (workspace = None) | (silent) |
| Permission denied / I/O error | first-run mode + warn log | WARN |
| TOML parse error | `.broken.<UTC-ISO>` へ rename + first-run mode | WARN |
| `schema_version` mismatch | 同上 (退避 + first-run) | WARN |
| Semantic invalid (Uuid parse fail, unknown shell kind) | serde error 経路 = TOML parse error と同じ | WARN |

**Broken 退避命名:** `workspace.toml.broken.20260915T143000Z` (UTC basic ISO 8601、秒精度)。既存 `.broken.*` は消さない (user が手動整理)。退避後 workspace.toml は消えるので次 save で新規生成。

### 7.2 Write path (save 時) 挙動テーブル

| Situation | Behavior |
|---|---|
| 親 dir 未作成 | `fs::create_dir_all` で auto-create、失敗なら warn + latest 保持 |
| Temp file write fail (disk full, permission) | warn log + latest 保持 (`latest.take` しない) + tmp file cleanup best-effort |
| Rename fail (Windows `ReplaceFile` 失敗、file lock 等) | warn log + latest 保持 + tmp cleanup |
| TOML serialize fail | ほぼ internal bug、warn log + latest 保持 |

**Retry policy:**

- Debounce loop の次 timeout 時 (500ms) に `latest.take()` で回収 → 再度 save 実行
- 新しい `mark_dirty` が届けば snapshot が置き換わり、それを retry
- 回数制限なし (毎回 warn log、log 溢れは受容範囲、将来 backoff 検討)

### 7.3 Race conditions (multi-instance)

- 現状 noriba には multi-instance ガード無し (design doc §5.2 の Named Pipe 単一化構想は v1.0 手前で再評価予定、P4 scope 外)
- 2 つの noriba が同時起動: 各々 load → 各々 save → **Last-Write-Wins**
- P4 では **multi-instance を Non-goal と明示**、Last-Write-Wins を受容
- 将来 (v1.0 前) に Named Pipe 単一化が入る時に整合性 spec 化

### 7.4 Log verbosity 原則

- workspace.toml missing (first-run) = **log なし** (spec §1.1 の「静かな起動」原則)
- broken workspace / save fail = **WARN** (user が調査するトリガーになる)
- success save = **log なし** (frequency 高、noise になる)
- Restore 完了時 = **INFO** (1 回のみ、project 数と terminal 数を summary で)

### 7.5 design doc §9.2 との対応

- 「ワークスペース破損 | 破損 tab を skip、警告表示、破損ファイル温存」 → P4 では partial parse せず **全体を defaults に落とす** (partial parse は将来 enhancement)。破損ファイル退避 ✅、表示は log のみ (spec §1.1 notification toast なしのため)
- 「ディスク空き無し | オンメモリ状態は保持、書き込みリトライ」 → §7.2 retry policy と一致

---

## 8. Testing strategy

### 8.1 Pure unit tests (`crates/noriba-config/src/workspace.rs`, OS 独立)

- `WorkspaceState` serde round-trip: Rust struct → TOML string → parse back → 同一性
- Sample TOML (golden fixture) → parse → 期待 state 一致
- Broken TOML → `serde` error 検出
- `schema_version` mismatch (1 が 999 で来た場合) → error 検出
- `PersistedShellChoice` 全 variant (PS5 / PS7 / WSL{distro=Some} / WSL{distro=None}) round-trip
- `expanded_projects` の `Vec<Uuid>` 順序安定性 (連続 serialize で同一出力)

### 8.2 I/O tests (`crates/noriba-config/src/workspace_io.rs`, `tempfile` 使用)

- `load()` — 存在時 / 不在時 (Ok(None)) / broken 時 (退避 + Ok(None))
- `save_atomic()` → file 存在確認 + parse → 内容 verify
- Broken 退避 — `.broken.<UTC-ISO>` が作られる (regex で pattern 検証)
- Save → Load round-trip の同一性 (WorkspaceState 完全一致)
- Parent dir 自動作成 (存在しない親を渡して save 成功)

### 8.3 App state ↔ workspace 変換 tests (`crates/noriba-gui/src/state/persist.rs`, pure Rust 部分)

- `AppState::from_workspace(&ws)` / `WorkspaceState::from_app_state(&s)` 双方向 round-trip
- `HashSet<ProjectId>` ↔ `Vec<Uuid>` 変換の順序安定性 (sort key = Uuid の bytes 順)
- Empty AppState (Default project only) → WorkspaceState → 復元 → 同一
- Multi-project + multi-terminal AppState → WorkspaceState → 復元 → 同一

### 8.4 Save thread tests (integration in noriba-gui)

- `mark_dirty` → 500ms 待機 → tempfile に save される
- 連続 `mark_dirty` (10 個 / 1 秒) → debounce で **1 save に coalesce** される (file mtime を見て 1 回の write のみ確認)
- `flush_and_join` 呼び出し後、latest が確実に flush される
- `SaveMsg::Shutdown` でスレッド正常終了 (thread.join() が 100ms 以内に返る)
- Save fail simulation (存在しないパス) → warn log 発生 + `latest` が消えない (次サイクルで retry される)

### 8.5 Manual QA v0.3.1 (Windows)

`docs/manual-qa-v0.3.1.md` を新規作成、`docs/manual-qa-v0.3.0.md` の 12 section 全再実行 + 以下の Persist 追加 section:

- **Persist section 1**: 起動 → 何もせず ✕ → 再起動 → state 完全一致 (projects, active, sidebar_width, expanded)
- **Persist section 2**: Terminal spawn → 500ms 待ち → `workspace.toml` に反映確認
- **Persist section 3**: Splitter drag → drag 終了 500ms 後に `sidebar_width` 更新
- **Persist section 4**: Shell 内で `exit` 入力 → workspace.toml から該当 spec 消滅
- **Persist section 5**: `workspace.toml` を手動で壊す (TOML syntax error) → 起動 → `.broken.*` 生成 + first-run 起動
- **Persist section 6**: Task Manager kill → 最大 500ms 分 loss 確認 (kill 前 100ms 以内の変更が消える境界)
- **Persist section 7**: 2 プロセス同時起動 → Last-Write-Wins 確認 (Non-goal だが挙動明示)
- **Persist section 8**: `--shell wsl` 指定で起動 (workspace あり) → warn log + restore のみ
- **Persist section 9**: 個別 spec spawn 失敗 (`--shell wsl` で WSL 未 install マシン) → app 継続 + workspace.toml から該当 spec 消える

---

## 9. Non-goals (P4 の scope 外、事前明示)

以下は本 Phase の対象外。scope 爆発を防ぐため明示する。

1. **Project 追加 / rename / delete UI** — P5 (v0.3.2)
2. **cwd auto-tracking の実装** — schema slot は P4 で確保 (常に None serialize)、実 tracking は P5 spike (Open Item #1) 待ち
3. **Session crash reconnect UI** — 現状 v0.3.0 behavior 維持 (Q4 で決定、shell exit → spec 削除 → workspace 同期)
4. **Multi-workspace switching** (project とは別の workspace 概念) — v0.4.0+ または Backlog
5. **Multi-instance conflict resolution** (Named Pipe locking) — v1.0 手前で再評価 (P4 は Last-Write-Wins 受容)
6. **Partial parse** (破損 project/terminal 単位 skip) — 将来 enhancement (P4 は全体 defaults 落とし)
7. **Cloud sync / share / export/import** — v1.0+
8. **Undo/redo** — v0.4.0+
9. **workspace.toml GUI 編集 UI** — 常に外部エディタ (debug/support 用途)
10. **自動 backup / snapshot rotation** — v0.4.0+
11. **UUID v7 化** — v0.3.0 で v4 seed 済、bump 理由なし (schema は Uuid 版数不問なので後日変更可能)

---

## 10. Open Items / P5 handoff

### 10.1 P5 (v0.3.2) 引き継ぎ事項

**cwd 追跡 (Open Item #1):**

- `PersistedTerminalSpec.cwd: Option<PathBuf>` の slot は P4 で確保済み
- P5 で cwd 検出 spike (OSC 7 vs PROMPT_COMMAND vs タイトル parse) 結果に応じて:
  - `Terminal::cwd()` getter を noriba-terminal に追加 (spec §5.6 の title と同じ観測 pattern)
  - `App::render` に cwd change detection loop 追加 → 変化検出 → `mark_dirty`
  - Restore 時: `cwd = Some(path)` があれば ConPTY spawn の `PtySpec.cwd` に設定 (現状 default = home)
- Schema 変更不要 (forward-compat)

**Project CRUD UI (Open Item #2 隣接):**

- P5 で Project 追加/rename/delete UI 実装時、`mark_dirty` trigger 箇所 (§5.2 のリスト) を拡張:
  - `add_project` / `rename_project` / `delete_project` 各 mutation 直後に `mark_dirty`

**キーボードショートカット (Open Item #2):**

- P5 で追加、mutation を伴うショートカット (project 切替、terminal spawn 等) は `mark_dirty` 経由で workspace.toml に反映

### 10.2 本 Phase から派生しうる新 Open Item

以下は P4 実装中に発覚したら **繰延 Open Item として記録** し、v0.3.1 scope 内では手を出さない:

- **Save fail の backoff 戦略** — 現状 unlimited retry、warn log 溢れの可能性 (実運用で該当ケース報告があった時に着手)
- **Partial parse** — 破損 project/terminal 単位 skip (design doc §9.2 の完全実装)
- **Backup / snapshot rotation** — 起動時に自動 backup

---

## 11. Rollout 計画

### 11.1 Branch 戦略

- **`feature/ui-reset-p4-persist`** 単一 branch で完結
- 実装 plan (Task 分割) は本 spec 承認後に `writing-plans` skill 経由で `docs/superpowers/plans/2026-09-15-noriba-ui-reset-p4-persist.md` に執筆
- 各 Task は独立 commit、TDD (test 先、実装後、commit)
- ローカル merge に main、push は洋一郎さん明示指示のみ (feature branch workflow 準拠)

### 11.2 Tag

Phase 完了時に annotated tag `v0.3.1` を打つ (v0.2.2 pattern に倣い主要成果を tag message に索引化):

- schema shape (workspace.toml v1)
- Save mechanics (background thread + 500ms debounce + atomic write)
- Restore semantics (full auto-restore)
- CLI 相互作用 (--shell restore-priority)
- Failure modes (broken 退避 + Last-Write-Wins 受容)

### 11.3 Docs 成果物

| Doc | 場所 | 状態 |
|---|---|---|
| **本 spec** | `docs/superpowers/specs/2026-09-15-noriba-ui-reset-p4-persist-design.md` | 新規 (本ファイル) |
| Implementation plan | `docs/superpowers/plans/2026-09-15-noriba-ui-reset-p4-persist.md` | 本 spec 承認後 `writing-plans` skill 経由 |
| Manual QA | `docs/manual-qa-v0.3.1.md` | 実装完了後、v0.3.0 template を踏襲 |
| ui-reset-design §7.1 更新 | `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md` | P4 status を「完了」に更新 (実装完了時) |
| 上位 design doc §11 更新 | `docs/superpowers/specs/2026-09-05-noriba-design.md` | v0.3.1 status を「完了」に更新 (実装完了時) |

---

## 12. 参考

### 12.1 本 Phase の入力

- Brainstorming session 決定事項: 2026-09-15 (本 spec §2 の Q1〜Q7 + Approach)
- 依存 spec: [ui-reset-design §7.1 P4 Deliverable](2026-09-11-noriba-ui-reset-design.md)
- 前例 config.toml persistence: `crates/noriba-config/src/loader.rs` (graceful fallback + schema_version pattern)

### 12.2 継承する context

- [ui-reset-design §5.1](2026-09-11-noriba-ui-reset-design.md) (AppState 型定義)
- [ui-reset-design §5.5](2026-09-11-noriba-ui-reset-design.md) (Terminal ライフサイクル)
- [ui-reset-design §5.6](2026-09-11-noriba-ui-reset-design.md) (name/cwd 自動追随)
- [ui-reset-design §8 Open Item #6](2026-09-11-noriba-ui-reset-design.md) (Session crash UX、本 spec §2.4 で吸収)
- [design doc §9.2](2026-09-05-noriba-design.md) (エラーシナリオテーブル、本 spec §7 で参照)
- [ADR 0001](../../adr/0001-ui-framework-not-adopted.md)
- [ADR 0002](../../adr/0002-msrv-pin-removed-toolchain-file-adopted.md)

### 12.3 参照する Manual QA

- `docs/manual-qa-v0.3.0.md` (12 section 全 green、v0.3.1 QA テンプレの原型)

---

**次のステップ:**

1. 洋一郎さんが本 spec を review
2. 修正あれば inline で反映 or 対話で iterate
3. 承認後、`superpowers:writing-plans` skill を invoke して `docs/superpowers/plans/2026-09-15-noriba-ui-reset-p4-persist.md` を執筆
