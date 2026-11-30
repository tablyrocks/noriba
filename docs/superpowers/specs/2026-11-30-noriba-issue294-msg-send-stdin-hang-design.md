# 設計仕様書: `msg send` が開いたままの stdin パイプで固まらないようにする

- **Issue**: #294: msg: prevent noriba-cli msg send from hanging indefinitely on an open non-TTY stdin pipe
- **ステータス**: 承認済み (2026-11-30)
- **日付**: 2026-11-30
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:messaging（`noriba-cli msg send` の stdin の読み方。IPC とメッセージの配信は変えない）
- **ブランチ**: `feature/issue-294-msg-send-stdin-hang`

## 1. 背景と課題

- `noriba-cli msg send` は、メッセージの引数 `<MSG>` がないとき stdin から本文を読む。stdin が端末（TTY）ならすぐ使い方のエラーを返すが、TTY でなければ `read_to_string` で **EOF が来るまで無期限に待つ**（`crates/noriba-gui/src/bin/noriba-cli/main.rs:181-191`）。
- シェルから普通に起動すると、stdin は端末か、すぐ閉じるパイプか、`/dev/null` なので問題にならない。ところが、対話入力（`send_input`）を持つエージェント実行環境（Antigravity CLI など）は、**書き込み側を開いたままのパイプ**を stdin に付ける。このパイプは TTY ではなく、データも EOF も来ない。
- その環境で `<MSG>` のない `msg send` を実行すると、出力もエラーもなく止まり続ける。エージェントは原因が分からないまま待つ。
- `<MSG>` が抜ける経路は 2 つある。
  1. 本当に書き忘れた（`noriba-cli msg send --role mac`）。
  2. **宛先を書き忘れた**（`noriba-cli msg send "hello"`）。`--role` / `--all` がないと最初の位置引数は宛先 `<ID>` になるので（`args.rs:296-306`）、`"hello"` が宛先、本文なし、と解釈される。エージェントが踏みやすいのはこちら。
- stdin を読む場所は CLI 全体でこの 1 か所だけ（`stdin` を全ソースで検索して確認）。`msg list` などほかのコマンドは stdin に触らない。送信後の IPC の往復（`round_trip_retrying`、`main.rs:251`）には既にタイムアウトがある。

### 1.1 読み取りスレッドを残したまま終了できることの確認（実測、2026-11-30、Windows）

§3 の案 1 は、stdin を読むスレッドがブロックしたままプロセスを終了する。Windows でこれが素直に終わるかを、使い捨てのプログラム（待ち 1 秒、コミットしていない）で確かめた。

| stdin | 結果 |
|---|---|
| 開いたままのパイプ、データなし（`sleep 6 \|`） | 1.00 秒で打ち切りを判断、プロセスは 1.06 秒で終了（exit 2）。パイプの相手が生きていても待たない |
| `echo hello \|` | 6 バイトを読んで即終了（exit 0） |
| `< file` | 全体を読んで即終了 |
| heredoc | 全体を読んで即終了 |
| `< /dev/null` | 0 バイトで即終了 |
| `(echo a; sleep 3; echo b) \|` | 最初のデータの後は待ち続け、3 秒後に 4 バイトを読んで終了 |

- 打ち切りのとき、ブロック中のスレッドがプロセスの終了を妨げることはなかった。
- macOS は同じ std のコードで動く想定だが、未実測。§6 の結合テストを Gate 1 の macOS 側で走らせて確かめる。

## 2. ゴールと非ゴール

### ゴール

1. `<MSG>` のない `msg send` は、stdin が TTY でないとき、**最初のデータか EOF を 5 秒だけ待つ**。5 秒のあいだに何も届かなければ、stderr に診断を書いて exit 2 で終わる。何も送らない。
2. 最初のデータか EOF が届いた後は、今までどおり EOF まで無期限に読む。データの間が空くパイプ（`(echo a; sleep 10; echo b) |`）は壊さない。
3. `<MSG>` に `-` を書くと、**上限なしで** stdin を EOF まで読む。出力まで 5 秒以上かかる上流（`遅いコマンド | noriba-cli msg send <ID> -`）のための逃げ道。
4. 既存の使い方はそのまま動く：`echo ... | msg send ...`、heredoc、`< file`、引数の `<MSG>`。引数の `<MSG>` があるときは、今までどおり stdin を一切読まない。
5. 診断は、何が宛先と解釈されたかを示す。宛先の書き忘れ（§1 の経路 2）に気付けるようにする。
6. Windows と macOS で同じ動きをする。OS 別のコードと unsafe を足さない。

### 非ゴール

- データを途中まで書いて EOF を送らないパイプへの対処。上限は最初の到着までにだけ掛ける（2026-11-30 に洋一郎さんが選択）。
- 上限の秒数を変えるフラグや設定。5 秒固定とする。
- 暗黙の stdin 読み取りをやめること（`-` を必須にすること）。既存の `echo ... | msg send <ID>` を壊すので採らない。
- 宛先の解釈（最初の位置引数を `<ID>` とする規則）を変えること。
- UTF-8 でない入力の扱いを変えること。今は本文が空になり `the message is empty` で exit 2 になる。この動きは保つ。
- `msg send` 以外のコマンド、IPC のプロトコル、メッセージの配信（#288 の配信キュー）。

## 3. アーキテクチャとアプローチ検討

### 3.1 遅い上流の扱い（仕様）

| 案 | 内容 | 評価 |
|---|---|---|
| **明示の `-` で無期限（採用）** | `<MSG>` なしは上限付き、`-` は上限なし | 既存の使い方を壊さず、遅い上流にも道が残る |
| 上限だけ、逃げ道なし | 遅い上流は使えなくなる | できないことが 1 つ増える |
| 上限を 30〜60 秒にする | 逃げ道を作らない | エージェントがハングに気付くまで長い |
| 暗黙の stdin をやめる | `-` のときだけ読む | 時間に頼らず確実だが、既存の使い方が壊れる |

### 3.2 待ちの実装

| 案 | 内容 | 利点 | 欠点 |
|---|---|---|---|
| **1: 読み取りスレッド + チャネル（採用）** | 別スレッドが stdin を読み、main が `recv_timeout` で最初の到着を待つ | std だけ、unsafe なし。待つか打ち切るかの判断が main の 1 か所。読み手を差し替えて短い時間で単体テストできる | 打ち切りのとき、ブロック中のスレッドを残して終了する（§1.1 で Windows は確認済み） |
| 2: OS の待機 API | Windows は `PeekNamedPipe`、macOS は `poll(2)` | スレッドが要らない | CLI に OS 別のコードと unsafe が入る。ハンドルの種類（ファイル / パイプ / NUL）ごとの検証が増える |
| 3: 見張りスレッド | main は今までどおり読み、別スレッドが 5 秒後に `process::exit(2)` | 変更が最小 | 終了の判断が main の外にあり、単体テストしにくい |

**推奨と決定：仕様は「明示の `-` で無期限」、実装は案 1**（2026-11-30、洋一郎さんが選択）。上限は 5 秒、範囲は最初のデータか EOF まで。

## 4. セキュリティ影響度判定

**Security Review: Not Required**

- IPC（Named Pipe / Unix ドメインソケット）の接続、権限、プロトコルは変えない。
- シェルの起動、引数の受け渡し、環境変数は変えない。
- 暗号、鍵、nonce に触れない。
- WebView、ファイルパスの解決、OSC の処理に触れない。
- 変わるのは「CLI が自分の stdin をいつまで待つか」だけ。読んだ本文が IPC に渡る経路と、本文の大きさの扱いは今と同じ。

## 5. 詳細設計

### 5.1 引数の解析（`args.rs`）

`Cli::MsgSend` の `message: Option<String>` を、本文の出どころを表す型に替える。

```rust
/// Where the text of `msg send` comes from.
pub enum MessageSource {
    /// Given as an argument: stdin is never read.
    Text(String),
    /// No <MSG>: stdin, waiting a bounded time for the first data or EOF.
    StdinBounded,
    /// <MSG> is `-`: stdin until EOF, however long it takes.
    StdinToEof,
}
```

- 位置引数の本文がない → `StdinBounded`。`-` → `StdinToEof`。それ以外 → `Text`。
- `-` 1 文字は今のトークナイザでも位置引数として通る（`args.rs:226` は 2 文字以上だけをフラグとして見る）。フラグ表（`usage::CommandSpec`）にフラグは足さない。
- `--` の後ろの `-` も `StdinToEof` とする（トークナイザは `--` の前後を区別して残さない）。**「-」1 文字だけの本文を引数で送ることはできなくなる**。必要なら stdin で渡す（`printf -- - | noriba-cli msg send <ID>`）。今 `msg send <ID> -` で「-」を送っている利用は想定しにくいが、挙動の変化として履歴に書く。
- 解析は今までどおり、環境変数にも stdin にも触れない。

### 5.2 stdin の読み取り（新しいモジュール `stdin_message.rs`）

`main.rs` と同じディレクトリ（`crates/noriba-gui/src/bin/noriba-cli/`）に置く。

```rust
/// Nothing arrived on stdin within the wait: no data and no EOF.
pub struct NoInput;

/// Read the whole of `reader`. With `first_wait`, give up when neither data
/// nor EOF arrives within it; after the first arrival the read is unbounded.
pub fn read_all<R: Read + Send + 'static>(
    reader: R,
    first_wait: Option<Duration>,
) -> Result<Vec<u8>, NoInput>
```

- `first_wait` が `None`（`-`）：呼び出したスレッドでそのまま EOF まで読む。スレッドを作らない。
- `first_wait` が `Some`：読み取りスレッドを 1 本作る。スレッドは `read` を繰り返し、**最初の `read` が返った時点**（データ、EOF、エラーのどれでも）で「届いた」とチャネルに送り、EOF まで読んだら全体を送る。
  - main は「届いた」を `recv_timeout(first_wait)` で待つ。時間切れなら `Err(NoInput)`。
  - 「届いた」を受けた後は、全体が来るまで上限なしで `recv` する。
- 読み取りのエラーは、今までどおり EOF と同じに扱う（今は `let _ = read_to_string` で捨てている）。stdin のハンドルがない場合もここに入り、本文が空になって `the message is empty` で exit 2 になる。
- バイト列から本文への変換は `main.rs` 側で行う。UTF-8 でなければ空文字列にする（今の `read_to_string` の失敗と同じ結果）。その後 `message_from_stdin` で末尾の改行を 1 つ落とす。この関数は変えない。
- 上限は定数 `STDIN_FIRST_WAIT: Duration = 5 秒` として `main.rs` に置く。

### 5.3 `main.rs` の流れ

| 本文の出どころ | stdin が TTY | stdin が TTY でない |
|---|---|---|
| `Text` | stdin を読まない | stdin を読まない |
| `StdinBounded` | 今と同じ `missing message text` のエラー（exit 2） | `read_all(stdin, Some(5 秒))`。`NoInput` なら §5.4 の診断で exit 2 |
| `StdinToEof` | 端末から EOF（Ctrl+D / Ctrl+Z）まで読む（`cat` と同じ慣習） | `read_all(stdin, None)` |

- 順序は今と同じ：引数の解析 → ヘルプ / 版 → 環境変数の確認 → stdin → IPC。打ち切りは IPC に接続する前に起きるので、相手には何も届かない。
- 打ち切りのときは `main` から `ExitCode::from(2)` を返す。ブロック中の読み取りスレッドは、プロセスの終了と一緒に消える。

### 5.4 診断の文言

exit 2、stderr。宛先は解釈されたとおりに示す（`<ID> "hello"` / `--role mac` / `--all`）。

```
noriba-cli msg send: no message arrived on stdin within 5 s (target: <ID> "hello")
give the message as an argument, or pass - as <MSG> to wait for stdin to end
```

- 1 行目が何が起きたか、2 行目が直し方。宛先の書き忘れなら、1 行目の `target:` に自分の本文が出るので気付ける。
- 既存の `missing message text`（TTY のとき）と `the message is empty` は変えない。

### 5.5 ヘルプ（`usage/msg.rs`）

- `<MSG>` の説明に、`-` と 5 秒の上限を足す。`--help` の各行は 80 桁に収める（既存の不変条件）。
- 例に `-` を使う形を 1 つ足す（`slow-command | noriba-cli msg send --role mac -`）。
- `usage/tests.rs` の文言の検査を合わせる。

### 5.6 プラットフォーム

- Windows / macOS で同じコード。`std::thread` と `std::sync::mpsc` だけを使う。
- WSL から Windows の `noriba-cli` を呼ぶ場合も stdin はパイプなので、同じ経路を通る。
- `main.rs` は今 340 行ほどで、1,000 行の目安に対して余裕がある。

### 5.7 合わせて直す文書

| 文書 | 内容 |
|---|---|
| `.agents/rules/invariants.md`（noriba-cli Tool Invariants） | 「stdin を読むのは `msg send` に本文の引数がないときだけ」に、`-` と「最初の到着を 5 秒だけ待つ」を足す |
| `docs/guide/en/messaging.md` / `docs/guide/ja/messaging.md` | stdin の説明、`-` の使い方、エラー表に新しい診断 |
| `README.md` / `README.ja.md` | `msg send` の 1 行コメント |
| `skills/noriba-messaging/SKILL.md` | 本文の渡し方の節。`~/.dotfiles/claude/skills/` にも同じ内容をコピーする |
| `docs/history.md` | リリース時に記載（`-` 1 文字の本文の変化を含む） |

## 6. 検証戦略

### 6.1 単体テスト

- `args/tests.rs`：本文なし → `StdinBounded`、`-` → `StdinToEof`、`-- -` → `StdinToEof`、通常の本文 → `Text`。既存の `send_with_a_positional_message_never_needs_stdin` / `send_without_a_message_defers_to_stdin` は新しい型に合わせる（QA マニフェストが参照しているので名前は保つ）。
- `stdin_message.rs`：読み手を差し替えて、短い待ち（数十ミリ秒）で確かめる。
  - 何も返さずブロックし続ける読み手 → `NoInput`。
  - すぐ EOF → 空のバイト列。
  - すぐデータ、その後 EOF → 全体。
  - 最初のデータの後、待ちより長く間を空けて続きを返す読み手 → 全体（上限は最初の到着までだけ）。
  - `first_wait: None` で、待ちより遅く最初のデータを返す読み手 → 全体。

### 6.2 結合テスト（`crates/noriba-gui/tests/noriba_cli.rs`、実バイナリ）

既存の偽 IPC サーバ（`IpcServer`）と `cli()` を使う。子プロセスは、失敗したときも必ず kill する（テストのプロセスを残さない）。

| テスト | stdin | 期待 |
|---|---|---|
| 開いたままのパイプ、本文なし | 書き込み側を持ったまま何も書かない | 5 秒ほどで exit 2、stderr に §5.4 の診断、サーバに要求が届かない |
| 開いたままのパイプ、本文は引数 | 同上 | 待たずに要求が届く（stdin を読まない） |
| データを書いて閉じる、本文なし | `hello\n` | 要求の本文が `hello` |
| データを書いて閉じる、本文は `-` | `hello\n` | 要求の本文が `hello` |
| 開いたままのパイプで `msg list` | 何も書かない | stdin を待たずに応答を出して終わる（Issue の Item 3） |

- 5 秒を実際に待つテストは 1 本だけ。待ちを縮めるテスト専用の環境変数は足さない（本番のコードにテスト用の口を作らない）。
- どのテストも実シェルを起動しないので、ユーザーの履歴や設定に触れない。

### 6.3 QA マニフェスト（`docs/qa/messaging.toml`）

新しい項目を足す（ID は実装時に採番）。

- 本文なしの `msg send` は、開いたままの TTY でない stdin に対して 5 秒で exit 2 と診断を返し、何も送らない。
- 引数の本文は stdin の状態に関係なく使われる（既存の項目に、開いたままのパイプの結合テストを証拠として足す）。
- `-` は上限なしで stdin を読む。
- パイプ / `-` で渡した本文は、今までどおり末尾の改行を 1 つ落として届く。

### 6.4 Gate

- `cargo check-win` / `cargo check-mac`、`cargo test -p noriba-gui`、`cargo xtask qa lint`。
- Gate 1 は両 OS。§1.1 の「スレッドを残して終了」は、macOS では §6.2 の 1 本目のテストが初めての確認になる。
- noriba-gallery での先行検証は不要（UI の変更がない）。

## 7. レビューと承認ゲート

- [x] 洋一郎さんによる spec の承認 (2026-11-30)
- 未決（リリース時に判断）：版番号。`-` という新しい書き方が入るので、規約（vA.B.C）では B を上げる変更にあたる。#5 / #7 / #288 と合わせた未リリース分に含める想定。
