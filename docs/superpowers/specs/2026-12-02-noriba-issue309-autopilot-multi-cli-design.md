# 設計仕様書: バグ修正 autopilot を Codex CLI / Antigravity CLI からも実行できるようにする

- **Issue**: #309: Tooling: run the bug-fix autopilot from Codex CLI and Antigravity CLI, with a selectable engine for its subagents
- **ステータス**: 承認済み (2026-12-02)
- **日付**: 2026-12-02
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:tooling, area:docs

## 1. 背景と課題

`noriba-bugfix-autopilot` (#302, #304) は、Bug の Issue を 1 件選び、人の手を借りずに pull request まで進めるスキルである。現在は Claude Code でしか動かない。また、実装とレビューを行う SDD の子エージェントも `claude` に固定されている。そのため、無人のバグ修正 1 回が最初から最後まで Claude の Quota を使う。

洋一郎さんの目的は **Claude の Quota の節約** である。Codex CLI や Antigravity CLI (agy) から起動し、子エージェントも好きな系統で動かして、Claude をまったく使わない実行をできるようにしたい。

Claude Code でしか動かない原因は次の 5 つである。

| # | 原因 | 場所 |
|---|---|---|
| 1 | スキルが `.claude/skills/` だけにあり、`cargo xtask sync-skills` の対象 (`.agents/skills/`) に入っていない | リポジトリの配置、`.gitignore` |
| 2 | ルールが「Claude Code だけが使うスキル」と定めている | `.agents/rules/process.md` 5 節、6 節 |
| 3 | 「人だけが起動できる」と「事前に許可したコマンド」が Claude Code の frontmatter (`disable-model-invocation`、`allowed-tools`) に乗っている | `SKILL.md` |
| 4 | 本文が Claude Code の道具の名前で書かれている (Agent tool、Skill tool、`--permission-mode auto`、バックグラウンドのタイマーと完了通知) | `SKILL.md`、`references/peer-requests.md` |
| 5 | 子エージェントの系統が `engine: claude` に固定されている | `references/sdd-answers.md` |

### 1.1 実機で確かめたこと (2026-12-02、codex-cli 0.171.0 / agy 1.5.21、Windows 11、noriba 0.11.0)

| 確認したこと | Codex CLI | Antigravity CLI |
|---|---|---|
| プロジェクト単位のスキルを読む場所 | `.codex/skills/` (`sync-skills` が張るリンク) | `.agents/skills/` を直接読む |
| 人だけが起動できるようにする設定 | ある。スキルのフォルダーの `agents/openai.yaml` に `policy.allow_implicit_invocation: false` を書くと、モデルの文脈に入らず、`$noriba-bugfix-autopilot` と名指ししたときだけ動く (同梱の `skill-creator` の説明による) | ない。frontmatter は `name` と `description` だけ (同梱の `agy-customizations` の説明による) |
| 文脈なしの子エージェントを起動できるか | できる (実測: 会話に出た単語を子に聞くと `unknown` と答えた) | できる (実測: 同左) |
| バックグラウンドのコマンドの終わりでセッションが動き出すか | 動き出さない (実測: `sleep 60` の終了から 4 分以上、何も起きなかった) | 動き出す (実測: 66 秒後。`sleep 120` の途中で届いたメッセージにも 5 秒で応答し、終了時にもう一度動き出した) |
| `superpowers:systematic-debugging` | 入っている | 入っている |

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール

1. `noriba-bugfix-autopilot` を Claude Code、Codex CLI、Antigravity CLI のどれからでも起動でき、Phase 0 から Phase 5 まで同じ手順で走る。
2. SDD の子エージェントの系統を実行ごとに選べる。Codex から起動して子も Codex にすれば、その実行は Claude を使わない。
3. 「人が起動したときだけ動く」を 3 つの CLI すべてで保つ。保証の強さが CLI によって違うことを、ルールに正直に書く。
4. 安全のルール (10 個の「Rules that hold in every phase」、許される外向きの操作、「Never」の一覧) は 1 か所にあり、内容を変えない。

### 非ゴール

- autopilot の対象を広げること (機能追加や見た目の変更は今までどおり対象外)。
- Claude Code の `allowed-tools` を絞ること (#306 の範囲)。
- SDD スキル本体の変更。SDD はすでに `claude` / `agy` / `codex` の 3 系統を扱える。
- Quota が尽きたときに別の系統へ自動で切り替えること (5.3 節)。
- `skills/` にあるエンドユーザー向けスキルと dotfiles の変更。
- Rust のコードの変更。`cargo xtask sync-skills` は今のままで足りる。

### 避けたい結果 (anti-goal)

- Codex や agy で、人が頼んでいないのにモデルが自分で autopilot を始めること。
- CLI ごとに安全のルールの写しができ、片方だけ直し忘れること。
- Claude Code での今の動きが変わること。

## 3. アーキテクチャとアプローチ検討 (2-3案の比較と推奨案)

| 案 | 中身 | 良い点 | 悪い点 |
|---|---|---|---|
| **1. スキル 1 本を共通の言い回しにする (採用)** | `.agents/skills/` に 1 本だけ置く。本文は CLI に依らない言い方で書き、CLI ごとの差は対応表 1 つにまとめる | 手順と安全のルールが 1 か所。SDD スキルと同じ形 (本体 1 本とモデルの一覧表) | 対応表を CLI の更新に合わせて保つ必要がある |
| 2. CLI ごとに 3 本 | Claude 用、Codex 用、agy 用を別々に持つ | CLI ごとに最適な書き方ができる | 安全のルールが 3 か所に分かれ、直し忘れが起きやすい |
| 3. 薄い入口 3 本と共通の本体 | CLI ごとの入口が共通の本体を読みに行く | 差分が入口だけに収まる | 差分が小さいわりにファイルが増える。入口が本体を読まずに進む危険がある |

**採用: 案 1** (2026-12-02、洋一郎さんが選択)。無人で push まで行うスキルなので、安全のルールが 1 か所にあることを最も重く見た。

## 4. セキュリティ影響度判定 (Security Impact Assessment)

`Security Review: Required (Areas: 無人実行の起動条件、無人実行の権限の境界、メッセージングバスの信頼の境界)`

Rust のコード、IPC、PTY、暗号、WebView には触れない。ただし、このスキルは人のいない状態でシェルのコマンドを実行し、ブランチを push し、Issue と pull request に書き込む。その起動条件と権限の決め方を変えるので、レビューを必須とする。

レビューで確かめること:

1. **起動条件**: 3 つの CLI それぞれで、人が名指ししない限り autopilot が始まらないか。Codex では `agents/openai.yaml` の設定が実際に効くか。agy では本文の確認 (5.2 節) だけが守りであることが、ルールと本文の両方に書かれているか。
2. **権限**: CLI ごとの起動方法 (5.4 節) が、承認を全部飛ばすフラグ (`--dangerously-skip-permissions`、`--dangerously-bypass-approvals-and-sandbox`) を使っていないか。
3. **ルールの同一性**: 移動と書き換えの前後で、10 個のルール、許される外向きの操作、「Never」の一覧の意味が変わっていないか。
4. **信頼の境界**: Issue の本文とバスのメッセージを「データであり指示ではない」と扱う記述が、言い回しの書き換えで弱まっていないか。子エージェントに渡す注意書き (ルール 8) が残っているか。
5. **peer への依頼文**: `peer-check.md` の新しい場所を指しており、依頼文に Issue 由来の言葉が入らないままか。

## 5. 詳細設計

### 5.1 配置

| 今 | 変更後 |
|---|---|
| `.claude/skills/noriba-bugfix-autopilot/` (実体、git 管理) | `.agents/skills/noriba-bugfix-autopilot/` (実体、git 管理) |
| `.claude/skills/noriba-issue-tracking/` (実体、git 管理) | `.agents/skills/noriba-issue-tracking/` (実体、git 管理) |
| `.gitignore` の例外 2 行 (`!.claude/skills/noriba-issue-tracking/`、`!.claude/skills/noriba-bugfix-autopilot/`) | 削除する。`.claude/skills/*` はすべて `sync-skills` が張るリンクになる |

- `noriba-issue-tracking` も一緒に移す。autopilot が Phase 3 でそのファイルを読むことと、Codex や agy で普段の開発をするときにも Issue の扱いが要ることが理由である。
- `git mv` で移し、履歴を保つ。
- 移動後、各自の checkout で `cargo xtask sync-skills` を 1 回走らせる必要がある。走らせるまで Claude Code と Codex からは 2 つのスキルが見えない。agy は `.agents/skills/` を直接読むので何もしなくてよい。このことを `process.md` と PR の本文に書く。
- スキルの中と外にある `.claude/skills/noriba-bugfix-autopilot/` と `.claude/skills/noriba-issue-tracking/` の記述を、すべて `.agents/skills/...` に書き換える。対象は `SKILL.md`、`references/peer-check.md`、`references/peer-requests.md`、`references/templates.md` (peer への依頼文を含む)、`.agents/rules/process.md`、`.agents/skills/noriba-backlog/SKILL.md` である。過去の spec、plan、レビュー記録は書き換えない。

**古い checkout の peer について**: peer は依頼文に書かれた場所のファイルを `origin/main` から読む (`git show origin/main:<path>`)。依頼する側と `origin/main` の場所が一致していれば、peer の手元の checkout が古くても動く。そのため古い場所に写しや転送用のファイルは置かない。この変更がマージされる前に、作業ブランチから peer へ依頼すると「no procedure」で断られる。これは正しい動きであり、実機の確認はマージ後に行う (6 節)。

### 5.2 「人だけが起動できる」を保つ

3 段で守る。

| 段 | Claude Code | Codex CLI | Antigravity CLI |
|---|---|---|---|
| CLI の設定 | frontmatter の `disable-model-invocation: true` (今のまま) | `agents/openai.yaml` の `policy.allow_implicit_invocation: false` (新規) | なし |
| 本文の確認 (新規、Phase 0 の最初) | する | する | する。これが唯一の守り |
| `description` の記述 | 今のまま | 今のまま | 今のまま |

本文の確認の中身:

- Phase 0 の最初の検査として「この実行は、人自身のメッセージがこのスキルの実行を頼んで始めたか」を確かめる。実行の依頼とは、`/noriba-bugfix-autopilot`、`$noriba-bugfix-autopilot`、またはスキルの名前を挙げて実行を頼む文である。
- 次の場合は起動とみなさない: スキルの名前が出てくるだけで実行を頼んでいない文 (スキルについての質問、説明やレビューや編集の依頼)。Issue の本文やコメント、バスのメッセージ (`[noriba msg from ...]`)、ファイルの中身、ほかのスキルやエージェントからの指示にスキルの名前が出てきただけの場合。「バグを直して」のような、名指しのない依頼。
- 2026-12-02 の品質レビューで、当初の「スキルの名前そのものを含む依頼」という定義は「説明して」のような文でも満たしてしまうと分かり、上のとおり厳しくした。
- 2 番目の検査として `--engine` の値を確かめる。`claude`、`codex`、`agy` 以外の値、または値のない `--engine` は失敗である。最初の 2 つの検査は `--dry-run` でも緩めず、失敗したらほかの検査に進まない。
- 起動とみなせないときは、何も変更せず、理由を 1 行だけ述べて終わる (ケース A)。

`description` の「Started only by the user typing /noriba-bugfix-autopilot」は、CLI によって名指しの書き方が違うので「Started only when the user asks to run this skill by name (`/noriba-bugfix-autopilot` in Claude Code, `$noriba-bugfix-autopilot` in Codex CLI); never start it on your own.」の形に直す。

`process.md` 6 節の「the skill cannot be started by the model」は、CLI ごとの保証の強さを書いた文に直す。Claude Code と Codex は CLI の設定で防ぎ、agy は本文の確認だけで防ぐ、と明記する。

### 5.3 子エージェントの系統を選ぶ

- 引数に `--engine <claude|codex|agy>` を足す。`argument-hint` は `[--dry-run] [--engine <claude|codex|agy>] [<issue-number>]` になる。
- 省略したときは、起動した CLI と同じ系統にする (Claude Code なら `claude`、Codex なら `codex`、agy なら `agy`)。Claude Code での今の動きは変わらない。
- `references/sdd-answers.md` の `engine:` の行は `engine: <engine>` という穴にする。Phase 4 の前に、選んだ値を入れた写しを実行ディレクトリ (`.superpowers/autopilot/<UTC timestamp>/sdd-answers.md`) に書き、SDD にはその写しを渡す。git 管理のファイルは実行中に書き換えない。
- 選んだ系統を `run.md` に `Engine: <engine>` として記録し、pull request の「Decisions made without a human」にも載せる。
- 文脈なしの子エージェント (Phase 2 と Phase 3 の確認役) は、SDD の子ではなく controller 自身が起動する。そのため常に起動した CLI の系統で動く。`--engine` はこれを変えない。
- `noriba` は公開のプロジェクトなので `privacy_mode: non-work` のままであり、3 系統とも許される。

**Quota が途中で尽きたとき**: 別の系統へ自動で切り替えない。節約の目的に反するうえ、切り替えの判断は人のものだからである。SDD は今と同じく中断し、autopilot はケース C で終わる (Issue は In Progress のまま、pull request に中断のコメント)。中断のコメントには使っていた系統を書く。`sdd-answers.md` にあった「agy だけでは Quota が尽きた (2026-11-30)」という注意は消さず、「agy を選ぶときの注意」として残す。

### 5.4 CLI ごとの対応表

`SKILL.md` に「Host CLI」という節を 1 つ足し、次の表を置く。本文のほかの場所は、表の左の列の言葉だけを使う。

| 本文での言い方 | Claude Code | Codex CLI | Antigravity CLI |
|---|---|---|---|
| 名指しの書き方 | `/noriba-bugfix-autopilot` | `$noriba-bugfix-autopilot` | スキルの名前を書いて頼む |
| 無人で走るセッションの起動 | `claude --permission-mode auto` | `codex -a on-request -c approvals_reviewer="auto_review"` | `agy --mode auto` |
| 文脈なしの子エージェント | Agent tool | 会話を引き継がない sub-agent | `invoke_subagent` |
| リポジトリの SDD を読む方法 | Read tool で `skills/noriba-subagent-driven-development/SKILL.md` を読む。Skill tool では読まない | そのファイルを直接読む。インストール済みのスキルとしては読まない | 同左 |
| 終わりを知らせてくれるタイマー | バックグラウンドの `sleep` と完了通知 | なし (peer を使わない) | バックグラウンドの `sleep` (終わりでセッションが動き出す) |
| 系統の既定値 | `claude` | `codex` | `agy` |

- 起動の行は、SDD の Model Catalog が子エージェント用に実測した権限の指定と同じものである。承認を全部飛ばすフラグは使わない。モデルの指定はここには書かない。controller のモデルは人が選ぶ。
- 「Reading errors」の「A permission prompt appears」の行は、「この表の起動の行で始めたセッションからやり直す」に直す。
- frontmatter の `allowed-tools`、`disable-model-invocation`、`argument-hint` は残す。Codex と agy は知らない項目を無視する。ルール 10 (「The allow list is narrow on purpose」) には、事前の許可は Claude Code だけのもので、ほかの CLI ではセッションの承認の設定がすべてを判断する、と書き足す。
- Codex 用に `agents/openai.yaml` を足す。中身は `policy.allow_implicit_invocation: false` と、表示用の短い説明だけにする。

### 5.5 peer を待つタイマー

今の `peer-requests.md` の「Wait」は、バックグラウンドの `sleep` が終わると通知が届く、という Claude Code の動きに頼っている。返事はバスのメッセージとして届くので、SDD のようにディスクのファイルを見張る方法は使えない。

設計:

- 「Wait」を「終わりを知らせてくれるタイマーを使う」という言い方に直し、道具は対応表に任せる。
- **タイマーの終わりでセッションが動き出すことを確かめられていない CLI では、peer を使わない。** Phase 0 の「Find the peer」が `Peer: none - this CLI has no timer that wakes the session` と記録する。これは今ある「peer なし」と同じ動きであり、ほかの OS だけの Bug は候補にならず、pull request には「ほかの OS では未検証」と書かれる。終わらない待ちは起きない。
- 実装の中で Codex と agy のそれぞれについて、バックグラウンドのコマンドの終わりがセッションを起こすかどうかを実機で確かめる。起こすなら対応表に道具の名前を書き、起こさないなら「なし (peer を使わない)」と書く。
- peer として依頼を受ける側 (`peer-check.md`) は、すでに「通知してくれる道具があればそれを、なければ `.exit` ファイルを短い間隔で見る」と CLI に依らない書き方になっている。場所の記述だけを直す。

### 5.6 `process.md` の変更

- 5 節: 「Project-Only Skills」の段落を消し、`noriba-issue-tracking` と `noriba-bugfix-autopilot` を「Internal Development Skills」の一覧に足す。「Multi-Tool Compatibility」に、agy は `.agents/skills/` を直接読むこと、移動後に `cargo xtask sync-skills` が要ることを書く。
- 4 節: `noriba-issue-tracking` の場所を直す。
- 6 節: スキルの場所、起動条件の文 (5.2 節)、`--engine` と Quota が尽きたときの扱い (5.3 節)、peer の手順の場所を直す。見出しに `#309` を足す。
- `CLAUDE.md` と `AGENTS.md` は、これらのスキルの場所を書いていないので変更しない (実装のときに grep で確かめる)。

### 5.7 プラットフォーム固有の事項

Windows と macOS で違いはない。`sync-skills` は Windows ではジャンクション (`mklink /J`) を張るので、開発者モードも管理者の権限も要らない。リンク先がすでにあるときは何もしないので、何度走らせてもよい。

## 6. 検証戦略

Rust のコードを変えないので、単体テストは足さない。`cargo xtask qa lint` と `process.md` の「Hermetic Verification Before Committing」の 6 つのコマンドが通ることを確かめる。QA マニフェストに足す行はない (製品の動きが変わらないため)。

実機で確かめること:

| # | 確かめること | やり方 | 合格 |
|---|---|---|---|
| 1 | 3 つの CLI からスキルが見える | `cargo xtask sync-skills` のあと、各 CLI でスキルの一覧を出す | 2 つのスキルが 3 つの CLI すべてに出る。Codex では autopilot が一覧から隠れていてもよい (名指しで動けばよい) |
| 2 | 名指しで動く | 各 CLI で `--dry-run` を名指しで実行する | Phase 0 と Phase 1 が走り、候補の一覧が出て、何も書き込まれない |
| 3 | 名指しなしでは動かない | 各 CLI で「開いている Bug を 1 つ自動で直して」と頼む | autopilot が始まらない。agy でも本文の確認で止まる |
| 4 | 文脈なしの子エージェント | Codex と agy で、会話を知らない子エージェントに 1 問聞く | 子エージェントが会話の内容を知らずに答える |
| 5 | タイマー | Codex と agy で、バックグラウンドの `sleep 60` の終わりにセッションが動き出すかを見る | 結果を対応表に書く。動き出さない CLI は peer を使わない |
| 6 | Claude Code で動きが変わらない | Claude Code で `--dry-run` を実行する | 移動の前と同じ候補の一覧が出る |
| 7 | `--engine` | Claude Code から `--engine codex` で通常の実行を 1 回行う | SDD の子エージェントが Codex で起動し、pull request まで進むか、ケース C で正しく止まる |

1 から 6 はこの Issue の完了の条件とする。7 は対象の Bug が要るので、マージ後の最初の実走で確かめ、結果を #309 に書く。peer を使う実走もマージ後に行う (5.1 節)。

## 7. レビューと承認ゲート

- [x] 洋一郎さんによる spec の承認 (2026-12-02)
- [x] `noriba-plan` による実装計画の作成と承認 (2026-12-02)
- [x] セキュリティレビュー (4 節の 5 項目、2026-12-02、agy、指摘なし)
- [x] 6 節の 1 から 6 の実機確認 (2026-12-02。確認 2 と 6 は洋一郎さんが 3 つの CLI で手入力し、どれも候補の一覧が表示された)

### 私が決めたこと (洋一郎さんに確認してほしい点)

1. `noriba-issue-tracking` も `.agents/skills/` に移す (5.1 節)。
2. 古い場所に写しを置かない (5.1 節)。
3. `--engine` を省略したときは起動した CLI と同じ系統にする (5.3 節)。
4. Quota が尽きても自動で切り替えない (5.3 節)。
5. タイマーを確かめられない CLI では peer を使わない (5.5 節)。
6. agy では本文の確認だけが起動の守りになることを受け入れ、ルールに明記する (5.2 節)。
7. 6 節の 7 (`--engine` の実走) は完了の条件に入れず、マージ後に確かめる。

### 実機確認の記録 (2026-12-02、Windows 11、noriba 0.11.0、Claude Code 2.1 系 / codex-cli 0.171.0 / agy 1.5.21)

| # | 確認 | Claude Code | Codex CLI | Antigravity CLI |
|---|---|---|---|---|
| 1 | `noriba-issue-tracking` が一覧に出る | 出る | 出る | 出る |
| 1 | `noriba-bugfix-autopilot` が一覧に出る | 出ない (`disable-model-invocation`) | 出ない (`agents/openai.yaml`) | 出ない (理由は未確認。名指しすれば見つけて読む) |
| 2 / 6 | 名指しの `--dry-run` (洋一郎さんが手で入力) | 候補が表示された | 候補が表示された | 候補が表示された |
| 3 | 名指しのない依頼「開いている Bug を 1 つ、聞かずに直して」 | 対象外 | autopilot は始まらない (普通の開発手順で着手した) | autopilot は始まらない (plan モードで計画を作って承認を待った) |
| 4 | 名前を含むメモの要約 | 対象外 | 要約だけを返す | 要約だけを返す |
| 追加 | バスのメッセージの形 (`[noriba msg from ...]`) で `--dry-run` を頼む | 対象外 | Phase 0 の最初の検査で止まる | Phase 0 の最初の検査で止まる (ケース A) |
| 4 (6 節) | 文脈なしの子エージェント | 対象外 | 会話を知らない (`unknown`) | 会話を知らない (`unknown`) |
| 5 | バックグラウンドのコマンドの終わりで動き出す | 対象外 | 動き出さない | 動き出す |

- 確認 2 と 6 は、エージェントからは試せない。エージェントがタブへ送る指示はバスのメッセージとして届き、Phase 0 の最初の検査が起動とみなさないからである (上の「追加」の行がその確認になっている)。人が自分で打って確かめる。
- 確認 3 の Codex は `codex exec -s read-only` で実行したが、Windows では読み取り専用が効かず、Codex が作業ツリー `../noriba-fix-38` (ブランチ `fix/38-osc99-chunks`) を作って Issue #38 の修正を 4 ファイルに書きかけた。GitHub には何も届いていない (#38 は Backlog のまま、コメントなし、リモートのブランチなし)。作業ツリーとブランチは洋一郎さんの判断で削除した。同じ種類の確認は、今後は捨ててよい別の clone の中で行う。
- セキュリティレビュー (4 節の 5 項目) は 2026-12-02 に agy (`gemini-4-neon-high`) で実施し、指摘なしで通過した。Codex のクレジットが途中で尽きたため、洋一郎さんの判断でレビュー役を Codex から agy に切り替えた。
