# 設計仕様書: noriba-cli のサブコマンドごとの --help

- **Issue**: #221: Tooling: answer --help on every noriba-cli subcommand and child command
- **ステータス**: 承認済み (2026-11-14)
- **日付**: 2026-11-14
- **作成者**: Claude (Opus 5.5) & Yoichiro
- **対象エリア**: area:app, area:docs
- **Security Review**: Not Required (§4)

## 1. 背景と課題

noriba のターミナルで動く AI エージェントは、`noriba-cli` の使い方を確かめるために、サブコマンド (`view` / `msg` / `terminal`) やその子コマンド (`view open`、`msg send`、`terminal open` など) に `--help` を付けて実行する。ところが今は、トップレベルの `noriba-cli --help` しか答えない (main 5e0d9b27 で実測)。

| コマンド | 今の結果 |
|---|---|
| `noriba-cli --help` / `-h` | 全体のヘルプ (stdout、終了コード 0) |
| `noriba-cli view --help` | `view: unknown subcommand "--help"` (終了コード 2) |
| `noriba-cli view open --help` | `--help` という名前のファイルとして扱い、`no such file` になる |
| `noriba-cli msg send --help` | `msg send: unknown flag --help` |
| `noriba-cli terminal open --help` | `terminal open: unknown flag --help` |
| `noriba-cli msg` (子コマンドなし) | 全体の USAGE を stderr に出して終了コード 2 |

エージェントは失敗するたびに、全体のヘルプを読み直したり、試行錯誤したりする。そのぶんトークンも時間も無駄になる。

## 2. ゴールと非ゴール

### ゴール

1. **子コマンドのヘルプ**: `noriba-cli <group> <child> --help` (または `-h`) で、その子コマンドだけのヘルプを stdout に出し、終了コード 0 で終わる。中身は次のとおり。
   - 1 行の説明
   - 書き方
   - 引数の説明
   - フラグごとの説明
   - 例を 1〜2 個
   - 終了コード
2. **グループのヘルプ**: `noriba-cli <group> --help` / `-h` で、そのグループの子コマンドの一覧 (1 行の説明付き) を stdout に出し、終了コード 0 で終わる。`term` は `terminal` の別名として同じものを出す。
3. **子コマンドのないグループ**: `noriba-cli <group>` だけのときは、そのグループのヘルプを stderr に出し、終了コード 2 で終わる。これは今の `noriba-cli` (引数なし) と同じ扱い。使い方の誤りなので 2 にする。
4. **noriba に頼らない**: ヘルプは noriba に接続しない。noriba のターミナルの外 (`NORIBA_TERMINAL_ID` が無いところ) でも出る。
5. **`--` のあとは今までどおり**: `--` のあとの `--help` は普通の引数のまま。
   - `msg send <ID> -- --help` は、`--help` という文字列を送る。
   - `terminal open -- cmd --help` は、`--help` をそのままコマンドに渡す。
6. **ヘルプと解析は 1 つの元から作る**: 子コマンドの説明・引数・フラグ・例を 1 つの「コマンド表」に書く。次の 3 つを、すべてこの表から作る。
   - 子コマンドのヘルプ
   - グループのヘルプ
   - 全体の `--help`
   - さらに、解析が受け付けるフラグの一覧もこの表から作る。だから「ヘルプにはあるのに受け付けない」「受け付けるのにヘルプに無い」が起きない。
7. **全体の `--help` は今の一覧を残す**: 全コマンドの書き方と 1 行の説明の一覧は今のまま残し、最後に「詳しくは `noriba-cli <command> <sub> --help`」と書き足す。
8. **文書を直す**: スキル (`noriba-viewer`、`noriba-messaging`、`noriba-terminal`) とガイド (en/ja の `viewer.md`、`messaging.md`) に、`--help` で子コマンドのヘルプが出ることを書く。

### 非ゴール

- `noriba-cli help <group> <child>` や `noriba-cli <group> help <child>` の形 (洋一郎さんの判断: `--help` / `-h` だけ)。
- clap など、引数解析のライブラリへの乗り換え。今のエラー文、引用 (`view open 'a.md:12 "..."'`) の扱い、`--` の扱いは変えない。
- 短縮形 `noriba-cli open` / `close` 自身のヘルプ。`noriba-cli open --help` は、今までどおりファイル名として扱う。
  - 短縮形は引数を 1 つだけ取って、それをそのままパスとして扱う形で、このルールはスキルにも書いてある。
  - 案内は `view open --help` に寄せる。全体の `--help` の一覧では「(shortcut for view open)」と書く。
- `--json` の出力、色付け、ページャー。
- ヘルプの多言語化 (英語のみ。noriba の UI 文言と同じ)。

## 3. アーキテクチャとアプローチ検討

| 案 | 内容 | 評価 |
|---|---|---|
| A. 手書きの文字列 | 子コマンドごとにヘルプの文字列を手で書き、全体の `--help` はそれをつなげる | 変更は一番小さい。けれどフラグを足したときにヘルプを直し忘れうる。照合テストは書けるが、照合する仕組みを別に作ることになる |
| **B. コマンド表から生成 (採用)** | 子コマンドごとの `CommandSpec` (説明・書き方・引数・フラグ・例・終了コード) を静的な表に書く。ヘルプ 3 種類と、`tokenize` に渡すフラグの一覧を、すべてこの表から作る | ずれが構造的に起きない。今の自前の解析 (`tokenize` に値フラグとスイッチの一覧を渡す形) にそのまま乗る。変更は中くらい |
| C. clap に乗り換え | 解析を clap の derive に置き換え、ヘルプを自動で作る | 一番標準的。けれどエラー文、引用の扱い、`--` の扱いが変わり、スキルのエラー表も直す必要がある。依存も増える |

洋一郎さんの判断で **B** にする。

## 4. セキュリティ影響度判定

| 観点 | 該当 | 理由 |
|---|---|---|
| Named Pipe / UDS / DACL | なし | ヘルプは IPC を開かない (ゴール 4)。今の IPC の決まり (現在のユーザー、64 KB、5 s) は変えない |
| シェルの実行・引数・環境変数 | 注意点あり | `terminal open -- <command>...` の引数の渡し方に触れうる。ゴール 5 のとおり、`--` のあとは一切解釈しない。これを回帰テストで固定する |
| 暗号・鍵 | なし | `msg` の実行の流れには触れない |
| WebView・外部のウェブ資源 | なし | |
| リンクのパス解決・OSC | なし | `view open` のパスの解析 (`split_quote` / `parse_location`) は変えない |

→ **Security Review: Not Required**。ただし `--` の扱いは回帰テストで必ず固定する (§6)。

## 5. 詳細設計

### 5.1 データ構造 (`crates/noriba-gui/src/bin/noriba-cli/usage/`)

今の `usage.rs` (66 行、`USAGE` 定数) を、ディレクトリ `usage/` に分ける。

```rust
pub(crate) struct FlagSpec {
    pub name: &'static str,             // "--role"
    pub aliases: &'static [&'static str], // ["--bg", "-b"]
    pub value: Option<&'static str>,    // Some("<ROLE>"), None for a switch
    pub help: &'static str,             // one line
}

pub(crate) struct ArgSpec {
    pub name: &'static str,             // "<ID>"
    pub help: &'static str,
}

pub(crate) struct CommandSpec {
    pub group: Group,                   // View / Msg / Terminal
    pub name: &'static str,             // "send"
    pub summary: &'static str,          // one line, also used by the group and top-level lists
    pub synopsis: &'static [&'static str], // one or more usage lines
    pub args: &'static [ArgSpec],
    pub flags: &'static [FlagSpec],
    pub notes: &'static [&'static str], // extra lines, e.g. the sender header of msg join
    pub usage_notes: &'static [&'static str], // top-level --help only (the child help says it in ARGUMENTS / FLAGS)
    pub examples: &'static [&'static str],
    pub exit: &'static str,             // "0 delivered, 1 not delivered, 2 usage error"
}

pub(crate) static COMMANDS: &[CommandSpec] = &[ /* view.rs, msg.rs, terminal.rs */ ];
pub(crate) fn command(group: Group, name: &str) -> Option<&'static CommandSpec>;
pub(crate) fn render_command(spec: &CommandSpec) -> String;   // child help
pub(crate) fn render_group(group: Group) -> String;           // group help
pub(crate) fn render_usage() -> String;                       // top-level --help
```

ファイル構成 (どれも 1,000 行よりずっと小さく):

- `usage/mod.rs`: 型、`command()`、描画の 3 関数
- `usage/view.rs`、`usage/msg.rs`、`usage/terminal.rs`: 表の中身

`USAGE` 定数は `render_usage()` に置き換える。今 `USAGE` を使っている所 (`main.rs` の `Cli::Help`、引数なし、`parse_view_open` の誤り) は、`render_usage()` か、該当するグループのヘルプに変える。

### 5.2 解析との接続 (`args.rs`)

- `Cli` に `Help(HelpTopic)` を足す。`HelpTopic` は `All` / `Group(Group)` / `Command(Group, &'static str)` の 3 つ。今の `Cli::Help` は `Help(HelpTopic::All)` になる。
- `tokenize` (とその別名つき版) が受け付けるフラグを、表から作るようにする。
  - 値フラグは `value.is_some()` のもの、スイッチは `None` のもの、別名は `aliases`。
  - 今は解析の関数ごとに直接書いている `&["--role", "--desc"]` などの一覧を、すべて表に移す。
- `--help` と `-h` は、すべての子コマンドで受け付ける暗黙のスイッチにする。
  - `tokenize` は左から読み、これを見つけたら、その場で `Help(Command(..))` を返す。だから、`--help` より後ろにあるフラグの誤り (未知のフラグ、値の欠け) より先に返る。`--help` より前に未知のフラグがあれば、今までどおり使い方の誤りになる (`terminal open --bogus --help`)。
  - 「引数が足りない」「組み合わせが悪い」といった、解析のあとの検査より前に判定するので、`msg send --help` が「宛先がない」で落ちることはない。
- `--help` / `-h` が、値フラグの値として取られたとき (例: `--desc -h`) は値のまま。`--` のあとは普通の引数のまま (ゴール 5)。今の `tokenize` の順序 (左から読み、`--` で止まる) がそのまま効く。
- **`view open`**: 今は独自の解析 (`parse_view_open`) で、引数をパスとして扱う。
  - そこで、`--help` か `-h` のちょうど 1 語のときだけヘルプにする。
  - `--help` という名前のファイルは、`view open ./--help` で開ける。今は `view open` に `--` が無く、この点は変えない。
- **グループのヘルプ**: `parse_args` のトップレベルで次のように扱う。
  - `[view|msg|terminal|term, --help|-h, ..]` → `Help(Group)`
  - `[view|msg|terminal|term]` だけ → グループのヘルプを `UsageError` として返す (stderr、終了コード 2)
- 未知の子コマンドのエラー文 (`view: unknown subcommand "x" (open, goto, ...)`) の子コマンド名の一覧も、表から作る。

### 5.3 出力の形

子コマンドのヘルプ (洋一郎さんの承認したプレビューの形):

```
noriba-cli msg send: send a message to other noriba terminals

USAGE:
  noriba-cli msg send (<ID> | --role <ROLE> | --all) [<MSG>]
                     [--wait <SECS>] [--no-enter]

ARGUMENTS:
  <ID>            terminal ID or a unique prefix (8+ chars)
  <MSG>           the message; read from stdin when omitted

FLAGS:
  --role <ROLE>   the first joined terminal of that role
  --all           every joined terminal (waits the whole window)
  --wait <SECS>   discovery wait, 1-3 s (default 2)
  --no-enter      paste without pressing Enter
  -h, --help      show this help

EXAMPLES:
  noriba-cli msg send --role mac "run the tests"
  noriba-cli msg send 4c5ce1f8 < prompt.md

EXIT: 0 delivered, 1 not delivered, 2 usage error
```

- 引数やフラグの無い節は出さない。
- 行の幅は 80 桁以内にする (テストで確かめる)。
- 長い説明は、表の中で手で折り返しておく。描画のときに自動で折り返すことはしない。

グループのヘルプ:

```
noriba-cli msg: cross-machine terminal messaging

COMMANDS:
  join     join the messaging bus (required to receive)
  leave    leave the messaging bus
  status   show this terminal's messaging state
  list     list the joined terminals of the project
  send     send a message to other noriba terminals

Run `noriba-cli msg <command> --help` for the flags of one command.
```

全体の `--help`:

- 今と同じ節立て (File viewer / Terminal management / Cross-machine terminal messaging / General) で、書き方と説明の一覧を表から作る。
- 今の文面が持つ情報 (送り手の見出し、`--raw`、`--no-screen`、`--` の説明など) は、`notes` などに移して残す。
- そのうち、子コマンドのヘルプでは ARGUMENTS / FLAGS の行がすでに言っている文 (`--raw` / `--no-screen`、stdin、引用と `p.<n>`、`--role` で参加、`--` の後はコマンド) は `usage_notes` に置き、全体の `--help` にだけ出す。子コマンドのヘルプに同じ内容を二度書かない (全体レビュー M1、2026-11-14 に洋一郎さんが #221 に含めると決定)。
- 最後に `Run noriba-cli <command> <sub> --help for one command's flags and examples.` を足す。

### 5.4 #169 (PR #218) との関係

このブランチは main (v0.5.38) から切ってある。#169 は次のものを足すが、main にはまだ無い。

- `view open <URL>`
- `view status` / `view close` の `--web` / `--file`
- URL を断るときのエラー

進め方:

1. #218 がマージされるまでは、main にある形だけを表にする。
2. #218 がマージされたら、このブランチに main を取り込む。そのうえで、#169 の解析の変更を表に移し、`--web` / `--file` と `<URL>` の書き方を表に足してから、PR を出す。
3. #218 より先にこちらを出すことはしない。これを計画の最後のタスクの前提条件として書く。

### 5.5 プラットフォーム差

なし。`noriba-cli` は Windows / macOS / WSL で同じコードで、出力も同じ。WSL から呼ばれる Windows の `noriba-cli.exe` でも同じ。

## 6. 検証戦略

- **単体テスト** (`args/tests.rs` と `usage/` のテスト):
  - すべての子コマンドで、`<group> <child> --help` と `-h` が `Help(Command)` を返す。正しいフラグや引数が前後にあっても返す。`--help` より前の未知のフラグは使い方の誤りのまま。
  - `<group> --help` / `-h` が `Help(Group)` を返す (`term` も同じ)。`<group>` だけは、グループのヘルプを持つ `UsageError` になる。
  - `msg send <ID> -- --help` は `--help` という文字列を送る。`terminal open -- cmd --help` はコマンドの引数に `--help` が残る。`--desc -h` の `-h` は値になる。
  - `view open --help` はヘルプになる。`view open ./--help` はパスのまま。`open --help` (短縮形) はパスのまま。
  - **表と解析の一致**: 表の各フラグが、その子コマンドで受け付けられる (値フラグは値を取り、スイッチは値を取らない)。表に無いフラグは「unknown flag」になる。
  - **描画**:
    - 子コマンドのヘルプが、表のすべての引数・フラグ・例を含む。
    - どの行も 80 桁以内。
    - 全体の `--help` が、すべての子コマンドの書き方を含む。今の `usage_mentions_every_view_subcommand` などの既存テストも通る。
  - 今のエラー文 (未知のフラグ、値の欠け、未知の子コマンド) は変わらない。既存の `args/tests.rs` 616 行はそのまま通る。
- **結合テスト**: `noriba-cli` のバイナリを、`NORIBA_TERMINAL_ID` なしで `msg send --help` 付きで起動する。stdout にヘルプが出て、終了コード 0 で終わる。今の「`--help` は stdout が閉じていてもパニックしない」テストと同じ場所に置く。
- **QA マニフェスト**: 新しいテストを `docs/qa/viewer.toml` (`view`)、`docs/qa/messaging.toml` (`msg`)、`terminal` の項目がある manifest に登録する。`cargo xtask qa lint` を通す。
- `cargo check-win` / `cargo check-mac` / clippy `-D warnings` / fmt。
- gallery は対象外 (GUI の変更なし)。

## 7. レビューと承認ゲート

- この仕様書の承認 → 計画 (`noriba-plan`) → 実装 (TDD)。
- タスクごとの spec / quality レビュー → 全体のレビュー → PR。マージは洋一郎さん。
- §5.4 のとおり、PR は #218 がマージされて、それを取り込んだあとに出す。
