# WebView2 ファイルビューア Spike: 終了処理と DPI (Windows)

**実施日:** 2026-10-06
**環境:** Windows 11 Pro (10.0.26300)、モニター 2 枚 (主モニター 150%)、Rust 1.98.1、`webview2-com 0.39.1`、デバッグビルド
**ベース:** `main` (`e3aaf3a`, v0.4.24) から切った使い捨てブランチ `spike/webview2-exit-dpi` (コードは破棄)
**関連:** 前回の spike [`2026-10-03-webview-file-viewer-spike.md`](2026-10-03-webview-file-viewer-spike.md) の §6「未確認・残課題」のうち、終了処理と DPI 変更の 2 件を確かめた。macOS 側は [`2026-10-06-wkwebview-file-viewer-spike-plan.md`](2026-10-06-wkwebview-file-viewer-spike-plan.md) (未実施)。

## Executive Summary

- **終了処理: 原因が分かった。** WebView2 の COM オブジェクト (コントローラーなど) を `thread_local` に置いたまま `main` を抜けると、プロセスの後片付け中に毎回 `RaiseException` (KERNELBASE.dll) が起き、noriba の SEH フィルターがクラッシュとして記録する (JSON + 約 35MB の minidump)。画面上はすぐ閉じたように見えるが、**次に起動すると「前回クラッシュした」トーストが出る** (洋一郎さんの手動確認で発見)。`main` を抜ける前にオブジェクトを手放せば (`Close()` を呼ぶ・呼ばないに関係なく) 一度も起きなかった。
- 前回の「ExitApp で OK を押すと白くなって固まる」は今回は再現しなかった。同じ例外を SEH フィルターが終了処理の途中で受け、プロセス内で minidump を書くときにローダーロックで止まった可能性が高い (v0.4.12 で分かっている、プロセス内ダンプのデッドロックのリスク)。**これは推測で、固まり自体は確かめていない。**
- **DPI 変更: 追従する (洋一郎さんの手動確認で LGTM)。** WebView2 は `ShouldDetectMonitorScaleChanges = true` (既定) でモニターの倍率を自分で検知して `RasterizationScale` を変える。noriba 側は物理ピクセルの矩形を `SetBounds` とビジュアルのオフセットに渡し直すだけでよい。
- 新しく分かった注意点が 3 つ: (1) noriba は COM を初期化していない (`CoInitializeEx` が必要)。(2) 環境の作成完了コールバックが `CreateCoreWebView2EnvironmentWithOptions` から戻る前に同期で呼ばれる (再入)。(3) トーストは今のままだと WebView の下に隠れる (前回の記録どおり、トースト用のビジュアルが要る)。

## 1. やったこと

noriba 本体に最小限の組み込みをした (前回の Spike 2 の作り直し。マウスの転送とショートカットの横取りは入れていない)。

- **ユーザーのデータに触らない仕掛け:** `NORIBA_SPIKE_DATA_DIR` が設定されていれば、`noriba_config::paths::config_dir()` と `shell_integration::hook_dir()` をその下に向けた。Windows の `dirs` は環境変数で行き先を変えられないため。単一起動のロックは `NORIBA_NO_SINGLE_INSTANCE=1` で外した。WebView2 のユーザーデータフォルダも同じ一時フォルダの下にした。
- **描画:** `RenderSurface` の DComp デバイスとルートビジュアル (スワップチェーンが載っている) を外から取れるようにし、`ICoreWebView2Environment3::CreateCoreWebView2CompositionController` で作ったコントローラーのルートビジュアルを、そのルートビジュアルの子ビジュアルにした (前回と同じビジュアル方式)。
- **配置:** `build_widget_tree` で MainTerminalContainer の幅を半分にし、右半分 (8 DIP の隙間) をビューアの矩形にした。`App::render` がフレームを出すたびに、その矩形を物理ピクセルに直して `SetBounds` とビジュアルのオフセットに渡した (変化したときだけ)。
- **終了の順番の切り替え** (`NORIBA_SPIKE_EXIT`): `none` = 何もしない (前回の PoC と同じ。COM オブジェクトは `thread_local` に残る)、`close` = イベントループを抜けた直後に `ICoreWebView2Controller::Close()` を呼んでから全部手放す、`drop` = `Close()` を呼ばずに全部手放す。
- **終了の操作:** スクリプトから `WM_CLOSE` → ExitApp モーダルに Tab → Enter を Post した (モーダルの初期フォーカスは「キャンセル」側で、`confirm_top_modal` は 2 つ目のボタンにフォーカスがあるときだけ終了する)。加えて洋一郎さんが本物のマウスで ✕ → OK を 2 回押した。

## 2. 結果: 終了処理

| 終わり方 | WebView のフォーカス | 回数 | 終了までの時間 | クラッシュレポート | 残った msedgewebview2 |
|---|---|---|---|---|---|
| WebView なし (比較用) | — | 1 | 0.5 秒 | なし | — |
| `none` (前回の PoC と同じ) | なし | 3 | 0.5 秒 | **毎回 1 件** | 0 |
| `none` | あり (`MoveFocus`) | 2 | 0.5 秒 | **毎回 1 件** | 0 |
| `none` (洋一郎さんの手動、本物のマウス) | あり | 2 | すぐ閉じた | **毎回 1 件** | 0 |
| `drop` (`Close()` なしで手放す) | なし | 2 | 0.5 秒 | なし | 0 |
| `close` (`Close()` してから手放す) | なし / あり | 4 | 0.5 秒 | なし | 0 |

クラッシュレポートの中身 (6 件とも同じ):

- `trigger.kind = "seh_exception"`、`exception_code = 2170` (`0x87A`)、`fault_address = null`
- 命令アドレス `0x7FFC185D41CA` は **KERNELBASE.dll + 0xC41CA** (= `RaiseException`。同じ起動中のプロセスのモジュール一覧で調べた。システム DLL は起動中ずっと同じアドレスに載る)
- ログでは `event loop returned` → `runner dropped, returning from main` まで進んでおり、その後 (約 10ms 後) に記録されている。つまり `main` から戻った後、`thread_local` のデストラクタなどでオブジェクトが解放されるときに起きている
- `Controller.Close()` 自体は 1.2ms で終わった

例外コード `0x87A` が何を意味するか、どのコードが投げたかまでは調べていない (デバッガーがない)。

## 3. 結果: DPI の変更

洋一郎さんがウィンドウをモニター間で動かし、表示倍率も変えて確かめた: **位置のずれなし、文字と 1px の格子のにじみなし、ページの `devicePixelRatio` も新しい倍率に変わった (LGTM)。**

ログ (抜粋):

```
initial RasterizationScale=1 ShouldDetectMonitorScaleChanges=true BoundsMode=COREWEBVIEW2_BOUNDS_MODE(0)
sync scale=1.5 px=(863,303,1256,755) size=393x452 RasterizationScale=1
RasterizationScaleChanged -> 1.5
sync scale=1   px=(575,202,836,502)  size=261x300 RasterizationScale=1.5
RasterizationScaleChanged -> 1
sync scale=1.5 px=(863,303,1256,756) size=393x453 RasterizationScale=1
RasterizationScaleChanged -> 1.5
```

- 作った直後の `RasterizationScale` は 1 で、すぐに WebView2 が自分で 1.5 に変える。
- noriba の `WM_DPICHANGED` → `App::rescale` → 次のフレームで矩形を渡し直す流れと、WebView2 が `RasterizationScaleChanged` を出す順番は前後する (同じフレームで矩形と倍率が食い違う瞬間がある) が、見た目の問題は出なかった。
- `BoundsMode` は既定の `USE_RAW_PIXELS` のままで、物理ピクセルの矩形を渡せば合う。

## 4. 結果: そのほか

| 項目 | 結果 |
|---|---|
| COM の初期化 | noriba はどこでも `CoInitializeEx` を呼んでいない。WebView2 は UI スレッドに STA が要るので、spike では生成の直前に `COINIT_APARTMENTTHREADED` で初期化した (`S_OK`) |
| 作成の時間 | 環境 29ms、コンポジションコントローラーまで合計 360〜516ms (デバッグビルド、2 回目以降の起動) |
| 再入 | 環境の作成完了コールバックが `CreateCoreWebView2EnvironmentWithOptions` から戻る前に呼ばれた (ログの順番で確認)。`&mut App` を借りている最中にこの関数を呼ぶと、コールバックの中から App に触れない |
| トーストとの重なり | 起動時の「前回クラッシュした」トーストが **WebView の下に隠れた** (洋一郎さんの手動確認)。今はトーストをスワップチェーンに描いており、WebView の子ビジュアルがその上に合成されるため。前回の Spike 1 で、トーストを別のスワップチェーン (ビジュアル) に描けば WebView の上に重ねられることは確かめてある |
| 背景色 | `ICoreWebView2Controller2::SetDefaultBackgroundColor` で暗い色にすると、読み込み前に白く光らなかった |

## 5. 設計への示唆

- **WebView2 の後始末は、`main` を抜ける前に、明示的にやる。** 順番は「ExitApp 確定 (`post_quit`) → イベントループを抜ける → `Controller.Close()` → COM オブジェクトをすべて手放す → `App` を破棄」。`drop` でもクラッシュはしなかったが、WebView2 の文書は親ウィンドウより前に `Close()` を呼ぶことを求めているので `Close()` も呼ぶ。WebView2 のオブジェクトは `thread_local` の中に置きっぱなしにせず、持ち主 (`Window` か platform の viewer ホスト) の破棄で確実に手放せる場所に置く。ビューアを閉じたとき (遅延生成したものを捨てるとき) も同じ手順にする。
- **終了処理のテストを作る。** 「WebView2 を作ってから終了しても、クラッシュレポートが増えない」は自動テストにできる (v0.4.21 の `tests/single_instance.rs` と同じく、テストバイナリ自身を子プロセスとして起動し、一時フォルダのクラッシュレポートを数える)。今回の不具合は画面では見えず、次の起動のトーストでしか気づけなかった。
- **COM の初期化をどこで行うか**を設計で決める (WebView2 を初めて作る前、UI スレッドで 1 回)。終了時の `CoUninitialize` は、WebView2 のオブジェクトをすべて手放した後にする。
- **生成は handler の外で始める。** 完了コールバックが同期で呼ばれることがあるので、v0.4.19 のモーダルウィンドウと同じく、`App` を借りていないところ (`flush_all` と同じ位置) で生成を始め、コールバックからは状態を直接いじらずにメッセージ (`PendingInput` 相当) を投げる。
- **DPI は WebView2 に任せてよい。** noriba は物理ピクセルの矩形を毎フレーム (変化したときだけ) 渡すだけ。`SetRasterizationScale` は呼ばない。
- **トーストは WebView より上のビジュアルに描く** (前回の記録どおり)。設計で「トースト用のスワップチェーンを足す」か「トーストの間だけ別の描き方にする」かを決める。

## 6. 未確認・残課題

| 項目 | 内容 |
|---|---|
| 前回の「固まる」の原因 | 今回は再現しなかった。§Executive Summary の推測 (終了処理中の例外 → プロセス内 minidump → ローダーロック) は確かめていない。後始末を正しくすれば起きない見込み |
| 例外コード `0x87A` の意味 | 未調査 (どのモジュールが `RaiseException` を呼んだかも含む) |
| マウスの転送・ショートカットの横取りを入れたときの終了 | 今回の spike には入れていない。本実装でも §5 の順番を守れば同じ結果になるはずだが、組み込んだ時点で終了のテストを流して確かめる |
| リリースビルド | デバッグビルドでのみ確認 |
| メモリ | 今回は測っていない (前回: WebView 側 private 約 195MB) |
