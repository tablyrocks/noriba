# 設計仕様書: 構造的な widget の左クリックがマウスアプリに届く

- **Issue**: [#13: Left-clicking a structural widget (sidebar header, background, carousel) sends a mouse press to the active terminal's app](https://github.com/tablyrocks/noriba/issues/13)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-03)
- **日付**: 2026-12-03
- **対象エリア**: area:input
- **ブランチ**: `fix/13-structural-click-fallback`

## 1. 不具合と原因

再現: アクティブなターミナルでマウストラッキング (`ESC [ ? 1002 h` + `ESC [ ? 1006 h`) を有効にし、固有のアクションを持たない widget (サイドバーの背景 `WidgetId::Sidebar`、`ProjectHeader`、`PreviewCarousel`) を左ボタンで押し、ターミナルの上までドラッグして離す。マウスアプリに Press、motion、Release の 3 つが送られる (テストでは `ESC[<0;1;1M`、`ESC[<32;4;2M`、`ESC[<0;4;2m`)。

根本原因: `crates/noriba-gui/src/app/input/router.rs` の `InputRouter::on_mouse_down` は、`app.hit_test_at` が widget を返しても `dispatch::widget_id_to_action` が `None` を返すと (`dispatch.rs` で `Sidebar | ProjectHeader | PreviewCarousel => None`)、hit-test の外れ (最初のフレームの前) と同じ、widget tree 導入前の fallback に落ちる。fallback は `App::handle_mouse_click` を呼び、マウストラッキング中は Press を PTY に送って `pressed_route[Left] = Pty` を記録する。そのため、続く motion と Release も PTY に送られる。v0.4.15 の spec §3.3.3 の訂正が、v0.3 からある既存の問題としてこれを記録し、Backlog に回していた。

## 2. ゴールと非ゴール

ゴール: 固有のアクションを持たない widget への左ボタンの押下は、何もしない (PTY に何も送らず、選択も始めず、`pressed_route` も記録しない)。その押下から始めたドラッグの motion と離したときの Release も PTY に送られない。

非ゴール:
- hit-test の外れ (最初のフレームの前) の fallback は今のまま残す。Issue が残すと言っている。
- アクションを持つ widget の扱い、右 / 中ボタンの扱い、モーダル中の扱いは変えない。
- `widget_id_to_action` が `None` を返す widget の一覧は変えない。

## 3. 直し方

`on_mouse_down` で `app.hit_test_at` が `Some(widget)` を返し、アクションがなかったときは、`self.pressed_route[button_idx(button)] = None` にして return する。fallback (`handle_mouse_click` と `begin_selection`) に進むのは `hit_test_at` が `None` のときだけにする。アクションを持つ widget が右ボタンを無視するときと同じ終わり方になる。

検討して捨てた直し方: `widget_id_to_action` で構造的な widget に「何もしない」アクションを足す。`WidgetAction` に新しい種類が増え、dispatch の網羅表 (`dispatch_matrix`) も変わるので、router の中で閉じる上の直し方より範囲が広い。

この変更で、構造的な widget を左クリックしても、ターミナルの選択を始めたり消したりしなくなる。アクションを持つ widget (サイドバーの行など) のクリックと同じ扱いになる。

## 4. セキュリティ影響度判定

Security Review: Not Required。入力のルーティングで、PTY に送るバイトが減るだけ。`.agents/rules/process.md` の Security Review Focus に挙がった subsystem (メッセージング、リンク、IPC、ウェブ、ファイルアクセス) には触れない。

## 5. 検証

失敗するテスト: `crates/noriba-gui/tests/input_router.rs` の `a_left_press_on_a_structural_widget_sends_nothing_to_a_mouse_app`。直す前の失敗:

```
assertion `left == right` failed
  left: "\u{1b}[<0;1;1M\u{1b}[<32;4;2M\u{1b}[<0;4;2m"
 right: ""
```

テストは OS に依存しない (`input_router` は Windows と macOS の両方で動く)。QA マニフェスト: `docs/qa/mouse-clipboard.toml` に CLIP-038 を足す。macOS では、この機械 (Windows) では走らせない。macOS のピア (`mac` ロール) が Phase 5 で `cargo test --workspace` を走らせる。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| 構造的な widget への左押下は `pressed_route = None` で終わらせ、選択を始めない | Issue が「fallback を hit-test の外れだけに絞る」と書いている。アクションを持つ widget が押下を無視するときと同じ終わり方 | サイドバーの背景のクリックでターミナルの選択を消したい人がいれば、その動きがなくなる |
| 修正は router の中だけにして、`WidgetAction` は増やさない | 変更の範囲が最小になる | なし (動きは同じ) |
