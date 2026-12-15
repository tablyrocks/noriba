# 設計仕様書: noriba-cli terminal peek（同じプロジェクトの別ターミナルの画面を読む）

- **Issue**: #383: Terminal: let noriba-cli terminal peek print the screen of another terminal in the same project
- **ステータス**: 承認済み
- **日付**: 2026-12-15
- **作成者**: Claude (Opus 5.5) & Yoichiro
- **対象エリア**: area:terminal, area:app, security

## 1. 背景と課題

noriba のターミナルで動くプログラムは、別のターミナルに何が表示されているかを知る手段がない。SDD スキルの controller は `noriba-cli terminal open` で worker / reviewer のタブを開くが、その後に見えるのはメッセージと handoff ファイルだけである。サブエージェントが Quota 切れ・クレジット切れ・答えのないプロンプト・アップデートのダイアログで止まると、controller からは「沈黙」にしか見えない。過去の実行では、人がタブを見に行くまで毎回最大 1 時間ほどを失い（Antigravity CLI の Quota 停止、Codex のクレジット停止）、controller は 2 人目のレビュアーを立てて同じ場所で止まらせた。

`noriba-cli terminal peek <TID>` は、ターミナルの今の画面をプレーンテキストで出力する。呼び出し側は、止まったエージェントと長いビルドを見分けられるようになる。

## 2. ゴールと非ゴール

### ゴール

1. `noriba-cli terminal peek <TID> [--lines <N>]` が、対象ターミナルのライブ画面の最後の N 行をプレーンテキストで 1 行ずつ出力する。
2. 読むのはライブの画面（シェルが「画面にある」と思っている行）であり、ユーザーがスクロールバックで見ている位置には左右されない。
3. 読めるのはこの PC の、呼び出し元と同じプロジェクトのターミナルだけ（`terminal open` / `close` と同じ範囲）。
4. `--no-screen` で開かれた / join したターミナルは断る。`--no-screen` は join の印なので、`terminal open --no-screen` を `--role` なしで使うのは usage error（exit 2）にする（今は黙って無視されていて、守られない約束になっている。ブレインストーミングで決定）。
5. 読むだけで、何の跡も残さない（入力・フォーカス・スクロール・待ちの既読・ログ・`workspace.toml` に変化なし）。
6. `--help`、ユーザーガイド、invariants（§17 CLI Terminal Lifecycle）、QA マニフェストが新しいコマンドを扱う。

### 非ゴール

- 他の PC のターミナルを読むこと（画面は `Wants` で表示中の間しかこの PC に届かないので、別の設計が要る）。
- スクロールバック（履歴）を読むこと。
- 色・属性・カーソル位置の出力。
- 画面の変化を待つ / 追い続ける（`--follow` や `--wait-change`）。
- SDD スキルの watchdog で `peek` を使うこと（#382 の範囲）。

## 3. アーキテクチャとアプローチ検討

### 案 1（推奨）: noriba-terminal にテキスト化の純粋関数、GUI に専用の IPC ハンドラ

- `noriba-terminal` の `Terminal` に、ライブ画面の末尾をテキストで返す純粋関数を足す。既存の `live_rows()`（スクロール位置に関係なくライブの行）と `extract_row_slice`（書記素クラスタをまとめ、全角の右半分を飛ばす）を使う。
- `noriba-viewer::protocol::IpcRequest` に `TerminalPeek` を末尾に足す（ADR 0025）。
- GUI 側は新しいファイル `app/terminal_peek.rs` に `&self` のハンドラを置く。`&self` なので、ハンドラが App の状態を変えないことをコンパイラが保証する。
- 応答は既存の `IpcResponse::ok_with_data(text)`。CLI は `data` をそのまま標準出力に書く。

**良い点**: テキスト化が pure Rust でテストしやすい（全角・クラスタ・末尾の空白・空行の扱いを noriba-terminal の単体テストで固定できる）。プロトコルの追加は 1 variant だけ。`&self` で「跡を残さない」を型で守れる。
**悪い点**: noriba-terminal に GUI 向けの小さな API が 1 つ増える。

### 案 2: ミラーの `snapshot_of` を流用して GUI 側でテキスト化

- 既存の `mirror_publish::snapshot_of` で `ScreenSnapshot` を作り、その行をテキストにする。

**悪い点**: `snapshot_of` はスクロール中だと「見えている行」を取る（ミラーの目的に合わせた仕様）ので、ゴール 2 に反する。属性ごと全行を複製するのも無駄。ミラーの仕様変更が peek に波及する。**却下**。

### 案 3: 行データを CLI に送り、CLI 側でテキスト化

- IPC で `Row`（セルと属性）を送り、`noriba-cli` がテキストにする。

**悪い点**: IPC に端末の内部表現が乗り、プロトコルの面が大きくなる。応答も大きい。色や属性を出さないのに送る意味がない。**却下**。

**推奨は案 1。**

## 4. セキュリティ影響度判定

**Security Review: Required (Areas: ローカル IPC（Named Pipe / Unix Domain Socket）、ターミナル画面内容の読み出し、`--no-screen` の約束)**

これは「ターミナルの中身をプロセスの外へ出す」最初のローカル IPC 操作である。画面にはパスワードのプロンプトやトークンが映っていることがある。

| 観点 | 判定 | 方針 |
|---|---|---|
| 信頼の前提 | プロジェクトの範囲は礼儀の境界 | ADR 0017 のとおり、同じユーザーのプロセスはどの `NORIBA_TERMINAL_ID` でも名乗れる。プロジェクトで絞るのは誤操作と偶然の覗き見を防ぐためで、同じユーザーの悪意あるプロセスへの防御ではない（それは OS のユーザー境界の仕事）。ADR 0041 にもそう書く |
| 経路 | ローカル IPC のみ | ADR 0017 の per-instance・同一ユーザーのみのエンドポイント。メッセージングのバスとミラーには `TerminalPeek` に当たるフレームを作らない |
| 範囲 | 呼び出し元のプロジェクトだけ | `tid_and_project_of` で呼び出し元の `NORIBA_TERMINAL_ID` からプロジェクトを決め、`resolve_target_terminal` でそのプロジェクトの中だけを探す |
| 存在の秘匿 | 他プロジェクトの ID・存在しない ID・リモートのターミナルは区別しない | どれも `terminal close` と同じ `terminal not found: <TID>` |
| `--no-screen` | 断る | messaging ホストの join 表（`share_screen == false`）または保存された join（`TerminalSpec.messaging.share_screen == false`）のどちらかが no-screen なら `terminal does not share its screen: <TID>`。同じプロジェクト内なので存在を明かしても漏れにはならない |
| 出力の安全性 | 制御文字と見えない書式文字を出さない | C0 / ESC / DEL はパーサが Execute に回すのでセルに入らないが、**C1（U+0080〜U+009F）は UTF-8 で届くとセルに入る**（`parser.rs:112` → `print_cluster`）。GUI 側で `char::is_control`（C0・DEL・C1）と `noriba_viewer::link::is_hidden_format_char`（bidi 制御・ゼロ幅など、#42 と同じ一覧）に当たる文字を落とす。呼び出し元のターミナルに 8 ビットの制御を流さず、読み手（エージェント）を bidi で騙させない。ZWJ も落ちるので、ZWJ でつないだ絵文字は部品に分かれて出る（読めれば十分なので許容） |
| ログ | 中身を残さない | 画面テキストは `log` に一切出さない。失敗の理由も ID と理由の種別だけ |
| 状態変化 | なし | ハンドラは `&self` で、App の状態を変えない（`&self` でも配信の enqueue やウィンドウ操作はできるので、「副作用ゼロを型が保証」ではなく「状態を変える呼び出しをしない」をレビューで確かめる）。入力・フォーカス・スクロール・`Attention` の既読・`mark_dirty` に触れない |

**監査基準（Gate 2 で確認）**:
1. `TerminalPeek` を扱うのはローカル IPC の振り分け（`serve_pending_request` → `dispatch_ipc_request`）だけで、messaging / mirror のコードから到達できない。
2. 他プロジェクトのターミナル ID・リモートの ID・未知の ID に対する応答が文字列として同一。
3. `--no-screen` の判定が join 表と保存された join の両方を見る。`terminal open --no-screen` は `--role` なしでは通らない。
4. 画面テキストがログに出る経路がない。
5. 出力に C0 / DEL / C1 / `is_hidden_format_char` の文字が含まれない。
6. `answer_terminal_peek` が状態を変える関数を呼ばない。

## 5. 詳細設計

### 5.1 CLI（`noriba-cli`）

```
noriba-cli terminal peek <TID> [--lines <N>]
noriba-cli term peek <TID> [--lines <N>]
```

- `<TID>`: `terminal close` と同じく、完全な UUID または 8 文字以上の前置。前置が複数に当たれば `ambiguous terminal prefix '<TID>' (matches N terminals)`。
- `--lines <N>`: 1 以上の整数。省略時は画面の高さ。画面の高さを超える値は画面の高さに丸める（エラーにしない：呼び出し元は相手の画面サイズを知らない）。CLI は `u64` で解析して `u16::MAX` に丸めてから送るので、どんなに大きい値でも usage error にはならない。0・負数・数でない値は usage error。
- 出力: 行ごとに `\n` で終わるテキスト。何も表示されていない画面は 0 行（空の出力）で exit 0。既存の応答表示（`main.rs` の `format!("{}\n", data)`）は末尾に `\n` を足すので、peek は `data` をそのまま書く専用の分岐を持つ。
- 終了コード（`terminal open` と同じ）: 0 = 出力した、1 = 断られた / 応答なし（noriba が動いていない・古い noriba が op を知らない場合を含む）、2 = usage error（noriba のターミナルの外で動かした場合も、既存のとおり 2）。
- 古い noriba は `TerminalPeek` を知らない（`bad request: unknown variant`）ので、既存の仕組み（`terminal_sub` に `"peek"` を足す）で「this noriba does not support `terminal peek` (update noriba)」を出す。
- `--help` は #221 の共有コマンド表（`usage/terminal.rs` の `COMMANDS`）に `peek` を足して生成する。`args/help_tests.rs` の `run_flag` に `(Group::Terminal, "peek")` を足す（`table_and_parser_agree` が表の全行を歩くため）。
- 対象は呼び出し元自身でもよい（自分の画面を読んでも害はない）。
- あわせて `terminal open --no-screen` を `--role` なしで使ったら usage error（exit 2、`--no-screen needs --role`）にする（§2 ゴール 4）。`usage/terminal.rs` の `open` の説明も直す。

`Cli::TerminalPeek { target_id: String, lines: Option<u16> }` を `args.rs` に足し、`IpcRequest::TerminalPeek` に変換する（`main.rs` の網羅的な `request` の match と `terminal_sub` の match）。

### 5.2 プロトコル（`noriba-viewer::protocol`）

```rust
// appended last (ADR 0025)
TerminalPeek {
    terminal: String,          // caller's NORIBA_TERMINAL_ID
    target_id: String,         // full UUID or 8+ char prefix
    #[serde(default, skip_serializing_if = "Option::is_none")]
    lines: Option<u16>,
},
```

ワイヤ上の op 名は `"terminalpeek"`（`tag = "op", rename_all = "lowercase"`）。`protocol/tests.rs` の網羅的なテスト `no_ipc_request_changes_a_projects_passcode_or_name` に `TerminalPeek` を `NoCredential` として足す。

応答は既存の `IpcResponse`（`ok` + `data: Some(text)` / `error`）。画面の最大は数百列 × 数百行程度で、応答は 1 行の JSON（`read_line`）なので大きさの問題はない。

### 5.3 テキスト化（`noriba-terminal`）

`Terminal` に次を足す（ファイルは `terminal/mod.rs` が大きければ `terminal/peek.rs` などの新しいファイル）:

```rust
/// The last `lines` rows of the live screen as text, one String per row,
/// counted after the blank rows at the bottom are dropped. Reads the live rows
/// (not the user's scroll position); a wide glyph and a grapheme cluster print
/// once; trailing spaces are trimmed. Characters are returned as stored.
pub fn live_text_tail(&self, lines: u16) -> Vec<String>
```

`terminal/mod.rs` は 855 行なので、新しいファイル `terminal/peek.rs` に置く（`pub(super)` の `ops::extract_row_slice` は `terminal` モジュールの子から呼べる）。画面の大きさはセッションではなく端末自身の `viewport_rows()` / `cols()` を使う。

規則（ブレインストーミングで決定）:

1. ライブ画面の各行を `extract_row_slice(row, 0, cols - 1)` でテキストにし、末尾の半角スペース（`' '`）を落とす。全角スペース（U+3000）など他の空白は文字として残す。
2. **画面の下に続く空行を先に落とし、残りの最後の N 行を返す**。途中の空行は空文字列として残す（行の位置関係を保つ）。画面がまるごと空なら空の `Vec`。
3. 代替画面（`?1049h`）が有効ならそれを読む（`live_rows` と同じ）。TUI のエージェントの画面がそのまま見える。
4. 折り返し（`row.wrapped`）でできた行もつながず、画面の 1 行を 1 行として出す（Issue の「one row per line」。`--lines` が画面の行を数えるのと揃う）。
5. 文字の消毒はしない（noriba-terminal は noriba-viewer に依存できないため）。消毒は GUI 側（§5.4）。

既知の限界（今回は直さない）:

- 全角文字の右半分に半角文字を上書きすると、左半分の幅 2 が残り、`extract_row_slice` はその半角文字を落とす（選択のコピーと同じ既存の挙動）。
- 同期出力（`?2026`）の途中で peek すると、書きかけの画面が返ることがある。

### 5.4 GUI（`noriba-gui`、新ファイル `app/terminal_peek.rs`）

```rust
impl App {
    pub(crate) fn answer_terminal_peek(&self, terminal: &str, target_id: &str, lines: Option<u16>) -> IpcResponse
}
```

手順:

1. `tid_and_project_of(terminal, &self.state)` で呼び出し元とプロジェクトを決める。なければ `unknown terminal`（`terminal close` と同じ）。
2. `resolve_target_terminal(target_id, project)` で対象を探す（`terminal_ipc.rs` から `pub(super)` にして共有）。見つからなければ `terminal not found: <TID>`。
3. 対象がリモート（`state.is_remote`）なら `terminal not found: <TID>`（念のため。プロジェクトの `terminals` は local だけのはずだが、表示順の型が混ざっても漏らさない）。
4. `--no-screen` の判定（§4）。no-screen なら `terminal does not share its screen: <TID>`。
5. `self.sessions.get(&tid)` がなければ `terminal has no screen: <TID>`（セッションのないターミナル。例: 起動に失敗した）。
6. **終了した（dead）ターミナルでもセッションが残っていれば最後の画面を出す**（ブレインストーミングで決定：エージェントが落ちた理由が見える）。ただし正常終了（exit 0）したタブは `reap_exited_sessions` がその場で閉じるので、peek は `terminal not found` になる。最後の画面が読めるのは、失敗して終了したタブと、猶予の間に終了状態が取れなかったタブ（`Dead` のまま残るもの）。
7. `lines` の既定は端末の `viewport_rows()`、上限も同じ。`Some(0)` は CLI で弾くが、UI スレッド側でも `invalid line count` で断る（多重の防御）。
8. `terminal.live_text_tail(n)` の各行から `char::is_control` と `noriba_viewer::link::is_hidden_format_char` に当たる文字を落とし（§4）、消した結果の末尾の半角スペースを落とし直してから、各行末に `\n` を付けて連結し、`ok_with_data` で返す。

振り分け（`TerminalOpen | TerminalClose` と並べて足す）:

- `app/messaging.rs` の `dispatch_ipc_request`: `TerminalPeek` → `IpcStep::Reply(self.answer_terminal_peek(..))`。
- `app/viewer.rs` の `answer_ipc_request`: 同じく `answer_terminal_peek` を呼ぶ。
- `app/messaging.rs` の `answer_messaging_request`: 網羅的な match なので `unreachable!` の腕に足す（足さないとコンパイルが通らない）。
- `answer_terminal_request` には入れない（`&mut self` の関数を通さないため。ワイルドカードがあるので変更は強制されない）。

### 5.5 Win / Mac の差

なし。IPC のエンドポイント（Named Pipe / UDS）は既存のものをそのまま使い、新しい OS API はない。

### 5.6 ファイルの大きさ（#77）

- `app/terminal_ipc.rs` は 840 行なので、peek は新ファイル `app/terminal_peek.rs` に置き、テストもそこに置く（大きくなれば `app/terminal_peek/tests.rs`）。
- `noriba-cli/args.rs`・`main.rs`・`usage/terminal.rs` の行数を実装時に確認し、1,000 行を超えるなら振る舞いを変えずに分ける。

## 6. 検証戦略

### 単体テスト（`noriba-terminal`）

- ASCII の行、末尾の空白が落ちる。全角スペースは残る。
- 全角文字（`こんにちは`）が 1 回ずつ出る。結合文字・絵文字の書記素クラスタが 1 回出る。
- 画面の下の空行が落ち、`lines` はその後の末尾から数える。途中の空行は空文字列で残る。
- 画面が空なら空。`lines` が画面より大きくても全行。
- ユーザーがスクロールバックにいても、ライブの行を返す。
- 代替画面ではその内容を返し、抜けたら主画面を返す。
- 折り返した長い行が、画面の行ごとに別の文字列になる。

### App のテスト（`App::create_test`、`app/terminal_peek.rs`）

- 同じプロジェクトの別ターミナルの画面テキストが返る（完全 ID と 8 文字前置）。
- 他プロジェクトのターミナル・未知の ID・短すぎる前置 → `terminal not found: <TID>`、他プロジェクトと未知で文字列が同じ。
- 曖昧な前置 → `ambiguous terminal prefix`。
- 未知の呼び出し元 → `unknown terminal`。
- `--no-screen` の join（ホストの join 表 / 保存された join のそれぞれ）→ `terminal does not share its screen`。`share_screen: true` の join・join していないターミナルは読める。
- 終了したターミナルでも最後の画面が返る。
- peek の前後で、アクティブなターミナル・フォーカス・スクロール位置・`Attention`（待ちの既読）・dirty フラグが変わらない。
- `lines: Some(0)` → `invalid line count`。
- UTF-8 の C1（`\u{9b}` など）と bidi 制御（U+202E など）を印字したターミナルの peek に、それらの文字が含まれない。
- 呼び出し元自身を peek できる。

### CLI のテスト（`args/tests.rs`、`usage/tests.rs`）

- `terminal peek <TID>`・`term peek <TID> --lines 5` の解析。`--lines 99999999` は `u16::MAX` に丸まる。`--lines 0`・`--lines -1`・`--lines x`・`<TID>` なし → usage error（exit 2）。
- `terminal open --no-screen` を `--role` なしで → usage error。`--role` ありなら通る。
- `--help` の出力に `peek` が出る（共有コマンド表のテスト、`run_flag`）。
- peek の応答の表示が `data` をそのまま書く（末尾の `\n` を足さない、空なら何も書かない）。表示を関数に切り出して単体テストする。

### 結合テスト（`tests/noriba_cli_terminal.rs` の形式）

- `App::handle_ipc_request` に `TerminalPeek` を渡し、画面テキストと断りの文字列を確かめる。このテストは実際の IPC も CLI のプロセスも動かさないので、終了コードは CLI の単体テスト（応答 → 終了コードの対応）で確かめる。

### noriba-gallery の先行検証

不要（UI の変化がない）。

### QA マニフェスト

`docs/qa/session-lifecycle.toml` の `terminal open` / `close` の項目の後に、上記のテストを証拠にした項目を足す（`noriba-qa-manifest` スキル）。主な主張: 同じプロジェクトの画面を読む / 他プロジェクトと未知の ID が区別できない / `--no-screen` を断る / `--role` なしの `--no-screen` は usage error / 跡を残さない / ライブ画面を読む / 全角・空白・空行の規則 / 制御文字と見えない書式文字を出さない。

### 更新する文書（`noriba-doc-sync` で確認）

- `README.md` / `README.ja.md` の CLI の一覧
- `docs/guide/{en,ja}/` の `terminal open` を説明しているページ（messaging.md など）
- `.agents/rules/invariants.md` §17（「Local Only」は今 open / close しか挙げていない）に peek の規則を足す
- `docs/architecture.md` の IPC の図（`terminal open / close → App::answer_terminal_request`）
- ADR 0017 の「The interface kept growing」に ADR 0041 への参照
- `skills/noriba-terminal/SKILL.md` と `skills/README.md`（dotfiles への同期はリリース時）
- SDD スキルの watchdog での利用は #382 の範囲なので触らない

## 7. ADR の要否

**要る: ADR 0041**「`noriba-cli terminal peek` reads a local terminal's live screen as plain text over the local IPC, only inside the caller's project, and refuses a `--no-screen` terminal」

理由: ADR README の「a security model that is hard to change later」に当たる。ローカル IPC がターミナルの中身をプロセスの外へ出すのは初めてで、`--no-screen` の意味が「他の PC に画面を送らない」から「この PC の別のプロセスにも読ませない」に広がり、`--role` なしでは使えなくなる。却下した実在の代替案がある（ミラー / メッセージング経由で他 PC も読む、スクロールバックを含めて読む、`--no-screen` を無視する、`--role` なしの `--no-screen` を記録する、CLI 側でテキスト化する）。ADR には、プロジェクトの範囲が礼儀の境界であること（ADR 0017: 同じユーザーのプロセスはどの ID でも名乗れる）を書く。

関連 ADR: ADR 0017（ローカル IPC）、ADR 0025（プロトコルは足すだけ）、ADR 0003 / 0004（リモート表示と返信）。どれとも矛盾せず、狭めもしない（ADR 0017 の「The interface kept growing」の列挙に足すのは ADR 0041 の参照だけで、後からの変更の注記は不要）。

ADR は仕様の承認後、同じブランチで英語で書き、`docs/adr/README.md` の索引に足す。

## 8. レビューと承認ゲート

- この仕様書は洋一郎さんの明示の承認を得てから commit し、`noriba-plan` に進む。
- Gate 2 のレビューでは §4 の監査基準を確認する。
- ブレインストーミングで決めたこと:
  - 「最後の N 行」は画面の下に続く空行を除いてから数える。
  - 終了したターミナルでもセッションが残っていれば最後の画面を出す（正常終了で閉じたタブは対象外）。
  - `terminal open --no-screen` を `--role` なしで使うのは usage error。
- 事実の裏取り: サブエージェントがコードと照合し、C1 がセルに入ること、網羅的な match 2 か所、CLI の表示の `\n`、正常終了でタブが閉じることを見つけて、この版に反映した。
