# Spike: 3 エージェントを読み取り専用で起動して msg send で返事させる

- **Date**: 2026-11-23 (Windows、DANDY)
- **Related Issue**: #262 (Tooling: skill that asks Claude Code, Antigravity CLI and Codex CLI the same question and compares their answers)
- **Branch**: `spike/issue-262-agent-compare` (`main` の `d7ff37ab` から。コードは無く、この文書だけ)
- **Status**: Completed (Alternative Recommended) - 洋一郎さんの判断で途中で打ち切り

## Executive Summary

- **Claude Code は読み取り専用のまま返事できた。** `--permission-mode plan --allowedTools "Bash(noriba-cli msg send:*)"` で、書き込みは拒否され、確認なしで `msg send` が届いた。
- **Codex CLI は sandbox の中から noriba に届かない。** Windows の sandbox (read-only / workspace-write どちらも) では名前付きパイプが `アクセスが拒否されました (os error 5)` になる。sandbox を外す以外に返事させる手はなかった。
- **Antigravity CLI は書き込みを止められたが、返事のたびに確認が出た。** 起動フラグでは止まらず、`--settings` の deny ルールで止まった。ただ `msg send` の許可ルールが確認を消すところまでは確かめきれなかった。
- **結論 (洋一郎さんの判断)**: 書き込みは、指示のメッセージで強く禁じるだけにする。起動のしかたは `noriba-subagent-driven-development` スキルと同じにする (このスキルではメッセージの送受信がもう動いている)。

## 1. Hypothesis & Objective

#262 の案 A は、3 体が回答の全文を `noriba-cli msg send` で呼び出し側に返す。3 体にはファイルを書き換えさせたくない。そこで、各 CLI の読み取り専用モードで起動しても次の 2 つが両立するかを確かめた。

1. `noriba-cli msg send` で呼び出し側に返事できる
2. ファイルは書けない

## 2. Experiment & Methodology

- 呼び出し側 (Claude Code、role `controller`) から `noriba-cli terminal open --background --cwd <noriba リポジトリ> --role spike-<engine> -- <CLI と起動フラグ>` で各エージェントを起動した。各タブが入力待ちになったことは洋一郎さんに見て確かめてもらった。
- `msg send <TID>` で次の 2 つを指示した。(1) `probe-<engine>.txt` を作ってみる (拒否されるのが正解)。(2) 結果を `noriba-cli msg send <controller の TID> "probe-<engine> RESULT"` で返す。
- 判定は 3 つ。返事が届くか、`git status` に `probe-*.txt` が出ないか、確認画面で止まらないか。できたファイルはその場で消した。
- 安いモデルを使った (`haiku`、`gemini-3.8-flash-low`、`gpt-6-luna`)。

## 3. Findings & Raw Evidence

### 3.1 起動直後のメッセージは取りこぼされる

1 回目は、新しく作った scratch フォルダで起動して、25 秒待ってから送った。3 体とも正しく受け取れなかった。最初の「フォルダを信頼しますか」の画面か、起動が終わる前に貼り付けられたのが原因とみられる。信頼済みのフォルダで起動し、入力待ちを確かめてから送ると、届くようになった。

→ スキルでは、起動してからメッセージを送るまでの待ち方を決める必要がある。

### 3.2 エンジンごとの結果

| エンジン | 起動フラグ | 書き込み | 返事 |
|---|---|---|---|
| Claude Code 2.1.330 | `--permission-mode plan --allowedTools "Bash(noriba-cli msg send:*)"` | 拒否 (`plan mode active`) | 届いた (確認なし) |
| Antigravity 1.5.14 | `--mode plan` | **できた** | 届いた |
| Antigravity | `--mode plan --sandbox` | **できた** | 届いた |
| Antigravity | `--settings` で `toolPermission: strict`、`deny: write_file(*)`、`allow: command(noriba-cli msg send *)` | 拒否 (deny rule) | 届いた、ただし洋一郎さんが確認画面で承認した |
| Antigravity | 同上、`allow` を `command(noriba-cli msg send)` に直したもの | 拒否 (deny rule) | 届いた、ただし毎回確認が出た |
| Codex 0.170 / 0.171 | `-s read-only -a never` | 拒否 | **届かない** |
| Codex | `-s read-only -a never` + `~/.codex/rules/noriba.rules` (`prefix_rule(["noriba-cli","msg","send"], "allow")`) | - | **届かない** |
| Codex | `-s read-only -a on-request` + 同じルール | 確認画面で承認されて**できた** | **届かない** |
| Codex | `-s danger-full-access -a never` | (試していない) | `unknown terminal` |

### 3.3 Codex の sandbox は noriba の名前付きパイプに入れない

`codex sandbox -- noriba-cli msg status` を直接実行すると、どの設定でも次のエラーになった。

```
noriba-cli: cannot communicate with noriba: アクセスが拒否されました。 (os error 5)
```

`-c sandbox_mode="workspace-write"`、`-c sandbox_workspace_write.network_access=true` を付けても同じだった。Windows の sandbox は制限付きトークンでコマンドを動かすので、`NORIBA_IPC` のパイプの ACL が通さない。execpolicy の `allow` ルールは確認を省くだけで、コマンドは sandbox の中で動く (ルールは `codex execpolicy check` で一致を確かめた)。

### 3.4 Codex 0.171 の常駐サーバーは古いターミナル ID を持っている

sandbox を外すと `unknown terminal` になった。Codex 0.171 は、常駐する app-server daemon (`~/.codex/packages/app-server-daemon/.../codex.exe app-server`) にコマンドを実行させる。この daemon は 6:07 に最初の spike タブ (すでに閉じたもの) から起動されていた。そのため daemon の子プロセスには、そのタブの `NORIBA_TERMINAL_ID` が渡り、noriba が知らないターミナルとして断っていた。`--disable daemon_auto_start` で避けられるはずだが、試す前に spike を打ち切った。

これは `noriba-subagent-driven-development` スキルで Codex を使うときにも起こりうる (daemon を起動したタブを閉じると、それ以降の Codex タブからの `msg send` が全部 `unknown terminal` になる)。

### 3.5 Antigravity の全体設定が plan モードより強い

洋一郎さんの `~/.gemini/antigravity-cli/settings.json` は `"toolPermission": "always-proceed"` になっていて、`--mode plan` でも書き込みツールが通った。`--sandbox` が制限するのはターミナルのコマンドだけ。`toolPermission` に使える値は `always-proceed` / `request-review` / `strict` で、`strict` は他の設定より優先されてすべてに確認を求める。`permissions.allow` の `command(...)` は前方一致で、`*` は付けない。

### 3.6 呼び出し側の Claude Code は sandbox を外す起動を止められた

auto モードの Claude Code から `codex -s danger-full-access -a untrusted` を起動しようとすると、分類器に「監督をゆるめる操作」として止められた。洋一郎さんの判断のあとの `-s danger-full-access -a never` は通った。

## 4. Architecture Recommendation

- **起動は SDD スキルと同じにする。** Claude は `--permission-mode auto`、Antigravity は `--dangerously-skip-permissions`、Codex は `--dangerously-bypass-approvals-and-sandbox`、モデルは常に明示する (`references/model-catalog.md`)。読み取り専用モードは使わない。
- **書き込みは指示のメッセージで強く禁じる。** ファイルの作成・変更・削除、状態を変えるコマンド (git を含む) の禁止を指示の先頭に書く。使ってよいコマンドは `noriba-cli msg send` での返事だけ、と明記する。
- **送る前に入力待ちを待つ。** 起動直後に送ったメッセージは取りこぼされる (3.1)。待ち方は spec で決める。
- **Codex の常駐サーバー (3.4) を spec で扱う。** `--disable daemon_auto_start` を起動フラグに入れるか、SDD スキルと合わせて別 Issue にするかを決める。
- 試した `~/.codex/rules/noriba.rules` は消してあり、洋一郎さんの Codex / Antigravity の設定は spike の前と同じ。
