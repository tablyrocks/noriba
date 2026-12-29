# 設計仕様書: Enter で固定した PDF の注釈のポップアップが、クリックするまでポインタを受けない

- **Issue**: [#33: PDF: an annotation popup pinned with Enter takes no pointer events until it is clicked](https://github.com/tablyrocks/noriba/issues/33)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-29)
- **日付**: 2026-12-29
- **対象エリア**: area:viewer
- **ブランチ**: `fix/33-pdf-popup-pinned-with-enter`

## 1. 不具合と原因

### 再現手順

1. 注釈 (付箋など) のある PDF をビューアで開く。
2. 注釈にフォーカスを置いて Enter を押す (pdf.js は修飾キーなしの Enter でポップアップの固定を切り替える)。
3. ポップアップは表示され、読める。
4. その中の文字をマウスで選ぼうとする。

期待: クリックで固定したときと同じく、文字を選べる。
実際: 選べない。ポップアップをもう一度クリックするまで、ポインタの操作を受けない。

### 根本原因

ホバーで出るポップアップは、注釈に重なってちらつかないように `pointer-events: none` にしてある (`crates/noriba-viewer/assets/pdfjs/pdf-layers.css` の `.popupAnnotation:not(.noriba-pinned) .popup`)。ポインタを受けるのはクラス `noriba-pinned` が付いたものだけ。

`crates/noriba-viewer/assets/pdf-view.js` の `watchPopups()` は、このクラスを `click` のリスナーでしか付けない。一方 pdf.js は `keydown` でも固定を切り替える (`pdf.mjs` の `PopupElement` の `#keyDown`: alt / shift / ctrl / meta のどれも押されていない Enter で `#toggle()`、固定中の Escape でも `#toggle()`)。Enter で固定すると `#show()` がポップアップを表示するが、`click` は起きないのでクラスが付かず、`pointer-events: none` のままになる。

Escape のほうは壊れていない。pdf.js の Escape は固定を外すだけで、外すとポップアップは隠れる。隠れたポップアップのクラスは、既存の `MutationObserver` が落とす。

## 2. ゴールと非ゴール

### ゴール

- 修飾キーなしの Enter で固定されたポップアップに `noriba-pinned` が付き、ポインタの操作を受ける。Enter で固定が外れたときはクラスも外れる。クリックのときと同じ決まり (クラス = ポップアップが見えているか) を使う。
- pdf.js が無視する Enter (修飾キー付き) では、ホバーで出ているポップアップにクラスを付けない。

### 非ゴール

- トリガーが注釈の section の子要素である注釈 (Line、Square、Circle、Polygon、Ink、FileAttachment、分割されたマークアップ)。これらは Enter が section で押され、section は `.popupTriggerArea` でもその中でもないので、この修正でもクラスが付かない。既存のクリックの経路にも同じ穴があるように見える。Issue が述べているのは「click でしか切り替えない」ことで、トリガーの探し方の変更は別の修正になる。
- 注釈にキーボードでフォーカスを移す手段 (Tab の巡回など) の追加や変更。
- ポップアップの見た目、位置、大きさ。`pdf-layers.css`。
- Escape の扱い (壊れていない)。
- ガイド (`docs/guide/*/viewer.md`) に Enter での固定を書き足すこと。

## 3. 直し方

`watchPopups()` の `click` リスナーの中身をローカル関数 `track` にして、`click` と、新しい `keydown` リスナーの両方から呼ぶ。`keydown` は、`e.key === 'Enter'` で alt / shift / ctrl / meta のどれも押されていないときだけ `track` を呼ぶ (pdf.js の `#keyDown` と同じ条件)。

```js
  const track = (e) => {
    if (st !== s) return;
    const t = e.target instanceof Element ? e.target.closest('.popupTriggerArea, .popupAnnotation') : null;
    if (!t) return;
    const els = t.classList.contains('popupAnnotation') ? [t] : popupsOf(s, t);
    for (const el of els) el.classList.toggle('noriba-pinned', !el.hidden);
  };
  s.viewer.addEventListener('click', track);
  // #33: pdf.js toggles the pin on an Enter with no modifier too. Its
  // Escape only unpins, which hides the popup: the observer drops the class.
  s.viewer.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && !e.altKey && !e.shiftKey && !e.ctrlKey && !e.metaKey) track(e);
  });
```

pdf.js の `keydown` リスナーは注釈の section (と、固定中はポップアップのコンテナ) に付いている。こちらのリスナーは祖先の `s.viewer` にあるので、バブルの順で pdf.js の後に走り、切り替え後の `hidden` を見る。`watchPopups` の説明コメントにも Enter を書き足す。

### 検討して捨てた直し方

- **Escape も `keydown` で扱う**: 「見えていればクラスを付ける」という切り替えを Escape にも当てると、固定していないホバー中のポップアップで Escape を押したとき (pdf.js は何もしない) にクラスが付いてしまう。Escape は既存の observer で足りる。
- **`MutationObserver` で、表示されたらクラスを付ける**: ホバーで出たポップアップにも付いてしまい、ちらつき防止が壊れる。固定かホバーかは `hidden` だけでは区別できない。
- **pdf.js の固定状態を直接読む**: `#pinned` は private フィールドで、外から読めない。

## 4. セキュリティ影響度判定

Security Review: Required (Areas: viewer page script pdf-view.js)

ビューアのページスクリプトの変更なので、`.agents/rules/process.md` の Security Review Focus (invariants §7 ファイルビューア) に当たる。確認する点:

1. 新しいリスナーが読むのはイベントの `key` と修飾キーの 4 つのフラグ、`target` だけ。PDF の中身や注釈の文字列は読まない。ページに入る新しい入力はない。
2. リスナーがするのは、既存の `click` と同じ要素の CSS クラス `noriba-pinned` の切り替えだけ。`preventDefault` / `stopPropagation` は呼ばず、キーをターミナルやホストに渡す経路 (`postMessage`、IPC) には触れない。
3. ナビゲーション、取得する URL、メッセージ種別、ファイルパスは変わらない。

## 5. 検証

### 失敗するテスト (直す前)

`crates/noriba-gui/tests/viewer_pdf_windows.rs` の `a_popup_pinned_with_enter_takes_pointer_events`。実物の WebView2 で注釈付きのテスト PDF を開き、付箋のトリガー要素に `keydown` を送って、「ポップアップが見えているか / `noriba-pinned` があるか / `.popup` の `pointer-events`」を 1 つの文字列で読む。Enter の後は `true true auto`、Escape の後は `false false none`、ホバー (`pointerenter`) の後に Ctrl+Enter を送った後は `true false none` を期待する。

```
test a_popup_pinned_with_enter_takes_pointer_events ... FAILED
panicked at crates\noriba-gui\tests\viewer_pdf_windows.rs:146:5:
assertion `left == right` failed: Enter pins the popup and it takes pointer events
  left: "\"true false none\""
 right: "\"true true auto\""
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 20 filtered out
```

赤いのは 1 つ目の確認 (Enter)。2 つ目 (Escape) と 3 つ目 (Ctrl+Enter) は直す前でも通る守りの確認で、修飾キーを見ない直し方や、Escape でクラスが残る直し方を落とす。

直し方の候補を当てた状態で `viewer_pdf_windows` の 21 件がすべて通ることを確認済み。

### QA マニフェスト

`docs/qa/viewer.toml` に `VIEW-088` を追加する (`os = ["windows"]`、`kind = "auto"`、上のテスト)。

### この機械で検証できない OS

macOS。修正は両 OS 共通のページスクリプトにあるが、追加するテストは Windows の WebView2 のバイナリだけ。macOS ではワークスペースのテストをピアに回してもらうが、新しい経路を通るテストは macOS にはない。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| `keydown` のリスナーは Enter だけを扱い、pdf.js と同じ「修飾キーなし」の条件を使う。Escape は扱わない | pdf.js の Escape は固定を外すだけで、外すとポップアップは隠れ、既存の observer がクラスを落とす。見えているかで切り替える処理を Escape に当てると、ホバー中のポップアップが固定扱いになる | 見つかっていない。テストが Escape と、ホバー中の Ctrl+Enter を確かめている |
| テストは、注釈のトリガー要素に合成した `keydown` を送って pdf.js を動かす。ウィンドウ経由の実際のキー入力は使わない | WebView のテストの土台には、PDF の注釈に届く実キー入力の経路がない。pdf.js のリスナーは送られたイベントを同じように受け取る | pdf.js は Widget / Link / Media 以外の注釈の section に `tabIndex = 0` を付けるので、キーボードの経路は DOM にはある。ただし WebView2 / WKWebView で実際に Tab で注釈にフォーカスできるかは確かめていない |
| テストは Windows の WebView バイナリだけに足す。`tests/macos_events` に対のテストは足さない | 修正は共通のページスクリプトにあり、この機械では macOS のテストを実行できない | WKWebView だけの違いはテストで捕まらない |
| テストは `viewer_pdf_windows.rs` に足す (このブランチでは 859 行) | 新しい WebView のテストバイナリを 1 件のために作ると、土台の補助関数が重複する | レビュー待ちの PR #457 (+89 行) と #458 (+77 行) も入ると約 1,025 行になり、~1,000 行の目安を超える。3 本が入った後に、動作を変えない分割が要る |
| トリガーが section の子要素である注釈は対象にしない | Issue が述べているのは click でしか切り替えないこと。トリガーの探し方はクリックの経路にも同じ穴があるように見え、直すなら別の修正 | そうした注釈では、Enter で固定してもポインタを受けないまま |
| QA の行は新しい `VIEW-088` にし、`VIEW-045` の項目の直後に置く | `VIEW-086` とファイルの末尾は PR #457 が、`VIEW-087` と `VIEW-044` の直後は PR #458 が使っている。lint は id の順序を見ない | #457 / #458 が入らなければ欠番になる。行の並びが id 順でなくなる |
| ガイドと invariants には書き足さない | 古い動作を書いた文がない。ガイドの「クリックすると固定」は今も正しい。Enter での固定を案内に書くかは、キーボードでのフォーカスの届き方を確かめてからの話 | Enter で固定できることは、利用者向けの文書には出ない |
