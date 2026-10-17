# noriba ロードマップの GitHub Issues への移行 — 設計

**Status:** ✅ 2026-10-18 完了 (Issue #4〜#77 の 74 件を作成、ラベルを 18 個に整理、`roadmap-v2.md` を凍結)
**作成日:** 2026-10-18
**Author:** 洋一郎さん (方針) + Claude Code (draft)
**対象:** `tablyrocks/noriba` (GitHub、organization `tablyrocks`)

---

## 1. 目的と背景

ロードマップは `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` (1,722 行・約 400 KB) で管理してきた。
洋一郎さんの困りごとは「全体を見たいたびに、エージェントに『ロードマップを教えてください』と頼まないといけない」こと。
ファイルが大きすぎて人が直接読む形になっておらず、まだ手を付けていない作業 (§5.3 の既知の問題など) が
完了の記録と同じファイルに埋もれている。

これから手を付ける作業を GitHub Issues に移し、洋一郎さんが GitHub を開けば自分で見られる状態にする。
GitHub Projects のボード (https://github.com/orgs/tablyrocks/projects/2、作成済み) への載せ込みは**この設計の範囲外**で、あとで別に行う。

### 成功の姿

- 既知の不具合・機能追加・性能改善が Issue として GitHub 上に並び、それぞれに種類 (Issue Type) と領域・OS・性質のラベルが付いている。
- 各 Issue を開けば、何が問題で、コードのどこを見ればよいか (`file:line`) が分かる。
- `roadmap-v2.md` は凍結され、今後は更新しない。凍結後もこれまでの参照 (約 100 ファイル) は読める。
- `CLAUDE.md` からロードマップの §5.3 を指す記述がなくなり、既知の問題の置き場所が Issues だと分かる。

### やらないこと (Non-goals)

- GitHub Projects のボードへの追加、優先度・バージョン (マイルストーン) の設定。
- v0.6.0+ / v1.0.0 / §5.1 (シェル) / §5.2 (UI 依存) / §5.4 (プラットフォーム) を Issue にすること (洋一郎さんの判断: Issue にしない)。
- 不具合の修正そのもの。
- 完了済みの版 (§2・§3) の記録の移動 (`docs/history.md` と重なっているので、そのまま残す)。

### 失敗とみなすこと (Anti-goals)

- 解決済みのものや、3 つの軸に当てはまらないもの (リファクタだけ等) が Issue になって、一覧が読みにくくなる。
- 1 件の Issue に複数の独立した問題が詰め込まれ、開いても何をすればよいか分からない。
- `roadmap-v2.md` を消したり書き換えたりして、過去の判断の経緯や既存のリンクが追えなくなる。
- 英語と日本語の内容が食い違い、どちらを信じればよいか分からない。

---

## 2. 決定事項 (洋一郎さんと合意済み)

### 2.1 何を Issue にするか

判断軸 (洋一郎さん):

- **不具合**に相当すると判断できるもの
- 明確な**機能追加**
- 明らかに**性能改善**が見込めるもの
- 残作業 (先送り・Minor 群) も、上の 3 つのどれかに当てはまれば対象
- **解決済み**と思われるものは対象外

この軸で §5.3 の 76 行 (表の 82 行から取り消し線つきの 6 行を除く) をばらして 135 項目にし、
4 つのサブエージェントが main @ `6ab0d479` のコードと `docs/history.md` を見て判定した。
さらに境界の 9 項目は洋一郎さんが対象外とした (開発ツールの不具合 2、「今のままでよい」と決めたもの 1、
効果の小さい性能改善 3、行に「不要」とあるもの 1、確認の結果不具合ではなかったもの 2)。
§4 の v0.5.11+ (ファイルビューアの拡張の残り) の 3 項目は、それぞれ 1 件の Issue にする。

結果: **73 件** (不具合 42 / 機能追加 22 / 性能改善 9)。一覧は付録 A。
(当初は不具合 43 件。B19「CLI モードの出力で CP_UTF8 を設定していない」は下書きの段階で、Rust の標準出力はコンソールに WriteConsoleW で書くのでコードページに依らず、`SetConsoleOutputCP` は親のコンソールを変えたまま残す、と分かり、2026-10-18 に洋一郎さんの判断で対象外にした。ID は振り直さない)
このほかに、今も生きている運用 (1,000 行を超えたファイルの追跡) の置き場として Type `Task` の Issue を 1 件作る (§2.8)。合計 **74 件**。

### 2.2 Issue Type

organization に既にある 3 つ (`Task` / `Bug` / `Feature`) をそのまま使う。増やさない。

| 判定 | Issue Type |
|---|---|
| 不具合 | `Bug` |
| 機能追加 | `Feature` |
| 性能改善 | `Feature` + ラベル `performance` |

`Task` は今後のリファクタやリリース作業の受け皿。今回は §2.8 の 1 件だけに使う。

### 2.3 ラベル

ラベルは「領域 (`area:`)・OS (`os:`)・性質」の 3 種類に絞る。種類は Issue Type、却下や重複はクローズ理由
(Not planned / Duplicate)、優先度とバージョンは後で Projects のフィールドとマイルストーンに任せる。

**削除する既存ラベル:** `bug`, `enhancement`, `duplicate`, `wontfix`, `invalid`, `question`

**置き換える既存ラベル:** `documentation` → `area:docs` (付いている Issue があれば付け替えてから削除。リネームでもよい)

**残す既存ラベル:** `accessibility`, `good first issue`, `help wanted`

**新規ラベル:**

| ラベル | 説明 (GitHub の description、英語) |
|---|---|
| `area:terminal` | VT parsing and terminal state |
| `area:render` | Drawing, glyphs and frames |
| `area:input` | Keyboard, mouse and IME |
| `area:ui` | Sidebar, modals, settings, themes, menus and windows |
| `area:app` | Startup, workspace persistence and CLI modes |
| `area:crash` | Crash diagnostics |
| `area:viewer` | File viewer (Markdown and PDF) |
| `area:notifications` | Attention state and OS notifications |
| `area:messaging` | Terminal messaging (`noriba-cli msg`) |
| `area:tooling` | QA runner, build and crate metadata |
| `area:docs` | Documentation |
| `os:windows` | Windows only |
| `os:macos` | macOS only |
| `performance` | Expected performance improvement |
| `security` | Security hardening or a security-relevant defect |

色は種類ごとに系統を揃える (領域 = 青系、OS = グレー系、`performance` = 黄系、`security` = 赤系)。具体的な色コードは作業者に任せる。

`os:` は片方の OS だけに関わる Issue にだけ付け、両 OS に関わるものには付けない。各 Issue のラベルは付録 A の「ラベル」列のとおり。

### 2.4 言語と本文の形

- **タイトルは英語。** 付録 A のタイトルは日本語の要約なので、作業者が英語にする (短く、何が起きるかが分かる文にする。例: `Ctrl+Shift+6 / Ctrl+Shift+2 send 0x1E / 0x00 to the shell on Windows`)。
- **本文は英語を正本とし、日本語を `<details>` で折りたたんで併記する。** 食い違ったら英語が正しい。
- 併記は最初の本文だけ。あとから付けるコメントはどちらか 1 言語でよい。
- 根拠 (`file:line`) と出典は英語の側にだけ書く。

本文のテンプレート:

````markdown
## Summary
<one or two sentences: what goes wrong / what is wanted>

## Details
<why it happens or what the feature does; enough to start work>

## Evidence
- `<path>:<line>` <what it shows>

## Source
Migrated from `docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md` §5.3, "<元の行の項目名 (日本語のまま)>".

<details>
<summary>日本語</summary>

<Summary と Details の日本語訳>
</details>
````

- 性能改善と機能追加では `Evidence` を省いてよい (根拠がある場合は書く)。
- v0.5.11+ の 3 件の `Source` は `§4 v0.5.11+` とし、要件の出典 (`docs/superpowers/specs/2026-10-01-noriba-file-viewer-discussion.md`、PDF は `docs/superpowers/specs/2026-10-14-noriba-v0.5.8-pdf-viewer-design.md` の要件 D / R4) を Details に書く。
- 内容は付録 A の行に対応する §5.3 の行の記述 (と根拠のコード) から書き起こす。§5.3 の行が複数の項目を束ねている場合 (付録 A の「元」が `62(c)` のようなもの) は、その項目の部分だけを書く。

### 2.5 `roadmap-v2.md` の扱い — 凍結して残す

- ファイルの冒頭 (タイトルの直後) に凍結の案内を足す: 「2026-10-XX に GitHub Issues へ移行。今後は更新しない。既知の不具合・機能追加・性能改善は GitHub Issues、完了の記録は `docs/history.md`、長期の構想は `docs/vision.md`」。
- 本文は消さない、書き換えない。例外は次の 1 点だけ:
- §5.3 の表で Issue にした行と、§4 の v0.5.11+ の行に、作成した Issue 番号を書き足す (例: 項目名の後ろに `→ #12`)。1 行が複数の Issue になった場合は全部の番号を書く。Issue にしなかった行には何も書かない。
- 理由: 約 100 ファイル (plans 40、specs 36 など) が `roadmap-v2.md` を節番号つきで参照しており、消すと過去の判断の経緯が追えなくなる。

### 2.6 長期の構想 — `docs/vision.md` を新設

Issue にしない v0.6.0+ / v1.0.0 / §5.1 / §5.2 / §5.4 を、`docs/vision.md` に短くまとめる (目安: 数十行、日本語)。
各項目は 1〜2 行の要約と、いつ復活を判断するか (roadmap の「復活判定基準」) だけを書き、詳細は `roadmap-v2.md` の該当節へのリンクで済ませる。
ファイル名 `docs/vision.md` は洋一郎さんの合意済み。

### 2.7 `CLAUDE.md` の更新

- 19 行目の `Roadmap: ... (§5.3 = known issues, backlog).` を、既知の問題は GitHub Issues (`tablyrocks/noriba`)、長期の構想は `docs/vision.md`、`roadmap-v2.md` は 2026-10-XX で凍結、という内容に書き換える。
- 29 行目 (`files over the guideline are tracked in roadmap §5.3`) は、§2.8 の Task Issue を指すように書き換える。
- 202 行目 (`hook_dir_if_complete` yet, roadmap §5.3) は事実の記述なので、凍結した `roadmap-v2.md` を指したままでよい (書き換えない)。
- Project の節の "Release history lives in `docs/history.md`" はそのまま。release の完了を roadmap に書き足す運用はなくなる (完了の記録は今までどおり `docs/history.md`、該当 Issue はクローズする)。

### 2.8 1,000 行を超えたファイルの追跡 — Task Issue を 1 件

`CLAUDE.md` の「1,000 行の目安を超えたファイルは roadmap §5.3 で追跡する」は今も生きている運用なので、凍結したファイルには置けない。
Type `Task` の Issue を 1 件作り (付録 A.4 の T01)、超えているファイルをチェックリストで持つ。

- タイトル例: `Split source files over the 1,000-line guideline`
- 本文はほかの Issue と同じ形 (英語が正本 + 日本語の折りたたみ)。チェックリストは §5.3 の 81 行目 (「1,000 行の目安を超えたファイル」) にあるファイルと、作業時点で実際に 1,000 行を超えているファイルを突き合わせて作る (`wc -l` などで確かめる)。`router.rs` / `metal/canvas.rs` のように §5.3 で個別の行になっているものも含める。
- ラベル: なし (領域をまたぐため)。
- 今後、ファイルが 1,000 行を超えたらこの Issue のチェックリストに足し、分割したらチェックを付ける。

§5.3 で Issue にしなかったそのほかの 42 件は、凍結した `roadmap-v2.md` に記録として残すだけにする。

---

## 3. 既存の Issue

- #2「macOSでプロジェクト名の日本語入力が正しく動かない」: Type `Bug`、ラベル `area:input` + `os:macos` を付け、`bug` ラベルを外す。タイトルと本文は変えない。
- #3「ファイルパスをクリック可能にし、それにより内蔵ビューワーで開けるようにする」: Type `Feature`、ラベル `area:viewer` を付ける。タイトルと本文は変えない。
- 74 件はどちらとも重ならない。

---

## 4. 作業者に任せること

- 作業の順序と手段 (`gh` CLI / GraphQL / スクリプト)。ただし既存ラベルの削除は、#2 に Type を付けて新ラベルに付け替えた**後**にする。
  - 参考: organization の Issue Type の ID は GraphQL の `organization(login:"tablyrocks") { issueTypes }` で取れる (2026-10-18 時点で Task / Bug / Feature の 3 つ)。現在の `gh` トークンで読める。Projects は `read:project` スコープがないが、この設計では不要。
- 英語のタイトルと本文、日本語訳の文面。
- ラベルの色コード。
- Issue を作る順番 (付録 A の ID 順を推奨。番号が ID 順に並ぶと `roadmap-v2.md` への書き足しが楽)。
- 作業ブランチ名と、ドキュメントの変更 (`roadmap-v2.md` / `CLAUDE.md` / `docs/vision.md` / この設計書) のコミットの切り方。main への直接コミットはしない (feature ブランチ → ローカル merge)。

### Claude の判断 (洋一郎さんの確認待ち)

- **コードと QA マニフェストにある「roadmap §5.3」への言及は書き換えない。** 該当: `crates/noriba-gui/src/app/input/router.rs:253` (B07)、`crates/noriba-gui/src/platform/windows/viewer/webview.rs:345` (B25)、`crates/noriba-gui/tests/macos_events/viewer.rs:161`、`crates/noriba-gui/tests/modal_terminal_settings.rs:1056` (B13)、`docs/qa/render.toml:285`、`docs/qa/sidebar.toml:6`、`docs/qa/viewer.toml:946`。凍結後も `roadmap-v2.md` は読め、Issue にした行には `→ #N` が付くので辿れる。書き換えるとソース・QA に手が入り、両 OS の Gate 1 の記録との関係を考える必要が出るため、今回はドキュメントだけの変更に留める。該当の Issue を直すときに、そのコメントも Issue 番号に書き換える。
- **security ラベルの Issue (B39 / B40 / F17 / F18 / F22) も、ほかと同じように根拠と `file:line` を書く。** 同じ内容が `roadmap-v2.md` にすでに書かれていて、リポジトリを公開すれば読めるので、Issue だけ伏せても意味がない。公開前に扱いを見直す場合は別途。

### 守ること

- GitHub への書き込み (ラベルの作成・削除、Issue の作成・編集) は外に見える操作なので、実行の直前に洋一郎さんの明示的な GO をもらう。まとめて作る前に 1〜2 件だけ作って見てもらうのが望ましい。
- 根拠の `file:line` は main @ `6ab0d479` 時点のもの。作業時に main が進んでいたら、該当行がまだ合っているかを確かめてから書く。
- 付録 A の判定に疑問が出た項目は、勝手に足し引きせず洋一郎さんに確認する。
- コミット・push は洋一郎さんの指示があってから。

---

## 5. 確認事項 (洋一郎さん)

なし (2026-10-18 にすべて回答済み: `docs/vision.md` の名前、1,000 行超のファイルは Task Issue、そのほかの残作業は凍結したファイルに残す)。

---

## 付録 B. 束ねた行の切り出し方

付録 A の `n(x)` が、§5.3 の行のどの部分を指すか。行の中でこの言葉を探す。

| 元 | 行の中の該当部分 |
|---|---|
| 26(a) | signal の claim に負けた側が、勝った側の書き込みを待たずに chain / raise する |
| 26(c) | `si_code <= 0` のとき fault_address を None にする |
| 33(b) | ⌘-Tab で他のアプリへ移ると `cycling_project` が pending のまま残る (`windowDidResignKey:` での確定が対策候補) |
| 33(i) | Task 8c: `GeometryTracker.pre_zoom` が un-zoom 後もクリアされない (28 と同じ原因なので B16 にまとめる) |
| 45(a) | サイドバーのスクロール本体 (展開時・畳んだ列) |
| 45(b) | 畳んだ列で、はみ出したセルのホバーがカードの外に描かれる |
| 60(a)〜(d) | `--json` / 短縮 ID (`term-1@HOST`) / `msg list` の `AUTO-ENTER / DESCRIPTION` 列 / ステルス |
| 61(b) | `deliver_plan` の予算 (`CONNECT_TIMEOUT` × 候補) を偽造レコードで使い切らせられる |
| 62(a) | 同ランクの IPv4 を mdns-sd の `HashSet` 順で試すため、到達不能な方が先だと 1.5 s 無駄になる |
| 62(b) | 直前の browse でレートリミットにかかり +1 s |
| 62(c) | 連続した `msg send` がワーカー 1 本で直列になり、2 本目が IPC の 5 s に引っかかる |
| 62(d) | IPv4 の候補がないときも接続失敗と同じエラー文になる |
| 62(e) | ロール宛ての送信が古い (stale) ピアで止まり、ほかのピアに届かない |
| 63(a)〜(f) | チャネルバインディング / passcode・master key の `zeroize` / IPv6 リスナー / join 状態の永続化 / Rename 後の master key 変更の警告 / 配送 ACK |
| 63(j) | sanitizer の Cf (bidi override / zero-width) 除去 |
| 63(k) | `MasterKey::derive` / `ServiceDaemon::new` の UI スレッド外への移動 |
| 64(a) | `msg join` がロールの文字を検証しない |
| 64(b) | join していない端末から送ったときの「返信できない」注意 |
| 66(a) | `getDocument` の同期 `TypeError` が「古い版」として握りつぶされる |
| 80(2) | フレーム p50 が目標 10 ms にわずかに届かない (続けるなら Windows の部分フレーム) |
| 82(3) | bake のクロージャが panic すると bake context が途中の状態で残る |
| 82(12) | `WM_SYSCHAR` がリピート回数を見ない |
| 82(14) | プレビューの倍率が変わるとグリフキャッシュが入れ替わる |

---

## 付録 A. 登録する Issue (74 件: Bug 42 / Feature 31 / Task 1)

「元」は `roadmap-v2.md` §5.3 の表のデータ行を上から数えた番号 (取り消し線つきの行も数える。見出し行と区切り行は数えない)。
`n(x)` は、その行に束ねられた項目のうちの 1 つ。次のコマンドで同じ番号を再現できる:

```sh
sed -n '1483,1569p' docs/superpowers/specs/2026-09-16-noriba-roadmap-v2.md \
  | grep -E '^\| ' | grep -vE '^\| (項目|---)' | nl
```

根拠は main @ `6ab0d479`。パスは `crates/` を省略している。

### A.1 不具合 — Type `Bug` (42 件、B19 は欠番)

| ID | 内容 (日本語の要約) | 元 | ラベル | 根拠 |
|---|---|---|---|---|
| B01 | DCS / SOS / PM / APC の文字列が画面にそのまま表示される | 15 | area:terminal | noriba-terminal/src/parser.rs:34-42, terminal/vt/esc.rs:21 |
| B02 | RIS (`ESC c`) が未対応で `reset` が端末を完全には初期化しない | 17 | area:terminal | noriba-terminal/src/terminal/vt/esc.rs:10-26 |
| B03 | BCE が未対応で、消去したセルが現在の背景色にならない | 18 | area:terminal | noriba-terminal/src/terminal/edit.rs:87,124 |
| B04 | XTVERSION が noriba-terminal のバージョン (0.0.1) を返す | 12 | area:terminal | noriba-terminal/src/terminal/vt/csi.rs:267 |
| B05 | 囲み文字の縮小倍率が 0.5 固定で、フォントによっては細くなりすぎる | 2 | area:render | noriba-render/src/grid/mod.rs:420 |
| B06 | リサイズの reflow で、全角文字の続きセル上のカーソルが 1 列右にずれる | 25 | area:terminal | noriba-terminal/src/terminal/ops.rs:770-783 |
| B07 | Ctrl+Shift+6 / Ctrl+Shift+2 がシェルに 0x1E / 0x00 を送る | 46 | area:input, os:windows | noriba-gui/src/app/input/router.rs:255-259 |
| B08 | AltGr+Shift+V / C がクリップボードのショートカットとして動く | 47 | area:input, os:windows | noriba-gui/src/shortcut.rs:254 |
| B09 | Alt+キー (`WM_SYSCHAR`) がキーリピート回数を無視する | 82(12) | area:input, os:windows | noriba-gui/src/app/input/router.rs:535 |
| B10 | 構造的なウィジェットへの左クリックがマウス操作対応のアプリに届く | 30 | area:input | noriba-gui/src/app/input/router.rs:708-725 |
| B11 | 左ボタンの release を取りこぼすと、次の左クリックまで右クリックが効かない | 32 | area:input | noriba-gui/src/app/input/router.rs:277-283,647 |
| B12 | ⌘-Tab で他のアプリに移ると、プロジェクトの巡回が確定しないまま残る | 33(b) | area:input, os:macos | noriba-gui/src/app/input/router.rs:480-507 |
| B13 | ウィンドウが低いと Settings の行がフッターに重なる | 31 | area:ui | Settings モーダル 540 × 600 DIP、スクロールなし |
| B14 | 畳んだサイドバーで、はみ出したセルのホバーがカードの外に描かれる | 45(b) | area:ui | noriba-gallery/src/widgets/sidebar_rail.rs:112 |
| B15 | シートの表示中にログアウト / 再起動を AppKit が拒むことがある | 40 | area:ui, os:macos | docs/history.md:1004-1006 (WillPowerOff の処理なし) |
| B16 | ズーム中に救出 / un-zoom したウィンドウの `pre_zoom` が古いまま残る | 28, 33(i) | area:ui, os:macos | noriba-gui/src/cocoa_geometry.rs:180-184,217-228 |
| B17 | 無効な `--shell` を指定しても workspace.toml を読み込み (リネームし) てしまう | 34 | area:app | noriba-gui/src/app/boot.rs:143,146 |
| B18 | タイトルが変わるたびに workspace.toml を書き直し、一時的なタイトルまで保存される | 3 | area:app | noriba-gui/src/app/sync.rs:69-79, state/persist.rs:312 |
| B20 | minidump をプロセス内で書くため、クラッシュ時に固まりうる | 14 | area:crash, os:windows | noriba-gui/src/crash/minidump.rs:53 |
| B21 | SEH 経路で同じスレッドが `CRASH_ONCE` に再入するとデッドロックする | 29 | area:crash, os:windows | noriba-gui/src/crash/seh_handler.rs:30-31 |
| B22 | signal の取り合いに負けたスレッドが、書き込みを待たずに終了する | 26(a) | area:crash, os:macos | noriba-gui/src/crash/signal_handler.rs:360-372 |
| B23 | `si_code <= 0` のシグナルで、クラッシュレポートの fault_address が誤る | 26(c) | area:crash, os:macos | noriba-gui/src/crash/signal_handler.rs:293-299 |
| B24 | Cargo.toml の repository が実際のリポジトリ (tablyrocks/noriba) と違う | 38 | area:tooling | Cargo.toml:20 |
| B25 | WebView2 のページが応答しなくなっても何もしない | 43 | area:viewer, os:windows | noriba-gui/src/platform/windows/viewer/webview.rs:345-358 |
| B26 | FSEvents のストリームを作り直すとき、ほかのフォルダの変更を取りこぼしうる | 42 | area:viewer, os:macos | noriba-gui/src/viewer/watch.rs:226-232 |
| B27 | Markdown の見出しへのリンク (`[概要](#概要)`) が動かない | 77 | area:viewer | noriba-viewer/src/markdown.rs:25-31 |
| B28 | PDF: ズームすると遠いページの text layer が消え、ページをまたぐ選択で文字を拾えない | 65 | area:viewer | noriba-viewer/assets/pdf-view.js:274-282 |
| B29 | PDF: 切り替えの読み込み中にファイルが変わると、1 ページ目・幅合わせで開き直す | 72 | area:viewer | noriba-viewer/assets/pdf-view.js (`open`) |
| B30 | PDF: `getDocument` の同期 TypeError を握りつぶし、エラーが表示されない | 66(a) | area:viewer | noriba-viewer/assets/pdf-view.js:384 |
| B31 | PDF: Enter で固定した注釈のポップアップが、クリックするまでポインタを受けない | 74 | area:viewer | noriba-viewer/assets/pdf-view.js:245-251 |
| B32 | PDF: 注釈のポップアップの縦位置が、見えている範囲から外れうる | 75 | area:viewer | noriba-viewer/assets/pdf-view.js:200-210 |
| B33 | 通知の許可バナーに答えないと、再起動まで通知が溜まり続ける | 51 | area:notifications, os:macos | noriba-gui/src/platform/macos/os_notify.rs:264-267,326 |
| B34 | Hide Message をオンにしても、すでに出ている通知の本文が隠れない | 52 | area:notifications | noriba-gui/src/os_notify/planner.rs:106-123 |
| B35 | 入力待ちが 1 フレームの間に終わって入り直すと、古い通知が残る | 53 | area:notifications | noriba-gui/src/os_notify/planner.rs:96-102 |
| B36 | OSC 99 の同じ id の 2 つ目の title / body が追記されず上書きされる | 50 | area:terminal | noriba-terminal/src/terminal/vt/osc.rs:92-93 |
| B37 | 連続した `msg send` の 2 本目が IPC の 5 秒タイムアウトにかかる | 62(c) | area:messaging | noriba-gui/src/messaging/host.rs:649-662 |
| B38 | ロール宛ての送信が古いピアで止まり、生きている別のピアに届かない | 62(e) | area:messaging | noriba-gui/src/messaging/host.rs (`send_can_stop`) |
| B39 | 偽の mDNS レコードで配送の予算を使い切らせ、ロール宛ての送信を妨げられる | 61(b) | area:messaging, security | noriba-gui/src/messaging/host.rs:37-39,413-427 |
| B40 | sanitizer が bidi / 幅ゼロ文字 (Cf) を落とさず、表示を偽装できる | 63(j) | area:messaging, security | noriba-gui/src/messaging/sanitize.rs:9-16 |
| B41 | IPv4 の候補がないときも、接続失敗と同じエラー文になる | 62(d) | area:messaging | noriba-gui/src/messaging/host.rs:212 |
| B42 | `msg join` がロール名の文字 (空白 / `@` / `]`) を検証しない | 64(a) | area:messaging | 検証コードなし |
| B43 | グリフの bake 中に panic すると、bake context が途中の状態で残る | 82(3) | area:render, os:windows | noriba-render/src/d2d (glyph cache) |

### A.2 機能追加 — Type `Feature` (22 件)

| ID | 内容 (日本語の要約) | 元 | ラベル |
|---|---|---|---|
| F01 | ビューア: コードファイルの表示 (シンタックスハイライト + 行番号)。今は `.md` / `.markdown` / `.pdf` しか開けない (noriba-viewer/src/resolve.rs:30-39)。highlight.js は Markdown のコードブロック用に同梱済み (noriba-viewer/assets/viewer.js:54) | §4 v0.5.11+ | area:viewer |
| F02 | ビューア: 画像ファイル (PNG / JPG / SVG) の表示。Markdown 内の画像は表示できる (resolve.rs:40) が、画像ファイル単体は開けない | §4 v0.5.11+ | area:viewer |
| F03 | PDF: 前回の読み込みから増えた注釈を目立たせる (要件 D)。PyMuPDF の注釈は `modificationDate` が null (v0.5.8 spec R4) なので「新しい」の判定方法を設計で決める | §4 v0.5.11+ | area:viewer |
| F04 | サイドバーのスクロール (展開時・畳んだ列) | 45(a) | area:ui |
| F05 | System テーマ (OS の Dark / Light 設定に自動で合わせる) | 58 | area:ui |
| F06 | ダークテーマのときメニューバーもダークにする | 37, 59 | area:ui, os:windows |
| F07 | ネイティブのモーダルを開くときのフェード | 6 | area:ui, os:windows |
| F08 | Undo / redo | 8 | area:ui |
| F09 | WebView2 のブラウザプロセスが落ちたら環境を作り直して復帰する | 39 | area:viewer, os:windows |
| F10 | heartbeat によるクラッシュの前兆の検知 | 11 | area:crash |
| F11 | `qa status` で HEAD と記録したコードのずれを警告する | 1 | area:tooling |
| F12 | msg: `--json` 出力 | 60(a) | area:messaging |
| F13 | msg: 短縮 ID (`term-1@HOST`) | 60(b) | area:messaging |
| F14 | msg list: AUTO-ENTER / DESCRIPTION 列 | 60(c) | area:messaging |
| F15 | msg: ステルス (`msg status` / `msg list` だけではデーモンを起動しない) | 60(d) | area:messaging |
| F16 | msg: join していない端末から送ったとき「返信できない」と案内する | 64(b) | area:messaging |
| F17 | msg: チャネルバインディング (同じ passcode 内での中継対策) | 63(a) | area:messaging, security |
| F18 | msg: passcode を zeroize する (MasterKey は対応済み) | 63(b) | area:messaging, security |
| F19 | msg: IPv6 リスナー | 63(c) | area:messaging |
| F20 | msg: join 状態の永続化 | 63(d) | area:messaging |
| F21 | msg: Rename で master key が変わることを警告する | 63(e) | area:messaging |
| F22 | msg: 配送 ACK (偽の mDNS でロール宛ての送信が落ちる対策) | 63(f) | area:messaging, security |

### A.3 性能改善 — Type `Feature` + `performance` (9 件)

| ID | 内容 (日本語の要約) | 元 | ラベル | 根拠 |
|---|---|---|---|---|
| P01 | ネイティブのモーダルがメインの D3D / D2D デバイスを共有する (今は開くたびに作る) | 5 | area:ui, os:windows, performance | noriba-gui/src/platform/windows/modal.rs:322 |
| P02 | ビューア: Phase A の同期ファイルアクセスを UI スレッドから外す (UNC や起動中の WSL でフレームが止まる) | 44 | area:viewer, performance | noriba-gui/src/app/viewer.rs:149,592-596 |
| P03 | フレームの p50 を 10 ms 未満にする (Windows の部分フレーム) | 80(2) | area:render, os:windows, performance | v0.5.10 の最終計測 10.7〜11.1 ms |
| P04 | プレビューの倍率が変わったときにグリフキャッシュを作り直さない | 82(14) | area:render, os:windows, performance | noriba-render の D2D グリフキャッシュ |
| P05 | ビューアのない端末に切り替えても PDF を解放せず、戻ったときに再解析しない | 73 | area:viewer, performance | v0.5.8 で受け入れたコストとして記録 |
| P06 | notify の `FsEventWatcher::stop` がデバイス全体を purge する | 71 | area:viewer, os:macos, performance | Cargo.toml:29 (`notify = "8"`) |
| P07 | msg: `MasterKey::derive` (Argon2、約 100 ms) と `ServiceDaemon::new` を UI スレッドの外で行う | 63(k) | area:messaging, performance | noriba-gui/src/messaging/host.rs:493 |
| P08 | msg: 同じランクの IPv4 候補を試す順番で最大 1.5 秒無駄になる | 62(a) | area:messaging, performance | noriba-gui/src/messaging/host.rs:332,354 |
| P09 | msg: 直前の browse によるレートリミットで +1 秒待つ | 62(b) | area:messaging, performance | — |

### A.4 Task (1 件)

| ID | 内容 | ラベル |
|---|---|---|
| T01 | 1,000 行の目安を超えたソースファイルを分割する (チェックリスト、§2.8) | なし |

### A.5 Issue にしないもの (記録)

- 解決済み (10): 元 4, 19, 20, 21, 26(b), 33(h), 54, 66(b), 78, 80(1)
- 3 つの軸に当てはまらない (43): リファクタ (ファイル分割など)、テストの追加だけ、ドキュメント・コードの整理、計測や調査だけ、手動確認だけ
- 境界で除外 (9): 35(b) / 36(a) 開発ツールの不具合、79 Running スピナー (今のままと決定済み)、67(c) / 82(7) / 82(10) 効果の小さい性能改善、9 workspace.toml の GUI 編集 (行に「不要」)、33(d) Meta で `base_char` がないキーの消費 (送る文字がないので正しい動き、noriba-gui/src/platform/macos/event_loop/host.rs:188-200)、33(j) 1x での文節の隙間の非対称 (1 px は左右に分けられない。spec は隙間があることを求めており満たしている、noriba-render/src/grid/composition.rs:182-201)
- 下書きの段階で除外 (1): 13 (B19) CLI モードの CP_UTF8 (コードページに依らない出力なので不具合ではない)
