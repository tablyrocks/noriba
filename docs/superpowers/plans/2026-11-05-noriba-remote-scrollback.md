# リモート端末の出力履歴スクロール (Issue #174) 実装計画

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** リモート端末を開いているとき、手元のキーボード（`PgUp/PgDn`、`Shift+PgUp/PgDn`、マウスホイール）および `⌨ Type` パネルから、Claude Code の TUI 内部スクロールと Antigravity CLI / シェルの出力履歴スクロールバックの両方を操作・閲覧できるようにする。

**Architecture:** `InputKey` を 12 キーに拡張（`PageUp`, `PageDown`, `ScrollUp`, `ScrollDown` を追加）。配信元（Publisher）は `PageUp/Down` を PTY に注入（Claude Code 内部スクロール）、`ScrollUp/Down` は `session.scroll_by` を実行して noriba バッファを遡る。スクロール中のスナップショット生成は `session.is_scrolled()` に応じて `visible_row` を配信する。手元の `InputRouter` / `mouse.rs` はリモート端末アクティブ時にスクロール系キー・ホイールをリモート入力として送信し、Type パネルは 2 段レイアウトで全 12 キーを描画する。

**Tech Stack:** Rust 1.98.1 (edition 2024)、`noriba-messaging` (wire protocol)、`noriba-gallery` (Taffy widget layout / Popover)、`noriba-gui` (`InputRouter`, `mirror_publish.rs`, `remote_input_apply.rs`)。

**Spec:** `docs/superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md` (以下「spec」)。

## Global Constraints

- ブランチは `feature/issue174-remote-scrollback`。
- `MIRROR_VERSION` は 1 のまま。`Hello` の形は変えない。
- 定数: `SCROLL_INPUT_MIN_VERSION = (0, 5, 35)`。
- キーのボタンは計 12 個。上段: `↑` `↓` `←` `→` `Enter` `Esc` `Tab` `Ctrl+C`、下段: `PgUp` `PgDn` `Scroll ▲` `Scroll ▼`。
- スクロール操作でエージェントの返事待ちマーク (✋) を勝手に解除（Acknowledge）しない。
- `router.rs` は現在 962 行のため、~1,000行ガイドライン（Directive 4）を守り、分岐呼び出しのみに留めてヘルパーは子モジュールへ置く。
- 各タスクの終わりに `cargo fmt --all --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo check-mac`、`cargo check-win` が clean。
- コミットメッセージは英語 1 行。

---

## Phase 1: プロトコルと配信元実行ロジック

### Task 1: `InputKey` 拡張とバージョン判定 (`noriba-messaging`)

**Files:**
- Modify: `crates/noriba-messaging/src/mirror/wire.rs:118-165`
- Test: `crates/noriba-messaging/src/mirror/wire.rs` (tests)

**Interfaces:**
- Produces:
  ```rust
  pub enum InputKey {
      Up, Down, Left, Right, Enter, Escape, Tab, CtrlC,
      PageUp,
      PageDown,
      ScrollUp,
      ScrollDown,
  }
  impl InputKey { pub const ALL: [InputKey; 12]; }
  pub const SCROLL_INPUT_MIN_VERSION: (u64, u64, u64) = (0, 5, 35);
  pub fn supports_scroll_input(app_version: &str) -> bool;
  ```

- [x] **Step 1: テスト作成**
  `crates/noriba-messaging/src/mirror/wire.rs` の `tests` モジュールに、12 キーすべてのシリアライズ・デシリアライズ往復テストと `supports_scroll_input` の境界値テストを追加。
- [x] **Step 2: テスト実行（失敗確認）**
  `cargo test -p noriba-messaging` を実行し、コンパイルエラーになることを確認。
- [x] **Step 3: 実装**
  `InputKey` に `PageUp`, `PageDown`, `ScrollUp`, `ScrollDown` を追加し、`ALL` を 12 要素に更新。`SCROLL_INPUT_MIN_VERSION` と `supports_scroll_input` を実装。
- [x] **Step 4: テスト通過確認**
  `cargo test -p noriba-messaging` を実行し、全テスト通過を確認。
- [x] **Step 5: Commit**
  `feat(messaging): add PageUp, PageDown, and Scroll keys to InputKey (#174)`

---

### Task 2: 配信元の入力適用と可視行スナップショット配信 (`noriba-gui`)

**Files:**
- Modify: `crates/noriba-gui/src/messaging/remote_input.rs:120-138`
- Modify: `crates/noriba-gui/src/app/remote_input_apply.rs:59-75`
- Modify: `crates/noriba-gui/src/app/mirror_publish.rs:36-52`
- Test: `crates/noriba-gui/src/app/tests/remote_input_apply.rs`
- Test: `crates/noriba-gui/src/app/tests/mirror_publish.rs`

**Interfaces:**
- Consumes: Task 1 の `InputKey` (12 キー)。
- Modifies: `key_event_for` が `PageUp` / `PageDown` をサポート。
- Modifies: `apply_remote_input` が `ScrollUp` / `ScrollDown` で `session.scroll_by` を呼び、`acknowledge` をスキップ。
- Modifies: `snapshot_of` が `session.is_scrolled()` 時に `visible_row(r)` を配信。

- [x] **Step 1: テスト作成**
  - `remote_input_apply.rs`: `ScrollUp` / `ScrollDown` で PTY に届かず `session.scroll_by` が動作すること、および `PageUp` / `PageDown` が PTY に届くことのテスト。
  - `mirror_publish.rs`: `session.scroll_by` 後に `snapshot_of` が過去行と非表示カーソルを返すことのテスト。
- [x] **Step 2: テスト実行（失敗確認）**
  `cargo test -p noriba-gui --lib app::tests::remote_input_apply` 等で失敗を確認。
- [x] **Step 3: 実装**
  `key_event_for` に `PageUp` / `PageDown` を追加。`remote_input_apply.rs` で `ScrollUp` / `ScrollDown` を分岐処理。`mirror_publish.rs` の `snapshot_of` で `session.is_scrolled()` を参照して可視行とカーソル可視性を設定。
- [x] **Step 4: テスト通過確認**
  `cargo test -p noriba-gui --lib app::tests::remote_input_apply` と `app::tests::mirror_publish` が通過することを確認。
- [x] **Step 5: Commit**
  `feat(gui): apply remote scroll keys and publish visible rows when scrolled (#174)`

---

## Phase 2: UI と手元（Viewer）側のルーティング

### Task 3: `Type` フローティングパネルの 2 段レイアウトと 12 ボタン描画 (`noriba-gallery`)

**Files:**
- Modify: `crates/noriba-gallery/src/widgets/remote_input_panel.rs`
- Modify: `crates/noriba-gui/src/widget_tree/draw/remote_input.rs`
- Test: `crates/noriba-gallery/src/widgets/remote_input_panel.rs` (tests)

**Interfaces:**
- Produces:
  ```rust
  pub const REMOTE_INPUT_KEY_LABELS: [&str; 12] = [
      "↑", "↓", "←", "→", "Enter", "Esc", "Tab", "Ctrl+C",
      "PgUp", "PgDn", "Scroll ▲", "Scroll ▼",
  ];
  pub struct RemoteInputPanelLayout {
      ...
      pub keys: [Rect; 12],
  }
  ```

- [ ] **Step 1: テスト作成**
  `remote_input_panel.rs` のレイアウト計算テストで、上段 8 キー・下段 4 キーの 2 段レイアウトの座標・幅が正しく計算されることをテスト。
- [ ] **Step 2: テスト実行（失敗確認）**
  `cargo test -p noriba-gallery` で失敗を確認。
- [ ] **Step 3: 実装**
  `RemoteInputPanelLayout::new` を更新し、上段 8 キー・下段 4 キーの 2 段構成に配置。`keys` を 12 要素に拡張。`draw_remote_input_panel` で 12 個のボタンをヒットテストと描画に登録。
- [ ] **Step 4: テスト通過確認**
  `cargo test -p noriba-gallery` が通過することを確認。
- [ ] **Step 5: Commit**
  `feat(gallery): add two-row key layout with scroll buttons to remote input panel (#174)`

---

### Task 4: リモート端末アクティブ時のキーボード＆マウスルーティング (`noriba-gui`)

**Files:**
- Modify: `crates/noriba-gui/src/app/input/router.rs`
- Create / Modify: `crates/noriba-gui/src/app/input/remote_scroll.rs` (1,000行ルール遵守のためヘルパー分離)
- Modify: `crates/noriba-gui/src/app/input/mouse.rs`
- Modify: `crates/noriba-gui/src/app/remote_input_panel.rs`
- Test: `crates/noriba-gui/src/app/tests/remote_input_panel.rs`
- Test: `crates/noriba-gui/tests/mouse_clipboard_router.rs`

**Interfaces:**
- Consumes: Task 1 の `InputKey`, Task 3 の 12 キーレイアウト。
- Routes:
  - `active_terminal` がリモートのとき：
    - `is_scroll_page_up_shortcut` (`Shift+PgUp`) → `InputKey::ScrollUp` 送信
    - `is_scroll_page_down_shortcut` (`Shift+PgDn`) → `InputKey::ScrollDown` 送信
    - `VK_PRIOR` (`PgUp`) → `InputKey::PageUp` 送信
    - `VK_NEXT` (`PgDn`) → `InputKey::PageDown` 送信
    - リモート端末上のマウスホイール → `InputKey::ScrollUp` / `InputKey::ScrollDown` 送信

- [ ] **Step 1: テスト作成**
  リモート端末がアクティブな状態で `Shift+PgUp`、`PgUp`、マウスホイールを入力した際に、対応する `InputKey` が相手のキューへ送信されることのテスト。
- [ ] **Step 2: テスト実行（失敗確認）**
  `cargo test -p noriba-gui --lib app::tests::remote_input_panel` 等で失敗を確認。
- [ ] **Step 3: 実装**
  `remote_scroll.rs` ヘルパーを作成し、`router.rs` と `mouse.rs` から呼び出す。`remote_input_panel.rs` のクリック処理で 12 キーをディスパッチ。
- [ ] **Step 4: テスト通過確認**
  `cargo test -p noriba-gui` が通過することを確認。
- [ ] **Step 5: Commit**
  `feat(gui): route remote keyboard shortcuts and mouse wheel to scroll keys (#174)`

---

## Phase 3: E2E 検証、品質ゲート、QA マニフェスト

### Task 5: 統合 E2E テスト・QA マニフェスト更新・クロスプラットフォーム検証

**Files:**
- Modify: `crates/noriba-gui/tests/remote_view_e2e.rs`
- Modify: `docs/qa/messaging.toml`

- [ ] **Step 1: E2E テスト作成**
  `remote_view_e2e.rs` に、リモート端末で `PageUp` が PTY に届くこと、および `ScrollUp` で過去行スナップショットが配信されて手元の画面に反映されることの E2E シナリオを追加。
- [ ] **Step 2: テスト実行・通過確認**
  `cargo test -p noriba-gui --test remote_view_e2e` を実行して通過を確認。
- [ ] **Step 3: QA マニフェスト更新**
  `docs/qa/messaging.toml` にリモートスクロールバック（`MSG-035` 等）を追加し、`cargo xtask qa lint` をパスさせる。
- [ ] **Step 4: クロスプラットフォーム型チェック & Clippy**
  `cargo fmt --all --check`
  `cargo clippy --workspace --all-targets -- -D warnings`
  `cargo check-win`
  `cargo check-mac`
  `cargo test --workspace`
- [ ] **Step 5: Commit**
  `test(messaging): add remote scrollback e2e tests and qa manifest items (#174)`
