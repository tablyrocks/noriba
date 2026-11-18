# 設計仕様書: Windows のタッチパッドで横スクロール (WM_MOUSEHWHEEL)

- **Issue**: #230: Viewer: scroll horizontally with a Windows touchpad (WM_MOUSEHWHEEL)
- **ステータス**: 承認済み
- **日付**: 2026-11-17
- **作成者**: Claude & Yoichiro
- **対象エリア**: `area:viewer`, `area:input`, `os:windows`

## 1. 背景と課題

Windows でビューアに PDF や画像を表示し、ペインより大きく拡大すると、Precision Touchpad の 2 本指の縦スワイプではスクロールできるが、横スワイプでは横にスクロールしない。macOS では同じ横スワイプで横にスクロールする。

原因は WebView2 のホスティング方法にある。

| | macOS | Windows |
|---|---|---|
| ホスティング | `WKWebView` を NSView のサブビューとして置く | `CreateCoreWebView2CompositionController` による合成 (visual hosting) |
| ホイールの経路 | AppKit が `scrollWheel:` を WKWebView に直接渡す。`scrollingDeltaX` / `Y` の両方が WebKit に届く | noriba のウィンドウがマウス入力を受け、`InputRouter` がページの上か判断し、`SendMouseInput` で 1 件ずつ転送する |
| 横スクロール | 動く | 届かない |

Windows の現在の経路は次のとおり。

```
WM_MOUSEWHEEL ─▶ DispatchOp::Wheel ─▶ WindowHandler::on_wheel ─▶ InputRouter::on_wheel
                                                                   ├─ ページの上: forward_page_mouse(ViewerMouseKind::Wheel)
                                                                   │              ─▶ SendMouseInput(KIND_WHEEL)
                                                                   └─ それ以外 : App::handle_wheel (ターミナル / サイドバー / TUI)
WM_MOUSEHWHEEL ─▶ (未処理) ─▶ DefWindowProc ─▶ 破棄
```

- `platform/windows/wnd_proc.rs` は `WM_MOUSEWHEEL` だけを処理する。タッチパッドの横スワイプが生む `WM_MOUSEHWHEEL` は `DefWindowProc` に落ちて捨てられる。
- `viewer::mouse::ViewerMouseKind` には `Wheel(i32)` しかない。
- `platform/windows/webview_common/input.rs` の `kind_and_data` は常に `COREWEBVIEW2_MOUSE_EVENT_KIND_WHEEL` を送る。WebView2 には `COREWEBVIEW2_MOUSE_EVENT_KIND_HORIZONTAL_WHEEL` があるが使っていない。
- `webview_common` はアプリ内ブラウザ (#169) と共通なので、ブラウザのページでも同じく横スクロールできない。
- v0.2.1 の計画 (`docs/superpowers/plans/2026-09-09-noriba-v0.2.1.md`) で「水平スクロール (`WM_MOUSEHWHEEL`) は scope 外」とされたまま残っていた。

viewer の JS (`image-view.js` / `pdf-view.js`) は Ctrl/⌘ + ホイールのズームだけを扱い、スクロール自体はエンジンに任せている。JS 側の変更は要らない。

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール

1. Windows で、ポインタがビューアのページの上にあるとき、`WM_MOUSEHWHEEL` (タッチパッドの横スワイプ、チルトホイール) でページが横にスクロールする。
2. アプリ内ブラウザのページの上でも同じく横にスクロールする。
3. ページの外 (ターミナル、サイドバー、タブバーなど) では `WM_MOUSEHWHEEL` は何もしない (再描画もしない)。
4. 縦ホイールの既存の経路 (アキュムレータ、スクロールバック、サイドバー、TUI への転送) の振る舞いを一切変えない。

### 非ゴール

- ターミナルでの横スクロールや、マウスレポート有効な TUI への xterm ボタン 66/67 (ホイール左右) の転送。macOS もターミナルでは横方向の値を使っておらず、両 OS の振る舞いがそろっている。
- macOS 側の変更 (すでに WKWebView が横スクロールを処理している)。
- `noriba-gallery` の viewer ウィンドウ、ネイティブモーダル (`modal.rs`)、ステータスポップアップ (`status_popup.rs`) の横ホイール。
- 横ホイールの速度や向きの調整 (WebView2 / Chromium の既定の扱いに任せる)。

## 3. アーキテクチャとアプローチ検討 (2-3案の比較と推奨案)

| 案 | 内容 | 長所 | 短所 |
|---|---|---|---|
| **A: 専用の経路を足す (採用)** | `DispatchOp::HWheel` → `WindowHandler::on_hwheel` → `InputRouter::on_hwheel`。ページの上なら `ViewerMouseKind::HWheel(d)` を転送し、それ以外は何もしない。`kind_and_data` で `KIND_HORIZONTAL_WHEEL` に対応させる | 縦ホイールの経路に触れない。WebView2 自体が WHEEL と HORIZONTAL_WHEEL を別の kind にしているので 1 対 1 に対応する。既存のテストは変わらず、テストを足すだけで済む | enum のバリアントが 3 つ、メソッドが 2 つ増える |
| B: 既存の Wheel に軸を持たせる | `DispatchOp::Wheel` / `ViewerMouseKind::Wheel` に `axis` を足す | 型の数が増えない | `App::handle_wheel` を含む縦の全経路と既存テスト十数か所に軸の分岐が入る。横を受けない経路のすべてに「横は捨てる」処理が要る |
| C: platform 層で直接転送する | `wnd_proc` が `WM_MOUSEHWHEEL` を router を通さずに WebView2 へ送る | 変更が最小 | 「ページの上かどうかは router が一度だけ判断する」という Input routing の原則に反する。ビューアとブラウザの振り分けも重複する |

**推奨と決定: 案 A。** 縦ホイールはアキュムレータやスクロールバックと深く結びついており、そこに触れない A が最も安全で、WebView2 の API の形にも素直に合う。

## 4. セキュリティ影響度判定 (Security Impact Assessment)

| 観点 | 該当 |
|---|---|
| Named Pipe / UDS / DACL | いいえ |
| シェル実行・引数・環境変数 | いいえ |
| 暗号・nonce・鍵 (`noriba-messaging`) | いいえ |
| WebView へのローカルファイル公開 / 外部リソース読み込み | いいえ (既存の `SendMouseInput` 転送に入力の種類を 1 つ足すだけで、ページが読めるものは変わらない) |
| リンクのパス解決 / OSC 8 / OSC 7501 | いいえ |

**Security Review: Not Required**

## 5. 詳細設計 (データ構造、モジュール分割、Win/Mac プラットフォーム固有設計)

### 5.1 データの流れ

```
WM_MOUSEHWHEEL ─▶ DispatchOp::HWheel { delta_raw, x, y } ─▶ WindowHandler::on_hwheel
               ─▶ InputRouter::on_hwheel
                   ├─ over_page: forward_page_mouse(ViewerMouseKind::HWheel(delta_raw))
                   │            ─▶ (browser_page_shown ? browser : viewer)::send_mouse
                   │            ─▶ SendMouseInput(KIND_HORIZONTAL_WHEEL, delta_raw)
                   └─ それ以外: 何もしない (App に渡さない、invalidate しない)
```

### 5.2 変更点

| ファイル | 変更 |
|---|---|
| `crates/noriba-gui/src/viewer/mouse.rs` | `ViewerMouseKind::HWheel(i32)` を追加する。doc comment: 「`WM_MOUSEHWHEEL` の生の delta (WHEEL_DELTA 単位、正 = 右)」 |
| `crates/noriba-gui/src/platform/windows/wnd_proc.rs` | `WM_MOUSEHWHEEL` の arm を足す。`WM_MOUSEWHEEL` と同じく、wParam の上位ワードを符号付き 16 bit の delta とし、lParam のスクリーン座標を `ScreenToClient` でクライアント座標にし、delta が 0 なら何も送らない。修飾キーは使わないので受け取らない |
| `crates/noriba-gui/src/platform/windows/dispatcher.rs` | `DispatchOp::HWheel { delta_raw: i32, x: i32, y: i32 }` を足し、`h.on_hwheel(delta_raw, x, y)` に配る |
| `crates/noriba-gui/src/platform/windows/mod.rs` | `WindowHandler::on_hwheel(&mut self, _delta_raw: i32, _x: i32, _y: i32) {}` を既定 no-op で足す |
| `crates/noriba-gui/src/platform/windows/runner.rs` | `on_hwheel` で `self.router.on_hwheel(&mut self.app, &mut self.host, delta_raw, x, y)` を呼ぶ |
| `crates/noriba-gui/src/app/input/router.rs` → 新 `app/input/router_wheel.rs` | `router.rs` は 983 行で、`on_hwheel` を足すと 1,000 行に迫る。先に既存の `on_wheel` を新ファイル `router_wheel.rs` の `impl InputRouter` に振る舞いを変えずに移し、そこに `on_hwheel` を足す (#77) |
| `crates/noriba-gui/src/platform/windows/webview_common/input.rs` | `kind_and_data` に `K::HWheel(d) => (COREWEBVIEW2_MOUSE_EVENT_KIND_HORIZONTAL_WHEEL, (*d as i16) as u16 as u32)` を足す。値は `WM_MOUSEHWHEEL` の向き (正 = 右) のまま渡す。WebView2 の HORIZONTAL_WHEEL は `WM_MOUSEHWHEEL` と同じ意味の mouseData を取る |
| `crates/noriba-gui/src/platform/windows/test_synth.rs` | `hwheel` / `hwheel_to` (lParam はスクリーン座標)、`RecordedOp::HWheel` と `on_hwheel` の記録を足す |

`InputRouter::on_hwheel` の形:

```rust
/// #230: a horizontal wheel (`WM_MOUSEHWHEEL`) scrolls only a page; the
/// terminal and the sidebar have no horizontal scroll, so it is dropped there.
pub fn on_hwheel(&mut self, app: &mut App, host: &mut impl InputHost, delta_raw: i32, x: i32, y: i32) {
    if Self::over_page(app, host, x, y) {
        Self::forward_page_mouse(host, ViewerMouseKind::HWheel(delta_raw), x, y);
    }
}
```

- ページが表示されていないとき (`over_page` が偽) は何も転送しない。縦ホイールと同じ判定を使う。
- ビューアとブラウザの振り分けは既存の `forward_page_mouse` (ブラウザが表示中ならブラウザ) に任せる。
- 各 host (`viewer/host.rs`, `browser/host.rs`) の `match ev.kind` は `_ => {}` を持つので変更不要。`HWheel` はユーザー操作 (`note_user_action`) として扱わない (縦の `Wheel` と同じ)。

### 5.3 macOS

変更しない。`ViewerMouseKind` は共有の型なのでバリアントの追加は macOS でもコンパイルされる。macOS の host は `forward_viewer_mouse` / `forward_browser_mouse` を既定の no-op のまま使っており、`on_hwheel` を呼ぶ箇所もないため、振る舞いは変わらない。`cargo check-mac` で確認する。

### 5.4 回避策との関係

現状でも、Shift + 縦スワイプは `virtual_keys()` が Shift を WebView2 に渡すため、Chromium が横スクロールとして扱う可能性がある。今回の変更はこれに影響しない。

## 6. 検証戦略 (テスト方針、noriba-gallery 先行検証、QA マニフェスト)

### 6.1 自動テスト (TDD)

| テスト | 場所 | 確かめること |
|---|---|---|
| `hwheel_converts_screen_to_client_and_keeps_small_deltas` | `tests/wnd_proc_translation.rs` | `WM_MOUSEHWHEEL` (delta 15 と -120) が、クライアント座標と生の delta のまま `RecordedOp::HWheel` になる |
| `zero_hwheel_delta_sends_nothing` | 同上 | delta 0 では何も記録されない |
| `horizontal_wheel_maps_to_the_webview2_horizontal_kind` | `webview_common/input.rs` の `tests` | `HWheel(-120)` → `(KIND_HORIZONTAL_WHEEL, 0xFF88)`、`HWheel(240)` → `(KIND_HORIZONTAL_WHEEL, 240)` |
| `the_horizontal_wheel_goes_to_the_page_and_nothing_else` | `app/tests/viewer_mouse.rs` | ページの上では `ViewerMouseKind::HWheel(d)` が 1 件送られる。ターミナルの上や、ページが非表示のときは何も送られず、スクロールバック位置も変わらない |
| `the_horizontal_wheel_over_the_browser_goes_to_the_browser_page` | `app/tests/browser_mouse.rs` | ブラウザ表示中はブラウザに送られ、ビューアには送られない |

`router_wheel.rs` への移動は振る舞いを変えないため、既存の縦ホイールのテスト (`wheel_noop`, `sidebar_scroll`, `viewer_mouse`, `remote_input*`, WEV-004) がそのまま通ることで確かめる。

### 6.2 noriba-gallery 先行検証

UI の見た目は変わらないため不要。

### 6.3 手動確認 (Windows 実機)

1. Precision Touchpad で、ビューアに表示した PDF を拡大し、2 本指の横スワイプで左右にスクロールすること。
2. 画像でも同じこと。
3. アプリ内ブラウザで横に長いページを横スワイプでスクロールできること。
4. ターミナルの上で横スワイプしても何も起きず、縦スクロールは従来どおりであること。

### 6.4 QA マニフェスト

- `docs/qa/windows-events.toml`: `WM_MOUSEHWHEEL` の変換 (クライアント座標、小さい delta の保持、0 の破棄) の項目を追加する。
- `docs/qa/viewer.toml`: ページの上の横ホイールが HORIZONTAL_WHEEL として転送され、ページの外では捨てられる項目を追加する。
- `docs/qa/browser.toml`: ブラウザのページへの横ホイール転送の項目を追加する。
- 実機のタッチパッド操作は manual 項目として追加する。

`cargo xtask qa lint`、`cargo check-win`、`cargo check-mac`、`cargo test --workspace` を通す。

## 7. レビューと承認ゲート

- [x] 洋一郎さんによる本仕様書のレビューと承認 (2026-11-17)
- 承認後、本仕様書をコミットし、`noriba-plan` で実装計画を作成する。
