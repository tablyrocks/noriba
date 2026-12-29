# 設計仕様書: 切り替えで始まった PDF の読み込みを再読み込みが置き換えると 1 ページ目・幅合わせで開く

- **Issue**: [#31: PDF: a file change during a terminal-switch load reopens the PDF at page 1 with fit-width](https://github.com/tablyrocks/noriba/issues/31)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-29)
- **日付**: 2026-12-29
- **対象エリア**: area:viewer
- **ブランチ**: `fix/31-pdf-reload-keeps-inflight-position`

## 1. 不具合と原因

### 再現手順

1. PDF を開いたターミナルが 2 つある。ターミナル A の PDF は 4 ページ目・倍率 1.5 で保存されている。
2. ターミナル B から A に切り替える。ホスト (`PageSync`) は A の文書を `position` (4 ページ目、倍率 1.5) 付きで送る。
3. その読み込みが終わる前に A の PDF ファイルが書き換わる。ホストは新しい版を `position: null` (再読み込み) で送る。
4. A の PDF が 1 ページ目・幅合わせで開く。ページは 150 ms 後にその位置を報告し、ホストに保存してあった `pdf_view` (ページと倍率) が上書きされる。

### 根本原因

`crates/noriba-viewer/assets/pdf-view.js` の `open()` は、再読み込みが引き継ぐ位置を表示中の文書 (`st`) からしか取らない。

```js
const keep = st && reload ? currentPosition() : null;
const prevZoom = st && reload ? st.zoom : null;
```

`position` 付きの送信 (切り替え) は、読み込みの前に `dispose()` で表示中の文書を捨てる (`st = null`)。その `open()` がまだ終わらないうちに再読み込みが来ると、`++gen` で進行中の `open()` を置き換えるが、`st` が無いので `keep = null`、`prevZoom = null` になる。開いた後は `z = prevZoom` (null = 幅合わせ)、`restore(null)` (何もしない = 1 ページ目) となり、`reportPosition()` がその位置をホストへ送る。進行中だった `open()` が持っていた `position` は、どこにも残っていない。

## 2. ゴールと非ゴール

### ゴール

- 表示中の文書が無い状態で来た再読み込みは、置き換えた `open()` が持っていたページと倍率で開く。
- 置き換えられた `open()` が「その版はもう宣言されていない」(404、または fetch 自体の失敗) で終わった後に再読み込みが来た場合も同じ。ホストが版を進めた直後は、古い版の fetch が先に断られることがあり、これは同じ競合の順番違いである。

### 非ゴール

- `viewer.js` の `setPdfDocument` が `pdf-view.js` を初めて import している間に再読み込みが来る経路 (最初の送信が `open()` に届く前に捨てられる)。ページの一生で 1 回だけの短い時間で、毎回失敗するテストが書けない。今回は触らない。
- `pdf-error` で終わった `open()` の後の再読み込み。Issue が述べていない。
- ホスト側 (`PageSync`、`on_viewer_pdf_position`) の変更。
- Markdown / ソースコード / 画像の読み込み。
- ユーザーに見えるものの変更 (描画、文言、レイアウト)。直るのは「開くページと倍率」だけ。

## 3. 直し方

`pdf-view.js` にモジュール変数 `pendingPos` を 1 つ足す。「文書が何も表示されていない間、これから開く文書が開く位置」を持つ。

| 場面 | `pendingPos` |
|---|---|
| `open()` の同期部分 (`pending = opts.version` の直後) | 表示中の文書があれば `null`、無ければ `opts.position || keep` |
| 再読み込み (`position` が null) で `st` が無い | `keep = pendingPos`、`prevZoom = pendingPos && pendingPos.zoom` として使う |
| 文書が開いた (`done()` の直後、`dispose()` の前) | `null` |
| `pdf-error` を送る失敗 (`failed()`) | `null` |
| `close()` (PDF モードを出る) | `null` |
| 版が宣言されていない (404 / fetch 失敗) で終わる | そのまま残す |

`st` がある再読み込みは今までどおり `currentPosition()` と `st.zoom` を使う。`position` 付きの送信は今までどおり自分の `position` を使う。

### 捨てた直し方

- **ホスト側で、切り替えの読み込みが終わる前の再読み込みに `position` を付ける**: ホストはページの `open()` が終わったかどうかを知らない (`pdf-info` を待つ状態を新しく持つことになる)。変更が大きく、Issue の対策案 (進行中の open の位置を引き継ぐ) とも違う。
- **404 で終わったときも `pendingPos` を消す**: 古い版の fetch が再読み込みの送信より先に断られる順番で、同じ不具合が残る。

## 4. セキュリティ影響度判定

`Security Review: Required (Areas: viewer page script pdf-view.js)`

`.agents/rules/process.md` の Security Review Focus が挙げる §7 (file viewer) の中のファイルを変えるため、Required とする。変更はページ内のモジュール変数 1 つと、その読み書きだけである。

- 新しい入力は無い。`pendingPos` に入るのは、ホストが `setDocument` で渡した `position` か、ページ自身の `currentPosition()` の値だけ。
- その値の使い道は今までと同じ `restore()` (ページ番号を 1〜ページ数に丸める) と倍率 (`ZOOM_MIN`〜`ZOOM_MAX` に丸める)。丸めは今ある行がそのまま行う。
- ナビゲーション、fetch する URL、`postMessage` の種類、IPC、ファイルのパスは変わらない。

## 5. 検証

### 失敗するテスト (修正前)

`crates/noriba-gui/tests/viewer_pdf_windows.rs` の 2 件。

1 件目は `a_reload_that_replaces_a_switch_open_in_flight_keeps_its_position` (ゴール 1)。5 ページの PDF を実際の WebView2 で開き、1 つのスクリプトタスクの中で `window.noriba.setDocument` を 2 回呼ぶ。1 回目はホストが配らない版 (今の版 + 1000) と `position: {page: 4, zoom: 1.5}` (進行中のままになる切り替えの送信)、2 回目は今の版と `position: null` (それを置き換える再読み込み)。ホストに保存された `pdf_view` が (4 ページ目, 倍率 1.5) であること、ページ自身の `--scale-factor` が 1.5 で 4 ページ目にスクロールしていることを確かめる。

2 件目は `a_reload_after_a_switch_open_ended_on_a_stale_version_keeps_its_position` (ゴール 2)。同じ 2 回の `setDocument` を別々のスクリプトに分け、間で、配られない版の fetch が 404 で返ったことをページの中で確かめてから (`window.fetch` を包んで状態を記録し、`until_eval` で待つ) 再読み込みを送る。ホストに保存された `pdf_view` が (4 ページ目, 倍率 1.5) であることを確かめる。最初の版は固定の 500 ms 待ちだったが、テストのスレッドが止まっている間はホストが fetch に答えられず、狙った順番にならないことを品質レビューが見つけたため、404 を待つ形に直した。

修正前の出力 (Windows):

```
test a_reload_that_replaces_a_switch_open_in_flight_keeps_its_position ... FAILED
test a_reload_after_a_switch_open_ended_on_a_stale_version_keeps_its_position ... FAILED
panicked at crates\noriba-gui\tests\viewer_pdf_windows.rs:443:5:
assertion `left == right` failed: the reload opens where the replaced open was going to
  left: (1, None)
 right: (4, Some(1.5))
panicked at crates\noriba-gui\tests\viewer_pdf_windows.rs:494:5:
assertion `left == right` failed: the reload opens where the open that ended on a stale version was going to
  left: (1, None)
 right: (4, Some(1.5))
test result: FAILED. 0 passed; 2 failed; 0 ignored; 0 measured; 20 filtered out
```

修正の候補を手元で当てると、この 2 件を含む `viewer_pdf_windows` の 22 件がすべて通った (候補は元に戻してある)。

### QA マニフェスト

`docs/qa/viewer.toml` に新しい行 (次の空き番号、`VIEW-086` の見込み) を足す。`os = ["windows"]`、`kind = "auto"`、`introduced = "v1.0.1"` (仮)。

### この機械で検証できない OS

macOS。修正は両 OS が共有するページのスクリプトにあるが、テストは Windows の WebView2 のバイナリにだけ足す。fetch 自体が失敗する出口 (`TypeError`) で位置を残す動作は macOS だけの経路で、どのテストも通らない。macOS は `cargo check-mac` で型を確かめ、ピアがいればワークスペースのテストを macOS で走らせる。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| 競合をページの入口で再現する (1 つのスクリプトタスクで `setDocument` を 2 回、1 回目はホストが配らない版)。実際の「切り替え中のファイル変更」は使わない | 実際の並びはタイミング次第で、たまにしか失敗しない。どちらも同じ引数・同じ順番で `open()` に入る | ホストの送信順だけにある不具合は見逃す |
| 置き換えられた open が「版が古い」で終わったときは引き継ぐ位置を残し、`pdf-error`・文書の表示・PDF モードを出るときに消す | 「版が古い」は同じ競合の順番違い (古い版の fetch が再読み込みの送信より先に断られる)。open のエラーは Issue の範囲外 | ファイル変更の競合でない「版が古い」の後の再読み込みも引き継いだ位置で開く。その位置はホストが保存している位置と同じ (同じターミナルで別のファイルを開いた送信が `null` で届く経路があれば、その位置は前のファイルのもの。表示中の文書がある場合の今の動作と同じ) |
| テストは Windows の WebView のバイナリにだけ足し、`tests/macos_events` に対のテストを足さない | 修正は共有のスクリプトにあり、この機械では macOS のテストを走らせられない | WKWebView だけの違いはテストで捕まらない |
| `viewer.js` の `setPdfDocument` の import 中の経路は直さない | Issue の根拠と対策案は進行中の `open()` を指している。その時間はページの一生で 1 回だけで、毎回失敗するテストが書けない | その短い時間に来た再読み込みは、今までどおり 1 ページ目・幅合わせで開く |
