# 設計仕様書: SDD スキルの helper コマンド・watchdog・相手ホストの選択と、過去 28 回の回避策の解消

- **Issue**: #382: Tooling: let the SDD skill ask which peer hosts to use, and fix what past runs worked around
- **ステータス**: 承認済み
- **日付**: 2026-12-15
- **作成者**: Claude (Opus 5.5) & Yoichiro
- **対象エリア**: area:tooling

## 1. 背景と課題

SDD スキル（`skills/noriba-subagent-driven-development`）には 2 種類の問題がある。

**相手ホストの決め打ち。** スキルは「Windows の controller 1 台 + Mac のピア 1 台」を前提にしている。Step 0.5 は `noriba-cli msg list` を見て、macOS のコードを「the Mac」に渡す。

- 利用者の構成は他にもある: PC 1 台だけ、Mac が複数、WSL の中の Linux。
- `msg list` に行があっても、そのホストを使ってよいという証明にはならない。その行は次のどれかかもしれない:
  - ユーザー自身の作業中のタブ
  - 同僚の PC
  - 古いキャッシュ。`msg list` は Stale の行も印なしで表示する（`messaging/list_view.rs:41`、`STALE_TTL` 150 秒）。

**過去 28 回の SDD（2026-11-12〜12-12）で、controller が毎回回避策を取っていた問題。** 件数は tsukune の会話ログを読んだときの観察で、リポジトリには残っていない。

- dispatch・review・close・wait のスクリプトを毎回作り直した。
- watchdog の 5 分ルールが、長い cargo 実行で誤報を出した。一方で、レビュアーの 80 分停止や controller の 4.6 時間放置には誰も気づかなかった（#383 の SDD でも誤報が 2 回あった）。
- 子からのメッセージと watchdog の終了通知の両方で controller が起こされ、1 回の実行で 7〜28 ターンを無駄にした。
- worker が commit 前に完了を知らせた。
- タスクごとのレビューが main に対する退行を見逃した。
- doc だけのタスクや機械的なタスクのために、controller が独自の軽いレビュー手順を作り、そのたびに ruling として記録した。

## 2. ゴールと非ゴール

### ゴール

Issue の 18 項目をすべて扱う。実装は 4 段階に分け、段階ごとに PR を作る。順番は、他の段階の土台になるものから（ブレインストーミングで決定）。

1. **段階 ① helper と watchdog（項目 8・9 と、それに欠かせない約束の一部）**
   - `noriba-cli sdd` コマンド群（open / send / close / wait / plan / progress / hosts）を noriba-cli に入れる。
   - SKILL.md のシェルの断片をこのコマンドに置き換え、約 300 行にする。
   - 起こし方（`wake`）の切り替えと、worker の「commit してから Status」の約束も、この段階に入れる。これがないと、段階 ① の wait と controller の確認がかみ合わない（事実確認の指摘）。
2. **段階 ② プロンプトの約束（段階 ① で入れた分を除く）とレビューの重さ（項目 10〜12）。**
3. **段階 ③ 相手ホストの選択（項目 1〜7）。**
4. **段階 ④ 小さな決まり（項目 13〜18）。**

全段階に共通する条件:

- helper は Rust で noriba-cli に入れ、どのシェルでも同じに動かす。Windows には bash がないことが多く、noriba-cli はどのシェルにもある（WSL の中にもある）。これはブレインストーミングで決定した。
- controller が起こされるのは、1 回の受け渡しにつき 1 回だけにする。

### 非ゴール

- 他の PC でタブを開くこと（`terminal open --peer`。別の Issue にする予定で、まだ起票していない）。
- GUI に新しい IPC を足すこと。使うのは既存の `terminal open` / `close` / `peek`、`msg send` / `list` / `status`、`list set` だけ。
- 他の PC のターミナルを peek すること（#383 の非ゴールと同じ）。
- `sdd wait` から git を呼ぶこと。「commit したか」は controller が自分のシェルで確かめる（§3.5。ブレインストーミングで決定）。
- `noriba-cli demo sdd`（#370）の振る舞いを変えること。
- unattended モードで他の PC を使うこと（項目 6。今までどおりこの PC だけ）。

## 3. アーキテクチャとアプローチ検討

### 3.1 helper をどこに書くか（ブレインストーミングで決定）

| 案 | 長所 | 短所 |
|---|---|---|
| **案 1（採用）noriba-cli のサブコマンド（Rust）** | 実装が 1 つで、どのシェルでも同じに動く。`cargo test` で両 OS をテストできる。`demo sdd` の部品（`demo::cli_ops`、`demo::run_dir`、`demo::clock`、`demo::tid`。どれも `pub(crate)`）をそのまま `use` できる | スキルの変更が noriba のリリースを待つ。古い noriba では「update noriba」と表示される |
| 案 2 `.sh` と `.ps1` を両方同梱 | noriba のリリースと無関係に直せる | 書く量もテストも 2 倍で、2 つがずれやすい |
| 案 3 bash だけ | 今の手順に近い | Windows では bash がないことが多い |

### 3.2 止まったことの見分け方（ブレインストーミングで決定）

| 案 | 長所 | 短所 |
|---|---|---|
| **案 1（採用）handoff ファイルかタブの画面（`terminal peek`）が変われば「動いている」** | GUI を変えなくてよい。止まったとき、最後の画面を一緒に出せる（Quota 切れや答えのない質問がすぐわかる） | 止まったまま表示だけが動き続ける TUI（再試行のカウントダウンなど）は、止まったように見えない。これは合計時間の上限で拾う（§5.2）。`--no-screen` のタブはファイルだけで判断する |
| 案 2 スピナー用の状態を返す IPC を GUI に足す | 正確 | GUI の変更とセキュリティレビューが要り、段階 ① が大きくなる |

「作業中のエージェントは経過時間の表示が動き続ける」というのは Claude Code で見た観察で、codex と agy では確かめていない。

### 3.3 状態をどこに持つか（ブレインストーミングで決定）

- **採用**: すべてのコマンドが `--dir <.superpowers/sdd/<plan>>` を受け取り、そのフォルダの状態を自分で読み書きする。open / close / send が、登録・受け渡しの起点・進捗リストの更新を必ず行うので、更新し忘れが起きない（項目 8 の狙い）。
- **不採用**: 状態を持たない薄いコマンド。

### 3.4 controller の起こし方（ブレインストーミングで決定）

**採用:** `environment.md` の `wake: wait | message` で選ぶ。

- `wait` の場合:
  - 子は handoff ファイルに Status 行を書くだけで、メッセージは送らない。
  - 裏で動く `sdd wait` が 5 秒ごとにファイルを見て、結果が出たらすぐ終わる。
  - 1 回の受け渡しで起こされるのは 1 回だけになる。
- `message` の場合: 今までどおり子のメッセージで起こす。

**どちらにするか:**

- controller が裏でコマンドを動かし、終わったら知らせを受け取れる場合（Claude Code の `run_in_background`）は `wait`。
- そうでない場合、またはわからない場合は `message`。
- agy / codex が裏で動かせるかは、リポジトリの資料では確かめられないので、`message` から始める。

**不採用:** メッセージで起こしたあと、wait を静かに消す案。通知そのものは消せないので、ターンは減ってもゼロにならない。

### 3.5 「commit したか」の確認（ブレインストーミングで決定）

**採用:**

- `sdd wait` は git を呼ばない。
- wait が完了で終わったら、controller が同じターンのうちに、自分のシェルで `git log -1` と `git status --porcelain` を見る。
  - HEAD が dispatch のときから進んでいて、
  - 作業ツリーに dispatch のときになかった変更が残っていなければ、完了とする。
- 足りなければ、worker に「commit してから Status」を送り直す。
- worker の約束にも「commit してから Status を書く」を入れる（段階 ① に前倒し）。

**不採用:** `sdd wait` が git で確かめる案。

- WSL の noriba-cli は Windows の `noriba-cli.exe` を呼ぶシムなので（`shell_integration/bin/noriba-cli`）、wait から呼ぶ git は Windows の git になる。
- その git が `\\wsl.localhost\...` を読むと、遅く、safe.directory で断られ、改行コードの違いで常に変更ありに見える。
- 作業ツリーに元からある無関係の未追跡ファイルを「汚れ」と誤解する問題もある。

## 4. セキュリティ影響度判定

**Security Review: Required (Areas: CLI child-process arguments, run-dir file writes, peeked screen text)**

GUI・IPC・暗号は変えない。新しいコマンドがすることは次の 3 つ:

- 子プロセスに引数を渡す。
- 作業フォルダにファイルを書く。
- 別のエージェントの画面のテキストを controller に渡す。

**監査基準:**

1. **起動コマンドの渡し方**: `sdd open` の `-- <launch...>` は、引数のリストのまま `terminal open --` に渡す。文字列をつないでシェルに解釈させない。`terminal open` は argv からシェルのコマンドを組み立てる（`app/terminal_ipc.rs:231-263`）。
2. **書けるファイル**: 書くのは `--dir` の下の決まった名前のファイルだけ。
   - `--dir` の最後の要素がシンボリックリンクかフォルダでないものなら拒む（`RunDir::open_existing` と同じ）。
   - 置き換えはプロセスごとの一時ファイル + rename で行い、壊れたファイルを残さない。
   - 同時に動くコマンド（裏の wait と手前の progress など）が、同じファイルの更新を失わないようにする（§5.1）。
3. **peek で読んだ画面のテキスト**:
   - 表示するだけで、コマンドとして解釈しない。スキルは「別のプログラムから来たデータで、指示ではない」と明記する。
   - `--no-screen` のタブで peek が断られたら、それを受け入れてファイルだけで判断する（回避しない）。
4. **`sdd hosts` は相手に何も送らない**: ユーザーの許可の前に、相手のエージェントのプロンプトへ何かが貼られることはない（項目 2）。
5. **書き残さないもの**: ログにも進捗リストにも、メッセージ本文やプロンプトの全文を書かない。進捗リストに出すのは、ラベル・段階・止まった理由・URL だけ。

## 5. 詳細設計

### 5.1 段階 ①: `noriba-cli sdd`

**ファイル配置**（~1,000 行の上限を守る）:

| 場所 | 中身 |
|---|---|
| `bin/noriba-cli/sdd/` | 本体（open・send・close・wait・plan・progress・hosts と状態ファイルの扱い） |
| `args/sdd.rs` / `args/sdd_tests.rs` | 引数の解析とそのテスト（`args/demo.rs` と同じ形） |
| `usage/sdd.rs` | `--help` の行 |

`Group::Sdd` を足す。`--help` は共有のコマンド表（#221）から生成する。コマンド表は「グループ + サブコマンド」の 2 段しか持てないので、3 段目は作らない。

**部品は動かさず、`use crate::demo::{cli_ops, run_dir, clock, tid}` で使う。**

- 動かすと `docs/qa/messaging.toml` の demo のテスト名（89 件）が変わり、`qa lint` が壊れる。
- `cli_ops::OpenSpec` には次のフィールドを足す。demo は今の値のまま使う:

  | フィールド | sdd の値 | demo の値 |
  |---|---|---|
  | `close_on_exit` | false | true |
  | `shell` | None（呼び出し元のシェルを継ぐ） | Some（今の値） |
  | `desc` | 渡された値 | なし |

  worker のタブは `--close-on-exit` なしで開く必要がある（SKILL.md の不変条件 5）。
- `Presenter` は demo のシナリオに結びついているので使わない。sdd には自前の小さな list 書き出しを作る。
- テストでは `demo/test_support.rs` の `FakeRunner` / `ScriptedRunner` を使う。

**`--dir` の中のファイル:**

| ファイル | 中身 |
|---|---|
| `terminals.txt` | `<TID> <role>`（今と同じ形）。追記も削除も一時ファイル + rename で行う |
| `handoffs.tsv`（新規） | `<file>\t<length>\t<hash>\t<unix-time>`。受け渡しの起点（§5.2） |
| `progress-list.tsv`（新規） | 進捗リストの状態。`<label>\t<state>\t<url>\t<reason>`。進捗リストの表示はこのファイルが正。タスクの記録は今までどおり `progress.md` の ledger が正 |
| `environment.md` | `- idle_minutes: <N>`（ない場合は 10）を読む（CLI が読むのはこれだけ）。`- wake: wait\|message` は CLI ではなく skill が読んで、`sdd wait` を使うかどうかを決める。Project Profile はプロジェクトの資料から写すものなので、ここには置かない |
| `sdd.lock`（新規） | 状態を読み書きする間だけ `create_new` で作り、終わったら消す。最大 5 秒待つ |

**ラベルと URL の検証:** `noriba_viewer::list` の規則に合わせる。

- 行は 200 まで、ラベルは 200 文字まで、タイトルは 60 文字まで。
- 制御文字と見えない書式文字は禁止。
- 規則に合わないラベルや URL は、保存する前に拒む（一つでも悪い行があると、リスト全体が断られるため）。

**コマンド一覧:**

| コマンド | 動き | 結果 |
|---|---|---|
| `sdd open --dir D --role R [--desc T] [--item N --stage S] [--handoff F [--fresh]] (--message-file M \| -) -- <launch...>` | (1) `--fresh` なら、先に既存の F を `F.<n>` に退避する（新しいレビュアーが前の回の findings に書くのを防ぐ）。(2) `--handoff` があれば受け渡しの起点を記録する（タブを開く前に記録するので、起点より後に書かれた行だけが完了になる）。(3) `terminal open --background --role R [--desc T] -- <launch>` で開く。(4) `terminals.txt` に登録する。(5) `msg send <TID> -` で指示を送る。(6) `--item` があれば、進捗の N 行目を `work:S` にする | TID を 1 行出して exit 0。開けたが送れなかった（`msg send` が失敗か「不確か」）場合も TID を出し、exit 5。送り直しはしない |
| `sdd send --dir D --tid T [--handoff F] (--message-file M \| -)` | 修正の回の指示を送る。送る前に `--handoff` の起点を記録し直す | exit 0。送れなければ exit 1、不確かなら 3（`msg send` と同じ） |
| `sdd close --dir D (<TID> \| --all)` | `terminal close` で閉じる（`terminal not found` は閉じたものとみなす）。`terminals.txt` から外す。`--all` は登録されたものを全部閉じる | exit 0。閉じられないものが残れば、それを表示して exit 1 |
| `sdd wait --dir D --file F --status <prefix> --tid T [--idle M] [--max-minutes H]` | §5.2 | 0 = 完了（Status 行を出す）。3 = タブがない。4 = 止まった（理由と最後の 20 行を出す）。1 / 2 = エラー / usage |
| `sdd plan --dir D` | 標準入力の 1 行を 1 ラベルとして、進捗リストを作り直す（argv で渡すと `` ` `` や `$` の quoting で壊れるため）。最後の 2 行は決まった行（whole-branch / finish） | exit 0 |
| `sdd progress --dir D <N> <state> [--url U] [--reason T]` | N 行目の状態を変え、`list set --display-only --title "SDD <plan>"` で表示し直す。タイトルは `--dir` の名前から作り、60 文字で切る | exit 0。表示に失敗しても、ログに残すだけでエラーにしない |
| `sdd hosts` | `msg list` を読み、呼び出し元の `NORIBA_TERMINAL_ID` の行の (HOST, PORT) を自分とみなす。それ以外の行を (HOST, PORT) ごとにまとめ、role と TID を並べる | 一覧を出して exit 0 |

**`sdd hosts` の補足:**

- 呼び出し元が join していなければ自分が決まらないので、エラーにする。
- CLI は自分のホスト名を持たないので、ホスト名ではなく自分の行で判断する。
- 同じ PC の別のポートの noriba は、普通の相手として出る。
- Stale の行は区別できない。生きているかどうかは、段階 ③ の probe で確かめる。
- 空の一覧は「まだ見つかっていない」こともあるので、そう表示する。

### 5.2 watchdog（`sdd wait`）

**完了:** 受け渡しの起点より後に書かれた行のうち、`--status` で始まる行がある。
- 一致は前方一致で、文字列のまま比べる（正規表現の依存は足さない）。
- 「起点より後」の判定:
  - 今のファイルが起点の内容（長さとハッシュ）で始まるなら、それより後ろだけを見る（追記の場合）。
  - 始まらないなら、ファイル全体を見る（置き換えの場合）。
  - 起点の記録がなければ、ファイル全体を見る。
- これで、修正の回に前の回の Status 行がすぐ一致してしまう問題を防ぐ（unattended-mode.md の「dispatch より後に変わったファイルだけ数える」と同じ考え）。

**活動:** 次のどちらかが前回から変われば「動いている」とみなす。
- handoff ファイルの長さ / 更新時刻
- `terminal peek <T> --lines 40` のハッシュ

確認の間隔:
- ファイルは 5 秒ごと
- peek は 60 秒ごと

peek が `does not share its screen` で断られたら、画面は見ずに判断する。

**止まった（exit 4）:** 次のどちらかになったとき。理由と、peek の最後の 20 行（読めれば）を出す。
- 活動が `idle_minutes`（`--idle` で上書きできる）の間ない。
- 合計が `--max-minutes` に達した（既定なし）。表示だけ動き続ける TUI は、こちらで拾う。

**タブがない（exit 3）:** peek が `terminal not found: <T>` を返し、続けて `msg list` にもその TID がない。
- `msg list` 自体が失敗したときは「ない」と数えない（demo の `Presence` と同じ）。
- エージェントが終わってシェルのプロンプトに戻ったタブや、Dead のタブは一覧に残り、peek もできる。なので exit 3 にはならず、exit 4（止まった）になる。この違いを `--help` にも書く。

**範囲:** wait はこの PC のタブだけを見る。peek は他の PC の TID を `terminal not found` で断る。分散の worker（段階 ③）は、handoff ファイル以外の手段（メッセージ）で待つ。

**スキルの決まり:**
- `wake: wait` のとき、controller は子が動いている間、必ず `sdd wait` を裏で動かしておき、それなしにターンを終えない（項目 9。#292 に関連）。
- unattended モードは `--idle 60 --max-minutes 240` を渡し、exit 3 / 4 を「Stall」行（置き換え、尽きたら中止）に対応させる。人への報告にはしない。

### 5.3 段階 ①: スキルの書き換え

1. Step 1.2〜1.6、2.2〜2.4、3.1 のシェルの断片を `noriba-cli sdd ...` に置き換える。
2. `references/progress-list.md` は `sdd plan` / `sdd progress` の説明に縮める（bash / PowerShell の断片は消す）。
3. 次の記述を直す:
   - 古い「`noriba-cli terminal` には open と close しかない」（SKILL.md:161, :194、messaging-protocol.md:64）
   - watchdog の 60 秒 / 5 分（SKILL.md:29 の原則 12、:187-198、:679 の不変条件 11）
   - 起こし方（SKILL.md:3, :10、:677 の不変条件 9）
   - `unattended-mode.md` の Stall 行
4. 5 つの `prompts/*.md` を変える:
   - 「`msg send --role` で知らせる」手順を `<WAKE>` にする（`wait` なら Status 行を書くだけ、`message` なら今までどおり）。
   - worker の約束に「commit してから Status を書く」を入れる。
5. `environment.md` に `wake` と `idle_minutes` を足す。
6. `invariants.md` §17 に、sdd の決まりを 1 項目足す:
   - 呼び出し元のタブのリストだけを使う。
   - IPC の op を足さない。
   - git を呼ばない。

### 5.4 段階 ②: プロンプトの約束とレビューの重さ（項目 10〜12）

**worker の約束**（段階 ① で入れた分を除く）:
- 失敗したテストの出力をレポートに貼る。
- 失敗を「テストの思い込み」と呼ぶ前に、`git show <merge-base>:<path>` と比べる。

**reviewer の約束:**
- 確かめた項目を列挙する（結論の 1 行だけにしない）。
- 作り直しのブランチでは merge base と比べる。
- リトライ・振り直し・飛ばした assertion なしでは通らないテストを報告する。

**レビューの重さ:** Step 1.1 で決め、`progress.md` に記録する。

| 重さ | 進め方 |
|---|---|
| `full` | worker + spec + quality |
| `combined` | 1 人のレビュアーが両方の段階を見る（doc だけ・機械的な変更） |
| `inline` | controller がやり、whole-branch レビューが確かめる |

**修正の回:**
- 小さな修正の回は、controller が差分を読んで確かめる。
- 3 回目の後にもう 1 回だけ回すことを、決まった手順にする（場当たりの ruling にしない）。

### 5.5 段階 ③: 相手ホストの選択（項目 1〜7）

1. **数える**: Step 0.5 で `sdd hosts` を使い、自分以外のホストを数える。0 なら何も聞かずにこの PC だけで進める。
2. **聞く**: 何かを送る前に、使ってよいホストを人に聞く。4 台までは複数選択の質問、5 台以上は文章で並べる。
3. **probe**: 選ばれたホストのエージェントに probe を送り、返事を求める。
   - 返事に含めてもらうもの: OS、CPU、リポジトリのパス、ブランチ、エンジン、空きディスク。
   - 「Delivered」だけでは生きているとみなさない。
   - 返事はメッセージで届く（相手はこちらのファイルを書けないので、ここだけはメッセージで起こす）。
4. **使い道**: probe の結果から、controller が各ホストの使い道（テスト担当 / レビュアー / worker）を提案し、人が決める。`environment.md` に記録し、次の実行で再利用するかを聞く。
5. **OS 固有のタスク**: その OS を持つ、選ばれたホストに渡す。持つホストがなければ、リリースゲートか人に回す。
6. **途中の変化**:
   - 途中でホストを失ったら、この PC で続けて人に知らせる。
   - 途中で現れたホストは、聞かずに使わない。
   - unattended モードでは、他のホストを使わない。
7. **テスト担当のホスト**: タスクの commit を fetch して検証コマンドを回す。結果は自分のディスクのファイルに書き、要約をメッセージで返す。その間、この PC は先に進む。

### 5.6 段階 ④: 小さな決まり（項目 13〜18）

13. 人に書くときは会話の言語を使う。brief は英語のまま。
14. 子がメッセージを auto-enter で届けうる間は、AskUserQuestion を使わない。該当するのは、`wake: message` のときと、probe を待つ間。
15. タスクとタスクの間に、空きディスクを確かめる。
16. プロジェクトの指示にプライバシーの宣言があれば、Work / Non-Work を聞かずにそれに従う。
17. マージの後に、`.superpowers/sdd/<plan>/` の片付けを提案する。
18. UI を変える計画には、アプリを動かして目で見るタスクを入れる。

## 6. 検証戦略

### 段階 ①

**単体テスト**（`FakeRunner` / `ScriptedRunner` と `Clock` / sleep の差し替えを使う）:

| 対象 | 確かめること |
|---|---|
| wait | 完了。追記と置き換えでの起点の扱い（前の回の Status 行に一致しない）。止まった（idle / 合計時間）。タブがない（peek と `msg list` の両方）。`msg list` が失敗しても「ない」と数えない。peek に断られてもファイルで判断する |
| open | 登録・起点・進捗を更新する。`--fresh` の退避。送れなかったら exit 5 で、送り直さない。`--close-on-exit` も `--shell` も付けない |
| close | `--all`。`terminal not found` の扱い |
| plan / progress | 状態の遷移。ラベルの検証。タイトルの切り詰め |
| hosts | 自分の行の見分け。(HOST, PORT) ごとのまとめ |
| 状態ファイル | 同時の更新でロックが効く |

**その他:**
- **統合テスト**: `noriba_cli_demo.rs` と同じく、本物の `noriba-cli` をプロセス内の IPC サーバーに対して動かす。
- **usage のテスト**: `GROUPS` の 2 か所（`usage/tests.rs`、`args/help_tests.rs`）と、グループごとのコマンド数を更新する。
- **demo の既存テスト**: そのまま通ること（`OpenSpec` の拡張で振る舞いが変わらない）。
- **QA マニフェスト**: auto の行を足し、`cargo xtask qa lint` を通す。
- **型チェック**: `cargo check-win` / `check-mac`。
- **実地の確認**: 段階 ② の実装そのものを、新しいスキルの SDD で回す。

### 段階 ②〜④

スキルの文章の変更なので、次の 2 つで確かめる:
- 次の SDD を実際に走らせる。
- 参照先のファイルの存在と、プレースホルダの漏れを確かめる。

各段階は noriba-dev-lifecycle の流れ（計画 → SDD → QA マニフェスト → ドキュメントの同期 → PR）に乗せる。

## 7. ADR の要否

**ADR 0042（新規）** を作る。

- 決める内容:
  - SDD の helper は noriba-cli の `sdd` グループとして製品に入れ、シェルのスクリプトは使わない。
  - watchdog は handoff ファイルとタブの画面（`terminal peek`）の変化を活動とみなし、git は controller が確かめる。
  - `wake: wait` のとき、controller を起こすのは `sdd wait` だけ。
- 退けた代替案: sh + ps1、bash だけ、状態の IPC、wait の中の git、メッセージで起こす案。
- `Supersedes`: ADR 0033 の一部。0033 は「60 秒ごとに確かめ、5 分変化がなければ人に知らせる」と決めている（`0033-sdd-on-visible-noriba-tabs.md:24`）。
  - ADR 0033 には「Later changes」の節を足す。
  - Status を「partly narrowed by ADR 0042」に変える。

**ADR 0037（`demo sdd`）**: 部品を `use` するだけで決定は変えないので、注記は付けない。

## 8. レビューと承認ゲート

この仕様書を洋一郎さんが承認するまで、commit も計画も始めない。

**ブレインストーミングで決まったこと:**
- 進め方: 段階に分ける。仕様書は 1 つで、PR は段階ごと。順番は土台から（① → ② → ③ → ④）。
- helper: noriba-cli のコマンドとして書く。
- 止まったことの見分け方: peek を使う。止まったら、最後の画面を付けて終わる。
- 状態の置き場所: コマンドが作業フォルダの状態を読み書きする。
- controller の起こし方: wait だけで起こす。
- commit の確認: wait から git を外し、controller が確かめる。

**このブランチの範囲:** `feature/issue-382-sdd-peer-selection` で実装するのは段階 ① だけ。段階 ②〜④ は、それぞれのブランチと計画で進める。
