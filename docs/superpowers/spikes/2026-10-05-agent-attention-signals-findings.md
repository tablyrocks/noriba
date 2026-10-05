# v0.4.23 spike: what AI agent CLIs emit when they wait for input (2026-10-05)

調査の目的: v0.4.23 (入力待ちの可視化、roadmap §3.32) の検知方式を決めるため、(1) 各エージェントが入力待ちのときに端末へ何を出すか、(2) それが Windows の ConPTY を通って noriba に届くかを確かめた。製品コードは変更していない (使い捨てのコードは scratchpad に置き、リポジトリには入れていない)。

対象: 洋一郎さんが noriba で使う Claude Code / Codex CLI / Antigravity CLI × PowerShell 7 / WSL zsh / macOS zsh。

表記: **[V]** = ソース・ドキュメント・バイナリで確認した事実、**[I]** = 推測。

## 1. ConPTY の透過テスト (Windows 11 build 26300)

`noriba_pty::NativePty` (noriba と同じ portable-pty → ConPTY の経路) で子プロセスを起動し、各シーケンスを出させて、noriba が受け取るバイト列を記録した。

- PowerShell 7: `pwsh.exe -NoLogo -NoProfile -NonInteractive -Command` (`Set-PSReadLineOption -HistorySaveStyle SaveNothing`)
- WSL zsh: `wsl.exe --exec env HOME=/tmp/noriba-osc-probe ZDOTDIR=/tmp/noriba-osc-probe HISTFILE=/dev/null zsh -f -c`

| シーケンス | PowerShell 7 | WSL zsh |
|---|---|---|
| `OSC 9;<msg>` (BEL 終端 / ST 終端) | 届く (終端もそのまま) | 届く |
| `OSC 9;4;1;50` (進捗) / `OSC 9;9;<path>` (cwd) | 届く | 届く |
| `OSC 777;notify;<title>;<body>` | 届く | 届く |
| `OSC 99;;<msg>` / `OSC 99;i=1:d=0;<msg>` | 届く | 届く |
| BEL | 届く | 届く |
| `OSC 0` / `OSC 133;A` / `OSC 1337` | 届く | 届く |

わかったこと:
- **すべてそのまま届く** [V]。
- **文字との順番は保たれない** [V]。ConPTY は解釈しない OSC をすぐに流し、文字は描画のタイミングで後からまとめて出す。「どの行のあたりで通知が来たか」は使えない。来たかどうかだけを使う。
- **ConPTY 自身が起動時に `ESC[?1004h` (フォーカス通知の要求) を送ってくる** [V]。
- **Windows 10 22H2 の ConPTY では未確認**。古い ConPTY が通知 OSC を捨てる可能性は残る。
- macOS の PTY はバイトをそのまま通すので問題ない [I] (実機では未確認)。

## 2. エージェントごとの出力

### Claude Code (2.1.289。ドキュメント + インストール済みバイナリの文字列で確認)
- **通知の設定** `preferredNotifChannel` (初期値 `auto`) [V]
  - 値: `auto` / `terminal_bell` / `iterm2` / `iterm2_with_bell` / `kitty` / `ghostty` / `notifications_disabled`
  - **`auto` が通知を出すのは Apple Terminal / iTerm2 / kitty / Ghostty だけ。それ以外の端末では何も出さない (BEL も出さない)** [V]。`TERM_PROGRAM` があればその値を端末名にするので、`TERM_PROGRAM=noriba` では何も出ない。Windows Terminal でも出ない。
- **バイト列** [V]
  - iterm2: `ESC]9;<msg>BEL`
  - ghostty: `ESC]777;notify;<title>;<msg>BEL`
  - kitty: 同じ `i=<id>` で 3 回送る: `ESC]99;i=<id>:d=0:p=title;<title>ST` → `ESC]99;i=<id>:p=body;<msg>ST` → `ESC]99;i=<id>:d=1:a=focus;ST`
  - bell: `0x07`
- **場面ごとの通知** [V]
  - 許可待ち: 約 6 秒後に `Claude needs your permission to use <Tool>`
  - 完了待ち: 約 60 秒後に `Claude is waiting for your input`
  - **バイト列には種類を示す欄がない** (区別するには文言を比べるしかなく、壊れやすい)。
- **フック** [V]: `Notification` (`notification_type` が `permission_prompt` / `idle_prompt` など)、`Stop`、`PermissionRequest` (遅延なしで発火)。フックは `{"terminalSequence":"..."}` を返すと、OSC 0/1/2/9/99/777 や BEL を端末に書ける。
- **タイトル** [V]
  - 作業中: `◐` / `◑` が 960 ms ごとに切り替わる。フォーカス通知 (1004) でフォーカスありのときだけ動き、フォーカスがないときは片方で止まる。
  - 入力待ちと許可待ち: どちらも `✳` で、**区別できない**。
  - 形式: `<glyph> <title>` (起動直後は `✳ Claude Code`)。tmux / screen / zellij では常に `✳`。
  - `CLAUDE_CODE_DISABLE_TERMINAL_TITLE=1` で無効になる。
- **進捗 `OSC 9;4`** [V]: ConEmu / Ghostty 1.2+ / iTerm2 3.6.6+ のときだけ出す (`WT_SESSION` があると出さない)。noriba には来ない。
- 参考 [V]: `~/.claude/sessions/<pid>.json` に `"status": "busy" | "idle" | "waiting"` がある (内部形式で API ではない)。

### Codex CLI (openai/codex main `7f89227` のソース)
- **通知の設定** `[tui]` [V]
  - `notifications`: 初期値 true
  - `notification_method`: `auto` / `osc9` / `bel`
  - `notification_condition`: `unfocused` (初期値) / `always`
  - `auto` は Ghostty / iTerm2 / Kitty / Warp / WezTerm なら OSC 9、**それ以外 (noriba を含む) は BEL** [V]。
- **フォーカスの扱いが要点** [V]: Codex は「フォーカスあり」の状態で起動し、フォーカス通知 (`ESC[I` / `ESC[O`) が来たときだけ状態を変える。**noriba はフォーカス通知を実装していないので、Codex は常にフォーカスありと考え、初期設定では何も出さない。**
- **文言** [V] (OSC 9 の中身はただの文で、種類を示す欄はない)
  - 承認待ち: `Approval requested: <cmd>` / `Codex wants to edit <file>`
  - 完了: 応答の先頭、または `Agent turn complete`
- **フック** [V]: `notify` 外部プログラム (完了時に JSON を渡す)、フック `PermissionRequest` / `Stop` ほか。
- **タイトル** (`ESC]0;…BEL`) [V]: **場面を区別できるのは Codex だけ**。
  - 作業中: 点字スピナー `⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏` (100 ms ごと) + 空白 + 残りの項目 (`" | "` 区切り)
  - 承認待ち・質問: `[ ! ] Action Required | <thread> | <project>`。1 秒ごとに `[ ! ]` と `[ . ]` が切り替わる
  - 完了後: 記号なしの `<thread> | <project>`

### Antigravity CLI (`agy` 1.2.17。ソースは非公開。ドキュメント + バイナリの文字列で確認)
- `~/.gemini/antigravity-cli/settings.json` の `notifications` は **初期値 false** [V]。完了時に通知と BEL を出す。許可待ちの通知はない。
- バイナリに `ESC]9;` (BEL 終端) はあるが、`ESC]777;` / `ESC]99;` はない [V]。具体的にいつ何を出すかは不明 [I]。
- `OSC 9;4` 進捗の一式を持ち、`ESC[?1004h` も出す [V]。
- **タイトル**: `/title on|off` で切り替え、`ESC]2;%s BEL` で書く [V]。状態は `idle` / `thinking` / `working` / `tool_use` / `initializing` で、**許可待ちの状態は文書にない** [V]。**初期設定のタイトル文字列は不明** → 実機での記録が必要。
- フック: PreToolUse / PostToolUse / Pre・PostInvocation / Stop だけ (Notification・PermissionRequest はない) [V]。

#### Recorded titles (2026-10-06, agy 1.2.17)

v0.4.23 plan の Task 1。洋一郎さんが WSL zsh で `script -q -f /tmp/agy-title.log -c agy` として記録した (165,574 バイト)。記録したときの `~/.gemini/antigravity-cli/settings.json` は、`notifications: true` (洋一郎さんが以前オンにしていた) と `toolPermission: always-proceed` (このため承認待ちの画面は出ていないと考えられる) [V]。

```
$ LC_ALL=C grep -ao $'\e\\][02];[^\a\e]*' /tmp/agy-title.log | sort | uniq -c
(出力なし)
$ LC_ALL=C grep -ao $'\e\\][0-9]*;' /tmp/agy-title.log | sort | uniq -c
      1 ]9;
$ LC_ALL=C grep -ao $'\e\\]9;[^\a\e]*' /tmp/agy-title.log | cat -v
^[]9;Antigravity CLI is ready for input
```

- **初期設定ではタイトル (OSC 0 / 2) を一度も出さない** [V]。`/title on` は `Error: No title command configured in settings.json. Please add a "title" block.` になる。つまりタイトルは、ユーザーが `settings.json` に `title` ブロック (タイトルを作るコマンド) を書いたときだけ出る。
- `notifications: true` のとき、作業が終わると **`ESC]9;Antigravity CLI is ready for input BEL`** を 1 回出す [V] (記録の後半、143,641 バイト目)。BEL の総数は 2 で、1 つはこの OSC の終端。
- 今回の記録には `ESC[?1004h` は出ていない [V] (バイナリには文字列がある。出す条件は不明 [I])。
- 承認待ちのときの出力は、`always-proceed` のため記録できていない。

**Rules for `classify_title`**: No distinctive default title: Antigravity relies on notification OSC / BEL (spec §2.4)。`notifications: true` なら OSC 9 で ✋ が付く (noriba v0.4.23 の OSC 9 の解析で拾える)。`notifications` が初期値 (false) のままだと、noriba は Antigravity の入力待ちを検知できない (既知の制限)。

### Gemini CLI (参考。google-gemini/gemini-cli main)
- 通知は初期値 off。`auto` は未知の端末に OSC 777 を出す。
- タイトル (初期値 on、`ESC]0;…`): `✋  Action Required (<folder>)` / `✦  Working… (<folder>)` / `⏲  Working… (<folder>)` / `◇  Ready (<folder>)`。

## 3. noriba への影響 (推奨)

- **初期設定のままだと、通知 OSC はほとんど来ない**: Claude Code と Antigravity は何も出さない。Codex は BEL を出すが、フォーカス通知がないので結局出ない。
- **設定なしで一番確かな手がかりは OSC 0/2 のタイトル** (noriba はもう解析している)。
- **DECSET 1004 フォーカス通知の実装は安く、効果が大きい**: これで Codex の BEL が届くようになる。
- **通知 OSC の解析** (`9`。ただし `9;数字;` は除く / `777;notify` / `99`) は、エージェント側を設定した場合の補強になる。
- **フック方式は正確だが**、エージェントごとの設定が要り、Antigravity の許可待ちは拾えない → 将来の追加。

出典:
- Claude Code docs (`code.claude.com/docs/en/{settings-reference,hooks,terminal-config,env-vars}`)
- openai/codex (`codex-rs/tui/src/notifications/`, `chatwidget/notifications.rs`, `terminal_title.rs`, `chatwidget/status_surfaces.rs`, `terminal-detection/src/lib.rs`, `config/src/types.rs`)
- antigravity.google/docs/cli (`reference` / `title` / `hooks`)、github.com/google-antigravity/antigravity-cli
- google-gemini/gemini-cli (`packages/cli/src/utils/{terminalNotifications,windowTitle}.ts`)

## R2 result (2026-10-06)

洋一郎さんが Windows 11 でこのブランチの noriba (`cargo run -p noriba-gui --release`) を使い、PowerShell 7 で Codex CLI をネイティブに起動して作業を頼み、終わる前に別のターミナルへ切り替えた。

- 結果: Codex のターミナルに ✋ が付き、Codex の BEL も届いた (ベルの音が鳴った)。
- つまり ConPTY は noriba の `ESC[O` / `ESC[I` をフォーカスイベントとして Codex に渡している。spec §7 の R2 は解消した。
- Claude Code でも、✋ の付き外れと `Ctrl+Shift+J` の移動が期待どおりだった。
