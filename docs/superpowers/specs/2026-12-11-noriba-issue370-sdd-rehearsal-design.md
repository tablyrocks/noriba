# 設計仕様書: SDD のターミナル連携のリハーサル (`noriba-cli demo sdd`)

- **Issue**: #370: Tooling: rehearse the SDD terminal flow (open, send, reply, close) end to end, as a check and as a demo
- **ステータス**: 承認済み (2026-12-11、洋一郎さん)
- **日付**: 2026-12-11
- **作成者**: Claude Code & Yoichiro
- **対象エリア**: area:tooling, area:messaging
- **依存**: なし。既存の CLI 操作 (`terminal open/close`, `msg send/list/status`, `list set`, `view`) の組み合わせだけを使い、配送の経路やエラー文の細部に依存しない。メッセージングの内部を作り替えている #357 の前後どちらの main でも同じに動く

## 1. 背景と課題

`noriba-subagent-driven-development` (以下 SDD スキル) は、noriba の次の機能を一続きで使う。

1. `noriba-cli terminal open --background --role <role> -- <agent>` でタブを開き、TID を受け取る
2. `noriba-cli msg send <TID>` で開いたタブに指示を届ける (コマンド付きで開いたタブは、bracketed paste がオンになり 1 秒出力が止まるまで配送が保留される)
3. エージェントが `noriba-cli msg send <controller>` で返信し、コントローラーの端末に `[noriba msg from <role>@<host> <id>]` のヘッダー付きで届く
4. 開いたままの worker に 2 通目 (修正依頼) を届ける
5. `noriba-cli terminal close <TID>` で閉じ、`msg list` から消える

部品ごとのテストはある (2026-12-11 時点の main 461321a8 で確認)。

| 部品 | テスト | 通らない所 |
|---|---|---|
| `terminal open` / `close` | `tests/noriba_cli_terminal.rs` (ヘッドレス App、fake spawn) | 本物の PTY、シェル経由のコマンド起動 |
| 配送キュー・保留・Enter 遅延 | `app/tests/delivery_gate.rs`, `app/tests/messaging_inject.rs` | 本物のプログラムが 2004 をオンにして読む経路 |
| mDNS + 暗号化 TCP | `tests/messaging_loopback.rs` | GUI の join 状態・TID 指定・閉じたタブの離脱 |
| CLI バイナリ | `tests/noriba_cli_demo.rs` (偽の IPC サーバー) | 本物の GUI |

起動している noriba で全体を一本通す仕組みは無い (xtask は `qa` / `bundle` / `sync-skills` のみ)。つなぎ目の不具合は、本物の SDD を走らせている最中に初めて見つかる。また、この一連の流れは noriba の特徴 (見えるタブ・ターミナル間のメッセージ・配送の保留) をいちばん分かりやすく見せる場面なので、人に見せるデモにも使いたい。

調査で分かった前提 (設計に効くもの):

- 受信側は join 済みでなければならない。送信側は join 不要だが、未 join だとヘッダーの role が `-` になる。join はワークスペースに保存される。
- `terminal open --role` は新しいタブを join させてから返る (auto-enter 付き)。プロジェクトのメッセージングが使えない (パスコードが無いなど) と、noriba のエラー文で失敗する。エラーの種類と文は noriba 側で増えうる。
- 同じ PC の端末どうしの配送が、内部でどの経路を通るか (今の main は mDNS のピア表と暗号化 TCP) は noriba の内部の事情で、変わりうる (#357 がメッセージングを作り替えている)。リハーサルは経路に依存せず、CLI から見える振る舞い (届く、返信できる、閉じたら一覧から消える) だけを確かめる。ネットワークと暗号の経路を確かめるのは、メッセージングのテストの役目。
- `msg send` は 0 が「届けた」で、それ以外は失敗 (今は 1 届かなかった / 2 使い方)。noriba が終了コードを足すことはありうる。`msg list` は `ID` / `ROLE` / `HOST` / `PORT` の表で、表の下に説明の行が足されることはありうる。
- 返信の仕組み (`msg reply`) は無く、ヘッダーの `<id>` (送信元の端末 UUID) に `msg send` する。
- `terminal open` のコマンドは呼び出し元のシェル (既定) で起動される。WSL のタブから開くと WSL の中で動く。

## 2. ゴールと非ゴール

### ゴール

1. **G1 コマンド**: 製品の `noriba-cli` に `noriba-cli demo sdd` を足す。インストールしただけの noriba で動く (cargo もリポジトリも要らない)。
2. **G2 同じ PC の SDD 経路を本物で通す**: 本物の GUI・PTY・シェル・`terminal open/close` の IPC・join と同じ noriba の中の宛先選び・配送キュー (保留と Enter の遅延)・受け手の確かめを通す。コントローラーも worker / reviewer も `--role` 付きで開いた join 済みのタブにする (SDD スキルと同じ構成)。
3. **G3 ミニ SDD の物語**: 次の順で進める (§5.3)。worker を開いてタスク → `READY_FOR_REVIEW` → reviewer 1 を開く → `CHANGES_REQUESTED` → reviewer 1 を閉じる → 開いたままの worker に修正依頼 → `READY_FOR_REVIEW` → reviewer 2 を開く → `PASS` → reviewer 2 と worker を閉じる → 閉じた TID をもう一度閉じると `terminal not found`。
4. **G4 偽エージェント**: worker / reviewer は AI を使わない決定的なプログラム (`noriba-cli` 自身の内部サブコマンド)。費用ゼロ、毎回同じ結果。
5. **G5 ユーザーの端末に触れない**: 呼び出した端末の join 状態・サイドバーリスト・ビューアは変えない。コントローラーは専用タブで動く。
6. **G6 2 つのモード**:
   - 既定 (デモ): タブを前面に出し、段階ごとに間を置き、controller タブのサイドバーリストに進行を、ビューアに解説を出す。偽エージェントは受信・考え中・返信を色付きで表示する。
   - `--check`: タブは `--background`、間を置かず最速で進め、終了コード (0 成功 / 1 失敗 / 2 使い方・前提エラー) と JSON の結果を出す。
7. **G7 後片付けの保証**: 成功・失敗・タイムアウト・Ctrl+C のどれでも、リハーサルが開いたタブを残さない。
8. **G8 表示は英語のみ** (既存の noriba-cli の出力に合わせる)。

### 非ゴール

- 本物の AI エージェントを動かすモード (`--agent claude` など)。将来の拡張。§5.9 で拡張点だけ決める。
- ネットワークと暗号の経路 (発見、ハンドシェイク、暗号化の接続) の確認。同じ PC の配送がそこを通るとは限らないので、保証しない。メッセージングのテストの役目。
- 配送の経路を選ばせる GUI のつまみ (GUI を変えない方針。経路は noriba 内部の事情として扱う)。
- LAN 越し (Windows ⇄ macOS) のモード。ほかの PC との経路を見せる・確かめる手段として、次の Issue の候補。§5.9 で拡張点だけ決める。
- CI での自動実行 (起動している GUI とパスコードが要るため。QA は manual 項目として扱う)。
- パスコードの自動設定。未設定なら案内して終了する。
- 新しい IPC op や GUI 側の変更。既存の `terminal open/close`・`msg send/list`・`list set`・`view open` だけを使う。
- ロケールに合わせた日本語表示。

## 3. アーキテクチャとアプローチ検討

ブレインストーミングで決めたこと (2026-12-11、洋一郎さん):

| 問い | 決定 | 退けた案 |
|---|---|---|
| どこに置くか | 製品の `noriba-cli demo sdd` (B) | `cargo xtask` (インストール版で見せられない) / スキルで Claude が叩く (決定的でなく費用がかかる。B の上に後から載せられる) |
| シナリオ | ミニ SDD の物語 (②) | 1 往復だけ (同時に複数タブ・開いたままのタブへの 2 通目・閉じた直後の open を通らない) |
| コントローラーの居場所 | 専用の controller タブ (案 2) | 呼び出した端末を一時的に join (状態を書き換え、Ctrl+C で戻し損ねるとワークスペースに残る。シェルの行編集とペーストが競合) / 返信をファイルで受ける (返信の配送を通らない) |
| デモの演出 | 進行リスト・ビューアの解説・間を取った進行・偽エージェントの見た目、全部 | — |
| 言語 | 英語のみ | ロケール追従 |
| 何を保証するか | 同じ PC の SDD 経路を CLI から見える振る舞いで確かめる (A)。ネットワークと暗号はメッセージングのテストに任せる | LAN モードを今回に格上げ (2 台と QA が要る。次の Issue に回す) / GUI に経路を選ばせるつまみ (GUI を変えない方針に反する) |
| ほかの Issue との関係 | 依存しない。配送の経路・終了コードの全種類・エラー文・`msg list` の表の下の行を前提にせず、どの main でも同じに動く書き方にする | 作り替え中の #357 のマージ後を前提にする (よその Issue の進み具合に縛られ、前提が変われば仕様も変わる) |

### プロセス構成

```
user's terminal                controller tab (role demo-controller)      worker / reviewer tabs
───────────────                ─────────────────────────────────────      ──────────────────────
noriba-cli demo sdd
  ├ preflight (msg status)
  ├ make run dir (temp)
  ├ terminal open --role demo-controller --close-on-exit
  │     -- <exe> demo controller --run-dir <dir> [--check]
  │                              ├ list set / view open (demo)
  │                              ├ terminal open --role demo-worker ──────▶ <exe> demo agent --kind worker
  │                              ├ msg send <worker TID> ─────────────────▶ paste + Enter
  │                              │◀──────────────── msg send <controller TID> "Status: READY_FOR_REVIEW - demo-1"
  │                              ├ ... reviewer 1 / fix / reviewer 2 ...
  │                              ├ terminal close (each)
  │                              └ write result.json, exit (tab closes)
  └ wait for result.json, print summary / JSON, exit code
```

## 4. セキュリティ影響度判定

**Security Review: Required (Areas: PTY/Shell — tab commands built from the CLI's own path; local files — the run directory in the temp folder; messaging — text delivered from other terminals is parsed by the fake agents and the controller)**

| 観点 | 該当 | 内容と監査基準 |
|---|---|---|
| Named Pipe / UDS / DACL | いいえ | 既存の `noriba-cli` の IPC クライアントをそのまま使う。新しいエンドポイントは作らない |
| シェルコマンド・引数・環境変数 | はい | タブのコマンドは `std::env::current_exe()` の絶対パスと固定の引数 (`demo controller --run-dir <dir>` など) だけ。ユーザー入力を混ぜない。クォートは既存の `synthesize_powershell_command` / `synthesize_posix_command` に任せる。**監査**: パスに空白・`'`・`$` を含む場合 (例 `C:\Users\a b\`) もコマンドが 1 つの引数として届くこと。PowerShell が単一引用符として読む曲線引用符 (U+2018 / U+2019 / U+201A / U+201B、例 `O’Brien`) も同じ扱いで、`powershell_quote_arg` が二重にして守る |
| 暗号・鍵 | いいえ | 暗号・鍵のコードに触れない (`noriba-messaging` に足すのはヘッダーの解析だけ、§5.6)。配送の経路は noriba に任せる |
| WebView へのファイル公開 | 間接的に | 解説の Markdown を run dir に書き、既存の `view open` で開く。**監査**: run dir は推測できない名前 (`noriba-demo-<uuid v4>`) で新規作成し、既にあれば失敗する (シンボリックリンクを辿らない)。書くのは埋め込みの固定テキストだけ |
| リンク・OSC | いいえ | 出力に OSC 8 などは出さない |
| 受信テキストの解析 | はい | 同じプロジェクトの別の端末は role 指定 (`--role demo-worker`) で偽エージェントに送れる。**監査**: 偽エージェントは受信テキストを実行も表示用以外に解釈もせず、決まった形の行 (§5.5) だけを読む。返信先はヘッダーの UUID だが、controller の TID (起動引数で渡す) と一致しないものには返信しない。表示前に制御文字を取り除く。controller も自分が開いた TID からの返信だけを受け付ける |

## 5. 詳細設計

### 5.1 コマンドと引数

| コマンド | 公開 | 用途 |
|---|---|---|
| `noriba-cli demo sdd [--check] [--json] [--timeout <secs>]` | `--help` に載せる | 入口。`--json` は結果の JSON を標準出力に出す (`--check` 以外でも可)。`--timeout` は結果が出るまでの上限で、開始から数える (最後の Enter 待ちには掛からない。既定 120 秒、10〜600) |
| `noriba-cli demo controller --run-dir <dir> --origin <TID> --origin-pid <PID> [--check]` | 載せない (内部) | controller タブの中身。`--origin-pid` は入口 (`demo sdd`) のプロセス ID で、controller が入口の消失を見張るのに使う (§5.2) |
| `noriba-cli demo agent --kind worker\|reviewer --run-dir <dir> --controller <TID> [--check]` | 載せない (内部) | 偽エージェント |

- 使い方の表 (`usage/mod.rs` の `Group`) に `Group::Demo` (`"demo"`、説明 `rehearse noriba's multi-terminal agent workflow`) を足す。内部の 2 つは表に行を持つが、`CommandSpec` に新しく足す `hidden: bool` を `true` にして `--help` とグループの help から外す (`--help` を表から生成する #221 の形を保つ。既存の行はすべて `false`)。
- 内部コマンドを直接打たれても壊れないよう、必須引数が無ければ使い方エラー (2) にする。
- **タブのコマンドの終了コード**: 内部の 2 つ (`demo controller` / `demo agent`) は、自分で終わるときは結果にかかわらずプロセスを 0 で終える (使い方エラーの 2 だけ例外。入口は内部コマンドを必ず正しい引数で起動するので、2 になるのは手で打ったときだけ)。noriba は `--close-on-exit` のタブを、プログラムが 0 で終わったときしか閉じない (#213、`terminal_ops.rs` の `reap_exited_sessions`)。0 以外で終わると Dead のタブが残り、`msg list` にも残るので、失敗した実行・入口の消失・諦めた偽エージェント・タブの中の Ctrl+C のたびにタブが残り、デモモードでは入口の「controller が一覧から消えるまで待つ」が終わらなくなる。結果は `result.json` / `controller.log` / 画面に残り、内部の終了コード (0 成功、1 失敗、130 Ctrl+C) は関数の戻り値とテストのために保ち、終わるときに 1 行表示する。

### 5.2 入口 (`demo sdd`) の流れ

1. **前提チェック**: `msg status` 相当の IPC で、プロジェクトのメッセージングが使えるかを確かめる。使えなければ noriba のエラー文 (パスコード未設定、パスコードが決まりに合わない、資格情報ストアから読めない、など) をそのまま出し、その下に `noriba-cli: demo sdd needs messaging for this project (set a passcode in the project settings)` を添えて 2 で終える。エラー文を自分で言い換えないので、noriba 側で種類が増えても追従できる。「starting」の間は既存の再試行 (5 秒) に任せる。
2. **run dir**: 一時フォルダに `noriba-demo-<uuid>` を新規作成。中身は `intro.md` などの解説 (デモのみ)、`terminals.txt` (開いた TID の記録)、`result.json` (結果)、`controller.log` (controller のログ: 開始、各段階、表示と破棄、終わり)。成功したら最後に消す。失敗したら残してパスを表示する。
3. **controller タブを開く**: `terminal open --role demo-controller --close-on-exit --shell <native> [--background] -- <exe> demo controller --run-dir <dir> --origin <自分の TID> --origin-pid <自分の PID> [--check]`。
   - `<native>` は Windows では `powershell` (PS 5 は常にある。#359)、macOS では `login`。呼び出し元が WSL のタブでも Windows 側の exe パスがそのまま動くようにするため。
   - デモでは前面、`--check` では `--background`。
   - 開いた TID は `terminals.txt` の 1 行目に書く。
   - controller には自分の TID (`--origin`) に加えて自分のプロセス ID (`--origin-pid`) を渡す。
4. **待つ**: `result.json` ができるまで 200 ms ごとに見る。デモでは待つ間 `controller.log` の新しい行を自分の端末にも出す (どこまで進んだか呼び出し元でも分かる)。
   - 入口のタブを閉じる (閉じるとその ConPTY ごと入口も死ぬ) か、入口を強制終了する (`Stop-Process -Force`、`kill -9`) と、入口は後片付けをせずに死ぬ。controller は noriba が起動した別のタブで動くので生き残り、見る人のいないまま最後まで演じてしまう。そこで **controller が入口のプロセスを見張る** (エージェントが controller を見張るのと同じ形、`demo/origin.rs`): Windows は `OpenProcess` のハンドル、Unix は `kill(pid, 0)` (`EPERM` は生きている扱い)。見張りは、間の待ち・返信待ちの一区切りごと・`wait_unlisted` の確認ごと・送信の前に見る。入口が消えたら、いまの段階を失敗にして (`RunResult.error` に `the demo sdd command that started this run is gone`)、通常の後片付けでエージェントのタブをすべて閉じ、`result.json` (ok false) を書き、最後の Enter 待ちは (どちらのモードでも) せずに終える。`result.json` を書いたあとで消えたと分かった場合は何も変えない (ビューアがまだ読んでいるかもしれないので Enter 待ちは残る)。入口のタブを閉じた場合は、入口自身の閉じるイベントの後片付けが先に全タブを閉じるので、見張りは強制終了のときの保険になる。
5. **終わり方**:
   - `result.json` あり: 要約を出し (`--json` なら JSON そのもの)、`ok` に応じて 0 / 1。
   - `result.json` が無いまま controller タブが `msg list` から消えた (結果を書く前に終了コード 0 で終わった): 約 1 秒ごとに `msg list` を見て、一度載ったあと (または開いてから 15 秒後) から 3 回続けて載っていなければ、タイムアウトと同じく閉じて run dir を残し 1 で終える (`msg list` の失敗は「不明」で、消えたとは数えない)。0 以外で終わったタブは Dead のまま一覧に残るので、この場合は `--timeout` まで待つ。
   - タイムアウト or Ctrl+C or 閉じるイベント (コンソールのタブを閉じる、ログオフ、シャットダウン): `terminals.txt` の TID を逆順にすべて `terminal close` し (`terminal not found` は閉じ済みとみなす)、タイムアウトなら 1、Ctrl+C なら 130 で終える。

### 5.3 controller の流れ (シナリオ)

controller は起動直後に bracketed paste をオンにし (§5.6)、生入力モードで stdin を読む。各段階は `StepName` (12 個) と段階ごとの期限の定数 (`scenario.rs`) の列で、1 段階ずつ `controller.log` と (デモでは) サイドバーリストを更新する。

| # | 段階 (step 名) | 中身 | 成功条件 |
|---|---|---|---|
| 1 | `open-worker` | `terminal open --role demo-worker --close-on-exit --shell <native> [--background] -- <exe> demo agent --kind worker ...` | TID が返る |
| 2 | `send-task` | worker に `Task demo-1` のブリーフ (§5.5) | `msg send` が 0 |
| 3 | `worker-ready-1` | 返信待ち | worker の TID から `Status: READY_FOR_REVIEW - demo-1 (attempt 1)` |
| 4 | `open-reviewer-1` | `--role demo-reviewer` で reviewer を開く | TID が返る |
| 5 | `review-1` | `Review demo-1 round 1` を送り返信待ち | `Status: CHANGES_REQUESTED - demo-1 (Spec, Round 1)` |
| 6 | `close-reviewer-1` | `terminal close` し、`msg list` から消えるのを待つ (5 秒) | 消える |
| 7 | `send-fix` | 開いたままの worker に修正依頼 | `msg send` が 0 |
| 8 | `worker-ready-2` | 返信待ち | `Status: READY_FOR_REVIEW - demo-1 (attempt 2)` (attempt 2 は同じプロセスが文脈を保っている証拠) |
| 9 | `open-reviewer-2` | 新しい reviewer を開く | TID が返り、reviewer 1 と違う |
| 10 | `review-2` | `Review demo-1 round 2` | `Status: PASS - demo-1 (Spec)` |
| 11 | `close-all` | reviewer 2 と worker を閉じ、`msg list` から消えるのを待つ | 両方消える |
| 12 | `close-again` | reviewer 1 の TID をもう一度閉じる | `terminal not found` で失敗する (期待どおり) |

- 返信待ちの上限は 1 通 30 秒 (配送の保留の上限 30 秒に揃える)。
- `msg send` は 0 だけを成功とする。0 以外はどの値でも (将来 noriba が足す値を含む) その段階の失敗とし、**再送しない** (届いたかどうか分からない失敗で再送すると、二重に届くことがあるため)。`detail` に終了コードと noriba の文を残す。
- 「`msg list` から消えた」は、表の `ID` 列に完全な UUID が無いことで判定する。見出しと区切りの行、表の下に足されうる説明の行は読まない (UUID の形をした最初の欄だけを見る)。
- 失敗した段階で止め、開いたタブをすべて閉じてから `result.json` を書く。
- 最後にデモでは、サイドバーに結果を出し、`Press Enter to close this demo` を表示して Enter を待つ (見ている人が結果を読めるように)。`--check` ではすぐ終える。controller は `--close-on-exit` なので、終わるとタブが閉じる。
- デモの間: 各段階の前に 1.5 秒。worker / reviewer を開いたあとは自動で前面に出る (前面で開くため)。controller に戻す手段は無いので、要約は入口と controller の両方に出す。

### 5.4 偽エージェント (`demo agent`)

- 起動直後に bracketed paste をオンにし、`[demo-worker] waiting for a message...` を出して読む (これで配送の保留が解ける: 2004 オン + 1 秒無出力)。
- 1 通を受け取ったら (§5.6)、ヘッダーを解析して送信元 UUID を得る。`--controller` と違えば `ignored: not from the controller (<id>)` を出して返信しない。
- 本文の `demo:` 行 (§5.5) に従って返信する。デモでは 1.5 秒の「thinking...」スピナーのあとに返信する。`--check` では待たない。
- worker は受け取った件数を数え、`attempt <n>` に入れる。reviewer は `round` に応じて round 1 なら `CHANGES_REQUESTED`、round 2 なら `PASS` を返す。
- 返信は `msg send <controller TID> -` を `CliRunner` 経由で呼ぶ (controller と同じ子プロセスの経路で、本文は標準入力に流す)。終了コードの扱いは controller と同じ (0 以外は再送せず、画面に失敗を出す。controller 側は返信待ちのタイムアウトで気づく)。
- 自衛: 120 秒のあいだ受け付けた依頼が 1 通もない (届いても controller からでなければ数えない)、または controller が `msg list` から消えたら終了する (`--close-on-exit` なのでタブも閉じる)。リハーサルが異常終了しても偽エージェントが残り続けないようにする。
- 表示: 受信 (シアン、制御文字を除いて最大 20 行)、考え中 (黄色のスピナー)、返信 (緑) を出す。

### 5.5 メッセージの形

人が読む文と、機械が読む 1 行を分ける。機械用の行は `demo: ` で始まる `key=value` の並び。

```
Task demo-1: add a greeting to the sample module and report back.
Reply to the controller with a Status line when done.
demo: kind=task task=demo-1
```

| 向き | 本文の最後の行 | 返信 |
|---|---|---|
| controller → worker | `demo: kind=task task=demo-1` / `demo: kind=fix task=demo-1 round=1` | `Status: READY_FOR_REVIEW - demo-1 (attempt <n>)` |
| controller → reviewer | `demo: kind=review task=demo-1 round=<1\|2>` | round 1: `Status: CHANGES_REQUESTED - demo-1 (Spec, Round 1)` / round 2: `Status: PASS - demo-1 (Spec)` |

Status 行は SDD スキルの正規化文字列 (`references/messaging-protocol.md` §3) と同じ形にする。

### 5.6 受信: 生入力と bracketed paste の解析

受信は controller と偽エージェントで共通の部品にする。

- **端末の設定** (`raw_input` モジュール、OS 別):
  - Windows: `GetConsoleMode` / `SetConsoleMode` で入力を `ENABLE_VIRTUAL_TERMINAL_INPUT` にし、`ENABLE_LINE_INPUT` / `ENABLE_ECHO_INPUT` / `ENABLE_PROCESSED_INPUT` を外す。出力は `ENABLE_VIRTUAL_TERMINAL_PROCESSING`。終了時 (Drop、Ctrl+C を含む) に元に戻す。`windows` クレートの `Win32_System_Console` は既に有効。
  - macOS: `libc` の `tcgetattr` / `tcsetattr` で `ICANON` / `ECHO` / `ISIG` を外す (Ctrl+C は 0x03 として読み、自分で後片付けしてから終える)。終了時に戻す。
  - 出力に `ESC[?2004h` を書いてオンにし、終了時に `ESC[?2004l`。
- **解析** (`paste_reader`、純粋な状態機械、OS 非依存):
  - `ESC[200~` から `ESC[201~` までを 1 通の本文として集め、そのあとの `\r` で確定する。
  - ペースト外の 0x03 (Ctrl+C) は中断の合図として返す。それ以外の入力は捨てる。
  - 1 通の上限は 256 KiB (配送キューの上限と同じ)。超えたら捨てて警告する。
  - 1 行目を `[noriba msg from <role>@<host> <id>]` として解析する。`noriba-cli` は `noriba_gui` のライブラリを使わない (使うのは `noriba-messaging` / `noriba-viewer` / `noriba-terminal`) ので、解析関数 `parse_sender_header` は純粋クレートの `noriba-messaging` (新しい `header` モジュール) に置く。生成側の `noriba_gui::messaging::format_sender_header` のテストで、その出力を `parse_sender_header` で読み戻す往復を確かめ、形のずれを防ぐ。
- **リスク**: ConPTY が `ESC[200~` を VT 入力としてそのまま渡すかは、実装の最初のタスクで確かめる (後述 §6 の T1)。渡らなければ、ペーストの区切りの代わりに「`\r` までの 1 行」+「ヘッダー行で始まる」で 1 通と見なす逃げ道を用意する (配送が 2004 オフ扱いになると改行がスペースに変わらないことは `dnd.rs` で確認済み: Enter が続くときは改行を保つ)。

### 5.7 結果の JSON

```json
{
  "schema": 1,
  "ok": true,
  "mode": "check",
  "noriba_cli": "0.13.0",
  "os": "windows",
  "elapsed_ms": 9123,
  "steps": [
    { "name": "open-worker", "ok": true, "ms": 412, "detail": "4f0c...e1" },
    { "name": "worker-ready-1", "ok": true, "ms": 1680, "detail": "Status: READY_FOR_REVIEW - demo-1 (attempt 1)" }
  ],
  "error": null,
  "run_dir": null
}
```

`run_dir` は失敗して run dir を残したときだけ入れる。

### 5.8 デモの演出

- **サイドバーリスト** (controller タブ): `list set --title "noriba SDD demo" --display-only` で 12 段階を並べる。行は `[x] Open worker tab` / `[>] Waiting for READY_FOR_REVIEW…` / `[ ] ...`。段階ごとに入れ替える。`--display-only` なので挿入ボタンは出ない。
- **ビューア** (controller タブ): 最初に `intro.md` (この demo で何が起きるか、noriba のどの機能か) を開き、主な段階で `view find "<見出しの文字列>"` で該当の見出しに移る (`view goto` は行番号・ページ用のため使わない)。Markdown は `include_str!` で CLI に埋め込み、run dir に書き出す。解説は CLI から見える振る舞い (見えるタブ、TID での宛先指定、プログラムが入力を読めるまでの保留、Enter の遅延、送信元ヘッダーでの返信、閉じたら一覧から消える) を語り、内部の配送経路や暗号の方式には触れない (経路が変わっても解説が嘘にならないように)。ほかの PC とも同じコマンドでやり取りできることは一文で添える。
- **間**: §5.3 / §5.4 のとおり。
- **偽エージェントの表示**: §5.4 のとおり。

### 5.9 将来の拡張点

- `demo agent` の役を `AgentBackend` トレイト (`receive → reply`) で抽象化し、偽エージェントはその実装の 1 つにする。本物の AI モードは、`terminal open` するコマンドを catalog の launch 行に替え、ブリーフで Status 行を返すよう頼む形で足せる。
- LAN モードは controller が `msg list` で他のホストの `demo-worker` を見つけて送る形で足せる (`terminal open` は自分のホストだけなので、相手側で `demo agent` を待たせておく)。ほかの PC との経路を確実に通すのはこの形になる。次の Issue の候補。

### 5.10 モジュール分割 (ヘッダーの解析以外は `noriba-gui` の `noriba-cli` bin、各 ~1,000 行未満)

| ファイル | 中身 |
|---|---|
| `bin/noriba-cli/demo/mod.rs` | 入口・controller・偽エージェントの振り分け、タブのコマンドの終了コード (`exit_for_tab`) |
| `demo/entry.rs` | `demo sdd`: 前提チェック、run dir、controller を開く、待つ、後片付け |
| `demo/controller.rs` | シナリオの実行 (IPC を呼ぶ側)、入口の見張り、後片付け |
| `demo/scenario.rs` | 段階の表と判定 (`Stage` の継ぎ目の上の状態機械、テスト可能) |
| `demo/agent.rs` | 偽エージェント |
| `demo/message.rs` | `demo:` 行・Status 行の解析と生成、受信文の表示用の整形 (純粋) |
| `noriba-messaging/src/header.rs` | `parse_sender_header` (純粋。§5.6) |
| `demo/paste_reader.rs` | bracketed paste の状態機械 (純粋) |
| `demo/inbox.rs` | 標準入力を読む 1 本のスレッドとイベントの受け皿 |
| `demo/raw_input.rs` (+ `raw_input/windows.rs` / `raw_input/unix.rs`) | 生入力モードと復元 |
| `demo/interrupt.rs` (+ `interrupt/windows.rs` / `interrupt/unix.rs`) | 入口の Ctrl+C・閉じるイベント・SIGTERM / SIGHUP の処理 |
| `demo/origin.rs` (+ `origin/windows.rs` / `origin/unix.rs`) | 入口のプロセスがまだ生きているかの見張り |
| `demo/report.rs` | 結果 JSON と要約 (純粋) |
| `demo/run_dir.rs` | run dir の作成・ログ・`terminals.txt` (開いた TID の記録)・`result.json` |
| `demo/cli_ops.rs` | `CliRunner` の継ぎ目の向こうで、子の `noriba-cli` を動かす端末・メッセージングの呼び出し |
| `demo/clock.rs`, `demo/tid.rs` | 「いま」の取り方、端末 ID の規則 (1 か所) |
| `demo/present.rs` | デモのサイドバーリストとビューアの解説ページ |
| `demo/show.rs` | 色・スピナー・段階の行 |
| `demo/assets/intro.md` | 埋め込みの解説 |
| `args/demo.rs` | `demo` の引数の解析 |
| `usage/demo.rs` | help の行 |

`main.rs` (491 行) と `args.rs` (606 行) には振り分けの数行だけ足す。引数の解析は `args/` の下に `demo.rs` として分ける。

## 6. 検証戦略

### 自動テスト (Windows / macOS の `cargo test`)

- `paste_reader`: 1 通、分割されて届く、2 通続く、ペースト外のゴミ、0x03、上限超え、`\r` 無し。
- `message`: `demo:` 行の解析、Status 行の生成、controller 以外からのメッセージを無視する判定。
- `noriba-messaging::header`: ヘッダーの解析 (`-` の値、制御文字を除いた値、壊れた行)。`noriba-gui` の `sender_header.rs` のテストで、**生成したヘッダーを `parse_sender_header` で読み戻す往復**を確かめる (形がずれたらテストが落ちる)。
- `scenario`: 返信の文字列ごとの判定、タイムアウト、失敗時に閉じる TID の列。
- `report`: JSON の形 (`schema: 1`)。
- `usage`: `demo sdd` が `--help` に載り、内部 2 つが載らない。既存の usage テストに足す。
- 引数: 内部コマンドの必須引数が無いと 2。
- 実 GUI を使わない結合テスト: `tests/noriba_cli_demo.rs` の偽 IPC サーバーで、`demo sdd` がパスコード未設定の答えに 2 で終わること、controller を開く要求の中身 (`--role demo-controller`、`--close-on-exit`、`--shell`、コマンド) を確かめる。

### 最初のタスクで確かめること (T1)

ConPTY / macOS の PTY で、子プロセスが生入力モードのとき `ESC[200~ ... ESC[201~` と `\r` がそのまま読めるか。小さな実験 (`demo agent` の受信だけ) を本物の noriba で動かして確かめ、結果を計画に反映する。ダメなら §5.6 の逃げ道を使う。

### 手動 QA (`docs/qa/` の manual 項目)

| 項目 | 手順 | 期待 |
|---|---|---|
| `--check` (Win / Mac 各) | パスコード付きのプロジェクトで `noriba-cli demo sdd --check --json` | 0 で終わり、12 段階すべて `ok`、タブが残らない、呼び出した端末の `msg status` が前と同じ |
| デモ (Win / Mac 各) | `noriba-cli demo sdd` | タブが順に開閉し、サイドバー・ビューア・偽エージェントの表示が出て、Enter で controller タブが閉じる |
| パスコード無し | パスコードの無いプロジェクトで実行 | 案内を出して 2、タブは開かない |
| 中断 | デモの途中で呼び出し元で Ctrl+C | 開いたタブがすべて閉じ 130 |
| WSL から (Win) | WSL のタブで `noriba-cli demo sdd --check` | 0 で終わる (タブは PowerShell で開く) |
| パスに空白 | 空白を含むフォルダに置いた noriba で `--check` | 0 で終わる |

manifest は `docs/qa/messaging.toml` に `MSG-xxx` として足す (reason = `other`、recheck = `when-touched`、paths は `crates/noriba-gui/src/bin/noriba-cli/demo/**`、`crates/noriba-gui/src/app/delivery_queue.rs`、`crates/noriba-gui/src/messaging/**`、`crates/noriba-gui/src/app/terminal_ipc.rs`)。配送やメッセージングを触った変更のたびに、`--check` が手早い確認として使えるようになる。

### ドキュメント

- `docs/guide/en/messaging.md` / `docs/guide/ja/messaging.md` に「Rehearse the workflow / ワークフローのリハーサル」節。
- `README.md` / `README.ja.md` の Terminal messaging 節に 1 段落。
- `skills/noriba-subagent-driven-development/SKILL.md` の Phase 0 (環境の確認) に、`noriba-cli demo sdd --check` で配送経路を先に確かめる手順を 1 つ足す (失敗したら本番の SDD に入る前に人に知らせる)。
- `docs/history.md` はリリース時。

## 7. ADR の要否

- **ADR 1 件 (要)**。番号は ADR を書く時点の main の次の空き番号 (今の main では 0037。ほかのブランチが同じ番号を使っていることがあるので、PR を Ready にする前とマージの前に確かめ直す): 「`noriba-cli` は、自分のタブで動く controller と偽エージェントを使う、自己完結した SDD リハーサル (`demo sdd`) を同梱する」。プロセスの境界をまたぐ構成 (入口 → controller タブ → エージェントタブ、run dir と messaging で連携) で、退けた案がある (xtask に置く、呼び出し元の端末を join させる、返信をファイルで受ける)。ADR 0017 (noriba-cli は薄い IPC クライアント) を狭めるものではない (新しい IPC op を足さず、既存の op の組み合わせだけを使う) ことを ADR に書く。配送の経路 (ADR 0021 など) には依存しないことも書く。

## 8. レビューと承認ゲート

- [x] 洋一郎さんによる仕様のレビューと承認 (2026-12-11)
- [ ] 承認後に仕様をコミット (`docs: add design spec for the SDD rehearsal (#370)`)
- [ ] `noriba-plan` で実装計画へ (T1 の確認を最初のタスクにする)
- [ ] ADR を同じブランチで書き、索引に足す (番号は §7 のとおり確かめる)
- [ ] Security Review (§4 の監査基準) を最終レビューで行う
