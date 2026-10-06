# WKWebView ファイルビューア Spike (macOS)

**実施日:** 2026-10-06
**環境:** macOS 26.3.1 (25D2128)、Apple M1 Pro (内蔵 Retina、backingScaleFactor 2.0。外部ディスプレイなし)、Rust 1.98.1、`objc2-web-kit 0.3.2`
**ベース:** `main` (`29a59ab`) から切った使い捨てブランチ `spike/wkwebview-file-viewer` (コードは merge しない)
**手順書:** [`2026-10-06-wkwebview-file-viewer-spike-plan.md`](2026-10-06-wkwebview-file-viewer-spike-plan.md)
**関連:** Windows (WebView2) の spike 結果 [`2026-10-03-webview-file-viewer-spike.md`](2026-10-03-webview-file-viewer-spike.md)、合意済みの要件 [`../specs/2026-10-01-noriba-file-viewer-discussion.md`](../specs/2026-10-01-noriba-file-viewer-discussion.md)

## Executive Summary

- **結論: macOS でも WKWebView 方式でファイルビューアを作れる。v0.5.0 の設計を再開してよい。** 手順書 §6 の必須項目 (M1、M2 (a)〜(e)、M4、M4a、M5、M6、M7 のリサイズ、M10、M12) と手動確認の M3 は、すべて ✅ だった (自動確認と洋一郎さんの手動確認。項目ごとの確認方法は §3・§4 の表)。
- **トースト (Airspace):** WKWebView の兄弟として、その上に透明な `CAMetalLayer` のビュー (OverlayView) を重ねる形で成り立った。`hitTest:` がトーストの上だけ自分を返すので、トーストのクリックとスクロールはホストが受け取り、ほかの場所はページが受け取る。必要だったのは `MetalBackend` のクリア色を透明にできるようにすることだけ (spike ではフィールドを 1 つ足した)。
- **ショートカット:** ルーターに聞く場所を **ContainerView (TerminalView と WKWebView の親) の `performKeyEquivalent:`** にすると、ページにフォーカスがあっても WebKit より先に ⌘ キーを受け取れる。⌘ を離したこと (⌘↑↓ の確定) は first responder にしか届かないので、ローカルのイベントモニター (または `NSWindow` の `sendEvent:`) で拾う。
- **終了で固まらない。** ⌘Q・✕・`terminate:`・ExitApp のどれでも固まらず、WebKit の子プロセス (GPU / Networking / WebContent) も残らない。Windows で起きた「終了で固まる」に当たるものはなかった。
- **メモリは Windows よりかなり小さい。** リリースビルドで、ビューアを出すと本体 62→74MB、WebKit の 3 プロセスで約 50MB (WebContent 34MB / GPU 12MB / Networking 4.3MB)、合計 +約 62MB。Windows の WebView2 (6 プロセス、private 約 195MB) の 1/3 程度。
- **テストしやすい。** `macos_events` ハーネスの画面外・最背面のウィンドウでもページは読み込まれ、`takeSnapshotWithConfiguration:completionHandler:` で中身の画像が取れた (0.12 秒)。
- **Windows との一番の違い:** マウスは WKWebView が直接受け取る (ホストを通らない)。`InputRouter` を入口にできるのはキーのショートカットだけ。

## 1. 進め方

- Spike 1: noriba 本体には手を入れず、手順書 §2 の形を最小限で再現した単体アプリ (ワークスペースの使い捨てメンバー `spikes/wkwebview`) を作った。描画は noriba-render の `MetalBackend` / `Canvas` をそのまま使った。ページは `noriba-viewer://` の `WKURLSchemeHandler` でメモリから返し、Markdown はローカルに置いた marked 15.0.7 (npm の tarball) で HTML にした。
- 単体アプリは標準入力から 1 行ずつコマンド (クリック・ドラッグ・スクロール・⌘ キーの合成、JS の実行、リサイズ、フルスクリーン、WKWebView の生成 / 破棄、終了) を受け取り、ログに残す作りにして、エージェントがシェルから動かした。キーの合成は `NSApplication sendEvent:`、マウスは `NSWindow sendEvent:`、スクロールは `CGEvent` から作った `NSEvent` (noriba のハーネスと同じやり方)。
- Spike 2: noriba 本体に組み込んだ。環境変数 `NORIBA_SPIKE_VIEWER=1` のときだけ有効にし、既存のテストに影響しないようにした。本体は `HOME` を一時ディレクトリにし、`NORIBA_NO_SINGLE_INSTANCE=1` を付けて動かした。
- 画面収録の権限がない環境だったので、`screencapture` でのスクリーンショットは撮れなかった。見た目は洋一郎さんの目視で確かめた。
- WKWebView は `WKWebsiteDataStore.nonPersistentDataStore()` で作った。spike の後も `~/Library/WebKit` の更新日時は変わらず (2026-04-22 のまま)、`~/Library/WebKit` / `~/Library/Caches` / `~/Library/HTTPStorages` / `~/Library/Saved Application State` に spike のデータは作られていない。

## 2. 選択肢の整理

### トーストの重ね方

| 案 | 結果 |
|---|---|
| **(1) 透明な `CAMetalLayer` の OverlayView (兄弟ビュー、WKWebView より上)** | **採用候補。** Spike 1 で成り立った。`layer.opaque = NO`、全面クリアを `(0,0,0,0)` にする。noriba-render の solid パイプラインの合成式 (`src*a + dst*(1-a)`、アルファは `a + dst_a*(1-a)`) は透明な下地に描くと乗算済みアルファになるので、そのまま CoreAnimation に渡せた。`hitTest:` はトーストの矩形の中だけ `self`、ほかは `nil` |
| (2) Metal を使わない普通の `CALayer` | 試していない ((1) が成り立ったため) |
| (3) 子ウィンドウ (borderless `NSPanel`) | 試していない ((1) が成り立ったため) |

OverlayView に要った部品: 自分の `CAMetalLayer` と `MetalBackend` (フォントローダーは共有できる。v0.4.20 の `new_with_fonts`)、透明クリア (spike では `MetalBackend::set_clear_rgba` を足した)、リサイズ時の再描画。Spike 1 は同期的に描いただけで、本番では `ModalView` と同じく自分の `RedrawScheduler` を持たせ、トーストのクリックをルーターに渡す作りが要る (Spike 2 ではトーストを OverlayView に移していない。§7)。

### ショートカットを拾う場所

⌘ キーは `NSApplication` → key window の `performKeyEquivalent:` → content view から順にビュー階層 → (誰も受け取らなければ) メインメニュー、の順に届いた (ログ)。候補 4 つのうち:

| 候補 | 結果 |
|---|---|
| (1) `TerminalView` の `performKeyEquivalent:` (今の形) | 兄弟の順番次第で WKWebView より後になる。ページにフォーカスがあっても呼ばれはする (ビュー階層を全部たどるため) が、WKWebView より先とは限らない |
| **(2) 親の ContainerView の `performKeyEquivalent:`** | **採用候補。** どの兄弟よりも先に呼ばれる。ここでルーターに聞けば、ページにフォーカスがあっても WebKit より先に noriba のショートカットを処理できた |
| (3) `NSWindow` サブクラスの `performKeyEquivalent:` | (2) より先に呼ばれる。使えるが、`NSWindow` のサブクラスが要る (今はテスト用の `OffscreenWindow` だけ) |
| (4) `NSWindow` の `sendEvent:` | **⌘ 付きの keyDown は来なかった** (NSApplication が key equivalent として先に処理するため)。flagsChanged は来る |

## 3. Spike 1 の結果 (単体アプリ)

| # | 確認項目 | 結果 | 確認方法 |
|---|---|---|---|
| M1 | WebView の上にトーストを重ねる | ✅ | 合成イベント: トーストのクリック → `OverlayView mouseDown:`、ページには `mousedown` が届かない。トーストの上のスクロール → `OverlayView scrollWheel:`、ページはスクロールしない。トースト以外のクリック・スクロール・ドラッグ選択はページに届く。見た目 (半透明で下の文字が透ける) は洋一郎さんの目視で ✅。スクリーンショットは画面収録の権限がなく撮れなかった |
| M2 (a) | ページにフォーカスがあるとき noriba のショートカットが先に動く | ✅ | 合成 (⌘1 / ⌘← / ⌘↑↑ / ⌘T / ⌘, / ⌘J / ⌘W): 全部 ContainerView のルーターが受け取り、WKWebView には届かない。実キーボードでの確認は洋一郎さん ✅ |
| M2 (b) | ページにフォーカスがあるときの ⌘C / ⌘A はページに効く | ✅ | first responder が WKWebView かどうかでルーターが ⌘C / ⌘V / ⌘A を「ページに任せる」。合成 ⌘A でページ全体が選択された (5155 / 5155 文字)。ターミナル役にフォーカスがあるときはルーターが受け取る。⌘C / ⌘V のページでの動作は洋一郎さん ✅ (本物のクリップボードに触るので合成では試していない)。`SPIKE_ROUTE=naive` (今の noriba と同じくフォーカスを見ない) のときはページにフォーカスがあってもルーターが ⌘C を取る |
| M2 (c) | ⌘↑↓ の巡回が ⌘ を離したときに確定する | ✅ | ページにフォーカスがあると flagsChanged は WKWebView にだけ届き、TerminalView には届かない (ログ)。`NSWindow sendEvent:` では flagsChanged を拾えた。Spike 2 ではローカルのイベントモニターで拾い、TerminalView の `handle_flags_changed` に渡した |
| M2 (d) | ⌘Q / ⌘H / ⌘M は AppKit に届く | ✅ | ページにフォーカスがある状態で合成: ルーターは受け取らず、WKWebView が一度受け取ってから送り直し、メインメニューの Quit / Hide / Minimize が動いた |
| M2 (e) | 同じキーが 2 度処理されない | ✅ (条件付き) | ルーターが受け取ったキーは WebKit に届かないので 1 回だけ。**ルーターが任せたキー (⌘A / ⌘M / ⌘H / ⌘Q / ⌘X など) は、WebKit が「ページで使わなかった」と分かった後に同じイベントを送り直すので、ルーターに 2 回届く** (ログ)。2 回とも「任せる」と答えるので二重には処理されないが、ルーターは任せるキーで副作用を起こしてはいけない |
| M3 | IME | ✅ | 洋一郎さんの手動確認 (ページの入力欄でのインライン変換・候補ウィンドウ・確定、ターミナル役に戻した後の変換がターミナル役に入る) |
| M4 | フォーカスの行き来 | ✅ | ページをクリックすると WKWebView が自分で first responder になる (`becomeFirstResponder`)。ターミナル役のクリックは `mouseDown:` の `makeFirstResponder:` で戻る。`makeFirstResponder:` でホストから戻すのも効く (合成 + 洋一郎さん) |
| M4a | マウスカーソルとホバー | ✅ | 洋一郎さんの手動確認。ターミナル役のトラッキングエリアをビューアの外に絞り (`InVisibleRect` をやめ、矩形を左側だけにする)、トーストは OverlayView の `addCursorRect:cursor:` で指のカーソルにした。`SPIKE_CURSOR=naive` (今の noriba と同じ) との違いの細かい記録はない |
| M5 (a) | スキームハンドラでページ・JS・本文を返す | ✅ | `noriba-viewer://app/index.html` / `marked.min.js` / `doc.md` をメモリから返した (ログ) |
| M5 (b) | ホスト → ページ (本文の差し替え) | ✅ | `evaluateJavaScript:` で `setDoc(md)` → スクロール位置 316 → 316 で保たれた |
| M5 (c) | ページ → ホスト (選択文字 → ペーストボード) | ✅ | `WKScriptMessageHandler` で受け取り `NSPasteboard` に書いて読み戻し一致 (テスト用の名前付きペーストボードを使った) |
| M5 (d) | リンクのクリックを止める | ✅ | 合成クリック → `decidePolicyForNavigationAction` に `LinkActivated` で来る → `Cancel` でページはそのまま |
| M5 (e) | Finder からのドロップでページが切り替わらない | ✅ | 洋一郎さんの手動確認。外部 URL を全部 `Cancel` にする `decidePolicyForNavigationAction` の判定で止まる (`file://` のページは開かない) |
| M5 (f) | 読み込み前に白い画面が出ない | ✅ | 洋一郎さんの目視。`drawsBackground` を KVC で NO にし、`underPageBackgroundColor` をページの背景色 (#1e1e2e) にした。ページ側も `color-scheme: dark` と背景色を指定。既定の設定 (`SPIKE_BG=default`) との違いの細かい記録はない |
| M6 | 終了処理 | ✅ | ⌘Q (ページにフォーカス)、✕ (`windowShouldClose:` → `terminate:`)、`terminate:` のどれでも固まらない。終了後、WebKit の 3 プロセスがすべて消えた (`ps`)。後始末 (`stopLoading` など) をしなくても問題なかった |
| M7 | ウィンドウの変化への追従 | ✅ (リサイズ / フルスクリーン / 最小化) | 800×500 / 1400×900 / 1100×700 へのリサイズ、フルスクリーンの出入り、最小化からの復帰で、WKWebView の frame が毎回レイアウトの計算どおり、トーストもビューアの中 (ログの数値)。ライブリサイズ中の見た目は洋一郎さん ✅。外部ディスプレイ (Retina ↔ 非 Retina) は **未確認 (N/A)** |
| M8 | メモリ | 記録 | 下の表 |
| M9 | 依存 | ✅ | `objc2-web-kit 0.3.2` (既定の feature)。増えたクレートは `objc2-web-kit` / `objc2-javascript-core` / `objc2-security` の 3 つ。`cargo tree -d` で objc2 系の重複なし (重複は前からある `syn` だけ)。`cargo check-win` 通過 |

### メモリ (`footprint`)

| 状態 | ホスト | WebContent | GPU | Networking |
|---|---|---|---|---|
| Spike 1 (デバッグ) WKWebView を作る前 | 59MB | — | — | — |
| Markdown を表示した後 | 99MB | 38MB | 12MB | 4.4MB |
| 破棄して 10 秒後 | 98MB | (終了) | 12MB | (終了) |
| もう一度作った後 | 102MB | 38MB | 12MB (同じプロセスを使い回し) | 4.4MB |
| noriba 本体 (リリース、`.app`) ビューアなし | 62MB | — | — | — |
| noriba 本体 (リリース、`.app`) README を表示 | 74MB | 34MB | 12MB | 4.3MB |

破棄すると WebContent と Networking は終わるが、GPU プロセスは残り、ホスト側の増加分 (デバッグで約 40MB) も戻らない。作り直したときの増加はホスト +3MB だけだった。

## 4. Spike 2 の結果 (noriba 本体への組み込み)

組み込みの形:

- `build_main_window` で ContainerView (`isFlipped`、layer-backed) を content view にし、`TerminalView` をその子にした (`autoresizingMask` = 幅 + 高さ)。window の delegate と first responder は `TerminalView` のまま。WKWebView は `TerminalView` のすぐ上の兄弟。
- `widget_tree/build.rs` で MainTerminalContainer を半分にし (間 8 DIP)、右半分をビューアの矩形にした。`TerminalView::render_now` の後 (host の借用が終わってから) WKWebView の frame をその矩形に合わせる。ターミナルがないときは隠す。
- ルーター: ContainerView の `performKeyEquivalent:` で `TerminalView::key_equivalent_consumed` を呼ぶ。ページにフォーカスがあるときは ⌘C / ⌘V / ⌘A / ⌘X / ⌘Z をページに任せる。`TerminalView` 自身の `performKeyEquivalent:` はルーターに聞かない (二重に聞かないため)。シートが出ているときは今までどおりシートの `ModalView` が聞く。
- ⌘ を離したこと: `NSEvent addLocalMonitorForEventsMatchingMask:FlagsChanged` で、ページにフォーカスがあるときだけ `TerminalView::handle_flags_changed` に渡す。
- Edit メニュー: ページにフォーカスがあるとき、Copy / Paste (`MenuTarget`) は `copy:` / `paste:` を first responder に送る。`validateMenuItem:` もそのときは有効にする (ターミナルに選択がないと Copy が無効になり、⌘C がページに届かなくなるため)。⌘A 用に Select All (`selectAll:`、ターゲットなし) を足した。
- カーソル: `TerminalView` の `mouseMoved:` で、マウスがビューアの上にあるときはルーターに渡さない (最初に入ったとき `MouseLeave` を 1 回だけ渡す)。
- トーストは OverlayView に移していない (§7)。

| # | 確認項目 | 結果 | 確認方法 |
|---|---|---|---|
| M10 | ContainerView を挟んでも今の動作が壊れない | ✅ | 洋一郎さんの手動確認 (ターミナル入力、IME、マウス選択、右クリック貼り付け、スプリッター、ライブリサイズ、Finder からのドロップ、最小化)。データは一時 `HOME` の `Library/Application Support/noriba/` にだけ作られた |
| M11 | シートとの関係 | ✅ | 洋一郎さんの手動確認 (シートが WKWebView より手前に出る、シートが出ている間はページに文字が入らない) |
| M12 | 本体での M2 / M4 / M4a / M6 | ✅ | 洋一郎さんの手動確認。ログには、ページにフォーカスがある状態で ⌘1 / ⌘2 / ⌘← / ⌘→ / ⌘T / ⌘↑ / ⌘↓ をルーターが受け取ったこと、⌘ を押す・離すがモニター経由で TerminalView に渡ったこと、⌘X をページに任せたことが残っている。ExitApp の OK で終了し、WebKit のプロセスも残らなかった。⌘, / ⌘J / ページでの ⌘C の痕跡はログになく、洋一郎さんの確認だけ |
| M13 | テストのしやすさ | 記録 (✅) | `macos_events` に spike 用のテストを 1 つ足して確認。画面外 (x = -20000)・最背面のハーネスのウィンドウでも、ページの読み込みが 0.74 秒、`takeSnapshotWithConfiguration:` が 0.12 秒で終わり、画像は真っ白ではなく README が写っていた ([スナップショット](assets/2026-10-06-wkwebview-m13-harness-snapshot.png))。テスト全体は 7.1 秒 (AppKit の起動込み) で、10 秒の監視には引っかからない |
| M14 | 署名した `.app` | ✅ | `cargo xtask bundle` の ad-hoc 署名 + Hardened Runtime (`flags=0x10002(adhoc,runtime)`)、entitlement なしで、ページの表示まで動いた。ただしバンドルの中のバイナリを一時 `HOME` で直接起動した。Finder / `open` からの起動 (本物の `HOME` を使う) は試していない |

ログに出た `error messaging the mach port for IMKCFRunLoopWakeUpReliable` は、IME まわりで macOS がよく出すメッセージで、動作への影響は見られなかった。

## 5. 実装で効いた知見

- **`objc2-web-kit` の使い方:** `WKWebView` は `initWithFrame:configuration:`。スキームハンドラは `WKURLSchemeHandler` を `define_class!` で実装し、`didReceiveResponse:` → `didReceiveData:` → `didFinish` を同期的に呼べばよい。設定はスキームハンドラをコピーし、`WKUserContentController` はメッセージハンドラを強参照する (循環参照に注意。破棄のときは `removeAllScriptMessageHandlers`)。ナビゲーションの delegate は弱参照なのでホストが持っておく。WKWebView のサブクラスも `define_class!` で作れた (ログ用)。
- **ページからホストへ:** `window.webkit.messageHandlers.<名前>.postMessage(...)`。spike では `種類\u001f内容` の文字列にした。
- **白い画面を出さない:** `setValue:@NO forKey:@"drawsBackground"` (公開 API ではない KVC。WebKit の多くの利用者が使っている) と `underPageBackgroundColor`。下のターミナル役もビューアの位置をページと同じ色で塗った。
- **フォーカス:** WKWebView はクリックで自分から first responder になる。`acceptsFirstMouse` は付けていないが、ウィンドウが key のときのクリックはそのまま届いた。
- **WebKit のキーの送り直し:** WKWebView の `performKeyEquivalent:` は、ページに送る前にいったん YES を返し、ページが使わなかったときに同じイベントで key equivalent の処理をやり直す。ページの JS には ⌘ 付きのキーも `keydown` で届く (`Cmd+a` など。⌘ を押しただけでも `Meta` が届く)。
- **合成イベント:** `CGEvent` から作った `NSEvent` は `locationInWindow` にスクリーン座標を入れるので、CGEvent の位置にはウィンドウ座標を (Quartz の向きで) 入れる (noriba のハーネスと同じ。spike ではこれを間違えて一度ずれた)。
- **画面外のウィンドウ:** WebKit は `OffscreenWindow` (x = -20000、最背面) でも描画を止めず、スナップショットも取れた。
- **WebKit の子プロセスは XPC サービス** (`com.apple.WebKit.GPU` / `.Networking` / `.WebContent`、親は launchd)。ホストが終われば消える。
- **`MetalBackend` は透明なクリアができない** (クリア色が不透明な黒に固定)。OverlayView には透明クリアの指定が要る。

## 6. 設計への示唆

- **入力の入口:** Windows のビジュアル方式ではマウスもホストの `wnd_proc` を通るので `InputRouter` を入口にできたが、**macOS では WKWebView がマウスとキーを直接受け取る** (ビューの hitTest と first responder で決まる)。`InputRouter` を通せるのは ⌘ のショートカットだけ (ContainerView の `performKeyEquivalent:` から)。設計では「ショートカットはルーター、ページ内の操作は WebKit」と分け、ルーティングの判断 (どの ⌘ キーをページに任せるか) をルーターの表に書いて両 OS で共有するのがよい。Windows の `AcceleratorKeyPressed` も同じ表を使える。
- **ルーターがページに任せるキー:** ページにフォーカスがあるとき ⌘C / ⌘V / ⌘A / ⌘X / ⌘Z (編集) はページに任せ、ほかの noriba のショートカットはルーターが取る。任せたキーは WebKit から送り直されてもう一度ルーターに来るので、「任せる」の判定は副作用なしにする。
- **⌘ を離したこと:** `flagsChanged:` は first responder にしか届かないので、ページにフォーカスがあるときの ⌘↑↓ の確定はローカルのイベントモニター (または `NSWindow` サブクラスの `sendEvent:`) で拾う。モニターの方が `NSWindow` のサブクラスを足さずに済む。
- **Edit メニュー:** noriba の Copy / Paste は `MenuTarget` 宛てなので、ページにフォーカスがあるときは標準の `copy:` / `paste:` を first responder に送り直し、`validateMenuItem:` も有効にする。⌘A のために Select All の項目が要る (ターミナルにフォーカスがあるときは今までどおりルーターが取る)。
- **カーソル:** 兄弟のビューはトラッキングエリアをさえぎらないので、`TerminalView` のホバー (ルーターがカーソルを設定する) はビューアの上で止める。トラッキングエリアの矩形をビューアの外に絞る形と、`mouseMoved:` で止める形のどちらでもよい (Spike 1 は前者、Spike 2 は後者)。
- **トースト:** OverlayView (透明な `CAMetalLayer`) を WKWebView より上の兄弟に置き、トーストだけをそこに描く。`ModalView` と同じく自分の `RedrawScheduler` と、フォントローダーを共有する `MetalBackend` を持たせ、トーストのクリックはルーターに渡す。`MetalBackend` に透明クリアの指定を足す。
- **宣言と生成の分け方:** v0.4.20 のシートと同じく、App はビューアの矩形を宣言し (Spike 2 では widget tree が矩形を決め、platform が `render_now` の後に合わせた)、WKWebView の生成・破棄・frame の変更は host の借用の外で行う。
- **遅延生成と使い回し:** 破棄しても GPU プロセスとホスト側のメモリは戻らないので、合意どおり「最初に開くときに 1 つ作り、閉じても破棄せず隠して使い回す」が合う。
- **データ:** `nonPersistentDataStore` で `~/Library` に何も残らない。ページはスキームハンドラでメモリから返せるので、ファイルを読むのはホスト (ロックの心配もホスト側で決められる)。
- **QA:** ハーネスのウィンドウでページの読み込みとスナップショットが取れるので、ビューアの見た目のテスト (画素スナップショット) を自動化できる見込み。
- **ページにフォーカスがあるときのターミナルの扱い (決めるのは設計):** spike では、ページにフォーカスがあってもウィンドウは key のままなので、ターミナルのカーソルは塗りつぶしのままで、DECSET 1004 のフォーカスの報告も出ない。キー入力はページに入るので、案としては「ページにフォーカスがある間はターミナルのカーソルを中抜きにし (ウィンドウが非アクティブのときと同じ)、DECSET 1004 を有効にしているセッションに `ESC[O` を送る、ターミナルに戻ったら `ESC[I`」。v0.4.23 の入力待ちの判定は「ユーザーの入力で解除」なので、ページへの入力はターミナルの入力ではない (待ちを解除しない) と決めておく必要がある。エージェント (Claude Code など) は `ESC[O` で自分の状態を変えることがあるので、送るかどうかは実際のエージェントで確かめたい。

## 7. 未確認・残課題

| 項目 | 内容 |
|---|---|
| 外部ディスプレイ (M7) | 外部ディスプレイがなく未確認。Retina ↔ 非 Retina の移動で WKWebView と OverlayView の倍率が追従するか |
| M1 のスクリーンショット | 画面収録の権限がなく撮れなかった (目視で確認済み) |
| M4a / M5 (f) の比較 | 今の noriba と同じ設定 (`SPIKE_CURSOR=naive` / `SPIKE_BG=default`) との違いを細かく記録していない |
| 本体でのトースト | Spike 2 ではトーストを OverlayView に移していない。ビューアの上に出るトーストは WKWebView の下に隠れる構成のまま |
| Finder / `open` からの `.app` 起動 | バンドル内のバイナリを直接起動しただけ (本物の `HOME` を使わないため) |
| ページ内の IME (本体) | Spike 1 では確認済み。本体のページでの IME は M10 の確認範囲外 |
| ページにフォーカスがあるときのターミナルの扱い | §6 の案。設計で決める |
| WebKit の送り直しの細部 | ルーターが任せたキーで、ページが `preventDefault` した場合 (送り直されない) の扱い |
