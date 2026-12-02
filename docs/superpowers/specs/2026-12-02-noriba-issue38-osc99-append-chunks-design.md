# 設計仕様書: OSC 99 の同じ id のチャンクが追記されず上書きされる

- **Issue**: [#38: OSC 99 overwrites a second title / body chunk with the same id instead of appending it](https://github.com/tablyrocks/noriba/issues/38)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-02)
- **日付**: 2026-12-02
- **対象エリア**: area:terminal
- **ブランチ**: `fix/38-osc99-append-chunks`

## 1. 不具合と原因

**再現**: 同じ `i=<id>` の OSC 99 で `p=title` のチャンクを 2 つ (`Build ` と `finished`)、`p=body` のチャンクを 2 つ (`All tests ` と `passed`) 送り、最後のチャンクで完了 (`d` なし) にする。通知のタイトルは `finished`、本文は `passed` になり、前のチャンクが消える。

**根本原因**: `crates/noriba-terminal/src/terminal/vt/osc.rs` の `Terminal::handle_osc_99` が、title / body のチャンクを途中のバッファ `osc99_pending.1` / `.2` に**代入**で入れている。v0.5.2 の spec (`docs/superpowers/specs/2026-10-09-noriba-v0.5.2-os-notifications-design.md` §9) は「同じ `i=<id>` のチャンクをつなぐ。`p=title` のペイロードは `title`、`p=body` (または `p` なし) は `body` に足す」と決めているので、実装がこの仕様と食い違っている。

## 2. ゴールと非ゴール

**ゴール**
- 同じ id の `p=title` のチャンクはタイトルに、`p=body` (または `p` なし) のチャンクは本文に、届いた順に区切りなしで追記する。
- 追記したタイトル / 本文も、今の 1 チャンクと同じく `MAX_TEXT_BYTES` (4096 バイト) で文字の境界で切る。

**非ゴール**
- 「直前の id と同じなら数えない」規則、`p=?` を数えない規則、`e=1` (base64) を捨てる規則、別の id が来たら古いバッファを捨てる規則は変えない。
- id のないチャンクの扱い (毎回バッファを作り直す) は変えない。
- GUI 側の整形 (200 書記素など) と OSC 9 / 777 は変えない。

## 3. 直し方

**採用**: `notify.rs` に、途中のテキスト (`Option<String>`) にチャンクを足して `MAX_TEXT_BYTES` で文字の境界で切る小さな関数を足し、`handle_osc_99` の 2 つの代入をその呼び出しに置き換える。最初のチャンクは今まで通りそのまま入る。上限に達した後のチャンクは捨てられる。

**捨てた直し方**
- 上限なしで追記する: プログラムの出力は信用できない入力なので、`d=0` のチャンクを送り続けるとバッファが際限なく大きくなる。`MAX_TEXT_BYTES` は「タイトル / 本文の最長」と定義されている定数なので、つないだ結果にも当てる。
- 完了時にチャンクのリストをまとめて結合する: 保持するデータ量は同じで、構造が増えるだけ。

## 4. セキュリティ影響度判定

`Security Review: Required (Areas: VT parsing of untrusted program output — the size bound of the OSC 99 pending buffer)`

根拠: 追記するバッファは端末内のプログラムの出力 (信用できない入力) から育つ。上限がないとメモリを使い切れる。上限は `MAX_TEXT_BYTES` で守るが、迷ったときは Required にする規則に従う。

## 5. 検証

**失敗するテスト (直す前)**: `crates/noriba-terminal/src/terminal/tests/notify.rs`

- `osc_99_chunks_of_one_id_are_appended`
  ```
  assertion `left == right` failed
    left: [(Some("finished"), Some("passed"))]
   right: [(Some("Build finished"), Some("All tests passed"))]
  ```
- `osc_99_appended_chunks_are_capped_at_4_kb_on_a_char_boundary` (4095 バイトの本文のあとに `éz` のチャンク: 2 バイトの `é` が 4096 バイトをまたぐので、本文は 4095 バイトのまま)
  ```
  assertion `left == right` failed
    left: Some("éz")
   right: Some("aaaa…a")   (4095 文字)
  ```

既存の OSC 99 のテスト (Claude Code の 3 回送り、id の切り替え、base64、問い合わせ) はそのまま通ること。

**QA マニフェスト**: `docs/qa/os-notify.toml` に新しい行 `OSNOTIFY-015` (`introduced = "v0.11.1"`, 両 OS, auto) を足し、上の 2 つのテストを載せる。

**この機械で検証できない OS**: macOS。`noriba-terminal` は純 Rust で OS による違いはないが、テストの実行は mac のピアに頼む (Phase 5)。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| チャンクは区切りなしでつなぐ | kitty の OSC 99 のチャンクは 1 つのテキストの断片で、v0.5.2 spec も「足す」と書いている | 区切りを期待するエージェントがいれば単語がくっつく (知られているエージェントはない) |
| つないだタイトル / 本文も 4096 バイトで文字の境界で切り、超えた分のチャンクは捨てる | `MAX_TEXT_BYTES` は最長のタイトル / 本文として定義されており、上限なしではバッファが際限なく育つ | 4 KB を超える分割通知は末尾が欠ける (GUI は 200 書記素しか出さない) |
| Security Review を Required にする | 信用できない入力から育つバッファで、迷ったら Required の規則 | レビューの手間が増えるだけ |
