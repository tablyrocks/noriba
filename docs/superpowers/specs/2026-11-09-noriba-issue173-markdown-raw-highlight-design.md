# Issue #173: Viewer: Highlight Markdown Syntax in the Raw View — 設計書

- **ステータス**: レビュー待ち (Reviewed with 洋一郎さん)
- **作成者**: Antigravity & 洋一郎さん
- **日付**: 2026-11-09
- **Issue**: [#173](https://github.com/tablyrocks/noriba/issues/173)
- **ブランチ**: `feat/173-highlight-markdown-raw-view`

---

## 1. 目的と背景

noriba の内蔵ファイルビューア（`noriba-viewer`）では、Markdown（`.md`, `.markdown`）ファイルを表示する際に「Preview モード（レンダリング済み HTML）」と「Raw モード（ソーステキスト）」を切り替えることができる。

しかし現状、Preview モード内のコードブロックや Code ドキュメント表示（`.rs`, `.ts` 等）では `highlight.js` による美しいシンタックスハイライトが適用されるのに対し、Markdown の Raw モードでは `viewer.js` がソース行を単なる `span.l` のプレーンテキストとして DOM に挿入している。

同梱済みの `highlight.min.js` にはすでに `markdown` 言語の文法定義（`grmr_markdown`）が含まれており、コードビューアで使われている行分割・ハイライトロジック（`noribaCode.render`）も整備されている。

洋一郎さんが noriba 内蔵ビューアで設計書や仕様書、README などの Markdown ソースを閲覧・確認する際、**Raw 表示でもシンタックスハイライト（見出し、リスト、太字、リンク、コードスパン等）を効かせ、視認性と閲覧体験を大幅に向上させる** ことが本機能の目的である。

---

## 2. ゴールと非ゴール

### ゴール
1. **Raw モードでのシンタックスハイライト**:
   - Markdown ドキュメントの Raw モード表示時に、`highlight.js` の `markdown` 言語文法を用いてソース行をハイライト表示する。
2. **既存機能・DOM 契約の完全維持**:
   - 各行は `<span class="l" data-line="N">` を維持し、行番号表示、行選択、引用コピー（Citation Copying: `file.md:12 "..."`）、行ジャンプ（`goto` / `find`）、および Preview ⇄ Raw 切り替え時のスクロール位置を完全に維持する。
3. **スタイルとガター幅の一致**:
   - `#code` と同様に、動的なガター幅（`--gutter: Nch`）と行のインデント計算を適用し、桁数が増えても行番号とテキストが重ならないようにする。
4. **テーマ対応**:
   - ライトテーマ / ダークテーマの CSS 変数（`--hl-keyword`, `--hl-string`, `--hl-title` 等）に Markdown 固有のトークン（`.hljs-bullet`, `.hljs-quote`, `.hljs-strong`, `.hljs-emphasis`, `.hljs-link`, `.hljs-code`）を適切にマッピングする。
5. **テスト自動化**:
   - `noriba-viewer` の HTML/JS アセットテストおよび `noriba-gui` のビューア統合テストを追加・更新する。

### 非ゴール
- Markdown 以外のプレーンテキスト表示規則の変更。
- 新たな外部ハイライトライブラリの追加（既存の同梱 `highlight.min.js` を利用）。

---

## 3. 主要な設計判断 (Decisions)

| # | 項目 | 決定内容 | 理由 |
|---|---|---|---|
| **D1** | **ハイライト適用エンジン** | 既存の `noribaCode.render(element, raw, 'markdown', true)` を再利用する。 | `code-view.js` にて行をまたぐトークンタグの閉鎖・再開処理 (`splitLines`) やガター幅計算が実績十分に実装されており、二重実装を防止できるため。 |
| **D2** | **CSS スタイルの共通化** | `viewer.css` の `#code` と `#raw` のスタイル（`--gutter`, `span.l`, `span.l::before`）を統一・統合する。 | `#raw` 独自の固定 `width: 3em` や `counter-increment: line` よりも、`#code` の `content: attr(data-line)` および動的ガター計算の方が大容量ファイルでも桁崩れせず安定するため。 |
| **D3** | **Markdown トークンのマッピング** | `.hljs-section`, `.hljs-bullet`, `.hljs-quote`, `.hljs-emphasis`, `.hljs-strong`, `.hljs-link`, `.hljs-code` を既存の配色変数へ割り当てる。 | 新たな CSS 変数を増やさず、既存のテーマパレット（`--hl-*`）と自然に調和させるため。 |
| **D4** | **パフォーマンストレードオフ** | 大規模 Markdown ファイルでも `noribaCode.render` の 1 回の同期処理で完了する。 | Markdown ファイルは上限 10MB（`MAX_FILE_BYTES`）に制限されており、`highlight.js` の markdown 解析は数万行でも数十ミリ秒以内で完了するため。 |

---

## 4. 詳細設計

### 4.1 `crates/noriba-viewer/assets/viewer.js`

`setMarkdownDocument` 内の Raw モード構築処理を `noribaCode.render` 呼び出しに置き換える：

```javascript
// Before:
$('raw').innerHTML = '';
raw.split('\n').forEach((line, i) => { const e = document.createElement('span'); e.className = 'l'; e.dataset.line = i + 1; e.textContent = line; $('raw').appendChild(e); });

// After:
noribaCode.render($('raw'), raw, 'markdown', true);
```

### 4.2 `crates/noriba-viewer/assets/viewer.css`

1. `#raw` のスタイルを `#code` と統合：
```css
#raw, #code {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    tab-size: 4;
    margin: 0;
    background: none;
    padding: 0;
    --gutter: 3ch;
    font-family: var(--mono-font);
    font-size: 1em;
    line-height: 1.5;
}
#raw span.l, #code span.l {
    display: block;
    padding-left: calc(var(--gutter) + 1.5ch);
    text-indent: calc(-1 * (var(--gutter) + 1.5ch));
}
#raw span.l::before, #code span.l::before {
    text-indent: 0;
    content: attr(data-line);
    display: inline-block;
    width: var(--gutter);
    margin-right: 1.5ch;
    text-align: right;
    color: var(--muted);
    user-select: none;
}
```

2. Markdown 向け hljs クラスの追加：
```css
.hljs-bullet, .hljs-quote { color: var(--hl-string); }
.hljs-emphasis { font-style: italic; }
.hljs-strong { font-weight: bold; color: var(--hl-keyword); }
.hljs-link { color: var(--hl-string); text-decoration: underline; }
.hljs-code { font-family: var(--mono-font); color: var(--hl-type); }
```

---

## 5. テスト計画

### 5.1 `noriba-viewer` 単体・アセットテスト
- `markdown` 言語のハイライト結果が `<span class="hljs-*">` を含んでいること。
- 生成された各行が `<span class="l" data-line="N">` を持ち、行番号が 1 起算で連続していること。
- 末尾改行の扱い（`raw.endsWith('\n')`）が Code 表示と同一であること。

### 5.2 `noriba-gui` 統合テスト
- Markdown ファイルを開き、`set_mode(ViewerMode::Raw)` を呼んだ際に `#raw` 内の行要素にハイライトクラスが存在すること。
- Preview ⇄ Raw の切り替えでスクロールや行番号が狂わないこと。

### 5.3 自動化品質ゲート
- `cargo check-win`
- `cargo check-mac`
- `cargo test -p noriba-viewer`
- `cargo test -p noriba-gui`
- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
