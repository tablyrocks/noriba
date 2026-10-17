# noriba ロードマップの GitHub Issues への移行 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `roadmap-v2.md` §5.3 と §4 v0.5.11+ のうち、まだ手を付けていない不具合・機能追加・性能改善と Task の 74 件 (B19 は欠番)を `tablyrocks/noriba` の GitHub Issues に移し、ロードマップのファイルを凍結する。

**Architecture:** Issue の本文はまず `target/issue-migration/drafts/` にローカルの Markdown (1 件 1 ファイル、先頭にメタデータ) として書き、検証スクリプトで形と根拠を確かめてから GitHub に作る。作成は ID 順に 1 件ずつ行い、ID → Issue 番号の対応を `numbers.tsv` に記録して再実行しても重複しないようにする。最後にその対応表を使って `roadmap-v2.md` に `→ #N` を書き足し、凍結する。

**Tech Stack:** `gh` 2.100.0 (REST / GraphQL)、Python 3 (検証・作成スクリプト)、Git Bash。

**Spec:** `docs/superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md` (以下「spec」。付録 A / B が Issue の一覧と切り出し方)

## Global Constraints

- 対象リポジトリ: `tablyrocks/noriba`。organization の Issue Type は `Task` (`IT_kwDOA2cJY84Asc3X`) / `Bug` (`IT_kwDOA2cJY84Asc3a`) / `Feature` (`IT_kwDOA2cJY84Asc3c`) の 3 つだけ使う。
- 判定 → Type: 不具合 = `Bug`、機能追加 = `Feature`、性能改善 = `Feature` + ラベル `performance`、T01 = `Task`。
- タイトルは英語。本文は英語が正本で、日本語は `<details><summary>日本語</summary>` で折りたたむ。根拠と出典は英語の側にだけ書く (spec §2.4 のテンプレートのとおり)。
- ラベルは spec §2.3 の表の名前と英語 description をそのまま使う。色は 領域 = 青系、OS = グレー系、`performance` = 黄系、`security` = 赤系。
- GitHub への書き込み (ラベルの作成・変更・削除、Issue の作成・編集) は、各タスクの GO ゲートで洋一郎さんの明示的な GO をもらってから実行する。
- `roadmap-v2.md` は本文を消さない・書き換えない。足してよいのは冒頭の凍結の案内と、Issue にした行への `→ #N` だけ。
- ソースコードと `docs/qa/*.toml` は変更しない (spec §4「Claude の判断」)。
- main に直接コミットしない。ブランチ `feature/roadmap-to-github-issues` でタスクごとにコミットし、merge / push は洋一郎さんの指示があってから。コミットメッセージは英語 1 行。
- 下書き・スクリプト・`numbers.tsv` は `target/issue-migration/` に置く (`/target` は gitignore 済み。リポジトリには入れない)。
- 根拠の `file:line` は main @ `6ab0d479` 時点。書く前に今の HEAD で該当行を開いて確かめ、ずれていたら今の行番号にする。

## Review Focus

1. **作成の途中で失敗して再実行** (ネットワーク、secondary rate limit) — 同じ ID の Issue を 2 件作らないこと。Task 5 の作成スクリプトは `numbers.tsv` にある ID を飛ばし、1 件作るたびに追記する (テスト: Task 5 Step 5 で 2 回目の実行が 0 件作成で終わることを確かめる)。
2. **本文の Markdown が崩れる** — `<details>` の `<summary>` の後に空行がないと中の Markdown が描画されない、シェル経由で渡すとバッククォートや日本語が化ける。本文は必ずファイルから渡し (`-F body=@file`)、検証スクリプトで空行を確かめる (Task 1 の `check_drafts.py`)。パイロット (Task 4) で実際の表示を洋一郎さんが見る。
3. **Type が付かないまま作られる** — `gh issue create` が Type を扱えない場合がある。作成は REST (`POST /repos/{owner}/{repo}/issues` の `type` フィールド) で行い、作った直後に GraphQL で `issueType.name` を読み戻して確かめる (Task 4 / Task 5)。
4. **根拠の行番号のずれ** — 下書きの `Evidence` にあるパスが存在しない、または行数が足りないものを検証スクリプトで落とす (Task 1)。
5. **`→ #N` の書き足しで roadmap の表が壊れる** — 表の行の区切り `|` を壊さない、取り消し線の行や Issue にしなかった行に書かない。Task 7 で、書き足した行の数が `numbers.tsv` から期待される行の数と一致し、`git diff` が追加の文字列だけであることを確かめる。

---

### Task 0: ブランチと設計書・計画のコミット

**Files:**
- 既存: `docs/superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md`、`docs/superpowers/plans/2026-10-18-noriba-roadmap-to-github-issues.md`

- [ ] **Step 1:** `git switch -c feature/roadmap-to-github-issues` (main @ `6ab0d479` から)
- [ ] **Step 2:** 洋一郎さんにコミットの GO をもらう (CLAUDE.md: コミット前に変更の要約を示す)
- [ ] **Step 3: Commit**

```bash
git add docs/superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md docs/superpowers/plans/2026-10-18-noriba-roadmap-to-github-issues.md
git commit -m "docs: add the design and plan for moving the roadmap to GitHub Issues"
```

---

### Task 1: 下書きの形式と検証スクリプト

**Files:**
- Create: `target/issue-migration/check_drafts.py`
- Create: `target/issue-migration/drafts/` (Task 2 / 3 が埋める)

**Interfaces:**
- Produces: 下書き 1 件 = `target/issue-migration/drafts/<ID>.md` (`<ID>` は spec 付録 A の `B01`〜`B43` / `F01`〜`F22` / `P01`〜`P09` / `T01`)。先頭にメタデータ、その後に本文:

```
---
id: B07
title: Ctrl+Shift+6 / Ctrl+Shift+2 send 0x1E / 0x00 to the shell on Windows
type: Bug
labels: area:input, os:windows
---
## Summary
...
```

- Produces: `python target/issue-migration/check_drafts.py [ID ...]` — 引数なしなら全件。問題があれば 1 行ずつ `<ID>: <理由>` を出して exit 1、なければ `OK <件数>` を出して exit 0。

- [ ] **Step 1: `check_drafts.py` を書く。** 検査すること:
  - メタデータの 4 つ (`id` / `title` / `type` / `labels`) がそろっていて、`id` がファイル名と一致する
  - `title` が ASCII だけで、120 文字以下
  - `type` が spec 付録 A の分類と一致する (`B*` = `Bug`、`F*` / `P*` = `Feature`、`T01` = `Task`)
  - `labels` が spec §2.3 の新規ラベル + `accessibility` のどれかだけで、`P*` には必ず `performance` がある。付録 A の「ラベル」列と一致するかは、スクリプトに付録 A の ID → ラベルの表を持たせて照合する (spec の表から生成してよい)
  - 本文に `## Summary`、`## Details`、`## Source` があり、`B*` には `## Evidence` もある
  - `<details>` の直後の行が `<summary>日本語</summary>`、その次が空行で、`</details>` で閉じている
  - `<details>` より前 (英語の側) に日本語の文字 (ひらがな・カタカナ・漢字) がない。例外は `## Source` の行の、引用した元の項目名
  - `## Evidence` の各行の `` `path:line` `` / `` `path:start-end` `` について、`path` がリポジトリにあり、行数が `end` 以上ある
- [ ] **Step 2: 失敗を確かめる。** 上の規則をそれぞれ 1 つずつ破る下書きを `target/issue-migration/selftest/` に用意し、`check_drafts.py` の対象をそこに向ける引数 (`--dir`) で実行する。
  Expected: 破った規則の数だけ `<ID>: <理由>` が出て exit 1。正しい下書き 1 件 (spec §2.4 の例を使った B07) だけのときは `OK 1`。
- [ ] **Step 3:** コミットはしない (`target/` は gitignore)。

---

### Task 2: 不具合 42 件の下書き (B19 は欠番)

**Files:**
- Create: `target/issue-migration/drafts/B01.md` 〜 `B43.md`

**Interfaces:**
- Consumes: Task 1 の下書き形式と `check_drafts.py`
- 材料: spec 付録 A.1 (要約・元・ラベル・根拠)、付録 B (束ねた行の切り出し方)、`roadmap-v2.md` §5.3 の該当行 (元の番号の数え方は spec 付録 A の冒頭のコマンド)、根拠のコード

- [ ] **Step 1:** 1 件ずつ、§5.3 の該当行と根拠のコードを読んでから書く。`Summary` は何が起きるか、`Details` はなぜ起きるかと直し方の手がかり (行に対策候補があれば書く)、`Evidence` は今の HEAD で確かめた `file:line`、`Source` は spec §2.4 の形で元の項目名を引用する。日本語は `Summary` と `Details` の訳。
- [ ] **Step 2:** B16 は §5.3 の 28 と 33(i) の両方を `Source` に書く。B13 / B42 / B43 のように付録 A の根拠に行番号がないものは、今の HEAD で該当箇所を探して行番号を書く (見つからなければ `Evidence` にその旨を書く)。
- [ ] **Step 3: 検証**

Run: `python target/issue-migration/check_drafts.py $(printf 'B%02d ' $(seq 1 43))`
Expected: `OK 43` (B19 を対象外にする前)

- [ ] **Step 4:** 洋一郎さんに 3〜5 件 (B07、B27、B39 など種類の違うもの) をスポットレビューしてもらう (CLAUDE.md: 外に出る文面はスポットレビューを提案する)。直しがあれば同じ傾向のものを全件見直す。

---

### Task 3: 機能追加 22 件・性能改善 9 件・Task 1 件の下書き

**Files:**
- Create: `target/issue-migration/drafts/F01.md` 〜 `F22.md`、`P01.md` 〜 `P09.md`、`T01.md`

**Interfaces:**
- Consumes: Task 1 の下書き形式と `check_drafts.py`
- 材料: spec 付録 A.2 / A.3 / A.4、§2.4 (F01〜F03 の `Source` と Details に書く要件の出典)、§2.8 (T01)

- [ ] **Step 1:** F01〜F03 は `Source` を `§4 v0.5.11+` にし、Details に spec 付録 A.2 の現状 (開ける拡張子、highlight.js の同梱、`modificationDate` が null の注意) と要件の出典を書く。
- [ ] **Step 2:** T01 のチェックリストを作る。

Run: `git ls-files '*.rs' '*.js' '*.toml' | xargs wc -l | awk '$1 > 1000 && $2 != "total"' | sort -rn`
§5.3 の 81 行目に挙がっているファイルと突き合わせ、今 1,000 行を超えているものを `- [ ] path (N lines)` で並べる。生成物 (`assets/pdfjs/` などの同梱物) は除く。`labels:` は空にする。

- [ ] **Step 3: 検証**

Run: `python target/issue-migration/check_drafts.py`
Expected: `OK 74`

- [ ] **Step 4:** 洋一郎さんに F01、F17、P02、T01 をスポットレビューしてもらう。

---

### Task 4: ラベルの作成とパイロット 2 件

**Files:**
- Create: `target/issue-migration/create_issues.py`
- Create: `target/issue-migration/numbers.tsv` (1 行 = `<ID>\t<Issue 番号>\t<URL>`)

**Interfaces:**
- Consumes: Task 1〜3 の下書き
- Produces: `python target/issue-migration/create_issues.py [--only ID ...] [--dry-run]` — `numbers.tsv` にない ID だけを ID 順 (B → F → P → T、番号順) に作り、1 件作るごとに `numbers.tsv` に追記する。作成は REST `POST /repos/tablyrocks/noriba/issues` (`title`、`body`、`type`、`labels`) を `gh api` で呼び、本文はファイルから渡す。作成直後に GraphQL で `issueType { name }` とラベルを読み戻し、下書きと違えば止まる。1 件ごとに 1 秒待つ。`--dry-run` は作らずに作る予定の ID とタイトルを出す。

- [ ] **Step 1: GO ゲート。** 作るラベル 14 個 (spec §2.3 の新規ラベルから `area:docs` を除いたもの) と色を洋一郎さんに見せて GO をもらう。`area:docs` は Task 6 で `documentation` をリネームして作る。
- [ ] **Step 2:** ラベルを作る (`gh label create <name> --description <desc> --color <hex> -R tablyrocks/noriba`)。

Run: `gh label list -R tablyrocks/noriba --limit 100`
Expected: 新規 14 個 + 既存 10 個がある

- [ ] **Step 3:** `create_issues.py` を書き、`--dry-run` で確かめる。
  Expected: 74 件、最初が `B01`、最後が `T01`
- [ ] **Step 4: GO ゲート。** パイロットとして B01 と B02 を作ってよいか GO をもらう (ID 順の先頭 2 件なので、番号の並びが崩れない)。
- [ ] **Step 5:** `python target/issue-migration/create_issues.py --only B01 B02`
  Expected: `numbers.tsv` に 2 行。読み戻しで Type が `Bug`、ラベルが `area:terminal`
  REST の `type` が効かない場合は、作成後に GraphQL `updateIssueIssueType` (`issueTypeId` は Global Constraints の ID) で付けるようにスクリプトを直し、B01 / B02 にも付ける。
- [ ] **Step 6:** 洋一郎さんに GitHub 上の B01 / B02 を見てもらう (タイトル、本文の表示、`<details>` の開閉、Type、ラベル)。直しがあれば下書きを全件直してから、B01 / B02 を `gh issue edit` で更新する。

---

### Task 5: 残り 73 件の作成

**Files:**
- Modify: `target/issue-migration/numbers.tsv`

- [ ] **Step 1: GO ゲート。** 残り 72 件を作ってよいか GO をもらう。
- [ ] **Step 2:** `python target/issue-migration/create_issues.py`
  途中で止まったら原因を直して同じコマンドを再実行する (作成済みの ID は飛ばされる)。
- [ ] **Step 3: 検証**

Run: `wc -l < target/issue-migration/numbers.tsv`
Expected: `74`

Run: `gh api graphql -f query='{ repository(owner:"tablyrocks", name:"noriba") { issues(first:100, states:OPEN) { nodes { number issueType { name } } } } }' --jq '[.data.repository.issues.nodes[] | .issueType.name] | group_by(.) | map({(.[0] // "none"): length}) | add'`
Expected: `Bug` 42、`Feature` 31、`Task` 1、`none` 2 (#2 / #3 の Type は Task 6 で付ける)

- [ ] **Step 4:** `numbers.tsv` の番号が ID 順に連番になっているか確かめる (なっていなくても困らないが、Task 7 の確認で使う)。
- [ ] **Step 5: 再実行しても重複しないことの確認**

Run: `python target/issue-migration/create_issues.py`
Expected: 0 件作成で終わる

---

### Task 6: 既存の Issue とラベルの整理

- [ ] **Step 1: GO ゲート。** #2 / #3 の変更と、ラベルの削除・リネームの GO をもらう (削除は元に戻せない)。
- [ ] **Step 2:** #2 に Type `Bug` とラベル `area:input` / `os:macos`、#3 に Type `Feature` とラベル `area:viewer` を付け、#2 から `bug` を外す。タイトルと本文は変えない。
- [ ] **Step 3:** `documentation` を `area:docs` にリネームし、description を `Documentation`、色を領域の青系にする (`gh label edit documentation --name area:docs ...`)。
- [ ] **Step 4:** `bug` / `enhancement` / `duplicate` / `wontfix` / `invalid` / `question` を削除する (`gh label delete <name> --yes`)。
- [ ] **Step 5: 検証**

Run: `gh label list -R tablyrocks/noriba --limit 100 --json name --jq '.[].name' | sort`
Expected: `accessibility`、`area:app`、`area:crash`、`area:docs`、`area:input`、`area:messaging`、`area:notifications`、`area:render`、`area:terminal`、`area:tooling`、`area:ui`、`area:viewer`、`good first issue`、`help wanted`、`os:macos`、`os:windows`、`performance`、`security` の 18 個だけ

Run: Task 5 Step 3 の GraphQL
Expected: `none` が 0

---

### Task 7: `roadmap-v2.md` の凍結と `→ #N` の書き足し

**Files:**
- Modify: `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` (冒頭、§4 の v0.5.11+ の行 (1454 行目付近)、§5.3 の表 (1483〜1569 行目付近))

**Interfaces:**
- Consumes: `target/issue-migration/numbers.tsv`、spec 付録 A の「元」列

- [ ] **Step 1:** 1 行目のタイトルの直後に凍結の案内を足す (日付は作業日):

```markdown
> **2026-10-XX: このファイルは凍結した。今後は更新しない。** 既知の不具合・機能追加・性能改善は [GitHub Issues](https://github.com/tablyrocks/noriba/issues)、完了の記録は `docs/history.md`、長期の構想は `docs/vision.md`。§5.3 の行の `→ #N` は移行先の Issue。
```

- [ ] **Step 2:** 「元」→ ID の対応 (spec 付録 A) と `numbers.tsv` から、§5.3 の行番号ごとの Issue 番号の一覧を作り、各行の項目名 (最初の `**...**` の後、`【` の前) に ` → #N` を足す (複数なら ` → #N, #M`)。§4 の v0.5.11+ の行には F01〜F03 の番号を足す。81 行目には T01 の番号を足す。手で 50 行以上を書き換えるので、スクリプトで足してよい。
- [ ] **Step 3: 検証**

Run: `git diff --word-diff=porcelain docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md | grep '^-' | grep -v '^---'`
Expected: 出力なし (削除された文字列がない = 追加だけ)

Run: `grep -c '→ #' docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` を変更前と比べる
Expected: 増えた数 = 書き足した行の数 (§5.3 で Issue にした行 + §4 の 1 行)。spec 付録 A の「元」列にある行番号の種類の数と一致する

- [ ] **Step 4: Commit**

```bash
git add docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md
git commit -m "docs: freeze roadmap v2 and link its open items to GitHub Issues"
```

---

### Task 8: `docs/vision.md` と `CLAUDE.md`

**Files:**
- Create: `docs/vision.md`
- Modify: `CLAUDE.md:19`, `CLAUDE.md:29`

- [ ] **Step 1:** `docs/vision.md` を日本語で書く (数十行)。節: v0.6.0+ (Polish)、v1.0.0 (安定版)、シェル (roadmap §5.1)、UI 依存 (§5.2)、プラットフォーム (§5.4)。各項目は 1〜2 行の要約と復活の判断基準だけにし、詳細は `superpowers/specs/2026-09-16-noriba-roadmap-v2.md` の該当節へのリンクにする。冒頭に「やることが決まったら GitHub Issue にする」と書く。
- [ ] **Step 2:** `CLAUDE.md` 19 行目を英語で書き換える: 既知の不具合・機能追加・性能改善は GitHub Issues (`tablyrocks/noriba`)、長期の構想は `docs/vision.md`、roadmap v2 は 2026-10-XX に凍結 (読み物として残る)。
- [ ] **Step 3:** `CLAUDE.md` 29 行目の `tracked in roadmap §5.3` を T01 の Issue (`#N`) を指すように書き換える。202 行目は変えない。
- [ ] **Step 4: 検証**

Run: `grep -n "roadmap" CLAUDE.md`
Expected: 19 行目は Issues / vision / 凍結の内容、29 行目は T01 の Issue 番号、202 行目は元のまま

Run: `wc -c CLAUDE.md`
Expected: 40,000 文字前後を超えない (CLAUDE.md の目安)

- [ ] **Step 5: Commit**

```bash
git add docs/vision.md CLAUDE.md
git commit -m "docs: add the vision note and point CLAUDE.md at GitHub Issues"
```

---

### Task 9: 仕上げ

- [ ] **Step 1:** spec の Status を「完了」にし、作業日と Issue 番号の範囲 (`#N`〜`#M`) を書き足す。

```bash
git add docs/superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md
git commit -m "docs: mark the roadmap to GitHub Issues migration complete"
```

- [ ] **Step 2:** ブランチ全体のレビュー (diff が docs だけであること、`roadmap-v2.md` の変更が追加だけであること、GitHub 上の 74 件と `numbers.tsv` が一致すること)。
- [ ] **Step 3:** main への merge と push は洋一郎さんの指示を待つ。
- [ ] **Step 4:** Claude のメモリ (`MEMORY.md` から辿れるもの) で roadmap §5.3 を前提にしている記述 (例: 「Roadmap renumber 後は §番号 duplicate を grep 確認」) を、移行後の運用に合わせて更新する。
