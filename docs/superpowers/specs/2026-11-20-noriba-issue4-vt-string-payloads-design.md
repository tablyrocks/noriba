# 設計仕様書: DCS / SOS / PM / APC 文字列の読み捨て

- **Issue**: #4: DCS / SOS / PM / APC string payloads are printed to the screen as plain text
- **ステータス**: 承認済み (2026-11-20)
- **日付**: 2026-11-20
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:terminal（`noriba-terminal` の VT パーサー）
- **ブランチ**: `feature/issue-4-vt-string-payloads`

## 1. 背景と課題

- noriba のターミナルで Claude Code を起動すると、入力欄に `Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA` という文字列が出る。Claude Code が起動時に送る Kitty graphics protocol の対応確認クエリ `ESC _ G i=31,s=1,v=1,a=q,t=d,f=24;AAAA ESC \`（APC 文字列）の中身である。起動のたびに出るので、毎日目に入る。
- 原因は VT パーサー（`crates/noriba-terminal/src/parser.rs`）にある。
  - 文字列を受け取る状態は OSC 用（`OscString` / `OscStringEsc`）しかない。
  - `escape()` が特別に扱うのは `[`（CSI）と `]`（OSC）だけで、`P`（DCS）/ `X`（SOS）/ `^`（PM）/ `_`（APC）は `escape_intermediate()` で「終端バイト 1 つの ESC シーケンス」として終わる。
  - `Terminal::handle_esc`（`terminal/vt/esc.rs`）はこれを "ignored ESC sequence" として捨て、パーサーは Ground に戻る。そのため、ST（`ESC \`）までの中身がすべて普通の文字として表示される。最後の `ESC \` も `ESC` + `\` の ESC シーケンスとして捨てられるので、中身だけが画面に残る。
- 同じ理由で、tmux の passthrough（`ESC P tmux; … ESC \`）、XTGETTCAP（`ESC P + q … ESC \`）、DECRQSS（`ESC P $ q … ESC \`）を送るツールでも画面にゴミが出る。中身に BEL（0x07）が含まれると、`Terminal` はそれをベルとして数えてしまう（注意状態の誤検出につながりうる）。
- パーサーは `noriba-terminal` に 1 つだけで、他のクレートは独自に VT を解析していない（`Parser::new()` の呼び出しは `Terminal::new` だけ）。

## 2. ゴールと非ゴール

### ゴール

1. 7 ビットの `ESC P`（DCS）/ `ESC X`（SOS）/ `ESC ^`（PM）/ `ESC _`（APC）で始まる文字列を、終端まで**何も表示せず、何も実行せずに**読み捨てる。
2. Claude Code 起動時の Kitty graphics クエリで、画面に文字が残らない。カーソルも動かない。
3. 文字列の中身の大きさにかかわらず、メモリを使わない（中身をためない）。Kitty graphics の画像データのように数 MB の文字列が来ても、使うメモリは一定。
4. 文字列が PTY の読み取り単位（`feed` の呼び出し）をまたいでも、正しく読み捨てる。
5. 文字列の中の BEL や他の C0 制御文字は、ベルや改行として扱わない。
6. 既存の CSI / OSC / ESC シーケンスと、プレーンテキストの高速経路（`Terminal::feed` の `is_ground()` 判定）の動きを変えない。

### 非ゴール

- DCS / APC への**応答**（XTGETTCAP、DECRQSS、Kitty graphics の `a=q` への OK / エラー応答など）。Kitty graphics に対応しない端末はクエリに答えないのが仕様どおりの振る舞い（Kitty の仕様は、クエリのあとに DA1 を送り、DA1 の応答が先に返れば非対応と判断する方法を勧めている。Claude Code が実際にどう判断しているかは確かめていない）。応答が必要になったら別の Issue で、読み捨ての状態にバッファを足す形（§3 の案 2）に広げる。
- 中身を `ParserEvent` として `Terminal` に渡すこと（案 2）。
- 8 ビットの C1 制御文字（0x90 DCS、0x98 SOS、0x9E PM、0x9F APC、0x9C ST）の解釈。noriba は PTY の出力を UTF-8 として扱っており、0x80〜0x9F は UTF-8 の継続バイトと区別できないため、今までどおり解釈しない。
- 既存の OSC の状態の振る舞いの変更（OSC の中の「ESC + `\` 以外」で次のバイトを捨てる今の動き、BEL での終端など）。
- パーサーの `vte` crate への置き換え（§3 の案 3）。
- DA1（`CSI c`）への応答。Windows では conhost が答えている。macOS で Claude Code の起動が遅くなる問題があるなら、別の Issue にする。

## 3. アーキテクチャとアプローチ検討

| 案 | 内容 | 利点 | 欠点 |
|---|---|---|---|
| **1: 読み捨てるだけ（採用）** | `parser.rs` に「文字列を ST まで読み捨てる」状態を 1 組足す。イベントは出さず、中身もためない | 変更が `parser.rs` だけで済み、`ParserEvent` も `Terminal` も変わらない。メモリは一定。壊すリスクが最小 | 将来 XTGETTCAP などに応答するときは、パーサーにもう一度手を入れる |
| 2: イベントとして渡す | 中身を上限付きでためて `ParserEvent::Dcs` / `Apc` を出し、`Terminal` は今は無視 | 応答を足すときに `Terminal` 側だけで済む | 使わないコードとテストが増える（YAGNI）。応答の形が決まる前に型を決めることになる。大きなペイロードで一時的にメモリを使う |
| 3: `vte` crate へ置き換え | パーサー全体を alacritty の `vte` に置き換える | 実績のある実装で、未対応の列によるゴミをまとめて防げる | `Terminal` のイベント処理を全部書き換える規模で、#4 の範囲を大きく超える。OSC の上限や高速経路の性能を測り直す必要がある |

**推奨と決定：案 1**（2026-11-20、洋一郎さんが選択）。ゴールは Claude Code 起動時のゴミ文字を消すことで、それには読み捨てで十分。応答が必要になる具体的な場面がまだなく、そのときに案 2 へ広げる手直しは小さい（読み捨ての状態にバッファを足すだけ）。

## 4. セキュリティ影響度判定

| 観点 | 該当 |
|---|---|
| Named Pipe / Unix Domain Socket / DACL | なし |
| シェルコマンドの実行、引数、環境変数 | なし |
| 暗号、nonce、鍵（`noriba-messaging`） | なし |
| WebView2 / WKWebView へのファイル公開、外部リソースの読み込み | なし |
| ターミナルのリンクのパス解決、OSC 8 / OSC 7501 の処理 | なし（OSC の状態には触れない） |
| 信頼できない入力の解析 | **あり**：PTY の出力（リモートのサーバーや、`cat` したファイルの中身も含む）を解析する VT パーサーを変える |

**Security Review: Required (Areas: VT parser on untrusted PTY output)**

監査の観点：

1. 文字列の長さに比例してメモリを確保しない（バッファも、長さのカウンタ以外の状態も持たない）。
2. 文字列の中身が、画面、カーソル、ベルの回数、タイトル、通知、OSC 7501 / OSC 133 の状態、PTY への応答のどれにも影響しない。
3. 文字列はいつまでも出力を隠し続けない：ST に加えて、CAN / SUB と、ST 以外の ESC で必ず終わる（§5.2）。CSI や OSC で色を付けるふつうの出力が来れば、そこで文字列は終わり、以降は通常どおり表示される。
4. 既存の OSC の上限（`OSC_BUFFER_CAP`）と、OSC / CSI / ESC の解析結果が変わらない。

## 5. 詳細設計

### 5.1 状態の追加

`parser.rs` の `State` に 2 つ足す。DCS / SOS / PM / APC は読み捨てるだけなので区別しない（ログのために種類だけ覚える）。

```rust
enum State {
    // ...existing states...
    /// Body of a DCS / SOS / PM / APC string: every byte is dropped until ST.
    IgnoreString,
    /// Saw ESC inside an ignored string; `\` completes ST, anything else
    /// starts a new escape sequence.
    IgnoreStringEsc,
}
```

`Parser` には、trace ログ用に「どの文字列か（`P` / `X` / `^` / `_`）」と「読み捨てたバイト数」を持たせる（`u8` と `usize`。バイト数は飽和加算）。中身そのものはためない。

### 5.2 状態遷移

xterm / DEC VT500 の状態遷移（DCS passthrough / SOS-PM-APC string）に合わせる。

| 状態 | 入力 | 動き |
|---|---|---|
| `Escape` | `P` / `X` / `^` / `_`（ESC の直後のバイト、intermediates なし） | `IgnoreString` へ。種類を覚え、バイト数を 0 にする |
| `IgnoreString` | `ESC`（0x1b） | `IgnoreStringEsc` へ |
| `IgnoreString` | CAN（0x18）/ SUB（0x1a） | 文字列を中断して `Ground` へ。何も出さない |
| `IgnoreString` | その他すべて（BEL、他の C0、0x20〜0x7f、0x80〜0xff） | 捨てる。バイト数を数える |
| `IgnoreStringEsc` | `\`（0x5c） | ST。`Ground` へ。何も出さない |
| `IgnoreStringEsc` | その他 | 文字列を中断し、そのバイトを「ESC の直後のバイト」として `escape()` で処理し直す（`ESC [` なら CSI が始まる、`ESC ]` なら OSC が始まる） |

決めたことと理由：

- **BEL では終わらない。** OSC は xterm の慣習で BEL でも終わるが、DCS / SOS / PM / APC は ST だけで終わる（VT500、xterm、alacritty の `vte` も同じ）。tmux の passthrough は DCS の中に BEL で終わる OSC を包んで送るので、BEL で切ると残りがゴミとして出てしまう。Issue #4 の本文の「ST か BEL まで」は、この点で訂正する。
- **ST 以外の ESC で文字列を終わらせる。** VT500 では文字列の中の ESC はどの状態からでも新しいエスケープシーケンスを始める。終端のない文字列（壊れたストリームや、`cat` したバイナリ）が来ても、次の CSI / OSC で表示が戻る。OSC の今の動き（ESC + `\` 以外で、次のバイトも捨てて Ground へ）とはそろえない。OSC は非ゴールで、変えない。
- **CAN / SUB で中断する。** 既存の ESC / CSI の状態と同じ（VT500 の "anywhere" 遷移）。
- **`ESC ( _` のように intermediates のあとに来た `P` / `X` / `^` / `_` は、今までどおり ESC シーケンスの終端バイト**として扱う。文字列が始まるのは ESC の直後だけ。

### 5.3 既存のコードへの影響

- `escape()` に 1 つ分岐を足す。`escape_intermediate()`、CSI、OSC の関数は変えない。
- `advance()` の `match` に 2 つの状態を足す。
- `ParserEvent` は変えない。そのため `Terminal::handle_event`、`terminal/vt/esc.rs`、`FedChange` などは変えない。文字列のあいだはイベントを出さないので、再描画も起きない。
- `is_ground()` は文字列のあいだ `false` を返す。`Terminal::feed` の高速経路は `is_ground()` が `true` のときだけ印字可能なバイトを直接描くので、文字列の中身が高速経路で表示されることはない（今の OSC と同じ）。
- `handle_esc` の doc コメントは「DCS などは ESC シーケンスとして来る」とは書いていないので変えない。
- ログ：文字列を ST で読み終えたとき、または中断したときに `tracing::trace!` で種類（`P` / `X` / `^` / `_`）とバイト数を出す。中身は出さない（ログに秘密が残らないように）。

### 5.4 ファイルの大きさ

`parser.rs` は今 615 行（テストを含む）。状態 2 つ（約 60 行）とテスト（約 150 行）を足して約 830 行で、~1,000 行の目安（#77）に収まる。分割はしない。

### 5.5 プラットフォーム

`noriba-terminal` は純 Rust で、OS 固有のコードはない。Windows（ConPTY）でも macOS（openpty）でも同じコードが動く。Windows でも APC がアプリから noriba まで届いていることは、Issue #4 の症状（中身が表示される）そのものが示している。`cargo check-win` と `cargo check-mac` の両方で確かめる。

### 5.6 ドキュメント

- `.agents/rules/invariants.md` の「1. Terminal / VT」に 1 項目足す：DCS / SOS / PM / APC は ST まで、表示もイベントも出さずに読み捨てる。終わらせるのは ST、CAN / SUB、ST 以外の ESC だけで、BEL では終わらない。中身はためない。
- ユーザー向けのドキュメントへの影響は `noriba-doc-sync` で確かめる（今の見込みではなし）。

## 6. 検証戦略

### 6.1 テスト（TDD）

**パーサーの単体テスト**（`parser.rs` の `tests`）：

1. `ESC _ G … ESC \` のあとの `X` が `Print(b'X')` だけになる（Claude Code の実際のクエリ）。
2. `ESC P` / `ESC X` / `ESC ^` のそれぞれで、中身が捨てられ、後ろの文字だけが出る。
3. 中身の BEL、CR、LF、他の C0、0x7f、0x80〜0xff がイベントにならない。
4. 1 バイトずつ `advance` しても同じ結果になる（`feed` をまたぐ場合の代わり）。
5. CAN / SUB で中断され、後ろの文字が出る。
6. 文字列の中の `ESC [ 3 1 m` が CSI として出る（ST 以外の ESC で文字列が終わり、新しいシーケンスが始まる）。`ESC ] 0 ; t BEL` も OSC として出る。
7. 文字列の中の `ESC ESC \` で文字列が終わり、パーサーが Ground に戻る。
8. `ESC ( _` は今までどおり `Esc { intermediates: [b'('], final_byte: b'_' }` になる。
9. 文字列のあいだ `is_ground()` が `false`、ST のあと `true`。
10. 大きな中身（`OSC_BUFFER_CAP` の数倍）でも後ろの文字が正しく出る（メモリを使わないことは、ためる場所がないことでコード上保証される）。

**`Terminal` の結合テスト**（`crates/noriba-terminal/tests/vt_string_payloads.rs` を新設）：

1. Claude Code のクエリを `feed` したあと、画面の 1 行目が空で、カーソルが (0, 0) のまま。
2. クエリを途中で分けて 2 回以上 `feed` しても同じ（PTY の読み取り単位をまたぐ場合）。
3. DCS の中の BEL で `bell_count` が増えない。
4. 文字列の前後のテキストはふつうに表示される（`ab ESC _ … ESC \ cd` → `abcd`）。

### 6.2 noriba-gallery

画面の部品を変えないので、gallery での先行確認はしない。

### 6.3 QA マニフェスト

`docs/qa/terminal-vt.toml` に `VT-026` を 1 つ足す（`kind = "auto"`、`os = ["windows", "macos"]`、上の結合テストとパーサーの代表的なテストを `tests` に並べる）。タイトルの案：「DCS / SOS / PM / APC strings (e.g. Claude Code's Kitty graphics query at start-up) are consumed up to ST without printing, ringing the bell or moving the cursor; CAN / SUB and any other ESC end them, BEL does not」。

### 6.4 手動確認（任意、ドッグフーディング）

両 OS で noriba から Claude Code を起動し、入力欄に `Gi=31,…` が出ないことを見る。完了条件（Gate 1 + Gate 2）には含めない。

## 7. レビューと承認ゲート

- [x] 洋一郎さんがこの spec を確認し、承認する（2026-11-20）。
- [ ] 承認後、spec をコミットしてから `noriba-plan` で実装計画を書く。
- [ ] 実装後、Gate 2 のコードレビューで §4 の監査の観点を確かめる。
