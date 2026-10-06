# WKWebView ファイルビューア Spike 手順書 (macOS)

**作成日:** 2026-10-06 (Windows 側のエージェントが作成。macOS での実施は別のセッション)
**目的:** v0.5.0 ファイルビューアの設計を再開する前に、macOS で WKWebView 方式が成り立つかを確かめる。2026-10-06 に洋一郎さんが「macOS の spike の結果が出るまで設計を止める」と決めた。
**関連:**
- 合意済みの要件とアーキテクチャ: [`../specs/2026-10-01-noriba-file-viewer-discussion.md`](../specs/2026-10-01-noriba-file-viewer-discussion.md) (2026-10-04 合意)
- Windows (WebView2) の spike 結果: [`2026-10-03-webview-file-viewer-spike.md`](2026-10-03-webview-file-viewer-spike.md) — 本手順書の項目と記録の形はこれにそろえる
- macOS のシート (v0.4.20): `docs/superpowers/specs/2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md`

## 0. 2026-10-06 に決まったこと (spike の前提)

- **v0.5.0 = ファイルビューア。** 最初の両 OS 同時公開も兼ねる。`v0.5.0-mac.6` (配布基盤) はその名前のまま進め、v0.5.0 のタグは mac.6 の merge 後に打つ。
- **v0.5.0 の範囲 = WebView の土台 + Markdown だけ。** コードのハイライト / PDF / 画像 / Quote コピーは v0.5.x 以降。
- 方式は 2026-10-04 の合意どおり: Windows は WebView2 のビジュアル方式、macOS は WKWebView。ロードマップ §5.5 ① の「自前 Canvas + PDFium」は古い記述 (後で直す)。

この spike で macOS が成り立たないと分かった場合は、v0.5.0 の方式自体を洋一郎さんと決め直す。

## 1. 進め方のルール

- **ブランチ:** `main` から使い捨ての `spike/wkwebview-file-viewer` を切る。コードは merge しない。終わったら結果の文書だけを残し、ブランチは消す (Windows の spike と同じ)。結果の文書のコミットは洋一郎さんの指示を待つ。
- **mac.6 とぶつけない:** mac.6 のブランチには触らない。`build_app.sh` / `Info.plist` / 署名まわりは読むだけ。
- **ユーザーのデータに触らない:** noriba 本体に組み込んで動かすときは `HOME` を一時ディレクトリに向け (`dirs` は macOS では `HOME` から `~/Library/Application Support` を決める)、`NORIBA_NO_SINGLE_INSTANCE=1` を付ける。洋一郎さんがふだん使っている noriba (`~/.cargo/bin` など) は止めない・触らない。WebKit のデータ置き場が `HOME` に従うかは分からないので、WKWebView は `WKWebsiteDataStore.nonPersistentDataStore()` で作り、終わったら `~/Library/WebKit` と `~/Library/Caches` の更新日時が変わっていないことを確かめる。
- **依存:** `objc2-web-kit` を既存の objc2 系 (`objc2 0.6.4` / `objc2-app-kit 0.3.2` / `objc2-foundation 0.3.2`) と同じ世代 (0.3.x) で入れる。`objc2` が 2 つ入らないことを `cargo tree -d` で確かめる。macOS 専用の依存 (`[target.'cfg(target_os = "macos")'.dependencies]`) にし、`cargo check-win` が通ることも見る (使い捨てメンバー `spikes/wkwebview` には macOS 以外向けの空の `main` を置く)。2026-10-06 時点で `objc2-web-kit` はこのリポジトリの `Cargo.lock` にもローカルのレジストリにもなく、版は未確認。使いそうな feature: `WKWebView`、`WKWebViewConfiguration`、`WKURLSchemeHandler` / `WKURLSchemeTask`、`WKUserContentController`、`WKScriptMessage` / `WKScriptMessageHandler`、`WKNavigationDelegate` / `WKNavigationAction`、`WKSnapshotConfiguration`、`WKWebsiteDataStore` (コールバックには `block2` を使う)。
- **手動での確認**が要る項目 (IME、実際のキーボード、外部ディスプレイ) は洋一郎さんにお願いする。それ以外はログやスクリーンショットで確かめる。
- 未確認の項目は「未確認」と書く。推測で ✅ を付けない。

## 2. 置き方の案 (spike で確かめる仮説)

今の作り: `NSWindow` の content view = `TerminalView` (`setLayer:` してから `setWantsLayer:YES` した layer-hosting view、`CAMetalLayer` 1 枚)。window の delegate と first responder も `TerminalView` (`event_loop/run.rs`)。トーストは同じ Metal レイヤーに描いている。

Apple の文書は layer-hosting view にサブビューを足すことを想定していないので、**WKWebView を `TerminalView` の子にはしない**。仮説の形:

```
NSWindow
└─ ContainerView (新規、layer-backed、描画なし、content view)
   ├─ TerminalView     (今の Metal ビュー。全面。delegate / first responder はそのまま)
   ├─ WKWebView        (ビューアの矩形だけ。App のレイアウトから frame を決める)
   └─ OverlayView      (新規、透明な CAMetalLayer。トーストだけを描く。hitTest: はトーストの上だけ自分を返し、それ以外は nil)
```

補足:

- `TerminalView` が content view でなくなると、ウィンドウのリサイズで自動的に大きさが変わらなくなる。ContainerView の中では `autoresizingMask` (幅 + 高さ) を付けないと `setFrameSize:` → `handle_frame_size_changed` (`view.rs:182`) が呼ばれない。
- `NSWindow` は first responder がどこにあっても `performKeyEquivalent:` をビュー階層に順に渡す。兄弟の `TerminalView` と WKWebView のどちらが先に受け取るかはサブビューの並び順で決まるので、親の ContainerView の `performKeyEquivalent:` が「どの兄弟よりも先に」ルーターに聞ける候補になる。
- OverlayView の作り方は 3 通りある: (1) 透明な `CAMetalLayer` (`opaque = NO`、乗算済みアルファ。`ModalView` と同じく自分の `RedrawScheduler` と、フォントローダーを共有するバックエンドが要り、トーストのクリックをルーターに渡す作りも要る)、(2) Metal を使わない普通の `CALayer`、(3) 子ウィンドウ (`addChildWindow:ordered:` の borderless `NSPanel`)。M1 では最初に試したものがうまくいかなければ次を試し、それぞれの手間も記録する。

## 3. Spike 1: 単体アプリ

noriba 本体には手を入れず、§2 の形を最小限で再現した単体アプリを作る (ワークスペースの使い捨てメンバー `spikes/wkwebview`)。Metal の描画は単色の矩形と文字で十分。ページは `WKURLSchemeHandler` で独自スキーム (例: `noriba-viewer://`) に割り当て、marked (Windows の spike と同じ 15.0.7) をローカルに置いて読み込む。CDN からは読まない。

| # | 確認項目 | 手順 | 合格の条件 |
|---|---|---|---|
| M1 | **WebView の上にトーストを重ねられるか (Airspace)** | OverlayView に半透明のトーストを描き、WKWebView の上に置く。トーストをクリックする / トースト以外の WebView 部分をクリック・スクロールする | トーストが WebView の上に半透明で見える (スクリーンショット)。トーストのクリックはホストが受け取り WebView には届かない。トースト以外ではページの選択・スクロールが今までどおり効く (ログ)。駄目なら §2 の別の作り方で同じことを確かめる。採った作り方と、そのために要った部品 (スケジューラ、バックエンド、入力の受け渡し) を記録する |
| M2 | **WebView にフォーカスがあるときに ⌘ ショートカットを拾えるか** | ページをクリックして WKWebView を first responder にしてから ⌘1 / ⌘← / ⌘↑ / ⌘↓ (⌘ を押したまま 2 回押してから離す) / ⌘T / ⌘W / ⌘, / ⌘J / ⌘C / ⌘V / ⌘A を押す。拾う場所の候補は 4 つ: (1) `TerminalView` の `performKeyEquivalent:` (今の形)、(2) 親の ContainerView の `performKeyEquivalent:`、(3) `NSWindow` のサブクラスの `performKeyEquivalent:`、(4) 同じく `sendEvent:`。それぞれの呼ばれる順番をログに出す。WebKit は first responder のときに ⌘ キーをいったん受け取ってから、使わなかったものを後から送り直すと言われている (未確認) ので、同じキーが 2 度届かないかも見る | (a) ⌘C / ⌘V / ⌘A 以外の noriba のショートカットは、WKWebView より先にホストが受け取って本来の動作をする。(b) 今の `key_equivalent_consumed` (`view.rs:476`) はフォーカスの場所を見ずにすべての ⌘ キーをルーターに渡すので、そのままだとページにフォーカスがあっても ⌘C がターミナルの選択をコピーする。first responder が `TerminalView` かどうかで分ける仕組みを試し、ページにフォーカスがあるときに ⌘C / ⌘A がページの選択に効くこと、どのキーをページに任せたかを記録する。(c) ⌘↑↓ の巡回は ⌘ を離したときの `flagsChanged:` で確定する (`view.rs:222`) が、`flagsChanged:` は first responder に届くので、ページにフォーカスがあると確定しない。確定させる方法 (`sendEvent:` で拾うなど) を見つける。(d) ⌘Q / ⌘H / ⌘M は今までどおり AppKit に届く。(e) 同じキーが 2 度処理されない |
| M3 | **IME** | テスト用に入力欄を 1 つ置いたページで、日本語 IME (ことえり / Google 日本語入力 / ATOK のうち入っているもの) を使う。そのあとターミナル役のビューをクリックして IME で入力する | ページ内でインライン変換・候補ウィンドウの位置・確定が正しい。フォーカスをターミナル役に戻したあとの変換がターミナル役に届き、ページには残らない (洋一郎さんの手動確認) |
| M4 | **フォーカスの行き来** | ページ → ターミナル役 → ページの順にクリックする。`becomeFirstResponder` / `resignFirstResponder` と、その後の `keyDown:` がどちらに届くかをログに出す | クリックした側が first responder になり、キー入力がそちらに届く。ホストからフォーカスを戻す方法 (`makeFirstResponder:`) も効く |
| M4a | **マウスカーソルとホバー** | ターミナル役のビューに今の noriba と同じトラッキングエリア (`MouseMoved \| MouseEnteredAndExited \| ActiveInKeyWindow \| InVisibleRect`、`view.rs:635`) を付け、ページの文字・リンクの上とトーストの上でマウスを動かす | 兄弟のビューはトラッキングエリアをさえぎらないので、そのままだとページの上でもターミナル役が `mouseMoved:` を受け取り `NSCursor` を設定して (`input_host.rs:38`)、WebKit の I ビーム / 指のカーソルと取り合いになる見込み。ページの上では WebKit のカーソル、トーストの上ではホストのカーソルになり、ちらつかない方法を見つける (トラッキングエリアの矩形をビューアの外に絞る、など) |
| M5 | **ページの読み込みとやり取り** | (a) スキームハンドラでページ・JS・Markdown 本文をメモリから返す。(b) ホスト → ページ: `evaluateJavaScript:` で本文を差し替え、スクロール位置が保たれるか見る。(c) ページ → ホスト: `WKScriptMessageHandler` で選択文字を送り、ホストが `NSPasteboard` に書く。(d) ページ内のリンクのクリックを `WKNavigationDelegate` で止め、ホストに URL を渡す。(e) Finder から WebView にファイルをドラッグ&ドロップする (WKWebView は自分でドロップを受け付け、そのままだと `file://` のページを開く)。(f) ダークのテーマ色でページを読み込む | (a)〜(d) がすべて動く。(e) でページが切り替わらない (`decidePolicyForNavigationAction` で止める、など。止め方を記録する)。(f) 読み込みの前に白い画面が一瞬出ない (`drawsBackground` / `underPageBackgroundColor` など、効いた設定を記録する) |
| M6 | **終了処理** | WKWebView が生きている状態で ⌘Q、ウィンドウの ✕、`terminate:` を試す | 固まらず、クラッシュせずに終わる。WebKit の子プロセス (WebContent など) が残らない (`ps` で確認)。Windows の spike で起きた「終了で固まる」に当たるものがないか |
| M7 | **ウィンドウの変化への追従** | リサイズ、フルスクリーン、最小化からの復帰。外部ディスプレイがあれば Retina ↔ 非 Retina の移動 | WKWebView の frame と OverlayView のトーストの位置がずれない。外部ディスプレイがない場合は「未確認 (N/A)」と書く |
| M8 | **メモリ** | WKWebView を作る前・Markdown を表示した後・WKWebView を破棄した後で、ホストと WebKit の子プロセスのメモリ (`footprint <pid>` または Activity Monitor の「メモリ」) を測る | 数字を記録する (合否なし)。破棄したら子プロセスが減るか (遅延生成・破棄の設計に使う) |
| M9 | **依存** | `objc2-web-kit` の版と必要な feature、`cargo tree -d` の結果、`cargo check-win` の結果 | objc2 系が重複しない。Windows 向けの型チェックが通る |

## 4. Spike 2: noriba 本体への組み込み

Spike 1 で M1 / M2 / M4 / M5 が通ったら、Windows の Spike 2 と同じく noriba 本体に組み込む。MainTerminalContainer の幅を半分にし、空いた右半分 (PreviewCarousel の下、ターミナルと同じ高さ) に WKWebView を置く。

- `run.rs` の `build_main_window` で ContainerView を content view にし、`TerminalView` をその子にする (delegate と first responder は `TerminalView` のまま)。
- ビューアの矩形は `widget_tree/build.rs` で決め、`App::render` から WKWebView の frame を同期する。
- トーストは OverlayView (または子ウィンドウ) に描く。PoC なので描画の分け方は雑でよい。

| # | 確認項目 | 合格の条件 |
|---|---|---|
| M10 | ContainerView を挟んでも今の動作が壊れないか | ターミナル入力、IME、マウス選択、右クリック貼り付け、スプリッターのドラッグ、ライブリサイズ (ドラッグ中もターミナルが追従する。`autoresizingMask`)、Finder からのドラッグ&ドロップ (ターミナルの上は今までどおり、トーストの上に落としたときも記録する)、ジオメトリの保存、遮蔽・最小化の検知が今までどおり (洋一郎さんの手動確認でよい) |
| M11 | シート (v0.4.20) との関係 | New Project などのシートが WKWebView より手前に出る。シートが出ている間、キー入力が WKWebView に届かない |
| M12 | 本体での M2 / M4 / M4a / M6 | WKWebView にフォーカスがある状態で noriba のショートカットが本来の動作をする (⌘↑↓ の巡回が ⌘ を離したときに確定することを含む)。ページにフォーカスがあるときの ⌘C はページの選択をコピーする。フォーカスの行き来とカーソルの形が正しい。ExitApp モーダルで OK を押すと固まらずに終わる |
| M13 | テストのしやすさ | `macos_events` ハーネスの `OffscreenWindow` (画面外・背面) で WKWebView がページを読み込むか、`takeSnapshotWithConfiguration:completionHandler:` で中身の画像が取れるか (QA の設計に使う。合否なし)。WebKit は隠れた・画面外のウィンドウの描画を止めることがあり、ハーネスの `occlusion_visible` の上書きは noriba の `os_state` にしか効かない。画像が真っ白、または完了ハンドラがハーネスの 10 秒の監視に引っかかることもありうるので、そうなったら不合格ではなく結果として記録する |
| M14 | (mac.6 の `.app` ができていれば) 署名した `.app` | mac.6 の `build_app.sh` で作った ad-hoc 署名 + Hardened Runtime の `.app` で、追加の entitlement なしに WKWebView が表示できるか。mac.6 が終わっていなければ「未確認」 |

## 5. 結果の記録

`docs/superpowers/spikes/<実施日>-wkwebview-file-viewer-spike.md` に、Windows の spike と同じ形で書く:

1. Executive Summary (結論を最初に。WKWebView 方式で v0.5.0 を進めてよいか)
2. 選択肢の整理 (トーストの重ね方: OverlayView / 子ウィンドウ、ショートカットを拾う場所)
3. Spike 1 の結果 (M1〜M9 の表: 結果 / 確認方法)、メモリの表
4. Spike 2 の結果 (M10〜M14 の表)
5. 実装で効いた知見 (API の使い方、ハマったところ)
6. 設計への示唆。特に次の 2 つ:
   - Windows との違い: macOS では WKWebView がマウスを直接受け取るので、`InputRouter` を入口にできるのはキーのショートカットだけになるか。
   - ページにフォーカスがあるときのターミナルの扱い: カーソルを中抜き (ウィンドウが非アクティブのときと同じ) にするか、DECSET 1004 を有効にしているセッションに `ESC[O` (フォーカスが外れた) を送るか。v0.4.23 の入力待ちの判定にも関わるので、spike で見た動きと案を書く (決めるのは設計)。
7. 未確認・残課題

使ったスクリーンショットは `docs/superpowers/spikes/assets/` に置く。

## 6. 設計を再開してよい条件

- **必須:** M1 (トーストを重ねる方法が 1 つは見つかる)、M2 の (a)〜(e)、M4、M4a、M5、M6、M7 のリサイズ、M10、M12 が ✅。M7 のリサイズを必須にするのは、WKWebView の frame を `App::render` から合わせる作りが設計の中心になるため。
- **手動確認:** M3 は洋一郎さんの確認で ✅。
- それ以外 (M7 のフルスクリーンと外部ディスプレイ、M8、M9、M11、M13、M14) は結果を記録すれば足りる。M11 で問題が出た場合は設計の論点として持ち越す。
- 必須の項目が 1 つでも ❌ のときは、代案 (子ウィンドウ、`NSWindow` サブクラスでのキーの横取りなど) を試した結果まで書き、方式の決め直しが要るかを洋一郎さんに判断してもらう。

## 7. エージェントへの依頼文 (そのまま渡せる形)

> noriba の v0.5.0 ファイルビューアに向けて、macOS で WKWebView 方式が成り立つかを確かめる spike をお願いします。手順書は `docs/superpowers/spikes/2026-10-06-wkwebview-file-viewer-spike-plan.md` です。合意済みの要件は `docs/superpowers/specs/2026-10-01-noriba-file-viewer-discussion.md`、Windows での同じ spike の結果は `docs/superpowers/spikes/2026-10-03-webview-file-viewer-spike.md` にあります。
>
> - `main` から `spike/wkwebview-file-viewer` を切って作業し、コードは merge しないでください。mac.6 のブランチには触らないでください。
> - noriba 本体を動かすときは `HOME` を一時ディレクトリにし、`NORIBA_NO_SINGLE_INSTANCE=1` を付けてください。ふだん使っている noriba には触らないでください。
> - IME と実際のキーボードの確認は私が手で行うので、確認してほしいことを具体的に教えてください。
> - 手順書の §5 の形で結果を書き、§6 の条件に照らした結論を最初に書いてください。コミットは私の指示を待ってください。
