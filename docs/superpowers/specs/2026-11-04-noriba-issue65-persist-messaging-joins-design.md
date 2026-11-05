# noriba 設計書: メッセージング参加状態 (msg join) の再起動越え永続化 (Issue #65)

- **日付:** 2026-11-04
- **状態:** 洋一郎さん承認済み (Approved)
- **Issue:** [#65 msg: keep messaging joins across a restart of noriba](https://github.com/tablyrocks/noriba/issues/65)
- **前提・関連文書:**
  - ロードマップ: `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` §5.3
  - ワークスペース永続化: `crates/noriba-config/src/workspace.rs`
  - メッセージングホスト & IPC: `crates/noriba-gui/src/app/messaging.rs`, `crates/noriba-gui/src/messaging/host.rs`
  - QA マニフェスト: `docs/qa/messaging.toml` (`MSG-013`)

---

## 1. 目的と背景

### 1.1 背景
noriba は LAN 内の同一プロジェクト（同一パスコード）に属するターミナル間で P2P メッセージング機能（`noriba-cli msg`）を提供している。ターミナルがメッセージを受信したり、別マシンの noriba のサイドバーやカルーセルに画面・状態を共有するためには、`noriba-cli msg join --role <ROLE> [--desc <TEXT>] [--auto-enter] [--raw] [--no-screen]` を実行して参加（join）する必要がある。

### 1.2 現状の課題
現在、ターミナルの join 状態（`role`, `desc`, `auto_enter`, `raw`, `share_screen`）はメモリ上の `MessagingHost` (`TerminalMessagingInfo`) にのみ保持されており、`workspace.toml` には保存されていない。
このため、noriba を再起動したりクラッシュから復元するたびに、すべてのターミナルで `noriba-cli msg join` を手動で再実行しなければならず、エージェント間連携やリモートターミナル監視の継続性が損なわれていた。

ロードマップ（§5.3）でも「再起動後も join を保ちたくなったら着手」と定義されており、今回この永続化と自動再参加を実現する。

---

## 2. ゴールと非ゴール

### 2.1 ゴール
1. **ワークスペースへの join 状態永続化**:
   `msg join` が成功したターミナルの join 構成（`role`, `desc`, `auto_enter`, `raw`, `share_screen`）を `workspace.toml` の `PersistedTerminalSpec` に保存する。
2. **`msg leave` による保存解除**:
   `noriba-cli msg leave` を実行した際、ワークスペースから join 情報をクリアする。
3. **起動・復元時の自動再参加**:
   noriba 起動時、パスコードを持つプロジェクトの `MessagingHost` が構築・初期化された際（`install_messaging_host`）、そのプロジェクト内の保存済み join 構成を持つターミナルを自動的に `host.join(...)` で再参加させる。
4. **完全な後方互換性**:
   既存の `workspace.toml`（`messaging` フィールドが存在しないファイル）を警告なく読み込め、`CURRENT_WORKSPACE_SCHEMA_VERSION = 1` を維持する。
5. **クロスプラットフォーム対応**:
   Windows および macOS の両方で同一に機能し、`cargo check-win` / `cargo check-mac` をパスする。

### 2.2 非ゴール
- ターミナル削除・終了後のゴースト保持（ターミナルが明示的に閉じられた場合は、既存のワークスペース仕様どおりターミナルごと消去される）。
- パスコードが存在しないプロジェクトでの強制 join（パスコード未設定時は従来どおりホストが生成されないため保留され、パスコード設定時に再試行される）。

---

## 3. 決定事項

| # | 論点 | 決定内容 | 理由 |
|---|---|---|---|
| **D1** | **保存スキーマ** | `crates/noriba-config/src/workspace.rs` の `PersistedTerminalSpec` に `messaging: Option<PersistedMessagingJoin>` を追加 | ターミナル単位の属性であり、`viewer` と同様にターミナル仕様に紐付けるのが最も自然であるため。 |
| **D2** | **スキーマ互換性** | `#[serde(default, skip_serializing_if = "Option::is_none")]` を指定し、スキーマバージョンは `1` のまま維持 | join していないターミナルや旧バージョンのファイルで不要な TOML キーを出力せず、互換性を損なわないため。 |
| **D3** | **実行時保持** | `crates/noriba-gui/src/state/project.rs` の `TerminalSpec` に `pub messaging: Option<PersistedMessagingJoin>` を追加 | `AppState` がワークスペース永続化の単一の情報源（SSOT）であり、`snapshot` 時に直接反映できるようにするため。 |
| **D4** | **保存契機** | `IpcRequest::MsgJoin` 成功時および `IpcRequest::MsgLeave` 受信時に `TerminalSpec.messaging` を更新し、`self.mark_dirty()` でワークスペース保存をトリガー | 500ms デバウンスのバックグラウンド書き込みにより、メインスレッドをブロックせず安全に保存される。 |
| **D5** | **復元・再参加契機** | `App::install_messaging_host` にて新規ホスト配備時、そのプロジェクトの `terminals` を走査して `messaging` が `Some` のものを `host.join(...)` | ホスト起動完了（ワーカースレッドでのキー導出・mDNS バインド完了）の直後に確実に全端末が再登録される。 |

---

## 4. 詳細設計

### 4.1 ワークスペーススキーマ (`crates/noriba-config/src/workspace.rs`)

```rust
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedTerminalSpec {
    pub id: Uuid,
    pub name: String,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    pub shell: PersistedShellChoice,
    /// v0.5.0: the file viewer this terminal had open (spec §3.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewer: Option<PersistedViewer>,
    /// Issue #65: persisted messaging join state across noriba restarts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub messaging: Option<PersistedMessagingJoin>,
}

/// Issue #65: terminal messaging join state persisted in workspace.toml.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersistedMessagingJoin {
    pub role: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub desc: Option<String>,
    #[serde(default)]
    pub auto_enter: bool,
    #[serde(default)]
    pub raw: bool,
    #[serde(default = "default_true")]
    pub share_screen: bool,
}

fn default_true() -> bool {
    true
}
```

### 4.2 状態モデル (`crates/noriba-gui/src/state/`)

1. **`TerminalSpec` (`crates/noriba-gui/src/state/project.rs`)**:
   - フィールド追加: `pub messaging: Option<PersistedMessagingJoin>`
   - `TerminalSpec::plant_with_id`: `messaging: None` で初期化。

2. **`persist.rs` (`crates/noriba-gui/src/state/persist.rs`)**:
   - `persisted_terminal`: `messaging: t.messaging.clone()` をセット。
   - `terminal_from_persisted`: `messaging: t.messaging.clone()` を復元。

### 4.3 IPC ハンドラでの更新 (`crates/noriba-gui/src/app/messaging.rs`)

- **`IpcRequest::MsgJoin`**:
  ```rust
  match messaging.join(tid, &role, desc.as_deref(), auto_enter, raw, share_screen) {
      Ok(()) => {
          if let Some(t) = self.state.find_terminal_mut(tid) {
              t.messaging = Some(PersistedMessagingJoin {
                  role: role.clone(),
                  desc: desc.clone(),
                  auto_enter,
                  raw,
                  share_screen,
              });
          }
          self.mark_dirty();
          self.invalidate();
          IpcResponse::ok()
      }
      Err(e) => IpcResponse::err(format!("failed to join messaging: {e}")),
  }
  ```

- **`IpcRequest::MsgLeave`**:
  ```rust
  self.mirror_terminal_left(tid);
  if let Some(t) = self.state.find_terminal_mut(tid) {
      t.messaging = None;
  }
  if let Some(messaging) = self.messaging.get_mut(&pid) {
      let _ = messaging.leave(tid);
      self.mark_dirty();
      self.invalidate();
  }
  IpcResponse::ok()
  ```

### 4.4 ホスト配備時の自動再参加 (`install_messaging_host`)

`crates/noriba-gui/src/app/messaging.rs`:
```rust
    fn install_messaging_host(&mut self, pid: ProjectId, mut host: MessagingHost) {
        if let Some(old) = self.messaging.remove(&pid) {
            let joins: Vec<_> = old.joined().map(|(t, i)| (t, i.clone())).collect();
            drop(old);
            self.forget_remote_project(pid);
            for (tid, info) in joins {
                if let Err(e) = host.join(
                    tid,
                    &info.role,
                    info.desc.as_deref(),
                    info.auto_enter,
                    info.raw,
                    info.share_screen,
                ) {
                    tracing::warn!("failed to re-join a terminal after a project change: {e}");
                }
            }
        } else if let Some(proj) = self.state.find_project(pid) {
            // Issue #65: brand new host (e.g. at boot or restore from workspace)
            // re-joins any terminal that had persisted messaging join info.
            let joins: Vec<(TerminalId, PersistedMessagingJoin)> = proj
                .terminals
                .iter()
                .filter_map(|t| t.messaging.as_ref().map(|m| (t.id, m.clone())))
                .collect();
            for (tid, info) in joins {
                if let Err(e) = host.join(
                    tid,
                    &info.role,
                    info.desc.as_deref(),
                    info.auto_enter,
                    info.raw,
                    info.share_screen,
                ) {
                    tracing::warn!("failed to restore messaging join for terminal {tid:?}: {e}");
                }
            }
        }
        self.messaging.insert(pid, host);
    }
```

---

## 5. QA マニフェスト更新とテスト計画

### 5.1 QA マニフェスト (`docs/qa/messaging.toml`)
`MSG-013` のタイトルおよびテスト項目に、再起動越えの join 永続化（`a_restored_workspace_rejoins_terminals_when_messaging_host_installs` 等）を追加する。

### 5.2 自動テスト
1. **スキーマ単体テスト (`crates/noriba-config/src/workspace.rs`)**:
   - `messaging_join_round_trips_and_is_optional`: TOML シリアライズ・デシリアライズのラウンドトリップと、古いファイル（キーなし）での `None` 復元を検証。
2. **ワークスペースアダプタテスト (`crates/noriba-gui/src/state/persist.rs`)**:
   - `snapshot` および `from_workspace` で `TerminalSpec.messaging` が正確に復元されることの検証。
3. **ホスト連携結合テスト (`crates/noriba-gui/src/app/tests/messaging_hosts.rs`)**:
   - `a_joined_terminal_persists_in_workspace_and_leave_clears_it`: `MsgJoin` で `t.messaging` がセットされ、`MsgLeave` でクリアされることを検証。
   - `a_restored_workspace_rejoins_terminals_when_messaging_host_installs`: `messaging` を持ったワークスペースから復元されたターミナルが、ホスト配備後に自動的に `host.joined()` に登録され、`msg status` が `Joined: yes` を返すことを検証。
