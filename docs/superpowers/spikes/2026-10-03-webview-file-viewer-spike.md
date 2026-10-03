# WebView ファイルビューア Spike (Windows / WebView2)

**実施日:** 2026-10-03
**環境:** Windows 11 Pro (10.0.26200)、表示スケール 125%、Rust 1.98.1、WebView2 Runtime 154.0.4258.48 (Evergreen)
**ベース:** `feature/v0.4.19-native-modal-window` (`8f93cc8`) から切った使い捨てブランチ `spike/webview-file-viewer` (コードは破棄、ブランチ削除済み)
**関連:** ロードマップ §5.5 ① ファイルビューア ([../specs/2026-09-16-noriba-roadmap-v2.md](../specs/2026-09-16-noriba-roadmap-v2.md))、v0.4.19 native modal window (`docs/superpowers/specs/2026-10-02-noriba-v0.4.19-native-modal-window-design.md`、2026-10-03 時点では `feature/v0.4.19-native-modal-window` ブランチにあり未マージ)、ADR 0001 ([../../adr/0001-ui-framework-not-adopted.md](../../adr/0001-ui-framework-not-adopted.md))

## Executive Summary

- **結論: Windows では、WebView2 の「ビジュアル方式」(visual hosting) でファイルビューアを作れる。** 確認した 5 項目はすべてクリアし、noriba 本体に組み込んだ PoC でも Markdown / PDF / IME / ショートカット / フォーカス / モーダルは期待どおり動いた。
- 2026-10-02 にロードマップ §5.5 ① で WebView (A 案) を不採用にした理由は「モーダルやトーストが WebView の下に隠れる」(Airspace) だった。モーダルは v0.4.19 で別ウィンドウになり、トーストはビジュアル方式なら WebView の上に重ねられることを確認した。**A 案を再検討する前提はそろった** (採否は未決、洋一郎さんの判断待ち)。
- 代償はメモリ。WebView 側だけで private 約 195MB (6 プロセス)。ADR 0001 の見積もり (+100〜200MB) どおりなので、ビューアを開いたときに初めて生成する (遅延生成) のが前提になる。
- 未確認: **macOS (WKWebView)**、終了処理 (本体組み込み PoC で ExitApp 確定後に固まった。後述)。

## 1. 選択肢の整理 (spike 前の検討)

| OS | 選択肢 | 評価 |
|---|---|---|
| Windows | **WebView2 + `webview2-com` を直接使う** | 採用候補。ランタイムは OS 付属 (Evergreen) |
| Windows | `wry` (Tauri の WebView 層) | 自前の `Window` に raw-window-handle の実装が要り、ウィンドウ方式 (子 HWND) が前提なので見送り |
| 両 OS | CEF (`cef-rs`) の OSR | Airspace は完全になくなるが、+200MB 前後の同梱と起動の重さが ADR 0001 の方針とぶつかる |
| 両 OS | Servo / Ultralight | Servo は未成熟、Ultralight は独自ライセンスで OSS 公開と両立しにくい |
| macOS | **WKWebView + `objc2-web-kit`** | 採用候補。既存の objc2 0.6.4 系と揃う。兄弟 NSView として置けば重ね順を決められる (未検証) |

WebView2 の置き方は 2 つある:

- **ウィンドウ方式** (`CreateCoreWebView2Controller`): 子 HWND として置く。簡単だが、noriba が Direct2D で描いたトーストは WebView の下に隠れる。
- **ビジュアル方式** (`ICoreWebView2Environment3::CreateCoreWebView2CompositionController`): WebView を DirectComposition のビジュアルとして合成する。noriba はすでに DComp のスワップチェーンを使っているので、そのツリーに WebView のビジュアルを足し、トーストのビジュアルを上に重ねられる。マウス入力はホストが `SendMouseInput` で渡す必要がある (= noriba の `InputRouter` を入口にできる)。

**今回はビジュアル方式を検証した。**

## 2. Spike 1: 単体アプリでの検証

noriba 本体には手を入れず、noriba と同じ構成 (Win32 ウィンドウ + `WS_EX_NOREDIRECTIONBITMAP` + D3D11 / D2D + DComp) を最小限で再現した単体アプリ (`spikes/webview`、ワークスペースの使い捨てメンバー) を作った。ビジュアルの重ね順は下から「ターミナル役の D2D スワップチェーン → WebView → トースト役の D2D スワップチェーン」。

ページは WebView2 の `SetVirtualHostNameToFolderMapping` で `https://spike.local/` にローカルフォルダを割り当てて読み込んだ。ライブラリは CDN から読まず、ローカルに置いた (本番の同梱を想定): pdf.js (`pdfjs-dist` 4.10.38)、marked 15.0.7、highlight.js 11.11.1。PDF は 2 ページの小さなファイルを自前で生成し、付箋 (Text) 注釈と、見た目データ (appearance stream) のない Highlight 注釈を入れた。

### 結果

| # | 確認項目 | 結果 | 確認方法 |
|---|---|---|---|
| ① | WebView の上にトーストを重ねられるか (Airspace) | ✅ | スクリーンショット。D2D のトーストが WebView の上に半透明で重なり、下の文字が透けた。トーストのクリックはホストが受け取り、WebView には渡らない |
| ② | WebView にフォーカスがあるときに `Ctrl+Shift+X` / `Ctrl+,` を横取りできるか | ✅ | 洋一郎さんの手動確認。`AcceleratorKeyPressed` で `SetHandled(true)` すればページには届かない |
| ③ | WebView の中で IME が使えるか (ATOK / MS-IME / Google 日本語入力) | ✅ | 洋一郎さんの手動確認。インライン変換、候補ウィンドウの位置、確定とも問題なし |
| ④ | `webview2-com` が `windows =0.62.2` と同居できるか | ✅ | `webview2-com 0.39.1` / `webview2-com-sys 0.39.1` は `windows = "0.62"` と `windows-core = "0.62"` に依存。`windows` クレートが 2 つ入ることはない |
| ⑤ | pdf.js で引用付きの参照をコピーできるか (要件 A) | ✅ | ドラッグ選択 → 「Copy ref」で `sample.pdf p.1 "The quick brown fox"` がクリップボードに入った。`page.getAnnotations()` で両方の注釈の本文 (Highlight 含む) を読めた |
| 他 | マウス転送 / フォーカス / ホイール | ✅ | クリックでタブ切り替え、ホイールでスクロール。WebView をクリックすると WebView が自分でフォーカスを取り (`GotFocus`)、ホストで `SetFocus` すると戻る (`LostFocus`) |

①⑤ と「他」は、実際のマウスを動かさずにウィンドウへ `PostMessageW` でマウスメッセージを送って確認した (このとき、DPI 非対応の PowerShell から送った座標は Windows によって表示スケール倍 = ×1.25 に変換されて届いた。テスト用の注意点で、spike の不具合ではない)。

### メモリ (spike 1、デバッグビルド)

| プロセス | 個数 | private |
|---|---|---|
| ホスト (`spike-webview.exe`) | 1 | 60.8MB |
| `msedgewebview2.exe` | 6 | 合計 195.5MB |

Working Set の合計は約 499MB だが、共有ページを重複して数えているので private で比較する。

## 3. Spike 2: noriba 本体への組み込み

MainTerminalContainer の幅を半分にし、空いた右半分 (PreviewCarousel の下、ターミナルと同じ高さ、間に 8 DIP の隙間) に WebView を置いた。

- noriba-render: `RenderSurface` / `D2dBackend` に DComp のデバイスとルートビジュアルを返す関数を追加し、WebView 用の子ビジュアルをルートビジュアルにぶら下げた (子ビジュアルは親のスワップチェーンの内容より上に合成される)。
- `widget_tree/build.rs` でビューアの矩形を決め、`App::render` で毎フレーム、ビジュアルのオフセット / クリップと `SetBounds` を同期した。
- `wnd_proc` の先頭で、ビューア矩形の中のマウスメッセージを `SendMouseInput` で WebView に転送した (PoC なので `InputRouter` は通さない)。noriba がドラッグ中 (自分でキャプチャ中) のときは横取りしない。ネイティブモーダルは自分の HWND のままメインの `wnd_proc` にメッセージを渡すので、メインウィンドウ宛てのものだけを対象にした。
- WebView にフォーカスがあるときの noriba のショートカットは、`AcceleratorKeyPressed` で横取りしてメインウィンドウに `WM_KEYDOWN` として送り直し、noriba 本来のショートカット処理に乗せた (`wnd_proc` が `GetKeyState` で読む修飾キーはまだ押されたまま)。
- WebView の生成は非同期にした (`CreateCoreWebView2EnvironmentCompletedHandler::create` → `CreateCoreWebView2CompositionControllerCompletedHandler::create`)。spike 1 の `wait_for_async_operation` は内部でメッセージを回すので、`App` の初期化中に使うと再入が起きうる。

### 結果 (洋一郎さんの手動確認)

| 項目 | 結果 |
|---|---|
| ターミナル半分 + WebView 半分の配置、リサイズへの追従 | ✅ |
| Markdown / PDF / IME | ✅ |
| ショートカット (WebView にフォーカスがある状態で noriba の動作をする) | ✅ |
| フォーカスの行き来 (WebView ↔ ターミナル) | ✅ |
| ネイティブモーダル (v0.4.19) が WebView より手前に出る | ✅ |
| 終了処理 | ❌ ExitApp モーダルで OK を押すとウィンドウが白くなり、強制終了するしかなかった |
| トースト | 未対応 (トーストをスワップチェーンに描いたままにしたので、WebView の下に隠れる構成のまま) |

### 終了時に固まった件 (原因は未調査)

画面が白くなったのは UI スレッドが止まったサイン。PoC では WebView2 の後始末を何もしていない (`ICoreWebView2Controller::Close()` を呼ばずに、noriba の終了処理とウィンドウ破棄に入る。COM オブジェクトは `thread_local` に置いたまま)。WebView2 は親ウィンドウを破棄する前に `Close()` を呼ぶことを求めているので、これが原因の第一候補。本番では「ExitApp 確定 → `Close()` → ウィンドウ破棄」の順番を設計に入れる。

## 4. 実装で効いた知見

- **配置**: `SetBounds` には親ウィンドウのクライアント座標での実際の矩形 (物理ピクセル) を渡し、`SetRootVisualTarget` に渡したビジュアルにも同じ左上をオフセット (`SetOffsetX2` / `SetOffsetY2`) として与え、幅と高さでクリップ (`SetClip2`) する。`SendMouseInput` の座標は矩形の左上を引いた WebView 内の座標。この組み合わせで表示位置もマウス位置も IME の候補ウィンドウの位置も合った。
- **マウス**: `COREWEBVIEW2_MOUSE_EVENT_KIND` の値は `WM_*` の値と同じなので、そのまま渡せる。ボタンを押したら `SetCapture`、全ボタンが離れたら `ReleaseCapture`。`TrackMouseEvent(TME_LEAVE)` で `WM_MOUSELEAVE` を受けて `COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE` を送る。ダブルクリックを渡すためにウィンドウクラスに `CS_DBLCLKS` が要る。ホイールの `lParam` はスクリーン座標なのでクライアント座標に直す。カーソルは `CursorChanged` で受け取り、`WM_SETCURSOR` で設定する。
- **キーボード**: キー入力はホストを通らず WebView が直接受け取る。noriba のショートカットだけ `AcceleratorKeyPressed` で拾う。`ICoreWebView2Settings3::SetAreBrowserAcceleratorKeysEnabled(false)` で `Ctrl+R` / `F5` などのブラウザのショートカットを止められ、ページ内の `Ctrl+C` (コピー) はそのまま使える。
- **フォーカス**: WebView はクリックされると自分でフォーカスを取る (`MoveFocus` は不要だった)。ターミナル側のクリックでホストが `SetFocus` すれば戻る。`GotFocus` / `LostFocus` で状態を追える。
- **配布**: `webview2-com-sys` のビルドで WebView2 のローダーが exe に静的リンクされ、実行時に `WebView2Loader.dll` は読み込まれなかった (読み込まれたのは OS の `EmbeddedBrowserWebView.dll` だけ)。**追加で配る DLL はない。** ただしユーザーデータフォルダを指定しないと exe の横に `<exe名>.WebView2` が作られるので、本番では `<data_local_dir>/noriba/` 配下などを指定する。
- **ローカルファイル**: `SetVirtualHostNameToFolderMapping` で `https://<任意のホスト名>/` にフォルダを割り当てると、`fetch` や pdf.js の worker もそのまま動き、安全なコンテキストなので `navigator.clipboard` も使えた。

## 5. 設計への示唆

- **PDF は pdf.js にすると、ロードマップ §5.5 ① の未決の論点がいくつか消える。** PDFium の DLL / dylib をどう配るか (`cargo install` では配れない)、壊れた PDF でのクラッシュの隔離 (PDF の処理は WebView の別プロセスで動く)、スレッド設計 (PDFium はスレッドセーフでない) の 3 つ。要件 A (引用付きコピー) と要件 B (注釈の読み出し) は spike で確認済み。
- **Markdown** は HTML にすれば、表・タスクリスト・コードのハイライトがそのまま揃う (Mermaid / 数式も JS ライブラリで足せる)。自前の `Canvas` 描画よりずっと安い。
- **入力は `InputRouter` を入口にできる。** マウスはすべてホストの `wnd_proc` を通るので、本番ではルーターが「ビューアの領域か」を判定して WebView に渡す形にすれば、「ルーティングは 1 か所に書く」方針を守れる。キーボードは WebView が直接受け取るので、ショートカットだけ `AcceleratorKeyPressed` からルーターに渡す。
- **v0.4.19 (未マージ) の形をそのまま使える。** 「App が宣言し、platform が生成する」(`Window::set_modal_surfaces`) と同じ形で、`set_viewer_surfaces` のような宣言を App から platform に渡せばよい。WebView の生成 / 破棄も `modal::flush_all` と同じく handler の外で行う。
- **トーストは別ビジュアルにする。** spike 1 のように、トーストを専用のスワップチェーン (またはビジュアル) に描いて WebView より上に置く。
- **遅延生成は必須。** ビューアを初めて開いたときに WebView2 を作り、閉じたら破棄する (またはしばらく残す)。ターミナルだけ使う人のメモリは増やさない。
- **QA**: `render_offscreen` や画素スナップショットには WebView の中身は写らない。`CapturePreview` を使うか、HTML の生成側をテストする設計にする。

## 6. 未確認・残課題

| 項目 | 内容 |
|---|---|
| macOS (WKWebView) | 未実施。WKWebView を `TerminalView` の兄弟 NSView として置き、トースト用の Metal ビューをその上に重ねられるか、`performKeyEquivalent:` でショートカットを拾えるか、IME。macOS のモーダルは inline のまま (v0.4.19 は Windows のみ) なので、macOS のモーダルを NSPanel / シートにする作業が前提になる |
| 終了処理 | `Close()` を呼ぶ順番で直るかの確認 |
| DPI 変更 | モニター間の移動で `RasterizationScale` と矩形の変換が追従するか (spike は 125% 固定でしか見ていない) |
| 見た目データのない注釈 | データとしては読めたが、pdf.js が画面に描くかは見ていない |
| ファイル変更の自動反映 (要件 C) | 未実施 |
| WebView2 Runtime がない環境 | Windows 11 と更新済みの Windows 10 には入っているが、ないときの案内は未検討 |
