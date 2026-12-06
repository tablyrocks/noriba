# ADR 0023: メッセージはキーボード入力として届く (bracketed paste 1 回)。Enter と送信者ヘッダーは受け手だけが決め、配信は受け手の端末ごとのキューが持つ

**Status:** Accepted
**Date:** 2026-10-11
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Antigravity (v0.5.4 設計書のドラフト)、Claude Code (#288 の設計書)
**Supersedes:** v0.5.4 設計書 [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) §6 の 3「1 回のブラケットペーストとして注入し、Enter は閉じブラケットの後に置く」の注入 (実装では貼り付けと Enter を 1 回の書き込みで送っていた、#288 §1.1) のうち Enter の書き込みだけ。#288 で別の書き込みにした (一部)

## Context

端末間メッセージング (v0.5.4) は、Windows と macOS のターミナル同士、そこで動く AI エージェント同士が仕事を頼み合うための仕組みである。最初に決める必要があったのは、届いたメッセージを受け手の端末にどう渡すか、そして実行 (Enter) を誰が決めるかだった。

議論メモ [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) の §3.1 は、エージェント専用の RPC を作らず、エージェントが動いていなくても届くことを土台にすると決めた。§4.1 は、Enter を受け手が決める形 (受信者主権) を評価している。

その後、受け取る側のエージェントが Claude Code 以外に広がった。2026-11-28 に、Windows の Codex では貼り付けと同じ書き込みの Enter が改行として扱われ、Antigravity CLI (`agy`) では準備前 (`?2004h` より前) の貼り付けが消えることが分かった ([`2026-11-28-noriba-issue288-msg-agent-delivery-design.md`](../superpowers/specs/2026-11-28-noriba-issue288-msg-agent-delivery-design.md) §1.1 / §1.2)。

## Decision

**メッセージは受け手の PTY に、人が貼り付けたのと同じ 1 回の bracketed paste として届く。Enter を押すか、送信者ヘッダーを付けるかは受け手だけが決める。配信の順番と時刻は受け手の App が端末ごとのキューで持つ。**

- **キーボード入力として届く** (議論メモ §3.1、R8、v0.5.4 §1.2 の 4、§6): クリップボードの貼り付けと同じ `paste_into` で `ESC[200~ … ESC[201~` を 1 回書く。本文は `sanitize_content` (ESC / C0 / DEL / C1 を除く) と閉じ列の除去を通す。bracketed paste が無いシェルで Enter を押さない配送は、CR / LF を空白に潰す。
- **Enter は受け手が決める** (議論メモ R4、§4.1、v0.5.4 §6 の 2): Enter を押すのは `受け手の auto_enter かつ 送り手が --no-enter でない` ときだけ。送り手の `--no-enter` は安全側に倒すだけで、受け手の意向を越えて実行させることはできない。
- **送信者ヘッダーも受け手が決める** (v0.5.7 設計書 [`2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](../superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md) §0 の決定 1 / 2、§3、§4): 本文の前に `[noriba msg from <role>@<host> <id>]` の 1 行を同じ paste に入れる。外すのは受け手の `msg join --raw` だけで、送り手のフラグは作らない。
- **配信は受け手の端末ごとのキュー** (#288 §3.1 案 A、§3.2 案 2): メッセージもリモート端末への返事 ([ADR 0004](0004-gui-sends-replies-to-remote-terminals.md)) も、端末ごとの `TerminalQueue` に入る。Enter は貼り付けとは別の書き込みで、#288 の時点では 300 ms 後。`terminal open` でコマンド付きで開いた端末は、`?2004h` が有効で出力が 1 秒止まるまで (最長 30 秒) 配信を預かる。UI スレッドは眠らず、`DeadlineKind::Delivery` で次の段を起こす。
- **相手のプログラムは見分けない** (#288 §2 非ゴール、§3.3): Codex か Claude Code かで動きを変えない。

## Alternatives considered

- **エージェント向けの構造化 RPC**: 通常のシェルやスクリプトも含め、どのプロセスとも同じように動くことを土台にしたため採らない (議論メモ §3.1、v0.5.4 §1.2 の 4)。
- **送り手が実行 (Enter) を決める**: エージェントの暴走で破壊的なコマンドがすぐ実行されるのを構造的に防ぐため、受け手が決める (議論メモ R4、§4.1)。
- **送り手側のヘッダーのフラグ** (`msg send --raw` など): ヘッダーの有無は受け手だけが決めると洋一郎さんが決めた (v0.5.7 §0 の決定 2、§4)。
- **呼び出し側が準備を待つ CLI** (`msg send` の前に準備待ちのコマンドを呼ぶ): 呼び忘れると同じ事故が起き、人が手で送る場合は守られない。`msg send` が「届けた」と返して実際は消えるのが一番の問題なので採らない (#288 §3.1 案 B)。
- **UI スレッドで 300 ms 眠ってから Enter を書く**: UI スレッドを止めるので不可 (#288 §3.2 案 1、invariants §13 UI Thread Non-Blocking)。
- **PTY の書き込みスレッドで時刻指定の書き込み**: PTY 層に時刻の概念が入り、保留の判定 (端末の状態を見る) は結局 App に要る (#288 §3.2 案 3)。
- **エンジンごとの出し分け**: 別の CLI で同じ穴に落ちないよう、遅延はすべての auto-enter の配信とリモートへの返事に同じく掛ける (#288 §3.3)。

## Consequences

- **良い点**: エージェントだけでなく素のシェルやスクリプトにも同じ仕組みで届く。受け手は `--auto-enter` / `--raw` / `msg leave` で、届き方と実行を自分で決められる。
- **ヘッダーは自己申告**: 送り手のホスト・ロール・ID は検証しない。パスコードを知る相手はもともと本文を注入できるので新しい脅威は足さないが、制御文字による行の偽装は衛生処理で塞ぐ (v0.5.7 §2.3)。暗号と認証の境界は [ADR 0022](0022-messaging-security-model.md)、ピア間の通り道は [ADR 0021](0021-messaging-p2p-inside-gui.md)。
- **ルール S2** (#288、`docs/history.md` の v0.11.0): 貼り付けた本文の Enter は必ず書く。取り消すのは端末が死んだ・終わった・閉じたときだけ。
- **後の変更**:
  - #310 (`docs/history.md` の v0.12.0): Enter の遅延を「300 ms + 1 文字ごとに 2 ms、最長 30 s」に変えた。Windows の Codex CLI が貼り付けを 1 文字約 0.8 ms で取り込むので、長い本文で Enter が改行になっていた。固定の時間には戻さない (invariants §13 Delivery Queue)。
  - #42 ([`2026-12-02-noriba-issue42-msg-sanitizer-hidden-format-chars-design.md`](../superpowers/specs/2026-12-02-noriba-issue42-msg-sanitizer-hidden-format-chars-design.md) §3): `sanitize_content` が bidi 制御文字と幅ゼロ文字も、`noriba_viewer::link::is_hidden_format_char` の一覧で落とす。
- **残る限界**: 相手が作業中・質問中のときに配信を保留しない (#172、議論メモ §4.1 の課題)。Enter を待つ間に人が打った文字は混ざりうる。リモートのキー操作 (`InputAction::Key`) はキューを通らないので、待っている Enter より先に届くことがある (#288 §2 非ゴール)。`msg send` の返事は「受け手の noriba が受け付けた」ことだけを表す。
- **ルール**: `.agents/rules/invariants.md` §13 の Message Routing & Injection、Delivery Queue、Sender Header Formatting、§3 の Delivery Deadline、§17 の Startup Gate。

## References

- 議論メモ [`2026-10-11-noriba-terminal-messaging-discussion.md`](../superpowers/specs/2026-10-11-noriba-terminal-messaging-discussion.md) (§3.1、§3.2 R4 / R8、§4.1)
- 設計書 [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](../superpowers/specs/2026-10-11-noriba-v0.5.4-terminal-messaging-design.md) (§1.2、§6)
- 設計書 [`2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](../superpowers/specs/2026-10-14-noriba-v0.5.7-msg-sender-header-design.md) (§0、§2、§3、§4)
- 設計書 [`2026-11-28-noriba-issue288-msg-agent-delivery-design.md`](../superpowers/specs/2026-11-28-noriba-issue288-msg-agent-delivery-design.md) (§1、§2、§3)
- 設計書 [`2026-12-02-noriba-issue42-msg-sanitizer-hidden-format-chars-design.md`](../superpowers/specs/2026-12-02-noriba-issue42-msg-sanitizer-hidden-format-chars-design.md) (§3)
- [ADR 0004](0004-gui-sends-replies-to-remote-terminals.md) (リモート端末への返事)
- `docs/history.md` の v0.5.4、v0.5.7、v0.11.0 (#288)、v0.12.0 (#310、#42)
