# Spike: GPU のデバイスロスト (TDR) からの復帰

- **Date**: 2026-12-17
- **Related Issue**: #397 (Render: recover from GPU device loss instead of staying white until restart)
- **Status**: Completed (Feasible: DComp デバイスを D3D から切り離せば、D3D とスワップチェーンを作り直して `SetContent` するだけで戻る。WebView2 のページは状態ごと残る)

## 1. Hypothesis & Objective

今の `RenderSurface::new` は DComp デバイスを D3D の DXGI デバイスから作る (`DCompositionCreateDevice(&dxgi_device)`)。MS Learn の `IDCompositionDevice::CheckDeviceState` には「DXGI デバイスがロストすると、それに紐づく DComp デバイスもロストする。新しい DXGI デバイスを既存の DComp デバイスに付け直すことはできない」とある。DComp のルートビジュアルの下には、ビューアとブラウザの WebView2 (visual hosting) がぶら下がる。洋一郎さんの要望は「WebView2 のページは状態ごと保つ (読み直さない)」。

確かめたかったこと:

1. **H1**: `rendering device = null` で作った DComp デバイスは TDR の後も有効なままか。新しい D3D デバイスで作ったスワップチェーンを、既存のルートビジュアルに `SetContent` し直すだけで画面が戻るか。
2. **H2**: WebView2 (CompositionController) のページは TDR の後も描画を続けるか。状態 (JS の変数、入力欄、スクロール位置) は残るか。
3. **H3** (H1 が駄目なときの代わり): DComp デバイスごと作り直したとき、新しいデバイスのビジュアルへ `SetRootVisualTarget` し直すだけで、ページの状態を保ったまま付け直せるか。
4. **H4**: `EndDraw` / `Present` / `ResizeBuffers` が返す HRESULT、`GetDeviceRemovedReason` と `CheckDeviceState` の値。アイドル中 (何も描いていないとき) にも `WM_PAINT` が届くか。

## 2. Experiment & Methodology

使い捨ての example `crates/noriba-gui/examples/spike_tdr.rs` (約 560 行、このコミットには含めない) を作った。

- 960×640 のウィンドウ (`WS_EX_NOREDIRECTIONBITMAP`)。DComp のルートビジュアルに D2D のスワップチェーン (FLIP_SEQUENTIAL、premultiplied、`CreateSwapChainForComposition`) を載せ、1 秒ごとに背景色と白い四角の位置を変えて描く。
- ルートの子ビジュアルに WebView2 の CompositionController をぶら下げ、`NavigateToString` でテスト用のページを出す。ページは読み込みごとの乱数 `loadId` を入力欄に入れ、`scrollY = 500` までスクロールし、`requestAnimationFrame` でフレーム数を数える。2 秒ごとに `{loadId, frames, scrollY, input}` を `postMessage` で送ってくるので、**ページが読み直されると `loadId` が変わる**ことでログから分かる。
- 起動引数でモードを選ぶ。
  - `--mode linked`: 今の noriba と同じ (`DCompositionCreateDevice(&dxgi)`)。ロストしたら D3D と DComp を作り直し、WebView に `SetRootVisualTarget(None)` してから、新しいデバイスのビジュアルへ `SetRootVisualTarget` し直す (H3)。
  - `--mode independent`: `DCompositionCreateDevice2(None)` で `IDCompositionDevice` を作る。ロストしたら D3D、D2D、スワップチェーンだけを作り直し、既存のルートビジュアルに `SetContent(new swapchain)` + `Commit` する。WebView には何もしない (H1)。
  - `--idle`: タイマーで描かず、`WM_PAINT` のときだけ描く (H4)。
- 失敗した描画は HRESULT、`GetDeviceRemovedReason`、`CheckDeviceState` をログに出す。ロストの HRESULT なら、`ResizeBuffers` を一度呼んで値を記録してから復帰する。`WM_PAINT` は毎回ログに出す。R キーで、TDR なしに復帰の手順だけを動かせる。
- 手順 1 (安全): 両モードで R キーの復帰を試した。
- 手順 2 (実機): 管理者の PowerShell から、モードごとに起動 10 秒後に `C:\Windows\System32\dxcap.exe -forcetdr` を 1 回ずつ実行した (independent / linked / independent + idle の計 3 回)。6 秒後と 16 秒後にスクリーンショットを撮った。
- 環境: Windows 11 Pro 26300、GPU 1 枚、debug ビルド、WebView2 は各回で新しいユーザーデータフォルダー。

## 3. Findings & Raw Evidence

### 3.1 R キー (TDR なし)

両モードとも成功した。

- linked: 新しい DComp デバイスに付け直したあとも、`loadId` は同じ (`9yxgmt`)、フレーム数は増え続けた (455 → 574 → … → 1415)。スクリーンショットにもページが出ている。
- independent: `SetContent(new swapchain) on old visual: S_OK`、`Commit: S_OK`。`loadId` は同じ (`p66byp`) まま。

### 3.2 `dxcap -forcetdr` (3 回とも同じ流れ)

時刻は spike の起動からの秒数。dxcap は 10.4 秒前後ですぐ戻るが、リセットが効くのは約 14 秒後だった。その間、ページのフレーム数はほぼ止まった (GPU が止まっている時間)。

independent モードのログ (抜粋):

```
[  25.384] WEBVIEW ProcessFailed kind=6
[  25.386] WM_PAINT removed=0x887A0007 (DXGI_ERROR_DEVICE_RESET) dcomp=valid=true
[  25.387] frame 19 (WM_PAINT): EndDraw=0x8899000C (D2DERR_RECREATE_TARGET) Present=(呼ばず) removed=0x887A0007 dcomp=valid=true
[  25.389] ResizeBuffers on lost device: 0x887A0005 (DXGI_ERROR_DEVICE_REMOVED)
[  25.390] old dcomp before rebuild: valid=true
[  25.459] SetContent(new swapchain) on old visual: S_OK
[  25.459] Commit on old dcomp: S_OK
[  25.528] frame 20 (after recovery): EndDraw=S_OK Present=S_OK removed=S_OK dcomp=valid=true
[  44.854] page: {"loadId":"ieu6hr","frames":1709,...}   ← 10.855 秒の時点と同じ loadId
```

linked モードは `dcomp=valid=false` になった。それ以外は同じ流れで、付け直しも成功した。

```
[  24.770] WM_PAINT removed=0x887A0007 dcomp=valid=false
[  24.772] old dcomp before rebuild: valid=false
[  24.803] SetRootVisualTarget(None): S_OK
[  24.828] dcomp created (Linked): valid=true
[  24.842] web re-hooked onto the new dcomp device
[  44.654] page: {"loadId":"noin0q","frames":1687,...}   ← 同じ loadId
```

independent + idle も、何も描いていない状態で `WM_PAINT` が届いた。同じ手順で復帰し、16 秒後のスクリーンショットでは描画が戻っていた。

| 確かめたこと | 結果 |
|---|---|
| H1: null デバイスの DComp は TDR を越えて有効か | **有効** (`CheckDeviceState` = TRUE、ロストの前も後も) |
| H1: 既存ビジュアルへの `SetContent(new swapchain)` で戻るか | **戻る** (S_OK、画面も戻った) |
| H2: WebView のページは状態ごと残るか | **残る** (3 回とも `loadId`、入力欄、`scrollY` がそのまま。GPU プロセスが再起動して描画も再開) |
| H3: DComp ごと作り直して `SetRootVisualTarget` で付け直せるか | **付け直せる** (状態も残る) |
| H4: `EndDraw` | `D2DERR_RECREATE_TARGET` (0x8899000C) |
| H4: `Present` | `EndDraw` が失敗したので呼んでいない (このとき noriba も Present しない: `end_frame` は `EndDraw` の失敗で戻る) |
| H4: `ResizeBuffers` | `DXGI_ERROR_DEVICE_REMOVED` (0x887A0005) |
| H4: `GetDeviceRemovedReason` | `DXGI_ERROR_DEVICE_RESET` (0x887A0007) |
| H4: アイドル中の `WM_PAINT` | **届く** (independent でも linked でも、リセットの直後に 1 回) |
| WebView の `ProcessFailed` | `kind=6` (`GPU_PROCESS_EXITED`)。`WM_PAINT` の 0.002〜0.8 秒前に届く |

### 3.3 そのほか

- noriba 本体 (v0.14.0、PID 31900) も同じ TDR を受けた。リセット直後のウィンドウのキャプチャーは全面が黒く、中身が消えていた (#397 の症状)。洋一郎さんが 12:21 に noriba を再起動した。
- noriba の `browser::events::process_kind` は `GPU_PROCESS_EXITED` を `None` (無視) に分類している。ブラウザが TDR でページを読み直したり、エラー表示を出したりすることはない。ビューア側の `ProcessFailed` の扱いは spec で確認すること。
- DComp のデバイスは `DCompositionCreateDevice2(None)` で作り、`IDCompositionDevice` (v1) の IID で受け取れた。今の `Composition` 型 (`IDCompositionDevice` + `IDCompositionVisual`) を変えずに済む。`DCompositionCreateDevice3` は試していない。
- dxcap はリセットを予約してすぐ戻る。実際のリセットまで約 14 秒かかり、その間は全アプリの GPU 描画が止まる。どの方式でも、この時間は短くできない。

### 3.4 試していないこと

- GPU が複数ある環境、ドライバーの更新、GPU の取り外し (`DXGI_ERROR_DEVICE_REMOVED` が理由のロスト)。
- noriba 本体のモーダルとステータスポップアップ (それぞれ独自の `D2dBackend` と `GraphicsDevice` を持つ)。
- 復帰を作り直す途中で、もう一度ロストした場合。
- release ビルド。

## 4. Architecture Recommendation

**推奨: DComp デバイスを D3D から切り離す (independent)。**

- `RenderSurface` は、DComp デバイス、ターゲット、ルートビジュアルを `DCompositionCreateDevice2(None)` で作る。これらはウィンドウが閉じるまで作り直さない。`D2dBackend::composition()` が WebView に渡す `Composition` は、TDR の後も同じものが有効なまま残る。**WebView のコード (`webview_common/visual.rs`、ビューア、ブラウザ) には手を入れなくてよい。**
- ロストしたら `D2dBackend` の中だけで次を作り直す。
  - `GraphicsDevice` の D3D / D2D 部分。DWrite のファクトリーとフォントローダーはデバイスに依存しないので、そのまま残せる。
  - スワップチェーンとターゲットのビットマップ。ルートビジュアルに `SetContent` して `Commit` する。
  - デバイスに紐づくキャッシュ: グリフ、レイヤー、影、ブラシ、bake 用のコンテキスト。
  
  そのあと全体を描き直す。
- ロストの検出は 2 か所で行う。
  - 描画の結果: `EndDraw` の `D2DERR_RECREATE_TARGET`、`Present` と `ResizeBuffers` の `DXGI_ERROR_DEVICE_REMOVED` / `_RESET` / `_HUNG` など。
  - `WM_PAINT`: `ID3D11Device::GetDeviceRemovedReason` が S_OK 以外なら作り直す。noriba は必要なときだけ描く (ADR 0007) ので、アイドル中の TDR はこの経路でしか分からない。今の `WM_PAINT` が描画を頼むかどうかは spec で確認すること。
- 代わりの案 (linked のまま、DComp ごと作り直して WebView を付け直す) も動く。ただし、render クレートの中で閉じる変更が gui クレートのビューアとブラウザにまで広がる。DComp の世代を通知する仕組みと、付け直しの手順が 2 か所に要る。推奨案より変更が大きい。
- テスト: 本物の TDR は CI では起こせない。`D2dBackend` に「ロストした」と見なす seam を設けて、作り直しの経路を通すテストを書く。実機での確認は `dxcap -forcetdr` (管理者) で行い、そのとき noriba は別の端末から動かす。このセッションのように noriba の中で Claude を動かしていると、noriba が白くなったときに会話が読めなくなる。
- ADR: 「DComp を D3D から切り離す」は、OS API の使い方を変え、代わりの案を退けた決定なので ADR にする。
