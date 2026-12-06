# ADR 0013: bash / zsh のシェル統合は、ディスクに書いた起動ファイルで読み込み、PTY に打ち込まない

**Status:** Accepted
**Date:** 2026-09-23
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** v0.4.6 シェル統合の設計書 [`2026-09-22-noriba-v0.4.6-shell-integration-design.md`](../superpowers/specs/2026-09-22-noriba-v0.4.6-shell-integration-design.md) §4.3 の「送信方法」(WSL のフックを spawn 直後に `ShellInit::SendBytes` で PTY に書き込む部分。一部)

## Context

v0.4.6 の WSL のシェル統合 (OSC 7 / OSC 133) は、最初は spawn の直後にフックのスクリプトを 1 行にたたんで `pty.write` し、末尾の `clear` で消していた (親設計書 §4.3、v0.3.2 の spike と同じ方式)。対話シェルはこれを「人がキーボードで打った 1 行」として受け取る。

そのため 2 つの問題が出た (補正設計書 [`2026-09-23-noriba-v0.4.6-wsl-rcfile-design.md`](../superpowers/specs/2026-09-23-noriba-v0.4.6-wsl-rcfile-design.md) §1.2)。

- インストール用のコマンドが `~/.zsh_history` / `~/.bash_history` にまるごと残る。
- `clear` が届くまでの 1-2 フレーム、プロンプトにそのコマンドが見えてしまう。scrollback にも残ることがある。

PowerShell は前から `-Command` の引数でフックを渡しており、readline を通らないのでこの問題は無かった (§9.2)。PowerShell は今も引数で渡しており、この ADR の対象は bash / zsh である。

## Decision

**bash / zsh のシェル統合は、ディスクに書いたシェルの起動ファイルで読み込む。PTY にフックを打ち込まない** (rcfile 設計書 §1.1、§5)。

- フックは App の起動時にディスクに書き出す (同じバイトなら書かない)。v0.4.6 の置き場所は `%LOCALAPPDATA%\noriba\wsl-hook\` で、mac.5a で両 OS 共通の `<data_local_dir>/noriba/shell-integration/` に移した (mac.5a §1-2)。bash は `--rcfile`、zsh は `ZDOTDIR` で読ませる。ユーザーの `~/.bashrc` / `~/.zshrc` も読む。
- WSL は `wsl.exe --exec sh -c '<wrapper>'` で起動し、ラッパーが login shell を調べて bash / zsh / その他に分ける。bash / zsh 以外では統合を切り、警告を 1 行出す (§1.1、§5)。
- 方式の切り替え (トグル) は作らない。止めたいときは既存の `[shell_integration] enabled = false` / `--no-shell-integration` を使う (§5、§8)。
- `ShellInit::SendBytes` の variant は消さずに残す。argv が届かないシェル (SSH など) のためである (§9.1)。
- **mac.5a で広げた (2026-09-29)**: macOS 対応で同じ方針を保ったまま形を変えた (mac.5a 設計書 §1 Q4、§1-1-§1-5)。zsh は `ZDOTDIR` に置いた `.zshenv` の shim (kitty / Ghostty 式) がユーザーの `ZDOTDIR` を戻してから `.zshenv` とフックを読み、ユーザーの起動順を崩さない。macOS の bash は非 login で `--rcfile` を使い、`bash-rcfile.sh` の先頭で login の読み込みを真似る。置き場所は両 OS で `shell-integration/` に揃え、WSL で `~/.zshenv` が読まれなかった漏れも同時に直した。

## Alternatives considered

- **`ShellInit::SendBytes` で打ち込む (元の方式)**: 履歴を汚し、エコーが見える (rcfile 設計書 §1.2)。mac.5a でも案 C として再び却下した (mac.5a §1.2)。
- **打ち込んだあと履歴を消す (`fc -R /dev/null`、`history -d $HISTCMD`)**: すでに追記された履歴の削除はシェルや設定によって動きが違い、`SHARE_HISTORY` が有効だと別のシェルにもう伝わっているので消しきれない (§1.2)。
- **両方式を残してトグルで選ぶ**: 新しい方式に旧方式より劣る点が無く、2 本立てのテストの負担を避けるため作らない。判断が誤っていても revert 1 回で戻せる (§5、§8)。
- **環境変数を `PtySpec` で渡す (v0.4.6 時点)**: WSL へは `WSLENV` が別に要り、`PtySpec` にフィールドを足すと影響が広がるとして採らなかった (§1.4)。この判断は mac.5a で覆した (下記)。
- **macOS も `/bin/sh -c` のラッパーで起動する (mac.5a 案 B)**: `PtySpec` を変えずに済むが、文字列の組み立てがクォートのバグの元になり、zsh の起動ファイルの shim は結局要るので節約にならない (mac.5a §1.2)。

## Consequences

- **良い点**: 起動時にインストール用のコマンドが見えず、`history` / `fc -l` にも残らない。ユーザーの dotfiles (alias、PS1、oh-my-zsh など) はそのまま効く。
- **v0.4.6 の「env は渡さない」を mac.5a が覆した**: mac.5a で `PtySpec` に `env` を足し (§1-1)、zsh の `ZDOTDIR` や bash の `NORIBA_BASH_LOGIN` を argv / env の配列で渡すようにした。空白入りのパス (`~/Library/Application Support`) もクォートが要らない。その後 `PtySpec.env` は Windows でも `NORIBA_TERMINAL_ID` などを運ぶようになり、WSL へは `WSLENV` で渡している (`.agents/rules/invariants.md` の Antigravity OSC 7501 Opt-In)。
- **既知の差**: macOS の login を真似た bash では `shopt login_shell` が off で、`$0` は `bash` になる。VS Code と同じ妥協である (mac.5a §1-4)。
- **今の不変条件**: どの起動経路も `apply_session_env` を通り、`App.hook_dir` を渡す (Shell Launch Plumbing)。埋め込みスクリプトは LF 改行で、bash / sh は Bash 3.2 互換を保つ (Embedded Shell Scripts)。
- 古い `%LOCALAPPDATA%\noriba\wsl-hook\` はもう書かないが、残っていても害が無いので消さない (mac.5a §1-2)。
- `SendBytes` は今は誰も作らない予約の variant で、`spawn_session` と `terminal_ops` が受け取る口だけが残っている。`state/shell_choice/mod.rs` の `ShellInit` の doc comment はまだ「WSL には SendBytes を送る」と書いており、古い。

## References

- 親設計書 [`2026-09-22-noriba-v0.4.6-shell-integration-design.md`](../superpowers/specs/2026-09-22-noriba-v0.4.6-shell-integration-design.md) (§4.3)
- 補正設計書 [`2026-09-23-noriba-v0.4.6-wsl-rcfile-design.md`](../superpowers/specs/2026-09-23-noriba-v0.4.6-wsl-rcfile-design.md) (§1.1、§1.2、§1.4、§5、§8、§9.1)
- mac.5a 設計書 [`2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md`](../superpowers/specs/2026-09-29-noriba-v0.5.0-mac.5a-feature-parity-design.md) (§1.1 Q4、§1.2、§1)
- cwd 検出の spike [`2026-09-15-cwd-detection.md`](../superpowers/spikes/2026-09-15-cwd-detection.md)
