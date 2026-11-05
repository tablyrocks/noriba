# noriba 設計: リモート端末の出力履歴スクロール (Claude Code & Antigravity CLI 両対応)

**日付:** 2026-11-05  
**Issue:** [#174](https://github.com/tablyrocks/noriba/issues/174)  
**状態:** 2026-11-05 の brainstorming（洋一郎さん）の決定を反映。全セクション承認済み（C案・B案採用）。  
**リリース:** v0.5.35  
**前提の設計:**
* [`2026-10-20-noriba-remote-terminal-view-design.md`](2026-10-20-noriba-remote-terminal-view-design.md) (v0.5.15, #87)
* [`2026-10-22-noriba-v0.5.17-remote-input-design.md`](2026-10-22-noriba-v0.5.17-remote-input-design.md) (v0.5.17, #98)

---

## 0. 目的と背景

v0.5.15 でリモート端末の画面ミラー表示、v0.5.17 で `⌨ Type`（返事）機能が導入され、別マシンで動いているターミナルの状態監視と簡単な返答（文＋Enter、矢印、Esc、Ctrl+C等）が可能となった。

しかし、Claude Code や Antigravity CLI などの AI コーディングエージェントをリモートで長時間動作させていると、大量のコマンド出力や diff、ツール実行結果、思考ログが一気に画面外へ流れてしまう。
現状のリモート端末表示では「最新の最下部グリッド」しか見えず、手元から過去ログを遡ることができないため、エージェントの過去の挙動やエラー箇所の確認が困難という大きな課題があった。

### 二種類のエージェントのスクロール方式の違い
調査と実機検証の結果、AI エージェントには以下の 2 通りのスクロール要求が存在することが判明した：
1. **Claude Code（TUI 内部スクロール型）**:
   * Ink（React ベースの TUI）で構成されており、アプリ自身が内部にスクロールビューを持っている。
   * PTY に対して単独の `PageUp` (`\x1b[5~`) / `PageDown` (`\x1b[6~`) キーコードを送ることで、アプリ内部のログがスクロールして再描画される。
2. **Antigravity CLI / シェル / git（標準出力ストリーム型）**:
   * 標準出力（stdout）に逐次ログを流す通常の CLI 形式。
   * PTY に `PageUp` を送っても無視されるため、noriba 自身のターミナルエミュレータバッファ（スクロールバック）を `Shift+PageUp` / `Shift+PageDown` やマウスホイールで遡る必要がある。

本機能では、この **両方の方式に完全対応** し、手元からリモート端末のログを自由自在に遡って確認できる体験を提供する。

---

## 1. 決定事項

| # | 項目 | 決定 | 誰が |
|---|---|---|---|
| D1 | 目的 | リモート端末の過去ログを、手元（閲覧側）から自由に遡って確認・操作できるようにする | 洋一郎さん |
| D2 | 2つの方式への両対応 | Claude Code 向けの PTY キーコード送信（`PgUp/PgDn`）と、Antigravity CLI 向けの noriba バッファスクロール（`Shift+PgUp/PgDn`）の両方をサポートする | 洋一郎さん (観察・課題提示) / 私 (分析・提案) |
| D3 | 手元での操作方法 | **C案（両対応）**: 手元のキーボード/マウスによる直接操作と、`⌨ Type` パネル上の明示的ボタンの両方を提供する | 洋一郎さん |
| D4 | パネルのボタン配置 | **B案（2段レイアウト）**: 上段に基本 8 キー、下段にスクロール系キーを配置して押しやすさと視認性を両立する | 洋一郎さん |
| D5 | Wire Protocol | `InputKey` enum に `PageUp`, `PageDown`, `ScrollUp`, `ScrollDown` を追加。対応バージョンゲート `SCROLL_INPUT_MIN_VERSION = (0, 5, 35)` を定義 | 私 (提案) / 洋一郎さん (lgtm) |
| D6 | 配信元の実行ロジック | `PageUp/Down` は PTY へ送信。`ScrollUp/Down` は PTY へ送らず `session.scroll_by(rows)` を実行する | 私 (提案) / 洋一郎さん (lgtm) |
| D7 | 画面ミラー配信 | `session.is_scrolled()` が真の時は `visible_row(r)`（可視過去行）をスナップショット化し、カーソル非表示で配信する。最下部時は通常の `live_rows()` に復帰 | 私 (提案) / 洋一郎さん (lgtm) |
| D8 | 待ちマーク (✋) の保護 | スクロール操作は閲覧操作であり返答ではないため、エージェントの返事待ち状態は自動解除（Acknowledge）しない | 私 (提案) / 洋一郎さん (lgtm) |
| D9 | 安全性の不変条件 | リモート端末がアクティブな時でも、任意の文字やショートカットは PTY へ流れない（スクロール関連の安全なキー・ホイールのみを安全に中継） | 私 (提案) / 洋一郎さん (lgtm) |

---

## 2. 全体の構成

```
手元 (見る側 / Viewer)                             相手 (公開側 / Publisher)
┌──────────────────────────────────────┐          ┌──────────────────────────────────────┐
│ [キーボード]                          │          │ MirrorPublisher                      │
│  PgUp / PgDn ─────────────┐          │          │  read_loop                           │
│  Shift+PgUp/PgDn ────────┐│          │          │   │                                  │
│  マウスホイール ──────────┤│          │          │   ▼                                  │
│ [Type パネル]            ││          │          │ sync_remote_input:                   │
│  PgUp / PgDn ────────────┤│          │  ミラー  │  ├─ PageUp/Down                      │
│  Scroll ▲ / ▼ ───────────┴┴─Input───▶│ ──c2s──▶ │  │   └─ PTY へキーコード送信 (\x1b[5~等)│
│                                      │          │  │      (Claude Code が自前スクロール)   │
│                                      │          │  │                                  │
│                                      │          │  └─ ScrollUp/Down                    │
│                                      │          │      └─ session.scroll_by(rows)      │
│                                      │          │         (noriba バッファを遡る)       │
│                                      │          │                                  │
│                                      │          │ snapshot_of:                         │
│                                      │          │  is_scrolled ? visible_rows          │
│ 画面描画 (過去ログ or 最新ログ)       │ ◀──s2c── │                : live_rows           │
│                                      │ ◀─Screen─│ host.publish_screen(snapshot)        │
└──────────────────────────────────────┘          └──────────────────────────────────────┘
```

---

## 3. 詳細仕様

### 3.1 ワイヤープロトコル (`noriba-messaging`)
`crates/noriba-messaging/src/mirror/wire.rs`：
1. `InputKey` を拡張：
   ```rust
   pub enum InputKey {
       Up, Down, Left, Right, Enter, Escape, Tab, CtrlC,
       PageUp,
       PageDown,
       ScrollUp,
       ScrollDown,
   }
   
   impl InputKey {
       pub const ALL: [InputKey; 12] = [
           InputKey::Up, InputKey::Down, InputKey::Left, InputKey::Right,
           InputKey::Enter, InputKey::Escape, InputKey::Tab, InputKey::CtrlC,
           InputKey::PageUp, InputKey::PageDown,
           InputKey::ScrollUp, InputKey::ScrollDown,
       ];
   }
   ```
2. バージョン判定定数：
   ```rust
   pub const SCROLL_INPUT_MIN_VERSION: (u64, u64, u64) = (0, 5, 35);
   
   pub fn supports_scroll_input(app_version: &str) -> bool {
       version_at_least(app_version, SCROLL_INPUT_MIN_VERSION)
   }
   ```

### 3.2 配信元側の実行 (`crates/noriba-gui`)
1. **入力適用 (`remote_input_apply.rs`)**:
   * `InputKey::PageUp` / `PageDown`:
     `key_event_for` で `KeyCode::PageUp` / `KeyCode::PageDown` に変換し、`self.send_key_to(tid, event)` で PTY へ送る。
   * `InputKey::ScrollUp` / `ScrollDown`:
     PTY には送らず、`session.scroll_by(rows)` / `session.scroll_by(-rows)` を呼ぶ。
   * スクロール操作では `tracker.acknowledge`（✋ 解除）を呼ばない。
2. **スナップショット生成 (`mirror_publish.rs`)**:
   * `snapshot_of` 内で `session.is_scrolled()` を検査。
   * スクロール中は `(0..session.rows()).filter_map(|r| terminal.visible_row(r).cloned()).collect()` を使用し、`cursor.visible = false`。
   * 最下部時は既存の `terminal.live_rows()` と本来の `cursor_visible()` を使用。
   * `session.scroll_by` が移動に成功すると自動的に `generation` が加算されるため、追加の明示フラグなしで `publish_screen` がトリガーされる。

### 3.3 手元（Viewer）側の操作・UI (`noriba-gui` & `noriba-gallery`)
1. **キーボード・マウスルーティング (`router.rs`, `mouse.rs`)**:
   * メイン領域のリモート端末がアクティブな時：
     * `is_scroll_page_up_shortcut` (`Shift+PgUp`) → `InputKey::ScrollUp` を送信。
     * `is_scroll_page_down_shortcut` (`Shift+PgDn`) → `InputKey::ScrollDown` を送信。
     * 単独の `VK_PRIOR` (`PgUp`) → `InputKey::PageUp` を送信。
     * 単独の `VK_NEXT` (`PgDn`) → `InputKey::PageDown` を送信。
     * マウスホイール（上回転） → `InputKey::ScrollUp` を送信。
     * マウスホイール（下回転） → `InputKey::ScrollDown` を送信。
2. **`⌨ Type` フローティングパネル (`noriba-gallery`)**:
   * ボタン配置（2段レイアウト）：
     * 上段: `↑` `↓` `←` `→` `Enter` `Esc` `Tab` `Ctrl+C` (8 キー)
     * 下段: `PgUp` `PgDn` `Scroll ▲` `Scroll ▼` (4 キー)
   * `keys_enabled` が偽（相手が古いバージョン等）の場合、新ボタンはディスエーブル表示としツールチップで理由を表示。

---

## 4. テスト・検証方針

1. **`noriba-messaging` 単体テスト**:
   * `InputKey::ALL` の 12 キーのシリアライズ・デシリアライズ往復テスト。
   * `supports_scroll_input` のバージョン境界値テスト（0.5.34 は false、0.5.35 / 0.6.0 は true）。
2. **`noriba-gui` 統合テスト**:
   * 配信元が `InputKey::PageUp` を受け取ったとき、PTY に `\x1b[5~` が届くことの検証。
   * 配信元が `InputKey::ScrollUp` を受け取ったとき、PTY には届かず `session.scroll_by` が進むことの検証。
   * `session.is_scrolled()` が真のとき、`snapshot_of` が `visible_rows` と非表示カーソルを返すことの検証。
   * リモート端末アクティブ時に手元の `Shift+PgUp` や `PgUp` を押した際、適切な `InputKey` が送信されることの検証。
3. **QA マニフェスト更新**:
   * `docs/qa/messaging.toml` にリモートスクロールバックに関する検証項目を追加。
