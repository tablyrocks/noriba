# 設計仕様書: 秘密情報スキャンの許可リストと QA ゲート (#364)

- **Issue**: #364: Tooling: scan the whole git history for secrets before the repository goes public (親: #361)
- **ステータス**: 承認済み (2026-12-23)
- **日付**: 2026-12-23
- **作成者**: Claude Code & Yoichiro
- **対象エリア**: area:tooling (xtask の QA ランナー)、security

## 1. 背景と課題

noriba は公開リポジトリになる (#361)。公開すると、履歴にあるものはすべて読めて、あとから消しても残る。

#364 の 4 項目のうち、項目 1 (スキャンと仕分け) と項目 2 (本物の秘密の失効) は済んでいる。

- 2026-12-18 に `git clone --mirror` した実物を gitleaks 8.30.1 で調べ、2026-12-23 に `main` = cf7a49b0 でもう一度調べた (ブランチ 2、タグ 97、PR ref 141、3,781 コミット)。検出は 8 件で、どちらの日も同じ。本物の秘密は 0 件。
- 8 件の中身は 2 種類の文字列だけ (2026-12-23 に `--redact` なしで確認)。
  - `ChaCha20-Poly1305`: 「HKDF session key, ChaCha20-Poly1305」のような散文の中の暗号名。`README.md`、`docs/history.md`、ADR 0022、ADR 0037 の 7 件。
  - `PVT_kwDOA2cJY84BniYK`: プロジェクトボードの ID。`.claude/skills/noriba-issue-tracking/SKILL.md` の 1 件。

残っているのは次の 2 項目。

- **項目 3: 誤検知の許可リストがない。** スキャンするたびに同じ 8 件が出るので、新しい検出が埋もれる。
- **項目 4: スキャンがリリースの QA に入っていない。** 今は人が思い出したときにしか走らない。

調べてわかった注意点が 2 つある。

- **設定を書き間違えると、何も検出しないまま合格する。** gitleaks は、設定ファイルに `[extend] useDefault = true` がないとルールが 0 個になり、偽のトークンを置いたフォルダーでも「no leaks found」で終了コード 0 を返す (2026-12-23 に実験)。
- **QA のゲートは「漏れる前に止める」仕組みにならない。** リリースの QA が走るのは、トピックブランチを push して `main` にマージした後。公開リポジトリでは push した時点で読める。

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール

1. **誤検知 8 件を許可リストで消す。** リポジトリのルートに `.gitleaks.toml` を置き、上の 2 つの文字列を完全一致で登録する (洋一郎さんの選択、§3.1)。
2. **QA に `secrets` ゲートを足す。** `cargo xtask qa run` が、ローカルの全 ref の履歴を gitleaks で調べる。検出があればゲートは Fail。
3. **gitleaks がない PC ではゲートを Fail にする。** インストール方法を表示する (洋一郎さんの選択、§3.2)。
4. **スキャナーが働いていることを毎回確かめる。** 履歴を調べる前に、その場で作った偽のトークンを同じ設定で検出できることを確認する。検出できなければ Fail。
5. **push 時の保護は GitHub に任せる。** 公開直後に GitHub の Secret Protection (secret scanning と push protection) を有効にする作業を、#361 の公開直後の項目に足す (洋一郎さんの選択、§3.3)。

### 非ゴール

- ローカルの pre-push フック、CI でのスキャン (§3.3 で見送り)。
- Issue、PR、コメントの本文のスキャン。公開前の確認は 2026-12-18 と 2026-12-23 に手で済ませた。
- メールアドレス、IP アドレス、ホスト名などの個人的な情報のパターン検索。gitleaks の対象外で、#364 のコメントに記録済み。
- 履歴の書き換え。本物の秘密が 0 件なので不要。
- #364 のコメントに残っている 2 つの宿題 (#2 に添付された動画の目視、コミット作者のメールアドレス)。人の確認が要るので、この作業には含めない。

## 3. アーキテクチャとアプローチ検討

### 3.1 許可リストの形

| 案 | 中身 | 良い点 | 困る点 |
|---|---|---|---|
| **A: `.gitleaks.toml` (選んだ案)** | 2 つの文字列を「秘密ではない値」として完全一致で登録 | その行を今後編集しても再検出されない | その 2 つの文字列はどこに書いても通る |
| B: `.gitleaksignore` | 8 件の指紋 (コミット:ファイル:ルール:行) を列挙 | 許す範囲が最も狭い | 同じ行に触るコミットのたびに新しい指紋で再検出される |

どちらも mirror に対して試し、8 件が 0 件になることを確認した (2026-12-23)。洋一郎さんが A を選んだ。理由として示したもの: 2 つとも値そのものが秘密ではない。該当する README や ADR の行は今後も編集されるので、B だとリリースのたびにゲートが落ちる。

2026-12-18 の #364 のコメントには「`.gitleaksignore` を足す」とある。A はそこからの変更になる。

### 3.2 gitleaks がない PC での動き

| 案 | 動き | 評価 |
|---|---|---|
| **A: Fail にする (選んだ案)** | インストール方法を表示して Fail | `licenses` ゲート (ADR 0047) と同じ扱い。QA を回す PC に gitleaks が要る |
| B: スキップする | 警告だけ出して通す | 入れ忘れたまま公開リポジトリへ push する穴が残る |

### 3.3 push する前に止める仕組み

| 案 | 内容 | 評価 |
|---|---|---|
| **A: QA ゲート + GitHub の保護 (選んだ案)** | 公開直後に GitHub の Secret Protection を有効にする | サーバー側で止まる。各 PC に何も入れなくてよい。GitHub が知っている形式しか止めない |
| B: QA ゲート + pre-push フック | push のたびに gitleaks を走らせる | 形式を問わず手元で止まる。clone や worktree ごとに入れる必要があり、入れ忘れると効かない |
| C: QA ゲートだけ | Issue の文面どおり | push の時点の穴がそのまま残る |

GitHub のドキュメントで 2026-12-23 に確かめられたこと、確かめられなかったこと:

- 確かめられた: 「Secret scanning alerts for users can be enabled on any free public repository that you own.」有効にする場所は Settings → Security and quality → Advanced Security → Secret Protection の Enable、その中の Push protection の Enable。
- 確かめられた: push protection は、既定では書き込み権限のある人なら理由を選んで回避できる。
- **確かめられなかった: 無料の公開リポジトリで、リポジトリ単位の push protection まで有効にできるか。** ドキュメントの該当ページには明記がなかった。公開後に設定画面で確かめる。有効にできなかった場合は、そのことを #361 に書いて洋一郎さんに知らせる。

### 3.4 スキャンの範囲

| 案 | 範囲 | 評価 |
|---|---|---|
| **A: ローカルの全 ref (推奨)** | `--log-opts=--all`。push していないブランチ、タグ、stash も入る | push する前のブランチも調べられる。約 3 秒 (2026-12-23 に計測) |
| B: `HEAD` の履歴だけ | リリースするコミットの祖先だけ | 速いが、差はほぼない。push していないブランチを見ない |
| C: 作業ツリーも (`gitleaks dir`) | コミットしていないファイルも | `target/` や `.gitignore` 済みのファイルで誤検知が出る。`--record` はもともと作業ツリーがきれいでないと走らない |

A を推奨する。GitHub 側にしかない PR ref (`refs/pull/*`) はローカルにないので、この範囲には入らない。公開前の全 ref のスキャンは mirror で済ませてある。

## 4. セキュリティ影響度判定 (Security Impact Assessment)

- Named Pipe、Unix ドメインソケット、DACL: 触らない。
- シェルコマンドの実行: xtask (開発用) が `gitleaks` を固定の引数で起動する。利用者の入力は引数に入らない。製品のバイナリには入らない。
- 暗号、鍵: 触らない。
- WebView、外部リソース: 触らない。
- リンクのパス解決、OSC: 触らない。

**Security Review: Not Required。**

ただし、次の 2 点はこの設計が守ること。

- **ログに秘密を残さない。** gitleaks は必ず `--redact` 付きで走らせる。ゲートのログは `target/qa/<run>/` に残るので、検出した値そのものは書かない。
- **偽のトークンをリポジトリに置かない。** §5.3 の確認用の文字列は実行時に 2 つの部品をつないで作り、ソースには完成形を書かない。完成形がソースにあると、履歴のスキャンがそれを検出する。

## 5. 詳細設計

### 5.1 `.gitleaks.toml` (リポジトリのルート)

```toml
# Secret scan settings for `cargo xtask qa run` (the `secrets` gate, #364, ADR 0049).
# Ask the maintainer before adding an entry: an entry lets that text through everywhere.

[extend]
useDefault = true

[[allowlists]]
description = "Not secrets: a cipher name in prose, and the id of the project board"
regexTarget = "secret"
regexes = [
  '''^ChaCha20-Poly1305$''',
  '''^PVT_kwDOA2cJY84BniYK$''',
]
```

- `regexTarget = "secret"` は、ルールが「秘密」として取り出した部分だけを比べる。行全体ではないので、同じ行に本物のトークンがあれば検出される (2026-12-23 に、暗号名と偽のトークンを 1 行に並べて確認した)。
- 項目を足すときは洋一郎さんに聞く。ライセンスの許可リスト (ADR 0047) と同じ決まりにする。

### 5.2 `xtask/src/secrets_gate.rs` (新規)

`licenses_gate.rs` と同じ形にする。起動と判定を分け、判定は純粋な関数にしてテストする。

```rust
/// Run the canary check and the history scan. The string is the gate log.
pub fn run_gate(root: &Path, timeout: Duration) -> (GateStatus, String)
```

走らせるコマンドは 3 つ。

1. `gitleaks version`: 版をログに書く。版は固定しない。
2. 確認用のスキャン (§5.3): `gitleaks dir --redact --no-banner --no-color -c <root>/.gitleaks.toml <一時フォルダー>`
3. 履歴のスキャン: `gitleaks git --log-opts=--all --redact --no-banner --no-color -c <root>/.gitleaks.toml .` (作業フォルダーは `root`)

`-c` で設定ファイルを明示する。環境変数 `GITLEAKS_CONFIG` や別の場所の設定に左右されないようにするため。

判定:

| 起きたこと | 結果 | ログ |
|---|---|---|
| gitleaks を起動できない (`NotFound`) | Fail | インストール方法 (下記) |
| 確認用のスキャンが終了コード 1 (検出あり) | 次へ進む | 「canary: found」 |
| 確認用のスキャンが終了コード 0 (検出なし) | Fail | 「スキャナーが偽のトークンを見つけなかった。`.gitleaks.toml` を確かめること」 |
| 履歴のスキャンが終了コード 0 | Pass | gitleaks の出力 |
| 履歴のスキャンが終了コード 0 以外 | Fail | gitleaks の出力 (値は伏せ字) |
| どれかがタイムアウト | Fail | そこまでの出力 |

- 確認用のスキャンが Fail でも、履歴のスキャンは走らせる。ログに両方の結果を残すため (`licenses` ゲートと同じ考え方)。
- 終了コード 1 は「検出あり」と「gitleaks 自身のエラー」の両方で返る。どちらも Fail にして出力を見せるので、区別しない。
- 確認用のスキャンだけは逆で、終了コード 1 が期待どおり。エラーで 1 が返った場合を取り違えないよう、出力に `leaks found: 1` があることも確かめる。
- **実装後の追記 (2026-12-23、ブランチ全体のレビューと実装中の確認から)。** 上の表に次の 4 点を足した。理由は ADR 0049。
  - 履歴のスキャンに `--verbose` を付ける。付けないと、検出時のログが件数だけで、ファイルもコミットもわからない。値は `--redact` で伏せ字のまま。
  - 履歴のスキャンが終了コード 0 でも、ログに `ERR` の行があるか、「N commits scanned」の N が 0 (または行がない) なら Fail。gitleaks は、中で走らせる `git log` が失敗しても「no leaks found」で 0 を返す (所有者の違う clone、`GIT_TRACE=1` で確認)。
  - リポジトリのルートに `.gitleaksignore` があれば、スキャンせずに Fail。gitleaks は、追跡していないファイルでもこれを読んで検出を隠す。
  - 履歴のスキャンに `--ignore-gitleaks-allow` を付ける。行に `gitleaks:allow` と書くだけで検出を隠せるのを止める。
- インストール方法の文言: `gitleaks is not installed: run "winget install Gitleaks.Gitleaks" (Windows) or "brew install gitleaks" (macOS)`。
- タイムアウトは `opts.timeout_build` を使う (`licenses` ゲートと同じ)。

### 5.3 確認用の偽のトークン

- 一時フォルダー (`tempfile`、xtask の依存にすでにある) に 1 ファイルを書く。
- 中身は GitHub の個人アクセストークンの形 (`ghp_` + 英数字 36 文字)。`"ghp_"` と残りを別々の定数にして、実行時につなぐ。
- 残りの 36 文字は意味のない固定の文字列。本物のトークンではない。
- 2026-12-23 に、この形の文字列を `.gitleaks.toml` 相当の設定で検出できること (終了コード 1)、ルールが 0 個の設定では検出できないこと (終了コード 0) を確かめた。
- フォルダーは `tempfile` がスキャンのあとで消す。

### 5.4 `xtask/src/run.rs`

- `GATES` を 13 個にし、`"secrets"` を `"licenses"` の直後に入れる。
- `licenses` の直後に次を足す。

```rust
// 3. secrets: the history scan and its canary
if cx.want("secrets") {
    let (status, log) = crate::secrets_gate::run_gate(root, opts.timeout_build);
    cx.log("secrets", &log);
    gates.insert("secrets".into(), status);
}
```

- 後ろのコメントの番号 (`3-5. fmt / clippy / ...`) を 1 つずつずらす。
- `--gates secrets` で単独で走らせられる (既存の仕組みのまま)。
- 記録 (`docs/qa/results/<ver>-<os>.json`) のゲート一覧に `secrets` が増える。v0.14.0 までの記録にはないので、`qa merge` / `qa status` が古い記録を読むときに困らないことを実装時に確かめる (`licenses` を足したときと同じ確認)。

### 5.5 Windows と macOS

差はない。gitleaks は両方にあり、引数も同じ。`secrets_gate.rs` に OS ごとの分岐は置かない。

### 5.6 文書

| ファイル | 変更 |
|---|---|
| `.agents/rules/process.md` | 「12 gates」を 13 に。`secrets` の説明を 1 行足す |
| `.agents/rules/cross-platform.md` | gitleaks の入れ方を「Gate 1 だけで要る道具」として足す |
| `README.md` / `README.ja.md` | QA に要る道具の節に gitleaks を足す |
| `docs/adr/0049-…md` と `docs/adr/README.md` | §7 |
| `docs/qa/qa-tooling.toml` | §6 |
| `CLAUDE.md` | Rule Navigation Index の Process の行は変えない。QA のコマンド例に `secrets` は出てこないので変更なし |

### 5.7 GitHub 側の作業 (コードの外)

- #361 の本文の「公開直後」の項目に「Secret Protection (secret scanning と push protection) を有効にする」を足す。Issue の編集なので、この設計書の承認をもって行う。
- 実際に有効にするのは公開後。この作業の範囲には入れない。

## 6. 検証戦略

### 単体テスト (`secrets_gate.rs`)

判定の関数を、起動の結果を手で作って確かめる (`licenses_gate.rs` のテストと同じやり方)。

1. gitleaks がないとき、エラーにインストール方法が入る。
2. 確認用のスキャンが検出なしで終わると Fail になり、理由がログに出る。
3. 確認用のスキャンが終了コード 1 でも `leaks found` がなければ Fail になる。
4. 履歴のスキャンが終了コード 1、またはタイムアウトなら Fail になり、出力がログに出る。
5. 両方が期待どおりなら Pass になり、ログに版と両方の結果が出る。
6. 偽のトークンの完成形が `ghp_` + 36 文字であること。

### 単体テスト (`run.rs`)

7. `secrets` が `licenses` の直後にあり、`--gates secrets` で選べる。

### QA マニフェスト (`docs/qa/qa-tooling.toml`)

- 判定の項目: 上の 1〜6 のテストを参照する。
- ホストでの実走の項目: `gate:secrets` を参照する (`licenses` の `gate:licenses` と同じ形)。これが「今のリポジトリで検出 0 件」と「偽のトークンを検出できる」の証拠になる。

### 手で確かめること (実装中に 1 回)

- `cargo xtask qa run --gates lint,secrets` が Pass する。
- `.gitleaks.toml` から `[extend]` を一時的に消すと Fail する (確認用のスキャンが効いている)。確かめたら戻す。
- 許可リストの 2 行を一時的に消すと、8 件ではなくローカルの ref にある分が検出されて Fail する。確かめたら戻す。

noriba-gallery での先行検証は対象外 (画面の変更がない)。

## 7. ADR の要否

**要る。ADR 0049** (次の空き番号) を英語で書く。

- 当てはまる基準: 「道具の採用」(gitleaks を Gate 1 の必須にする) と「プロジェクト全体の決まり」(許可リストに足す前に聞く、リリースごとに履歴を調べる)。
- 見送った案がある: `.gitleaksignore`、道具がないときのスキップ、pre-push フック、QA ゲートだけ、`HEAD` だけのスキャン。
- 同じ領域の ADR: ADR 0047 (ライセンスのゲート) と ADR 0048 (脆弱性の報告)。どちらとも矛盾しない。0047 の「道具がなければ Fail」に揃える。古い ADR への「later changes」の追記は不要。
- ADR には、公開前のスキャンの結果 (本物の秘密 0 件、履歴をそのまま公開する) も短く書く。

## 8. レビューと承認ゲート

- この設計書を洋一郎さんがレビューし、承認するまでコミットも計画の作成もしない。
- 特に見てほしい点:
  1. §3.4 のスキャンの範囲 (ローカルの全 ref)。聞かずに推奨として書いた。
  2. §5.2 の確認用のスキャン (偽のトークン)。質問には出していない追加。
  3. §3.3 の「確かめられなかった」点と、そのときの扱い。
  4. §5.7 の #361 の本文の編集。
