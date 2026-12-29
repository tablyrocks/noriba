# 設計仕様書: `getDocument` が同期的に投げた `TypeError` が握りつぶされ、PDF のエラーが出ない

- **Issue**: [#32: PDF: a synchronous TypeError from getDocument is swallowed and no error is shown](https://github.com/tablyrocks/noriba/issues/32)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-29)
- **日付**: 2026-12-29
- **対象エリア**: area:viewer
- **ブランチ**: `fix/32-pdf-getdocument-typeerror`

## 1. 不具合と原因

### 再現手順

1. PDF をビューアで開く (表示される)。
2. pdf.js の `getDocument` が呼び出しの中で同期的に `TypeError` を投げる状況にする。たとえば `Promise.withResolvers` を持たないエンジン (`getDocument` の最初の文 `new PDFDocumentLoadingTask()` が `Promise.withResolvers()` を呼ぶ)。
3. その PDF を書き換える (リロードが届く)。

期待: 開けなかった理由がビューアのエラーとして出る (`pdf-error`、種別 `open`)。
実際: 何も出ない。ホストの状態は `Ready` のままで、利用者には古い文書が黙って残る。初回の表示でこれが起きると、読み込み中の表示が出たまま何も起きない。

### 根本原因

`crates/noriba-viewer/assets/pdf-view.js` の `open()` の `catch` に次の行がある。

```js
if (e instanceof TypeError && !task) return; // the fetch itself failed (macOS refuse): stale version
```

この行は「`TypeError` で、まだ読み込みタスクがない」を「`fetch` そのものの失敗 = 古い版 (macOS のスキームハンドラが拒否した)」とみなして、`failed()` も `pdf-error` の投稿もせずに戻る。ところが `task` は `lib.getDocument(...)` が**戻ったとき**に初めて代入される。`getDocument` 自身が同期的に投げた `TypeError` も `task` が `null` のままここに届くので、同じ分岐に入って黙って戻る。

`getDocument` の非同期の失敗 (`task.promise` の reject、壊れた PDF など) は `task` が代入済みなので正しく報告される。壊れているのは同期の `TypeError` だけ。

## 2. ゴールと非ゴール

### ゴール

- `getDocument` の呼び出しが同期的に `TypeError` を投げたとき、ほかの開くエラーと同じ経路で報告する: `failed()` を呼び、`pdf-error` (種別 `open`、メッセージは例外の文) を投稿する。リロードなら古い文書は画面に残る (既存の仕様 §3.5 のとおり)。
- `fetch` そのものの失敗 (`fetch()` の `TypeError`、本文の読み取りの `TypeError`) は今までどおり「古い版」として黙って戻る。

### 非ゴール

- `fetch` の失敗のうち古い版ではないもの (本文の読み取りが別の理由で失敗するなど) を見分けて報告すること。Issue が述べているのは `getDocument` 自身のエラーの区別だけ。
- `Promise.withResolvers` のないエンジンへの対応 (polyfill など)。ここでの目的はエラーが見えるようになることで、開けるようにすることではない。
- エラーの文言・見た目の変更。既存のエラー表示をそのまま使う。
- ホスト側 (`on_viewer_pdf_error` など)、`viewer.js`、macOS のテスト (`tests/macos_events`) の変更。
- Issue の出典にあるもう 1 件 (import 失敗後の `unsupported` が差し替え・閉じた後でも投稿される) は別の不具合で、この Issue の対象ではない。

## 3. 直し方

`open()` の `try` の手前にローカル変数 `fetched` (初期値 `false`) を置き、本文を読み終えて世代を確かめた直後、`lib.getDocument(...)` を呼ぶ直前に `true` にする。`catch` の条件を `!task` から `!fetched` に変える。

```js
let task = null, doc = null;
// #32: set once the bytes are here, so a TypeError after that is
// `getDocument`'s own and not the fetch's.
let fetched = false;
try {
  const r = await fetch(u('pdf/' + opts.version));
  if (!r.ok) { done(); return; }
  const data = new Uint8Array(await r.arrayBuffer());
  if (g !== gen) return;
  fetched = true;
  task = lib.getDocument({ ... });
  doc = await task.promise;
} catch (e) {
  if (task) task.destroy().catch(() => {});
  if (g !== gen) return;
  done();
  if (e instanceof TypeError && !fetched) return; // the fetch itself failed (macOS refuse): stale version
  failed();
  post({ kind: 'pdf-error', ... });
  return;
}
```

Issue が挙げている直し方 (「`getDocument` を呼ぶ前に fetch が成功していたことを記録する」) そのもの。変わるのは `fetched` が `true` で `task` が `null` の場合だけ、つまり `getDocument` の呼び出しが同期的に投げた場合だけ。

### 検討して捨てた直し方

- **黙って戻る分岐を消す**: `fetch` の拒否 (古い版) までエラー表示になる。macOS では書き換えのたびにエラーが一瞬出うる。却下。
- **`getDocument` の呼び出しだけを別の `try` で囲む**: 同じ結果になるが、エラー処理 (`done()`、`failed()`、`post`) が 2 か所に分かれる。フラグ 1 つのほうが差分が小さい。
- **例外のメッセージで見分ける**: エンジンごとに文が違い、当てにならない。

## 4. セキュリティ影響度判定

Security Review: Required (Areas: viewer page script pdf-view.js)

ビューアのページスクリプトの変更なので、`.agents/rules/process.md` の Security Review Focus (invariants §7 ファイルビューア) に当たる。迷う場合は Required とする決まりに従う。確認する点:

1. 新しい状態は `open()` のローカルな真偽値 1 つだけ。ページに入る新しい入力はない。
2. 新しく投稿されうる `pdf-error` は既存の種別 `open` で、メッセージはページ自身の例外の文 (`String(e.message)`)。既存の開くエラーと同じ経路・同じ形で、ホストは今までどおり版が一致するものだけを受け取る。新しいメッセージ種別、IPC、ファイルパスはない。
3. ナビゲーション、取得する URL、`fetch` の呼び方は変わらない。古い版を拒否された `fetch` が黙って戻る動作も変わらない。

## 5. 検証

### 失敗するテスト (直す前)

`crates/noriba-gui/tests/viewer_pdf_windows.rs` の `a_type_error_thrown_by_get_document_is_reported`。実物の WebView2 で 2 ページの PDF を開き、ページの中で `Promise.withResolvers` を `TypeError` を投げる関数に差し替えてから、ファイルを 3 ページの正しい PDF に書き換える。リロードの `fetch` が 200 で戻ったのを待ち、ホストの状態がエラーになってその文が `no withResolvers` であること、古い 2 ページが残っていることを確かめる。

```
test a_type_error_from_the_fetch_itself_stays_quiet ... ok
test a_type_error_thrown_by_get_document_is_reported ... FAILED
panicked at crates\noriba-gui\tests\viewer_pdf_windows.rs:223:5:
assertion `left == right` failed: the error from getDocument reaches the host as the error status
  left: None
 right: Some("no withResolvers")
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 20 filtered out
```

### 追加するテスト

- `a_type_error_thrown_by_get_document_is_reported` (上記、直す前は失敗)。
- `a_type_error_from_the_fetch_itself_stays_quiet`: `fetch` 自体が `TypeError` を投げたとき (macOS が古い版を拒否する形) はエラーが出ず、古い文書が残る。直す前も後も通る守りのテスト。黙って戻る分岐を消すだけの「直しすぎ」を落とす。

直し方の候補を当てた状態で `viewer_pdf_windows` の 22 件がすべて通ることを確認済み。

### QA マニフェスト

`docs/qa/viewer.toml` に `VIEW-087` を追加する (`os = ["windows"]`、`kind = "auto"`、上の 2 テスト)。

### この機械で検証できない OS

macOS。修正は両 OS 共通のページスクリプトにあるが、追加するテストは Windows の WebView2 のバイナリだけ。macOS ではワークスペースのテストをピアに回してもらうが、新しい経路を通るテストは macOS にはない。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| `getDocument` を投げさせる方法として、ページの `Promise.withResolvers` を差し替える | pdf.js のモジュール名前空間はテストから書き換えられない。`Promise.withResolvers` のないエンジンは、この `TypeError` が実際に起きる形でもある | `getDocument` の後ろの文から投げられる `TypeError` は別には試していない (同じ `catch` に届く) |
| フラグは本文を読み終えた後 (`getDocument` の直前) に立てる。`fetch()` や本文の読み取りの `TypeError` は今までどおり黙って戻る | Issue が求めているのは `getDocument` 自身のエラーの区別だけ。古い版の経路がエラーを出し始めてはいけない | 本文の読み取りが古い版以外の理由で失敗した場合は、今と同じく何も出ない |
| テストは Windows の WebView バイナリだけに足す。`tests/macos_events` に対のテストは足さない | 修正は共通のページスクリプトにあり、この機械では macOS のテストを実行できない | WKWebView だけの違いはテストで捕まらない |
| 守りのテスト `a_type_error_from_the_fetch_itself_stays_quiet` を足す | 赤いテストの確認で、黙って戻る分岐を消すだけでも赤いテストが通ると指摘された | テストファイルが 30 行ほど増える (889 行。PR #457 も入ると 980 行前後) |
| QA の行は新しい `VIEW-087` にし、ファイルの末尾ではなく `VIEW-044` の項目の直後に置く | `VIEW-086` と末尾の位置は、レビュー待ちの PR #457 が使っている。同じ場所に足すとマージで衝突する。lint は id の順序を見ない (`VIEW-028` も欠番) | #457 が入らなければ `VIEW-086` が欠番になる。行の並びが id 順でなくなる |
| invariants には文を足さない | 古い動作を書いた文がない。足す場所の候補 (§9 の Document Switching & Reloading) は PR #457 が同じ行を書き換えている | 「`TypeError` を古い版とみなすのは本文を読み終える前だけ」という決まりは、コードのコメントとテストだけが守る |
