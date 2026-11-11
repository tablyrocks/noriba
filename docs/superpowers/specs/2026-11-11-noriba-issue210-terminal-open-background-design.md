# 設計仕様書: バックグラウンドでの新規ターミナル作成 (`--background`)

- **Issue**: [#210: Terminal: let noriba-cli terminal open create a terminal in the background (--background)](https://github.com/tablyrocks/noriba/issues/210)
- **ステータス**: ドラフト（レビュー中）
- **日付**: 2026-11-11
- **作成者**: Antigravity & 洋一郎さん
- **対象エリア**: `area:terminal`, `area:app`, `area:ui`
- **ブランチ**: `feature/issue-210-terminal-open-background`

---

## 1. 背景と課題

noriba は v0.5.36（#178）において `noriba-cli terminal open`（エイリアス `term open`）および `terminal close` を導入し、CLI や外部スクリプトからプロジェクトウィンドウ内に新しいターミナルタブを動的に作成・破棄する基盤を整備した。

これにより `noriba-subagent-driven-development` 等のマルチエージェント協調スキルによって、複数のコード生成 AI エージェント（Controller, Worker, Reviewer 等）を独立したターミナルタブで自動起動し、タスクを並行推進できるようになった。

しかし現在の実装（`crates/noriba-gui/src/app/terminal_ops.rs` の `spawn_terminal_custom`）では、新規ターミナルを生成した際に無条件で以下を実行している：

```rust
let prev_active = self.state.active_terminal;
self.state.set_active_terminal(tid);
self.start_gradient_transition(prev_active, self.state.active_terminal);
```

このため、`noriba-cli terminal open` が呼び出されるたびに GUI ウィンドウ内のアクティブタブが強制的に新しいターミナルへ切り替わり、フォーカスが奪われてしまう。開発者が作業用ターミナルでコーディングやレビューを行っている最中にエージェントが新しいタブを開くと、作業画面が不意に切り替わってタイピングや確認作業が阻害されるという深刻な作業妨害が発生している。

---

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール (Goals)
1. **バックグラウンド起動フラグの提供**:
   `noriba-cli terminal open` に `--background`（および短縮形 `--bg`, `-b`）フラグを追加し、指定時はアクティブタブを切り替えずに裏でターミナルを生成できるようにする。
2. **後方互換な IPC プロトコル拡張**:
   `noriba-viewer::protocol::IpcRequest::TerminalOpen` に `#[serde(default)] background: bool` を追加し、フラグ未指定時は従来の挙動（フォアグラウンドでアクティブ化）を完全に維持する。
3. **型安全なアクティブ化制御 (`TerminalActivation`)**:
   GUI 内部のターミナル生成パイプラインにおいて、ブール・トラップを避け、意図が自明な `TerminalActivation` enum を導入してアクティブ化の可否を制御する。
4. **アクティブタブの完全維持**:
   バックグラウンド起動時、呼び出し元を含む現在のアクティブターミナル ID、およびグラデーション遷移アニメーション状態を不変に保つ（万が一アクティブターミナルが存在しなかった場合のみフォールバックとしてアクティブ化）。
5. **エージェントスキルとドキュメントの更新**:
   `noriba-subagent-driven-development` および `noriba-terminal` スキルを更新し、自律サブエージェント起動時に `--background` を標準採用してユーザー作業を妨げないようにする。

### 非ゴール (Non-Goals)
- GUI 上の `+` ボタンやショートカット（`Ctrl+Shift+T` / `Cmd+T`）の挙動変更（ユーザーの手動操作時は従来通り新規タブをアクティブ化する）。
- リモート端末上でのバックグラウンド生成（ローカル IPC 境界 §14 に従い、本機能はローカルマシン上のプロジェクト内でのみ動作する）。
- タブの非表示・不可視化（生成されたターミナルはサイドバー一覧に正常に現れ、ステータスドットやスピナーの動作も通常通り観察可能とする）。

---

## 3. アーキテクチャとアプローチ検討

### 比較検討テーブル

| 項目 | Approach 1: `activate: bool` 引数追加 | Approach 2: `TerminalActivation` enum 導入（採用案 🌟） | Approach 3: 事後リストア |
| :--- | :--- | :--- | :--- |
| **概要** | `spawn_terminal_custom` に `activate: bool` を直接渡す | `pub(crate) enum TerminalActivation { Foreground, Background }` を定義して渡す | 生成後に `answer_terminal_open` 側で元の `active_terminal` に戻す |
| **可読性・安全性** | 呼び出し側で `true` / `false` の意味が曖昧になりやすい | 呼び出し箇所で `TerminalActivation::Background` と意図が明瞭 | 意図は追えるが状態の巻き戻しが発生する |
| **描画・アニメーション** | アニメーションは発火しない | アニメーションは発火しない | 一度アクティブ化された後に戻るため、不要な `start_gradient_transition` が発火し画面がチラつく |
| **拡張性** | 低い（将来のオプション追加で引数が増加） | 高い（将来のフォーカス状態や起動状態の拡張に対応可能） | 低い |
| **判定** | 見送り | **採用** | **不可** |

### 採用理由
`TerminalActivation` enum の導入により、コード上の意図が完全に自己文書化され、Rust のイディオムに沿ったクリーンな設計となる。また、GUI ボタン経由の起動（常に `Foreground`）と CLI IPC 経由の起動（オプション指定に応じた分岐）の違いが明確になる。

---

## 4. セキュリティ影響度判定 (Security Impact Assessment)

本機能について noriba のセキュリティ不変条件（Invariants §11, §14）に対する影響を監査した：

| 監査観点 | 影響有無 | 詳細と評価 |
| :--- | :---: | :--- |
| **IPC / トランスポート** | なし | 既存のローカル Named Pipe / Unix Domain Socket 境界を変更しない。アクセス権限（DACL / SDDL / ファイルモード）も同一。 |
| **Wire Protocol 互換性** | 軽微 | `IpcRequest::TerminalOpen` に `#[serde(default)] background: bool` を追加。旧バージョンの CLI または GUI との通信時も未指定時は `false`（既存挙動）となり完全な後方互換性を保持。 |
| **シェル起動・権限昇格** | なし | 起動される PTY、環境変数、シェル種別、カレントディレクトリ等の生成ロジックは一切変更しない。 |
| **暗号・WebView・リンク** | なし | 関連する処理には一切関与しない。 |

**判定:** **`Security Review: Not Required`**（Wire プロトコルへの後方互換フィールド追加のみであり、セキュリティ境界・権限・暗号には一切影響を与えない）。

---

## 5. 詳細設計

### 5.1 CLI 引数パーサー (`crates/noriba-gui/src/bin/noriba-cli/args.rs`)

`Cli::TerminalOpen` に `background: bool` フィールドを追加する：

```rust
pub(crate) enum Cli {
    ...
    TerminalOpen {
        shell: Option<String>,
        cwd: Option<PathBuf>,
        close_on_exit: bool,
        role: Option<String>,
        desc: Option<String>,
        auto_enter: bool,
        raw: bool,
        share_screen: bool,
        background: bool,
        command: Vec<String>,
    },
    ...
}
```

引数パースループにおいて、以下のトークンを処理する：
- `--background`
- `--bg`
- `-b`

エラーメッセージ / ヘルプメッセージ（`usage_err`）を更新：
```text
noriba-cli terminal open [--shell <pwsh|powershell|wsl|login>] [--cwd <path>]
                         [--background|-b|--bg]
                         [--role <ROLE>] [--desc <TEXT>] [--raw] [--no-screen]
                         [--close-on-exit] [-- <command> [args...]]
```

### 5.2 IPC Wire プロトコル (`crates/noriba-viewer/src/protocol.rs`)

`IpcRequest::TerminalOpen` に `background` を追加：

```rust
TerminalOpen {
    terminal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    shell: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cwd: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    command: Vec<String>,
    #[serde(default)]
    close_on_exit: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    desc: Option<String>,
    #[serde(default = "default_true")]
    auto_enter: bool,
    #[serde(default)]
    raw: bool,
    #[serde(default = "default_true")]
    share_screen: bool,
    #[serde(default)]
    background: bool,
},
```

`crates/noriba-gui/src/bin/noriba-cli/main.rs` で `Cli::TerminalOpen` から `IpcRequest::TerminalOpen` への変換時に `background` をそのまま渡す。

### 5.3 ターミナル生成パイプライン (`crates/noriba-gui/src/app/`)

#### 5.3.1 `TerminalActivation` enum の導入
`crates/noriba-gui/src/app/terminal_ops.rs`（または `state`）に以下を定義：

```rust
/// Whether a newly spawned terminal should take foreground focus or stay in the background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum TerminalActivation {
    #[default]
    Foreground,
    Background,
}
```

#### 5.3.2 `spawn_terminal_custom` の改修
```rust
pub(crate) fn spawn_terminal_custom(
    &mut self,
    pid: ProjectId,
    shell_choice: ShellChoice,
    mut pty_spec: PtySpec,
    init: ShellInit,
    activation: TerminalActivation,
) -> Result<TerminalId, AppError> {
    ...
    self.sessions.insert(tid, session);
    self.note_wsl_distro(tid, &shell_choice);

    // Background keeps the caller's focus. It adopts the tab only when
    // nothing is active AND the visible project is `pid` (or unset), so an
    // empty project the user is viewing is never switched away.
    let activate = match activation {
        TerminalActivation::Foreground => true,
        TerminalActivation::Background => {
            self.state.active_terminal.is_none()
                && self.state.active_project.is_none_or(|p| p == pid)
        }
    };
    if activate {
        let prev_active = self.state.active_terminal;
        self.state.set_active_terminal(tid);
        self.start_gradient_transition(prev_active, self.state.active_terminal);
    }

    self.mark_dirty();
    self.refresh_blink_tick_awake();
    Ok(tid)
}
```

#### 5.3.3 既存呼び出し元の更新
1. **GUI 新規タブ（`App::spawn_terminal`）**:
   ```rust
   let tid = self.spawn_terminal_custom(active_pid, shell_choice, pty_spec, init, TerminalActivation::Foreground)?;
   ```
2. **CLI IPC ハンドラー（`App::answer_terminal_open`）**:
   ```rust
   let activation = if background {
       TerminalActivation::Background
   } else {
       TerminalActivation::Foreground
   };
   let new_tid = match self.spawn_terminal_custom(pid, shell_choice, pty_spec, init, activation) {
       Ok(tid) => tid,
       Err(e) => return IpcResponse::err(format!("failed to spawn terminal: {e}")),
   };
   ```

### 5.4 エージェントスキル及びドキュメントの更新

1. **`noriba-subagent-driven-development` スキル**:
   - サブエージェントの Worker / Reviewer ターミナルを起動する際のコマンド `noriba-cli terminal open --role ...` に `--background` を付与。
2. **`noriba-terminal` スキル**:
   - チートシートおよびオプション一覧に `--background`（`-b`, `--bg`）を追記。
3. **ルールファイル (`.agents/rules/invariants.md`)**:
   - §14 Terminal Lifecycle CLI の項目に `--background` を追記。

---

## 6. 検証戦略 (Testing & QA Strategy)

### 6.1 単体テスト (Unit Tests)
- **CLI 引数パーステスト (`crates/noriba-gui/src/bin/noriba-cli/args/tests.rs`)**:
  - `terminal open --background` -> `background: true`
  - `terminal open --bg` -> `background: true`
  - `terminal open -b` -> `background: true`
  - 引数未指定時 -> `background: false`
- **IPC シリアライズテスト (`crates/noriba-viewer/src/protocol.rs`)**:
  - `background` 省略時の JSON デシリアライズで `false` になること。
  - `background: true` が正しく往復シリアライズできること。

### 6.2 統合テスト (Integration Tests)
- **フォーカス維持テスト (`crates/noriba-gui/tests/noriba_cli_terminal.rs`)**:
  - ターミナル A がアクティブな状態で、`IpcRequest::TerminalOpen` を `background: true` でディスパッチ。
  - レスポンスとして新しいターミナル B の UUID が返ること。
  - プロジェクト内のターミナル一覧にターミナル B が追加されていること。
  - `app.state.active_terminal` がターミナル A のままであることをアサート。
  - `background: false` でディスパッチした場合は `app.state.active_terminal` がターミナル C に切り替わることをアサート。

### 6.3 クロスターゲット検証
- `cargo check-win`: Windows ターゲットでの型検査と Clippy。
- `cargo check-mac`: macOS Apple Silicon ターゲットでの型検査と Clippy。
- `cargo test --workspace`: 全ワークスペーステストの通過。
- `cargo xtask qa lint`: QA マニフェストの整合性検証。

---

## 7. レビューと承認ゲート

<HARD-GATE>
本設計仕様書の内容（Approach 2 による `TerminalActivation` 導入、`--background` / `--bg` / `-b` オプションの提供、テスト方針）について、開発者（洋一郎さん）の明示的なレビューと承認を得てからトピックブランチへコミットし、実装計画（`noriba-plan`）の策定へ移行する。
</HARD-GATE>
