# 設計仕様書: GPU のデバイスロスト (TDR) からの復帰

- **Issue**: #397: Render: recover from GPU device loss instead of staying white until restart
- **ステータス**: 承認済み (2026-12-17)
- **日付**: 2026-12-17
- **作成者**: Claude (Opus 5.5) & Yoichiro
- **対象エリア**: area:render, os:windows
- **Spike**: [`docs/superpowers/spikes/2026-12-17-issue-397-device-loss-spike.md`](../spikes/2026-12-17-issue-397-device-loss-spike.md)

## 1. 背景と課題

ほかのアプリが GPU に重い負荷をかけると、Windows がドライバーをリセットすることがある (TDR)。このとき、noriba が描画に使っている D3D11 / Direct2D のデバイスは失われる。今の noriba はこれに対応していない。

- `GraphicsDevice` は `D2dBackend::new` で 1 回だけ作られる。
- `EndDraw` / `Present` / `ResizeBuffers` の失敗は `RenderError::Hr` になるだけ。`InputRouter::render_frame` は `render failed` をログに出して、次のフレームも死んだデバイスで描こうとする。
- 結果として、ウィンドウは再起動するまで白 (キャプチャーでは黒) のままになる。2026-12-17 の spike で、v0.14.0 の noriba が `dxcap -forcetdr` でこの状態になることを確かめた。

難しいのは DirectComposition (DComp) の扱いである。`RenderSurface` は DComp デバイスを D3D の DXGI デバイスから作っている (`DCompositionCreateDevice(&dxgi_device)`)。`D2dBackend::composition()` はその DComp デバイスとルートビジュアルを、ビューアとブラウザの WebView2 (visual hosting) に渡している。MS Learn (`IDCompositionDevice::CheckDeviceState`) によると、DXGI デバイスがロストすると、それに紐づく DComp デバイスもロストする。そして新しい DXGI デバイスを古い DComp デバイスに付け直すことはできない。つまり今の作りのまま D3D を作り直すと、WebView のビジュアルも付け直しになる。

spike で分かったこと (詳細は spike 文書):

- `DCompositionCreateDevice2(None)` で作った DComp デバイスは、TDR の後も有効なままだった。新しい D3D デバイスでスワップチェーンを作り、既存のルートビジュアルに `SetContent` + `Commit` するだけで画面が戻った。
- WebView2 のページは、3 回とも状態 (JS の変数、入力欄、スクロール位置) ごと残った。WebView2 は自分の GPU プロセスを再起動する。そのとき `ProcessFailed` (`GPU_PROCESS_EXITED`) が届くが、noriba のビューアとブラウザはこれを無視する作りなので、ページは読み直されない。
- ロストしたときの値: `EndDraw` は `D2DERR_RECREATE_TARGET`、`ResizeBuffers` は `DXGI_ERROR_DEVICE_REMOVED`、`GetDeviceRemovedReason` は `DXGI_ERROR_DEVICE_RESET`。何も描いていないときでも、リセットの直後に `WM_PAINT` が届く。

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール

1. TDR の後、メインウィンドウ、ネイティブモーダル、ステータスポップアップが**自動で描画を取り戻す**。noriba の再起動は要らない。
2. ビューアとブラウザの WebView2 は**ページの状態ごと残る** (読み直さない)。WebView のコードには手を入れない。
3. 作り直しが失敗したとき (ドライバーの更新中、GPU が外れた、など) は、間を空けて何度か試す。それでも駄目なら WARP (CPU で描く D3D) に切り替えて、画面を出し続ける。WARP で動いている間は、ときどき GPU に戻れるか試す。
4. 復帰は**ログだけ**に残す。画面にお知らせは出さない (洋一郎さんの決定)。理由の HRESULT、試した回数、WARP への切り替えと GPU への戻りを `tracing` に出す。
5. ロストしたと見なして作り直しの経路を通すテストを、CI (Gate 1) で動かせるようにする。

### 非ゴール

- macOS (Metal)。macOS には TDR に当たるものがなく、外付け GPU の取り外しくらいしか起きないため、今回は扱わない。`RenderError` に足す variant は共通だが、Metal はそれを返さない。
- 起動時に GPU のデバイスを作れない場合。今と同じくエラーになる。WARP で起動する扱いは別の Issue にする。
- ギャラリー (`noriba-gallery`) のウィンドウ。同じ `D2dBackend` を使うので結果として直るが、確認の対象にしない。
- 描画の失敗のうち、デバイスロスト以外のもの (今のまま `RenderError::Hr`)。
- dxcap で TDR を起こすテストを自動化すること (管理者権限が要り、PC のすべてのアプリに影響するため)。

## 3. アーキテクチャとアプローチ検討

### 案 A: `D2dBackend` が自分で直す + DComp を D3D から切り離す (採用)

- `RenderSurface` は DComp デバイス、ターゲット、ルートビジュアルを `DCompositionCreateDevice2(None)` で作る。これらはウィンドウが閉じるまで作り直さない。
- ロストしたら、`D2dBackend` の中で次のものを作り直す。
  - GPU デバイス
  - スワップチェーン (作り直したら `SetContent` でルートビジュアルに差し替える)
  - デバイスに紐づくキャッシュ
- App は「もう一度試す」予約と、全体の描き直しだけを受け持つ。

利点:

- `D2dBackend::composition()` が返すものが TDR の前後で同じなので、ビューアとブラウザのコードは変わらない。
- メインウィンドウ、モーダル、ポップアップが同じ仕組みで直る。

欠点:

- `D2dBackend` の中の作り直しがやや細かい。キャッシュの消し忘れは、テストで押さえる。

### 案 B: DComp も一緒に作り直して、WebView を付け直す (不採用)

spike の H3 で動くことは確かめた。しかし DComp が作り直されたことをビューアとブラウザに伝え、付け直す処理が 2 か所に要る。変更が render クレートから gui クレートの WebView の層まで広がる。案 A で同じ結果が出るので採らない。

### 案 C: DComp をウィンドウ側に移して、App が `D2dBackend` を丸ごと作り直す (不採用)

render クレートの中は「捨てて作り直す」だけになり単純になる。しかし App が持っている `ShadowId` などのハンドルが無効になるので、App の側で全部作り直す必要がある。DComp の持ち主も `noriba-render` から platform 層に移り、境界が変わる。変更の範囲が案 A より大きいので採らない。

**推奨と決定: 案 A** (洋一郎さん承認、2026-12-17)。

## 4. セキュリティ影響度判定 (Security Impact Assessment)

| 観点 | 該当 | 説明 |
|---|---|---|
| Named Pipe / UDS / DACL | なし | IPC は触らない |
| シェル実行・引数・環境変数 | なし | PTY は触らない |
| 暗号・鍵 | なし | |
| WebView2 へのファイル公開・外部リソース | なし | WebView のコード、ページ、CSP、許可の扱いは変えない。変わるのは、WebView のビジュアルをぶら下げる DComp デバイスの作り方だけ |
| リンク・OSC 8 / 7501 | なし | |

**Security Review: Not Required**

補足: WARP は Windows に入っている D3D のソフトウェア実装 (`D3D_DRIVER_TYPE_WARP`) で、新しい依存は増えない。

## 5. 詳細設計

### 5.1 DComp を D3D から切り離す (`swapchain.rs`)

- `RenderSurface` を 2 つに分ける。
  - **ウィンドウが閉じるまで生きる部分** (`CompositionTree`): `IDCompositionDevice` (`DCompositionCreateDevice2(None)` から `IDCompositionDevice` の IID で受け取る)、`IDCompositionTarget`、ルートビジュアル。
  - **デバイスごとに作り直す部分**: スワップチェーンとターゲットのビットマップ。
- `RenderSurface::new` の順番:
  1. `CompositionTree` を作る (`CreateTargetForHwnd` + `CreateVisual` + `SetRoot`)。
  2. スワップチェーンを作る。
  3. `SetContent` + `Commit` する。
- 作り直し (`RenderSurface::rebuild(&GraphicsDevice)`):
  1. 新しいデバイスでスワップチェーンを作り、ターゲットのビットマップを作り直す。サイズと DPI は今の値をそのまま使う。
  2. `root.SetContent(&new_swapchain)` + `Commit` する。
  3. 新しいスワップチェーンとビットマップに差し替える。古いものはここで捨てる。古いコンテキストから `SetTarget(None)` で外すことはしない。古いビットマップは古いデバイスと一緒に解放される。
  - 途中で失敗したら、`RenderSurface` のフィールドは古いスワップチェーンのまま残る (ビジュアルにはもう新しいものが載っていることがある)。`lost` が立ったままなので、次の試みでまた作り直すまで何も描かず、Present もしない。
- `composition()` は `CompositionTree` の clone を返す。作り直しの前後で、同じ COM オブジェクトを指す。
- `IDCompositionDevice` の型はそのまま使うので、`noriba_render::d2d::Composition` の公開の形は変えない。

### 5.2 デバイスの作り直し (`device.rs`、新規 `d2d/recovery.rs`)

- `GraphicsDevice` を 2 つに分ける。
  - **デバイスに依存しない部分**: `ID2D1Factory1`、`IDWriteFactory`。`D2dBackend` が持ち続ける。`DWriteFontLoader` (メインウィンドウとモーダルが `Rc` で共有している) も作り直さない。
  - **デバイスに依存する部分**: D3D11 デバイス、D2D デバイス、D2D コンテキスト。作り直す。
- `GraphicsDevice::new(kind: DeviceKind)` の `DeviceKind` は `Hardware` か `Warp` (`D3D_DRIVER_TYPE_WARP`)。
- 作り直しの手順 (`D2dBackend::rebuild_device`):
  1. デバイスに紐づくものを全部捨てる: `BrushCache`、`D2dGlyphCache`、2 つの `BakeContext`、`LayerStore`、`ShadowStore` の焼いたビットマップ。
  2. 新しいデバイスを作る。
  3. テキストの描き方の設定を当て直す (`apply_text_rendering_params`)。
  4. bake 用のコンテキストを作り直す。
  5. 影を焼き直す (5.4)。
  6. 描画先を作り直す。スワップチェーンなら 5.1 の `rebuild`。オフスクリーンなら、同じ大きさのビットマップを作り直す。生きている状態を書き換えるのはこの手順だけなので、最後に置く。5 までで失敗しても、描画先には触っていない。
- 作り直しの途中で失敗したら、デバイスに紐づくものをもう一度全部捨てて (`rebake_all` が新しいデバイスのビットマップを残していることがある)、`D2dBackend` を「ロストしたまま」の状態に戻す。次に試すときは 1 からやり直す。WARP からハードウェアに戻る試みが失敗したときも、キャッシュはもう捨てているので、ロストの印を付ける。次のフレームで作り直す。

### 5.3 ロストに気づく場所

`D2dBackend` は `Recovery` (`d2d/recovery.rs`) を持ち、その `lost: Option<String>` がロストの理由を表す。ロストと見なす HRESULT は次のとおり。

| HRESULT | 出どころ |
|---|---|
| `D2DERR_RECREATE_TARGET` (0x8899000C) | `EndDraw` |
| `DXGI_ERROR_DEVICE_REMOVED` (0x887A0005) | `Present`、`ResizeBuffers`、`GetDeviceRemovedReason` |
| `DXGI_ERROR_DEVICE_RESET` (0x887A0007) | 同上 |
| `DXGI_ERROR_DEVICE_HUNG` (0x887A0006) | 同上 |
| `DXGI_ERROR_DRIVER_INTERNAL_ERROR` (0x887A0020) | 同上 |

気づく場所は次の 4 つ。

1. **`begin_frame` / `begin_partial_frame` の最初**: `ID3D11Device::GetDeviceRemovedReason` を見る。S_OK 以外ならロストと見なし、その場で作り直してから描く。何も描いていないときに TDR が起きても、直後に `WM_PAINT` が届き、それが `App::render` を経て `begin_frame` に来るので、ここで気づける。
   - その `WM_PAINT` が後回しになる場合がある。前の起床 (wake) の印が残っていると、そのフレームは ambient tick まで延びる (`ambient.rs` の `may_defer_frame`。そのとき `AmbientOutput` が予約される)。`?2026` の同期中も延びる (`SyncPending` → 監視タイマー)。どちらの場合も、少しあとで `begin_frame` に届くので、取りこぼしはない。最小化している間は Phase B が走らないので、元に戻したときの `WM_PAINT` で気づく。
   - モーダル (`ModalPaint` → `modal::draw`) とポップアップ (`StatusPopupPaint` → `status_popup::draw`) は、それぞれ自分の `D2dBackend` の `begin_frame` に直接届く。
2. **`end_frame`**: `EndDraw` / `Present` が上の HRESULT を返したら、ロストの印を付けて `RenderError::DeviceLost` を返す。作り直しは次の `begin_frame` で行う。D2D のフレームが借用を持っている間は、作り直せないため。
3. **`resize` / `set_dpi`**: `ResizeBuffers` などが上の HRESULT を返したら、ロストの印を付けて、その場で作り直す (サイズや DPI は新しい値)。すでにロストしていれば、その場で作り直しを試す。作り直しが失敗したら `RenderError::DeviceLost` を返す。`set_dpi` は作り直しを試す前に新しい倍率を記録するので、失敗しても倍率は新しい値になる。`App::rescale` はこの `DeviceLost` を「倍率は採用された」と扱い、ペインターと影の spec も新しい倍率に合わせる (それ以外のエラーのときだけ、今までどおり何もせずに戻る)。
4. **`render_offscreen`**: 描く前にロストしたデバイスを作り直す。描いている途中で上の HRESULT を受けたら、ロストの印を付ける。

`RenderError` に `DeviceLost(String)` を足す (中身は理由の HRESULT と出どころ)。

### 5.4 影の ID を保つ (`d2d/shadow.rs`)

`ShadowStore` は `ShadowId` ごとに、元の `ShadowSpec` を持つようにする。作り直したら、同じ順番で全部を焼き直す。こうすれば、App (`PhaseShadows`) やウィジェット (`ElevationShadow`) が持っている `ShadowId` は、作り直しの後もそのまま使える。焼き直しが 1 つでも失敗したら、作り直し全体を失敗として扱う。

App には、すでに影を焼き直して新しい ID を受け取る `App::rebake_shadows` がある (テーマの変更と DPI の変更で使う)。それでもストアの中で焼き直すのは、次の 2 つの理由による。

- モーダルとポップアップの `D2dBackend` にも同じ仕組みが要るが、それらは App の外 (platform 層) で直る。
- 作り直しを `D2dBackend` の中で閉じれば、App が作り直しの完了を知る前に描かれるフレームでも、ID が無効にならない。

### 5.5 再試行と WARP (`d2d/recovery.rs`)

作り直しの判断は `D2dBackend` が持つ。いつ試すかは App が決める。

- `Recovery` は、ハードウェアと WARP それぞれの続けて失敗した回数と、最後にハードウェアを試した時刻を持つ。
- ハードウェアで作り直す試みが **5 回続けて失敗**したら、次の試みでは WARP を使う。
- WARP で動いている間は、`begin_frame` のたびに前回から **60 秒**たったかを見る。たっていたら、裏でハードウェアのデバイスを 1 つ作ってみる。作れたら、そのデバイスで 5.2 の作り直しをして GPU に戻る。駄目なら WARP のまま続ける。アイドル中は試さない。次に描くときに試せば十分なため。
- 時刻は `Recovery::now` (実際の時刻 + テスト用のずらし幅) から取る。テストは `test_advance_clock` で時計を進め、60 秒を待たずに済ませる。
- ログ (`tracing`):
  - ロストに気づいたとき: `warn`。理由の HRESULT と、どこで気づいたかを出す。
  - 作り直しが成功したとき: `info`。かかった時間と、ハードウェアか WARP かを出す。
  - 失敗したとき: `warn`。回数を出す。
  - WARP に切り替えたときと GPU に戻ったとき: `warn` / `info`。

App 側 (新規 `app/device_recovery.rs`。`render.rs` は 920 行あるので分ける):

- `InputRouter::render_frame` が `AppError::Render(RenderError::DeviceLost(_))` を受け取ったら、`DeadlineKind::DeviceRecovery` を予約する。間隔は 250 ms から 2 倍ずつ延ばし、上限は 4 s。
- その予約の時刻が来たら全体を描き直す。`begin_frame` で作り直しが試される。成功したフレームで予約を消し、間隔を最初に戻す。
- `DeviceRecovery` は ambient ではない (`Spin` と同じく、すぐ描く)。ウィンドウが隠れている間 (最小化) は Phase B が走らないので、試さない。予約も消す。元に戻したときの `WM_PAINT` で試す。
- **ロストしたフレームの後始末** (`FrameDeadlines::frame_lost`): 何も Present していないので、そのフレームを呼んだ予約は過去の時刻のまま残る。そのままだと、すぐにまた描こうとしてループになる。そこで、期限の来た予約と、毎フレーム予約し直す描画だけの予約 (`Spin`、`Bounce`、`SidebarMotion`、`PreviewRefresh`、`StatusLabel`、`SidebarAge`) を消す。こうしないと、15 fps のスピナーが 0.3 秒ほどでハードウェアの 5 回を使い切ってしまう。Phase A の仕事を持つ予約と、イベントで一度だけ予約されるもの (`Tooltip` など) は残す。
- **再試行の間のフレームは止める**: `DeviceRecovery` の予約が先にある間、Phase B は GPU の描画 (`begin_frame`) を止める。`begin_frame` は毎回作り直しを試すので、ここで描くと 250 ms〜4 s の間隔の外で試行を使い、予約も 2 倍に延びてしまう。止めたフレームは、一番早い予約の時刻をもう一度ウィンドウに頼む。止めるのをやめるのは、予約の時刻が来たフレーム、隠れた状態から戻ったとき、`render` の外での作り直し (ロスト中の `resize`) の 3 つだけ。作り直したデバイスが同じフレームの中でまたロストした場合は、止めたままにする。ADR 0043 の 4 にあるとおり、これは Ambient Tick (#148) の「明示の要求はすぐ描く」の例外になる。
- 作り直したフレームが Present されたら、もう 1 フレーム全体の描き直しを頼む (`request_frame_after_render`)。Windows では、そのフレームが部分的な `WM_PAINT` のことがあるため。
- メインウィンドウの復帰が成功したら、`App::invalidate` でモーダルも描き直す (ルール 3「`App::invalidate` はモーダルも描き直す」。`Runner::invalidate` はメインウィンドウしか描き直さないので使わない)。ステータスポップアップは `App::invalidate` の対象外なので、開いていれば `render_status_popup` を呼ぶ。モーダルとポップアップは、自分の `WM_PAINT` でも、5.3 の 1 で自力で直る。
- **App 側の記録との突き合わせ**: `D2dBackend` は、作り直すたびに 1 増える `device_generation()` を公開する。App は Phase B の最初 (プレビューカードを計画する前) に、覚えておいた値と比べる (`sync_device_generation`)。変わっていたら次のことをする。
  - 再試行の予約と間隔を消す。
  - `preview_cache` をリセットする (`frame_failed`。全部のカードを捨てる)。`PreviewCardCache` は、焼いたレイヤーがバックエンドの `LayerStore` に残っている前提で記録を持っている。作り直しで `LayerStore` は空になるので、記録がずれる。
  - `App::invalidate` でモーダルも描き直し、ステータスポップアップが開いていれば `render_status_popup` を呼ぶ。
  
  影の ID はストアの中で保たれる (5.4) ので、App 側で何かする必要はない。

### 5.6 変更するファイル (見込み)

| ファイル | 変更 |
|---|---|
| `crates/noriba-render/src/lib.rs` | `RenderError::DeviceLost` |
| `crates/noriba-render/src/device.rs` | デバイスに依存しない部分 / 依存する部分を分ける、`DeviceKind` |
| `crates/noriba-render/src/swapchain.rs` | `CompositionTree` + `rebuild`、`DCompositionCreateDevice2(None)` |
| `crates/noriba-render/src/d2d/backend.rs` | `lost` の状態、`begin_frame` / `end_frame` / `resize` で気づく、test seam |
| `crates/noriba-render/src/d2d/recovery.rs` (新規) | ロストの判定、作り直しの手順、再試行と WARP の方針、`Clock` |
| `crates/noriba-render/src/d2d/shadow.rs` | spec を持ち、焼き直す |
| `crates/noriba-render/src/d2d/offscreen.rs` | 作り直し |
| `crates/noriba-gui/src/app/device_recovery.rs` (新規) | `DeviceLost` を受けて予約する、間隔の管理、再試行の間のフレームを止める、`device_generation` の変化で `preview_cache` をリセットしモーダルとポップアップを描き直す |
| `crates/noriba-gui/src/app/frame_deadlines.rs` | `DeadlineKind::DeviceRecovery`、`frame_lost` |
| `crates/noriba-gui/src/app/render.rs` | 止めるかどうかの判断、`rescale` がロスト中の DPI を採用する |
| `crates/noriba-gui/src/app/input/router.rs` | `render_frame` が `DeviceLost` を振り分ける |
| `crates/noriba-gui/src/app/native_modal.rs`、`platform/windows/modal.rs`、`platform/windows/status_popup.rs` | `DeviceLost` をログで区別する (自力で直るので予約はしない)、テスト用の seam |

実装の結果: `preview_cache.rs` は変えずに済んだ (既存の `frame_failed` が全部を捨てる)。`app/status_item.rs` も変えていない。

WebView (`platform/windows/webview_common`、`viewer`、`browser`) は変えない。

### 5.7 プラットフォームの差

- Windows: 上のすべて。
- macOS: `RenderError::DeviceLost` は Metal からは返らない。App の `DeviceRecovery` の処理は共通コードだが、mac では予約されない。`cargo check-mac` で型が通ることだけを確かめる。

## 6. 検証戦略

本物の TDR は CI では起こせない。そこで `D2dBackend` に test seam を設け、作り直しの経路を通す。

- `#[doc(hidden)] pub fn test_simulate_device_loss(&mut self)`: 次の `begin_frame` で `GetDeviceRemovedReason` が `DXGI_ERROR_DEVICE_RESET` を返したものとして扱う。
- `#[doc(hidden)] pub fn test_fail_next_device_creations(&mut self, n: u32)`: ハードウェアのデバイスを作る処理を n 回失敗させる。
- `#[doc(hidden)] pub fn test_device_kind(&self) -> DeviceKind`、`test_device_generation(&self) -> u64`。
- 時計の seam (`Clock`)。

### 6.1 自動テスト (Windows、Gate 1)

`noriba-render` (オフスクリーン、`tests/` か `d2d` のユニットテスト):

1. ロストを模したあと、次のフレームで世代が 1 増え、描いた画素がロストの前と一致する。影、グリフ、キャッシュしたレイヤーを含む絵で確かめる。
2. ロストの前に作った `ShadowId` が、作り直しの後も同じ影を描く。
3. 作り直しでグリフのキャッシュが空になり、次のフレームで焼き直される (`glyph_bake_count` が増える)。
4. ハードウェアの作成を 5 回失敗させると、6 回目は WARP になり、描けるようになる。
5. WARP の間に時計を 60 秒進めると、次のフレームでハードウェアに戻る。60 秒未満では戻らない。
6. `end_frame` が `D2DERR_RECREATE_TARGET` の結果を受けたとき (seam で注入)、`RenderError::DeviceLost` を返し、次の `begin_frame` で作り直す。

`noriba-gui` (テスト用のウィンドウ。既存の `test_support` で `D2dBackend::new(hwnd, …)` を作る):

7. スワップチェーンのバックエンドでロストを模して描くと、`present_count` が増え、`composition()` の device / root が作り直しの前と**同じ COM オブジェクト** (`as_raw` が同じ) である。WebView に渡した木が生きていることを、これで確かめる。
8. `render_frame` が `DeviceLost` を受けたら `DeadlineKind::DeviceRecovery` が予約され、間隔が 250 → 500 → 1000 … 4000 ms で止まる。成功したフレームで予約が消える。App のロジックなので AppState / `InputRouter` の単位で確かめる (App::new は cargo test で作れないため)。
9. モーダルの `D2dBackend` でロストを模して `render_modal_surface` を呼ぶと、描けて `Ok(true)` になる。
10. `device_generation` が変わったら、`preview_cache` がリセットされ、次のフレームでプレビューカードのレイヤーが焼き直される (`layer_bake_count` が増える)。

### 6.2 手動の確認 (完了条件の外。記録だけ残す)

- noriba **の外** (Windows Terminal など) から Claude を動かした状態で行う。ターミナル、ビューア (Markdown)、ブラウザのページを開いた noriba を用意し、管理者で `dxcap -forcetdr` を実行する。
  - 確かめること: 十数秒後に画面が戻る、ビューアとブラウザのページが読み直されない、ログに復帰が出る。
  - noriba の中から実行しないこと。noriba が白くなると会話が読めなくなる (2026-12-17 の spike で起きた)。

### 6.3 QA マニフェスト

`docs/qa/render.toml` に項目を足す (番号は RENDER-040 から)。

- RENDER-040: TDR の後、メインウィンドウが描画を取り戻し、WebView に渡した DComp のデバイスとルートは同じ COM オブジェクトのまま残る (6.1 の 1, 2, 3, 7)。
- RENDER-041: デバイスの作り直しが続けて失敗すると WARP に切り替わり、60 秒ごとにハードウェアへ戻れるか試す (6.1 の 4, 5)。
- RENDER-042: `DeviceLost` は `DeviceRecovery` の予約になり、間隔は 4 s で止まる。成功で消える。作り直しの後はプレビューカードのキャッシュも焼き直される (6.1 の 6, 8, 10)。
- RENDER-043: ネイティブモーダルとステータスポップアップも自力で直る (6.1 の 9)。
- RENDER-044 (手動、実装時に追加): 本物の TDR (`dxcap -forcetdr`) で画面が戻り、ビューアとブラウザのページが読み直されずに状態を保つ (6.2)。ページの状態は自動テストでは証明できないので、手動の行に分けた。
- VIEW-022: Windows の `tests_windows` に、リークしてもクラッシュレポートが出ないことを固定する 2 本と、わざと例外を起こしてレポートが出ることを確かめる 1 本を足す (ADR 0043 の 6)。

ギャラリーのプレビューは不要 (見た目は変わらない)。ピクセルのベースラインも変わらない見込み。`DCompositionCreateDevice2` に変えても、合成の結果は同じはず。Gate 1 の `gate:pixel-gui` で確かめる。

## 7. ADR の要否

- **ADR 0043**: 「DirectComposition のデバイスは D3D のデバイスから切り離して作り、デバイスロストは `D2dBackend` が自分で直す (WebView の木はそのまま残す)」。
  - 理由: OS API の使い方を変える決定で、案 B (付け直し) と案 C (App が丸ごと作り直す) を退けている。
  - ADR 0007 (UI スレッドで、必要なときだけ描く) と矛盾しない。描き直しの予約も、`DeadlineKind` の仕組みに乗せる。
  - ADR 0016 / 0018 (ビューアとブラウザの WebView) の決定は変えない。ADR 0001 の「Direct2D 一本の描画経路」も変えない。WARP も同じ D3D11 / Direct2D の経路の上で動く。
- このほかに必要な ADR は「なし」。WARP への切り替えと再試行の間隔は、この機能の中の選択なので、spec に書けば足りる。

`.agents/rules/invariants.md` の「3. Rendering and Frames」に次の 2 点を足す (doc-sync のときに書く)。

- DComp のデバイスは D3D から独立させ、ウィンドウが閉じるまで作り直さない。
- デバイスに紐づくものを `D2dBackend` の外に持たない。

## 8. レビューと承認ゲート

- [x] 洋一郎さんによる spec のレビューと承認
- [x] 承認後に spec をコミット (`docs: add design spec for GPU device loss recovery (#397)`)
- [x] ADR 0043 は、PR を Ready にする前に、同じブランチで英語で書く
- [ ] `noriba-plan` に進む
