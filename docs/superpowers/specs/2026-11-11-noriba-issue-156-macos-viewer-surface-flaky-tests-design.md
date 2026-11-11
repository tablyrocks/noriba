# 設計仕様書: macOS viewer surface 並列テスト間欠的失敗の解消

- **Issue**: [#156: macOS: viewer surface tests are flaky when the noriba-gui lib tests run in parallel](https://github.com/tablyrocks/noriba/issues/156)
- **ステータス**: ドラフト（実測エビデンス反映・レビュー中）
- **日付**: 2026-11-11
- **作成者**: Antigravity (AI Pair-Programmer) & Yoichiro
- **対象エリア**: `area:tooling`, `area:viewer`, `os:macos`, `area:render`

---

## 1. 背景と課題

### 1.1 現象と実機エビデンス（Evidence）
macOS Apple Silicon（`aarch64-apple-darwin`）環境において、`cargo test -p noriba-gui --lib`（ライブラリ単体テスト）を実行した際、viewer surface / mouse / pdf 関連テストが間欠的に失敗する事象が確認されていた。

#### 実機再現検証結果（2026-11-11 実施）
macOS 実機（host: `penkichi`, branch: `main`, commit: `ddc39c23`）にて `cargo test -p noriba-gui --lib` を 20 回ループ実行した結果、**Iteration 6 で以下のパニックが実測再現**された：

```text
thread 'app::tests::viewer_mouse::a_page_press_whose_release_was_lost_stops_owning_the_moves' panicked at crates/noriba-gui/src/app/tests/viewer_mouse.rs:62:14:
viewer body drawn
```

このテストは、Issue #156 本文に挙げられていた `viewer_mouse::a_leave_during_a_page_press_is_held_until_the_release` と同一の `setup()` 関数を使用している：
```rust
fn setup() -> (App, (i32, i32), (i32, i32)) {
    let mut app = App::new_test_app().unwrap();
    let (tid, _fake) = app.test_seed_fake_session();
    app.test_state_mut().viewer.open(tid, PathBuf::from("/w/a.md"), true);
    app.render().unwrap();
    let body = centre(
        app.test_widget_rect_px(&WidgetId::ViewerBody(tid))
            .expect("viewer body drawn"),
    );
```
Line 62 の `app.test_widget_rect_px(&WidgetId::ViewerBody(tid))` が `None` を返したことによりパニックしている。
また、Issue #156 にある `viewer_surface::an_inline_modal_hides_the_surface` 等が `test_viewer_surface()` で `None` を返す事象も、内部で `self.hits.rect_of(&WidgetId::ViewerBody(tid))` を参照しているため全く同一の根源メカニズムである。

### 1.2 根本原因の特定
1. **`MetalBackend::size(&self)` の非同期待ち・プロパティ取得揺らぎ**:
   - Windows の `D2dBackend` はサイズ `(w, h)` を Rust メモリ上の構造体フィールドで厳密に保持しているのに対し、macOS の `MetalBackend::size()` は `self.layer.drawableSize()`（`CAMetalLayer` の Objective-C メソッド）を毎回直接問い合わせている。
   - `cargo test` のワーカースレッド（マルチスレッド）上で AppKit メインスレッドの RunLoop を介さずに `backend.resize(800, 600)`（`setDrawableSize:`）を呼び出した場合、CoreAnimation トランザクション（`CATransaction`）の確定遅延やスレッド境界により、`drawableSize()` が一時的に `(0, 0)` や不完全なサイズを返すレースコンディションが発生しうる。
   - `MetalBackend::size()` が `(0, 0)` を返すと、`viewport_rect_dip()` がゼロになり、レイアウトエンジンの `split_main_area`（最小幅 448 px を要求）が `None` を返す。その結果、ウィジェットツリーに `WidgetNode::ViewerContainer` が生成されず、`self.hits` に `WidgetId::ViewerBody` が一切 push されない。
2. **Phase A での不要な FSEvents（`fseventsd`）同期 IPC**:
   - `viewer_surface.rs` や `viewer_mouse.rs` などの単体テストで `app.render()` が走ると、Phase A の `sync_viewer_activation` が自動的に `viewer_watch` -> `Loader::spawn` を呼び出す。
   - `Loader::spawn` はバックグラウンドで `notify::recommended_watcher`（macOS の `fseventsd`）と同期通信を行うスレッドを生成する。数百個の並列単体テストから同時に FSEvents デーモンへのリクエストが殺到することで、CPU / IPC の滞留が発生し、描画タイミングの衝突を誘発する。
3. **ヘッドレス描画テストの並行実行競合**:
   - `Window::headless` と `MetalBackend` を用いた描画テスト群が並行して走る際、CoreAnimation / Metal デバイスリソースの競合を防ぐテスト排他ガードが存在しない。
4. **（付随的発見）`cwd_sync` の macOS パスセパレータ判定不具合**:
   - `cwd_sync::tests::display_cwd_path_abbreviates_the_home_and_keeps_the_separators` において、`r"C:\Users\y\projects\noriba"` という Windows スタイルのバックスラッシュパスがハードコードされており、Unix/macOS の `Path` では単一ファイル名と解釈されるため 20/20 常時失敗している。

---

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール (Goals)
1. `cargo test -p noriba-gui --lib` を macOS Apple Silicon 実機上で 20 回連続実行し、20/20 で 100% パスすること（Issue #156 の完全解消）。
2. `MetalBackend` のサイズ保持を Windows 同様に Rust メモリ内で決定論的に行い、プラットフォーム境界のプロパティ揺らぎを排除すること。
3. テスト中の不要な OS レベル FSEvents 通信を抑制し、テスト実行速度と決定論的信頼性を向上させること。
4. `cwd_sync` のクロスプラットフォームテスト不具合を是正し、macOS での全テスト グリーン化を達成すること。
5. Windows / macOS 双方で `cargo check-win`, `cargo check-mac`, `cargo test` が完全にパスすること。

### 非ゴール (Non-Goals)
1. `MetalBackend` のシェーダーパイプラインやオフスクリーンレンダリングの全面書き換え。
2. 統合テスト（`tests/macos_events/*.rs`）等のアーキテクチャ変更。

---

## 3. アーキテクチャとアプローチ検討

### アプローチ 1: テスト排他ロックのみ (Test Lock Only)
- **概要**: `VIEWER_TEST_LOCK: Mutex<()>` を導入し、対象テストを直列化する。
- **評価**: 衝突頻度は下がるが、`MetalBackend::size()` が CoreAnimation 側に依存している根本設計や FSEvents 競合が残る。

### アプローチ 2: `MetalBackend` の Rust サイズ保持 ＋ テスト Watcher 抑制 ＋ テスト同期ガード（採用）
- **概要**:
  1. **`MetalBackend` のサイズ決定論化**: `MetalBackend` 構造体に `size_px: (u32, u32)` を保持し、`size()` はこれを返す。`resize()` 時に `size_px` を更新しつつ、`CATransaction` でアクションを無効化して `setDrawableSize:` を適用する。
  2. **テスト用 Watcher 抑制**: `App` に `viewer_watch_disabled: bool` フラグを設け、単体テストで不要な `fseventsd` スレッドの生成を防止。
  3. **サーフェステスト同期ガード**: `crates/noriba-gui/src/app/tests/` の viewer surface / mouse / pdf テストに `VIEWER_TEST_LOCK` を適用。
  4. **`cwd_sync` のテスト修正**: プラットフォームに合わせたパス区切り処理、または Windows 専用 cfg-gate を適用。
- **選定理由**: 根本原因（MetalBackend のサイズ取得揺らぎと FSEvents 競合）を排除し、テストガードで確実な並行分離を行うことで、今後一切の Flake を恒久的に防げるため。

---

## 4. セキュリティ影響度判定 (Security Impact Assessment)

- IPC / Socket / DACL: なし
- シェル実行 / 環境変数変更: なし
- 暗号 / P2P メッセージング: なし
- WebView / 外部 Web アクセス: なし
- ターミナルリンク / エスケープシーケンス: なし

**判定**: `Security Review: Not Required`

---

## 5. 詳細設計

### 5.1 `MetalBackend` のサイズ決定論化
- ファイル: `crates/noriba-render/src/metal/mod.rs`
- 変更内容:
  ```rust
  pub struct MetalBackend {
      device: Retained<ProtocolObject<dyn MTLDevice>>,
      queue: Retained<ProtocolObject<dyn MTLCommandQueue>>,
      layer: Retained<CAMetalLayer>,
      size_px: (u32, u32), // 追加: Rust 側でサイズを確実・決定論的に保持
      ...
  }
  ```
  - `MetalBackend::new_with_fonts` で初期サイズ `(0, 0)` を設定。
  - `resize(&mut self, width_px: u32, height_px: u32)`:
    - `self.size_px = (width_px, height_px);`
    - `CATransaction::begin()`, `CATransaction::setDisableActions(true)`, `layer.setDrawableSize(...)`, `CATransaction::commit()` により CoreAnimation 側の暗黙的アニメーションや反映遅延を抑止。
  - `size(&self) -> (u32, u32)`:
    - `self.layer.drawableSize()` をクエリするのではなく、`self.size_px` を即座に返す（Windows の `D2dBackend` と完全に同一の構造）。

### 5.2 ヘルメティックなテスト Watcher 抑制 (`test_disable_viewer_watch`)
- ファイル: `crates/noriba-gui/src/app/viewer.rs`
- 変更内容:
  - `App` に `viewer_watch_disabled: bool` を追加。
  - `pub fn test_disable_viewer_watch(&mut self)` を追加。
  - `viewer_watch(&mut self, tid: TerminalId)` において、本フラグが有効な場合は `self.viewer_loader().watch(...)` をスキップ。
  - `viewer_mouse::setup()` および `viewer_surface::app_with_viewer()` 等で呼び出す。

### 5.3 テスト同期ガード (`VIEWER_TEST_LOCK`)
- ファイル: `crates/noriba-gui/src/app/tests/viewer_surface.rs`, `viewer_mouse.rs`, `viewer_pdf.rs`
- 変更内容:
  - `pub(crate) static VIEWER_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());`
  - 各テストの開始時に `let _guard = VIEWER_TEST_LOCK.lock().unwrap();` を取得。

### 5.4 `cwd_sync` テストのクロスプラットフォーム修正
- ファイル: `crates/noriba-gui/src/cwd_sync.rs`
- 変更内容:
  - `display_cwd_path_abbreviates_the_home_and_keeps_the_separators` 内の `C:\...` テストケースを `#[cfg(windows)]` でガードするか、プラットフォームに応じたパスを検証するように修正。

---

## 6. 検証戦略

1. **ローカル検証（Windows）**:
   - `cargo check-win`
   - `cargo check-mac`
   - `cargo test -p noriba-gui --lib`
   - `cargo fmt --all --check`
   - `cargo clippy --workspace --all-targets -- -D warnings`
2. **実機並列検証（macOS Agent `mac` 連携）**:
   - トピックブランチを push。
   - `noriba-cli msg send --role mac` により、macOS 側エージェントにブランチの fetch & checkout、および `cargo test -p noriba-gui --lib` の 20 回連続実行を指示。
   - 20/20 回すべてノーパニック・全テストパス（`cwd_sync` を含む）を確認！
3. **QA マニフェスト / リンター**:
   - `cargo xtask qa lint`
