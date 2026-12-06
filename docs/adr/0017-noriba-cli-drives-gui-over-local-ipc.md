# ADR 0017: 別の console バイナリ `noriba-cli` が、インスタンスごと・同じユーザー限定のローカル IPC で GUI を動かす (改行区切り JSON v1、1 接続 1 往復)

**Status:** Accepted
**Date:** 2026-10-06
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** ファイルビューアの議論メモ [`2026-10-01-noriba-file-viewer-discussion.md`](../superpowers/specs/2026-10-01-noriba-file-viewer-discussion.md) の §2.3 の `noriba open <file>` (GUI と同じ `noriba` の名前のコマンド) と、§3 の固定の宛先 (`\\.\pipe\noriba-ipc` / `~/.noriba/ipc.sock`) (一部)

## Context

v0.5.0 のファイルビューアでは、ターミナルの中のエージェントやユーザーが、コマンド 1 つで自分のターミナルの隣にファイルを開けるようにしたかった。議論メモ (2026-10-04) は、`noriba open <file>` というコマンド (GUI と同じ `noriba` の名前) から、固定の名前付きパイプ / UDS で要求を送る形で合意していた (§2.3、§3)。

ところが GUI の `noriba.exe` は v0.4.9 から Windows の GUI サブシステムのプログラムである。2026-10-06 に確かめると、PowerShell と cmd.exe は GUI サブシステムのプログラムの終了を待たず、出力も終了コードも取れなかった (設計書 [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md) D14)。

また v0.4.21 で、インストール版と開発中の `target/debug` 版が干渉せずに共存するよう、実行ファイルのパスからインスタンスを区別する仕組みを入れたばかりだった (設計書 [`2026-10-05-noriba-v0.4.21-single-instance-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.21-single-instance-design.md) §1)。

## Decision

**GUI とは別の console プログラム `noriba-cli` が、そのインスタンスだけの、同じユーザーだけが繋げるローカル IPC で GUI に要求を送る** (v0.5.0 設計書 D3 / D12-D14、§6)。

- **別のバイナリ (D14、§6.1)**: `noriba-gui` の 2 つ目の bin。全 OS で同じ名前。`noriba-gui` のライブラリ (windows-rs / objc2) は使わず、共有するものは `noriba-viewer` に置く。GUI の `noriba` には `open` / `close` を持たせない。終了コードは `0` 成功 / `1` 断られた・繋がらない・応答がない / `2` 使い方の誤り・noriba の外。
- **インスタンスごとの宛先 (D12、§6.2)**: Windows は `\\.\pipe\noriba-<instance key>-<pid>`、macOS はユーザーの一時フォルダ (`confstr(_CS_DARWIN_USER_TEMP_DIR)`) の `noriba-<instance key>-<pid>.sock`。instance key は v0.4.21 の `exe_hash_key` (正規化した実行ファイルのパスの 64-bit FNV-1a。v0.4.21 の Rev.2 §0-3 で `DefaultHasher` から替えた)。宛先は `NORIBA_IPC`、呼び出し元は `NORIBA_TERMINAL_ID` でシェルに渡す。
- **見つけ方 (D13)**: シェルの `PATH` の一番後ろに noriba の実行ファイルのフォルダを足す。WSL では起動ラッパーが POSIX sh のスクリプト `noriba-cli` (→ `noriba-cli.exe`) を `PATH` に足す。
- **プロトコル (§6.3)**: 1 接続で 1 往復の改行区切り JSON (`{"v":1,"op":...}` → `{"ok":...}`)。知らない `v` は断る。
- **同じユーザーだけ (§6.3)**: Windows はユーザーの SID と SYSTEM だけを許す DACL (`OW` は使わない) + `PIPE_REJECT_REMOTE_CLIENTS`、macOS はソケットを 0600。要求は 64 KB まで、応答は 5 秒でタイムアウト (サーバーも CLI も)。
- **サーバーが立たなくても止めない (§6.3)**: 失敗は `warn!` だけで、ほかの機能は使えるままにする。

## Alternatives considered

- **GUI の `noriba.exe` のサブコマンドにする** (議論メモ §2.3 の名前をそのまま GUI の exe に足す形): GUI サブシステムなので、PowerShell と cmd.exe が終了を待たず、出力も終了コードも取れない (D14)。
- **固定のグローバルな宛先** (議論メモ §3 の `\\.\pipe\noriba-ipc` / `~/.noriba/ipc.sock`): D12 で変えた。設計書は変えた事実だけを書き、理由は記録していない。
- **WSL ではシェル関数 `noriba-cli()` を定義する** (最初の実装): 関数は対話シェルにしか無く、エージェントが自分で起動する非対話のシェルから呼べなかった。2026-10-07 の補正で `PATH` 上のスクリプトに替えた (§6.2 補正 (2))。
- **インスタンスを区別しないグローバルなロック** (v0.4.21): インストール版と開発中の版が互いに干渉せず共存することをゴールにしたため、実行ファイルのパスのハッシュをロック名に含めた (v0.4.21 §1-2)。この key を IPC の宛先にも使う。
- **ロックが取れないときに起動を止める (fail-closed)** (v0.4.21): 重複起動抑止の不具合で noriba 自体が起動できなくなるのを避けるため、フェイルオープンにした (v0.4.21 Q3、§4.2)。
- **clap に乗り換える** (#221): エラー文、引用 (`view open 'a.md:12 "..."'`) の扱い、`--` の扱いが変わり、スキルのエラー表も直す必要があり、依存も増える ([`2026-11-14-noriba-issue221-cli-help-design.md`](../superpowers/specs/2026-11-14-noriba-issue221-cli-help-design.md) §3 案 C)。手書きのヘルプ (案 A) も、フラグを足したときに直し忘れうるので採らず、静的な `CommandSpec` の表からヘルプと解析のフラグを作る案 B にした。

## Consequences

- **良い点**: どのシェル (PowerShell、cmd.exe、WSL の非対話シェル、fish / nushell) からも、出力と終了コードが返る。インストール版と開発中の版は別の宛先を持つので、`cargo run` の noriba がふだん使いの noriba の要求を受けることはない。
- **口が増えていった**: 同じ IPC に `view` の goto / find / outline / status (v0.5.14)、`msg` ([ADR 0021](0021-messaging-p2p-inside-gui.md))、`terminal open` / `close` (#178)、`list set` / `clear` (#298) が載った。プロトコルの育て方 (`#[serde(default)]` のフィールドを足すだけ、版は上げない) は [ADR 0025](0025-protocols-grow-additively.md)。
- **`terminal open` / `close` はローカルの IPC だけ** (#178): 別のマシンにターミナルを作ることは非目標とし、ローカルの IPC でだけ受け付け、呼び出し元のプロジェクトの中だけで動き、1 プロジェクト 32 個で断る (設計書 [`2026-11-06-noriba-issue178-terminal-open-close-design.md`](../superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md) §2、D8)。`-- <command>` で何でも起動でき、noriba は起動するエージェントの種類を知らない。「メッセージングのバスやミラーからは開け閉めできない」は `.agents/rules/invariants.md` §17 の書き方である。
- **タイムアウトは後で分かれた**: PDF の find / outline などページを往復する要求だけ、応答を 30 秒待つ (`PAGE_REPLY_SECS`、v0.5.14)。v0.5.0 の Gate 2 で、送ってこない・読まないクライアントがスレッドを止めないよう、unix は読み書きに 5 秒、Windows は接続ごとに 16 秒の見張り (`CancelSynchronousIo`) を足した (§6.3)。
- **守りの限界**: `NORIBA_TERMINAL_ID` は同じユーザーのプロセスなら誰でも名乗れる。守るのは「別のユーザー・別のマシンから繋げない」までである。
- **ルール**: `.agents/rules/invariants.md` §7 の IPC Endpoint & Security / `noriba-cli` Tool Invariants / Command Table、§15 Single Instance Enforcement、§17 CLI Terminal Lifecycle。

## References

- 設計書 [`2026-10-06-noriba-v0.5.0-file-viewer-design.md`](../superpowers/specs/2026-10-06-noriba-v0.5.0-file-viewer-design.md) (D3、D12-D14、§6)
- 議論メモ [`2026-10-01-noriba-file-viewer-discussion.md`](../superpowers/specs/2026-10-01-noriba-file-viewer-discussion.md) (§2.3、§3)
- 設計書 [`2026-10-05-noriba-v0.4.21-single-instance-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.21-single-instance-design.md) (§0、§1、§2.3、§4.2)
- 設計書 [`2026-11-06-noriba-issue178-terminal-open-close-design.md`](../superpowers/specs/2026-11-06-noriba-issue178-terminal-open-close-design.md) (§2、§3)
- 設計書 [`2026-11-14-noriba-issue221-cli-help-design.md`](../superpowers/specs/2026-11-14-noriba-issue221-cli-help-design.md) (§2、§3)
- `docs/history.md` の v0.5.36 (#178)、v0.6.0 (#221)
