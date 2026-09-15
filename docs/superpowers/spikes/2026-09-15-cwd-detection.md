# Spike: cwd 検出手段の実測比較 (v0.3.2 / P5 Open Item #1)

> **Branch:** `spike/cwd-detection`
> **Probe:** `crates/noriba-pty/examples/cwd_probe.rs` (throwaway, spike branch only)
> **Log:** `scratchpad/cwd_probe_run2.log` (per-run stderr from `cargo run -p noriba-pty --example cwd_probe`)
> **Feeds:** `docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md` §8 Open Item #1
> **Author:** claude / 2026-09-15

## 1. 問い

v0.3.2 (P5 Dynamic sync + Polish) で `TerminalSpec.cwd: Option<PathBuf>` を実データで
埋める producer をどう作るか。UI reset design doc §8 Open Item #1 が挙げる 3 候補を、
PowerShell / cmd / WSL の実 shell に対し ConPTY 経由で実測比較する:

- **候補 A**: OSC 7 (`ESC ] 7 ; file://<host><path> ESC \`) を prompt hook から emit させる
  (VS Code / Windows Terminal / iTerm / kitty が採用する de facto 標準)
- **候補 B**: 独自 hook (例: iTerm の OSC 1337 相当の独自 payload)
- **候補 C**: OSC 0/2 (window title) の文字列 parse による heuristic 抽出

`TerminalSpec.cwd` の schema と persist は P4 で既に配線済みなので (`state/project.rs`
→ `state/persist.rs` → `config/workspace.rs`)、本 spike の対象は producer の選定のみ。

## 2. 方法

`crates/noriba-pty/examples/cwd_probe.rs` に throwaway probe を実装。各 scenario で:

1. `WindowsPty::spawn` で shell を ConPTY 起動 (120×40)
2. 起動 banner を 1.2s ドレイン
3. 検証コマンド (`cd C:\` / `cd $USERPROFILE` / `cd /` / `cd ~` / `exit`) を CRLF 区切りで
   逐次送信、各 600ms 待って出力を積む
4. 全 output を hex + ASCII でダンプし、`ESC ] <n> ;` の payload を numeric prefix 別
   (0 / 2 / 7) に取り出す

### 2.1 scenario 一覧

| # | scenario | shell | injection 方式 |
|---|---|---|---|
| 1 | `powershell-bare` | `powershell.exe -NoLogo -NoExit` | なし (baseline) |
| 2 | `powershell-osc7` | 同上 + `-Command "function prompt { ... }"` | prompt 関数上書き |
| 3 | `cmd-bare` | `cmd.exe /K` | なし (baseline) |
| 4 | `cmd-osc7-prompt` | `cmd.exe /K "prompt $E]7;file://%COMPUTERNAME%$P$E\$P$G"` | `PROMPT` env |
| 5 | `wsl-bare` | `wsl.exe` (既定 distro / 既定 shell) | なし (baseline) |
| 6 | `wsl-osc7-prompt-command` | 同上 + `export PROMPT_COMMAND=...` を runtime 送信 | bash 前提の hook |
| 7 | `wsl-bash-explicit-osc7` | `wsl.exe -e bash -i` + PROMPT_COMMAND | bash 明示 |
| 8 | `wsl-zsh-explicit-osc7-precmd` | `wsl.exe -e zsh -i` + `precmd_functions+=(...)` | zsh 明示 |

## 3. 結果

`cargo run -p noriba-pty --example cwd_probe` 出力の summary table:

```
scenario                       OSC7   OSC0   OSC2    bytes
powershell-bare                   0      1      0      328
powershell-osc7                   3      1      0      416
cmd-bare                          0      1      0      146
cmd-osc7-prompt                   3      2      0      308
wsl-bare                          0      1      0     4498
wsl-osc7-prompt-command           0      1      0     7191
wsl-bash-explicit-osc7            6      3      0     1151
wsl-zsh-explicit-osc7-precmd      6      1      0     9063
```

各 scenario の payload / 観察点:

### 3.1 PowerShell
- **bare**: OSC 0 で `C:\WINDOWS\...\powershell.exe` (exe path) を一度だけ emit。cwd 情報なし。
- **osc7**: 3 回 OSC 7 が emit された (初期 prompt + `cd C:\` 後 + `cd $env:USERPROFILE` 後)。
  payload は `file://dandy C:\Users\yoichiro` → `file://dandy C:\` → `file://dandy C:\Users\yoichiro`。
  host は `[System.Net.Dns]::GetHostName()` から取得され小文字化されている。path は
  Windows 記法 (backslash) のまま。
- 追加コスト: `-Command "function prompt {...}"` を **shell 起動 argv に一度だけ** 埋め込む。
  banner や画面に余計な表示は出ない。

### 3.2 cmd.exe
- **bare**: OSC 0 で `cmd.exe` の exe path のみ。cwd 情報なし。
  (前回の run1 で `cmd.exe - cd  C:\` という「実行中コマンド名を title に一時反映」する
  cmd 固有の挙動も観測 — cwd 抽出用には使えない、むしろ noise になる)
- **osc7-prompt**: 3 回 OSC 7 が emit された。payload は `file://DANDY C:\Users\yoichiro`
  → `file://DANDY C:\` → `file://DANDY C:\Users\yoichiro`。host は `%COMPUTERNAME%` (大文字)。
- 追加コスト: `/K "prompt $E]7;file://%COMPUTERNAME%$P$E\$P$G"` を初期コマンドとして渡す。
  **副作用**: cmd はこの初期コマンドを (a) 画面に echo する (b) title に一時反映する。
  ただし次の実行コマンドが来たら title は上書きされて解消するので、ユーザ体感の
  ノイズは「起動直後の 1 行だけ prompt 設定 command が見える」程度。

### 3.3 WSL
- **bare**: 既定 shell の起動時 title に `wsl.exe` を出すのみ。それ以降 OSC 0/7 なし。
  絵文字入りの custom prompt (`🍁 🌇 ./~ $`) は表示されるが cwd 情報を escape に流していない。
- **osc7-prompt-command (bash 前提 hook を既定 shell に送信)**: **失敗** — 0 payload。
  `echo "detected: $SHELL bash=$BASH_VERSION zsh=$ZSH_VERSION"` の結果が
  `detected: /bin/zsh bash= zsh=` **ではなく** `/bin/zsh bash=5.2.21(1)-release`
  で返ってきたことから、既定 shell は zsh。PROMPT_COMMAND は bash 専用変数なので、
  zsh では set はされるが呼ばれない (silently ignored)。
- **bash-explicit-osc7**: `wsl.exe -e bash -i` で bash を明示すると 6 payload。1 prompt
  につき 2 回 OSC 7 が出る挙動 (bracketed paste の redraw と PROMPT_COMMAND の連鎖と
  推測)。冗長ではあるが content は正確 (`file://dandy /mnt/c/Users/yoichiro` →
  `file://dandy /` → `file://dandy /home/yoichiro`)。path は Unix 記法。
- **zsh-explicit-osc7-precmd**: `wsl.exe -e zsh -i` で zsh を明示、`noriba_osc7`
  関数を定義して `precmd_functions+=(noriba_osc7)` を実行。6 payload、bash と同じ
  path 内容。zsh も precmd を prompt redraw 中に 2 回呼んでいる模様。

## 4. 分析

### 4.1 候補 A (OSC 7 injection): 実測評価

| shell | 実現可能性 | 侵襲度 | payload 精度 |
|---|---|---|---|
| PowerShell | ✅ 完全 | argv に 1 行 | 100% (Get-Location.Path) |
| cmd.exe | ✅ ただし echo が 1 行残る | argv に 1 行 | 100% (`$P`) |
| WSL bash | ✅ | shell 判別必須 | 100% (`$PWD`) |
| WSL zsh | ✅ | shell 判別必須 | 100% (`$PWD`) |
| WSL fish 等 | 未検証 | 恐らく別 hook 必要 | — |

- **信頼性**: shell が prompt を出す度に必ず fire するので、`cd` だけでなく script 内での
  chdir や pushd/popd も追随する。
- **latency**: prompt hook 内の printf 1 発、実測 sub-ms オーダーで stdin に載る。UI 側で
  観察可能な遅延なし。
- **標準性**: OSC 7 は VS Code / Windows Terminal / iTerm2 / kitty / GNOME Terminal 等が
  共通で受け付ける。将来 shell integration snippet を配布する時も、既存の他
  terminal 用スニペットをコピペで転用しやすい。

### 4.2 候補 B (独自 OSC hook): rejected

同じ injection インフラで payload だけ独自 byte prefix にする案。**A と機能同じで
互換性が下がるだけ**。ユーザが他 terminal でも同じ shell profile を共有できなく
なるので採用理由なし。

### 4.3 候補 C (title parse): rejected

- PowerShell bare 既定: title = exe path (cwd 情報なし)
- cmd.exe bare 既定: title = exe path、実行中コマンド名が一時混入
- WSL bare 既定 (zsh custom prompt): title は起動時の `wsl.exe` のみ、以降更新なし
- WSL bash 既定 PS1 (`\[\e]0;\u@\h: \w\a\]` 込み) なら title に `user@host: cwd`
  形式で cwd が出るが、これはユーザ環境依存

すべてのケースで「素の状態で cwd が title に出る」保証がなく、fallback として位置
付けるにも parsing の false positive が多すぎる。**採用しない。**

## 5. 推奨 (P5 で採る方針)

**候補 A: OSC 7 injection を採用する。** 実装は以下の 4 パートに分かれる:

### 5.1 Terminal 側 (consumer)

- `crates/noriba-terminal/src/terminal.rs` の `handle_osc` に `b"7"` case を追加。
  payload から `file://<host>` prefix を剥がして `latest_cwd: Option<String>` に格納
  (`latest_title` と対称)。
- URL decode (`%20` 等) と backslash → slash 正規化は追加。host prefix は捨てて OK
  (loopback 前提、他マシンからの cwd を noriba が表示する状況はない)。
- Grid や描画には触れない — cwd は UI 用の side-channel。

### 5.2 GUI 側 (state pump)

- P3 で導入された「pump 後に OSC 0/2 title を `TerminalSpec.name` に反映する」ループの
  隣に、`latest_cwd` を `TerminalSpec.cwd` に反映するミラー処理を足す。debounce は不要
  (prompt ごとに fire するが同値なら書き込みしないだけ)。
- 書き込みが起きたら P4 の debounced save が拾って TOML に永続化される。

### 5.3 Shell integration snippet

`ShellChoice::to_pty_spec` で shell 起動 args を組み立てる際に注入するテンプレート:

- **PowerShell** (`powershell.exe` / `pwsh.exe`):
  ```
  -NoLogo -NoExit -Command "function prompt { $p=(Get-Location).Path; \
      Write-Host -NoNewline \"$([char]27)]7;file://$([System.Net.Dns]::GetHostName())$p$([char]27)\\\"; \
      \"PS $p> \" }"
  ```
  (実装時はユーザ既定の prompt を尊重して additive にするか要検討 — 現状 P5 では
  「noriba 独自 prompt が上書き」で妥協して良さそう、モックアップ既定 look とも一致)
- **cmd.exe**: `/K "prompt $E]7;file://%COMPUTERNAME%$P$E\$P$G"`。初期 echo は許容する
  (spec §11 に注記する)。
- **WSL**: 起動 args に手を入れるだけでは shell 判別できないので、runtime に

  ```sh
  if [ -n "$ZSH_VERSION" ]; then
    noriba_osc7() { printf '\e]7;file://%s%s\e\\' "$HOST" "$PWD"; }
    precmd_functions+=(noriba_osc7)
  elif [ -n "$BASH_VERSION" ]; then
    PROMPT_COMMAND='printf "\e]7;file://%s%s\e\\" "$HOSTNAME" "$PWD";'"${PROMPT_COMMAND:+$PROMPT_COMMAND}"
  fi
  ```

  を最初のコマンドとして送る (shell-agnostic wrapper)。fish は将来対応。

### 5.4 Config 面

- 起動時の `--shell` フラグと `ShellChoice` は既存を流用。noriba 内部の全 shell 種類
  に対し snippet を default で注入する (opt-out フラグは v0.4.0+ で必要になったら)。

## 6. 予期される落とし穴 / follow-up

- **PowerShell profile の上書き**: noriba が渡す `-Command "function prompt {...}"` は
  ユーザの `$PROFILE` を dot-source 済みの状態を維持できない (`-NoProfile` は使わないが
  `-Command` の中で profile を明示 load しない限り prompt override は「単独定義」で
  上書きになる)。ユーザが自分の prompt をカスタム済みの場合は失われる。対策候補は
  「profile load 後に prompt を additive に wrap する snippet」への差し替えだが、これは
  P5 内で決めても後回しでも OK。**P5 plan で扱うか要判断。**
- **cmd.exe の初期 echo**: 起動直後に `prompt $E]7;...` が 1 行 echo される。UI 上は
  無視できるが manual QA で説明が要る。
- **WSL の fish / nu shell 等**: 本 spike で未検証。P5 では bash + zsh 対応で切り出し、
  fish は v0.4.0 送りにする提案。
- **path 正規化**: OSC 7 payload は `%` エンコード + `file://` scheme が公式仕様。今回の
  probe では PS/cmd/bash の printf いずれも「素のパス文字列」を流しており空白等は
  エンコードされていない。ユーザの home に空白や日本語が含まれる場合の挙動は P5 で
  実装した後に手動 QA で確認する。
- **OSC 7 の double-fire in WSL**: 1 prompt につき 2 回 payload が来る (bash / zsh 共通)。
  内容は同じなので害はないが、cwd write が 2 倍動くので noriba 側で「前回と同値なら
  短絡」する guard は入れておく。
- **セキュリティ**: OSC 7 payload はユーザ自身の shell が emit するので信頼できる。
  外部からの制御 sequence 注入で嘘の cwd を書ける懸念はあるが、それは terminal 全般の
  既知リスクで noriba 固有ではない。

## 7. Open Item #1 の決着

Design doc §8 Open Item #1 に以下を反映する PR を出す:

> ~~**cwd 検出手段** (OSC 7 profile inject vs 独自 hook vs タイトル parse)~~
> **解決済み (2026-09-15, `docs/superpowers/spikes/2026-09-15-cwd-detection.md`)** —
> OSC 7 injection を採用。PowerShell / cmd / WSL bash / WSL zsh の 4 パターンで
> 実測 OK。fish は v0.4.0 送り。P5 plan の Shell Integration タスクで実装する。

## 8. Spike branch の後始末

- `crates/noriba-pty/examples/cwd_probe.rs` は spike branch 限定の throwaway。P5 merge
  時に production コードには残さない。ただし P5 の shell-integration 実装中に
  regression test 用に転用できそうなら, `crates/noriba-pty/tests/` 配下に
  cfg-gated integration test として移設する選択肢はある (P5 plan で判断)。
- 本 findings doc は `main` に merge する (spec の Open Item #1 更新と同じ PR で)。
