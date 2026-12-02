# 設計仕様書: メッセージの sanitizer が bidi 制御文字と幅ゼロ文字を通してしまう

- **Issue**: [#42: msg: the content sanitizer keeps bidi and zero-width (Cf) characters, so text can be spoofed](https://github.com/tablyrocks/noriba/issues/42)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-02)
- **日付**: 2026-12-02
- **対象エリア**: area:messaging, security
- **ブランチ**: `fix/42-msg-sanitizer-hidden-format-chars`

## 1. 不具合と原因

**再現手順**: `noriba_gui::messaging::sanitize_content("echo \u{202e}dlrow\u{202c} hi")` を呼ぶと、U+202E (RIGHT-TO-LEFT OVERRIDE) と U+202C を含んだままの文字列が返る。期待する結果は `"echo dlrow hi"`。

**根本原因**: `crates/noriba-gui/src/messaging/sanitize.rs` の `sanitize_content` は、`char::is_control()` が真の文字 (Unicode カテゴリ Cc) と U+0080..U+009F だけを落とす。bidi 制御文字 (U+202A..U+202E、U+2066..U+2069 など) や幅ゼロ文字 (U+200B など) は Cc ではないので、そのまま通る。

**影響する経路**: `sanitize_content` を通った文字列は PTY に貼り付けられる。呼び出し元は次の 3 か所で、`sanitize_content` の後段にこれらの文字を落とす処理はない。

- `crates/noriba-gui/src/app/messaging.rs` (受信したメッセージ本文): 不具合がそのまま届く経路。
- `crates/noriba-gui/src/messaging/remote_input.rs` の `clean_reply_text` (リモート端末への返事): 同じく届く経路。
- `crates/noriba-gui/src/app/list_ops.rs` の `insert_list_row` (サイドバーの一覧の行を打ち込むボタン): 行の `insert` は `noriba-cli list set` の時点で `noriba_viewer::list::check_text` が `has_hidden_format_char` で拒否するので、いまは届かない。この経路では修正は多重防御になるだけ。

パスコードを知っている相手は、これらの文字を使って、貼り付けられたコマンドラインを実際に実行される内容と違って見せられる。

## 2. ゴールと非ゴール

**ゴール**

- `sanitize_content` が、`noriba_viewer::link::is_hidden_format_char` が真になる文字をすべて落とす。
- タブ、改行 (LF)、復帰 (CR)、目に見える非 ASCII の文字は、これまでどおり残す。

**非ゴール**

- Unicode カテゴリ Cf の全文字を落とすこと (6 節の判断 1)。
- `strip_paste_close`、配送キュー、Enter の遅延など、sanitizer 以外のメッセージング処理の変更。
- `is_hidden_format_char` の文字の一覧の変更。
- 送信側 (`noriba-cli msg send`) での検査や警告の追加。
- `msg list` の表のセルの掃除 (`format_peer_table`) の変更。

## 3. 直し方

`sanitize_content` のフィルタに条件を 1 つ足す: `noriba_viewer::link::is_hidden_format_char(c)` が真の文字も落とす。`noriba-gui` はすでに `noriba-viewer` に依存しているので、新しい依存は増えない。関数の doc コメントを新しい動作に合わせて直す。`is_hidden_format_char` の doc コメントは「唯一の定義」の使い手としてリンクの検査と web URL の解析しか挙げていないので、メッセージの sanitizer も使い手として書き足す (述語そのものは変えない)。

`is_hidden_format_char` が名指しする文字: U+061C、U+180E、U+200B..U+200F、U+2028..U+202E、U+2060..U+2064、U+2066..U+2069、U+FEFF、U+FFF9..U+FFFB、U+E0000..U+E007F。

**検討して捨てた直し方**

- *カテゴリ Cf の全文字を落とす*: 標準ライブラリにカテゴリ判定がなく、表を持つ新しい依存か手書きの表が要る。Issue は「少なくとも bidi 制御文字と幅ゼロ文字」でよいとしており、リポジトリにはすでに隠れた文字の唯一の定義 (`is_hidden_format_char`) がある。
- *`sanitize.rs` に独自の文字一覧を書く*: 同じ目的の一覧が 2 つになり、片方だけ更新される恐れがある。
- *呼び出し元 3 か所で個別に落とす*: 落とし忘れる経路が出る。3 経路とも同じ理由 (PTY への貼り付け) で同じ掃除が要る。

## 4. セキュリティ影響度判定

`Security Review: Required (Areas: terminal messaging and remote terminal view)`

根拠: Issue に `security` ラベルがあり、修正は `.agents/rules/invariants.md` §13 (ターミナル間メッセージングとリモート端末の表示) の受信経路に触れる。

- **脅威**: パスコードを知る相手が、bidi 制御文字や幅ゼロ文字で表示を偽装したコマンドラインを送り、受信側の利用者や AI エージェントに実際とは違う内容だと思わせる。
- **修正の効果**: 偽装に使える文字が PTY に届く前に取り除かれる。フィルタは落とす文字を増やすだけで、これまで落としていた文字 (ESC、C0、DEL、C1) はすべて引き続き落とす。
- **残るリスク**: `is_hidden_format_char` の一覧にない Cf 文字 (U+00AD など) は通る。見た目が似た文字 (ホモグリフ) による偽装は対象外。

## 5. 検証

**失敗するテスト**: `crates/noriba-gui/tests/messaging_host.rs` の `sanitize_content_drops_bidi_and_zero_width_format_characters`

直す前の出力 (`cargo test -p noriba-gui --test messaging_host -- sanitize_content`、Windows、main `233745f`):

```
test sanitize_content_drops_bidi_and_zero_width_format_characters ... FAILED

thread 'sanitize_content_drops_bidi_and_zero_width_format_characters' panicked at crates\noriba-gui\tests\messaging_host.rs:580:5:
assertion `left == right` failed
  left: "echo \u{202e}dlrow\u{202c} hi"
 right: "echo dlrow hi"

test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 25 filtered out
```

このテストは、偽装の例 1 件、`is_hidden_format_char` の各範囲から選んだ 20 文字 (それぞれ `a<文字>b` が `ab` になること)、タブ・CR・LF・日本語・記号が残ることを確かめる。

**QA マニフェスト**: `docs/qa/messaging.toml` に新しい行を足し、このテストで証明する (`introduced = "v0.11.1"`、`os = ["windows", "macos"]`、`kind = "auto"`)。

**この機械で検証できない OS**: macOS。テストは OS に依存しない純粋な関数のもの。plan の中では `cargo check-mac` で型検査だけを行う。macOS でのテストの実行は plan の外で、noriba-bugfix-autopilot の Phase 5 が peer (mac ロールの端末) に `verify` を頼んで行う (peer がいない、または答えないときは PR の「Not verified」に書く)。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| 落とす文字は `noriba_viewer::link::is_hidden_format_char` の一覧とし、カテゴリ Cf 全体にはしない | Issue は「少なくとも bidi 制御文字と幅ゼロ文字」でよいとしている。この述語はリポジトリで隠れた文字の唯一の定義で、Cf 全体の表には新しい依存が要る | 一覧にない Cf 文字 (U+00AD ソフトハイフン、アラビア数字記号、U+070F など) は引き続き通る |
| U+200D (ZERO WIDTH JOINER) と U+200C (ZERO WIDTH NON-JOINER) も、ほかの幅ゼロ文字と同じく落とす | これは autopilot が選んだ動作ではなく、Issue が決めている。Issue (メンテナが起票) は直し方として「Cf を落とす、または少なくとも bidi 制御文字と幅ゼロ文字を落とす」を挙げており、U+200C / U+200D は Cf であり幅ゼロ文字でもあるので、どちらの案でも落とす側に入る。リポジトリにも前例がある: サイドバーの一覧は同じ述語で、ZWJ を含む行を `list set` の時点で拒否している (`noriba_viewer::list::check_text`) | ZWJ でつないだ絵文字 (家族や職業の絵文字など) は、ばらばらの絵文字として届く。ペルシア語やインド系の文字の結合の指定が失われる。残したい場合は、述語を分ける別の Issue になる |
| U+2028 / U+2029 (行区切り / 段落区切り、Cf ではない) も落とす | リポジトリの隠れた文字の唯一の一覧 (`is_hidden_format_char`) に含まれており、一覧を 2 つに分けない。Issue の目的 (実行される内容と違って見せない) にも合う | これらを改行として使ったメッセージは、その改行を失う |
| タグ文字 (U+E0000..U+E007F) も落とす | `is_hidden_format_char` に含まれ、割り当て済みのものは Cf なので、Issue の「Cf を落とす」案にも入る | イングランド・スコットランド・ウェールズの旗の絵文字は、ただの黒い旗として届く |
| 修正は `sanitize_content` 1 か所に入れ、3 つの呼び出し元すべてに効かせる (Issue が名指しするのはメッセージの受信だけ) | 3 経路とも同じ関数で同じ目的 (PTY への貼り付け) の掃除をしており、関数の中で直すのが原因に対する最小の修正 | リモート端末への返事でも同じ文字が落ちる。隠れた書式文字だけでできた返事は、掃除の結果が空になり、`clean_reply_text` が `None` を返して貼り付けられずに拒否される (いまは貼り付けられる)。一覧の行を打ち込むボタンは、行が `list set` で検査済みなので、実際の動作は変わらない |
