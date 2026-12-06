# ADR 0027: OSC 7501 (Program Status Protocol) を一度送ったセッションでは、エージェントの状態はそれだけで決める (タイトル / ベルからの推測を止める)

**Status:** Accepted
**Date:** 2026-10-24
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** v0.4.23 の設計書 [`2026-10-06-noriba-v0.4.23-attention-design.md`](../superpowers/specs/2026-10-06-noriba-v0.4.23-attention-design.md) §0 / §2.4 / §2.5 の「タイトル (OSC 0 / 2) を主な手がかりにし、通知 OSC と BEL で補う」入力待ちの推測 (一部。OSC 7501 を送ったセッションについてだけ)

## Context

v0.4.23 では、エージェントの入力待ちを推測で決めた。エージェントは起動中ずっと 1 つのコマンドなので OSC 133 では区別できず、初期設定のままでは通知の OSC もほとんど来ない。設定なしで一番確かな手がかりがウィンドウタイトルだった (v0.4.23 §0)。許可待ちと完了待ちは、エージェントが区別して出さないので UI で分けなかった (§0 やらないこと)。

この推測には限界があった (設計書 [`2026-10-24-noriba-issue112-osc7501-program-status-design.md`](../superpowers/specs/2026-10-24-noriba-issue112-osc7501-program-status-design.md) §1.1)。Antigravity CLI (`agy`) は既定でタイトルを出さず、承認待ちを知る手段が無かった (v0.4.23 R11 でも既知の制限)。Claude Code はタイトルの `✳` で承認待ちと完了を区別できず、通知を強制しても承認待ちは約 6 秒、完了は約 60 秒遅れた。

2026 年 10 月に OSC 7501 が策定され、`agy` 1.4.0+ と Claude Code 2.1.295+ が対応した。起動時の `ESC ] 7501 ; ? BEL` に端末が返事をすれば、設定なしで遅れなく、working / blocked (permission / question / auth) / done / error を `msg=` 付きで送ってくる (§1.2)。

## Decision

**一度でも OSC 7501 を受け取ったセッションでは、入力待ち (`AttentionTracker`) は OSC 7501 だけで決め、タイトル分類 (`classify_title`) と BEL を使わない。プロセスの実行状態 (`SessionStatus`) も OSC 7501 を最優先にする** (設計書 D1 ② ③、§5.3)。

- **表示名は別 (D1 ①)**: ターミナル名は今までどおり OSC 7 と OSC 0 / 2 が決める。OSC 7501 は名前を書き換えない。
- **終わりの合図も従う (D2)**: OSC 7501 が有効だったコマンドでは、`OSC 133 ; D` による長時間コマンドの完了トーストと異常終了バッジ (`🔺`) を出さない。
- **有効な範囲 (§5.3 ①)**: シェルのプロンプトへの復帰 (OSC 133) か `state=clear` で解除し、次のコマンドは推測からやり直す。
- **送らないエージェントは従来どおり (§3 非ゴール)**: Codex CLI や Gemini CLI など OSC 7501 を送らないものは、タイトル分類と OSC 9 / 99 / 777 / BEL で動く。
- noriba は返事 `\x1b]7501;?\x07` を XTVERSION や DSR と同じ経路で PTY に返す (§5.2 ①)。

## Alternatives considered

- **タイトル / ベルからの推測だけを続ける** (v0.4.23 の方針): `agy` の承認待ちを検知できず、Claude Code では承認待ちと完了を区別できず、通知は数秒から数十秒遅れる (#112 §1.1)。
- **エージェントごとにユーザーに設定させる**: v0.4.23 は「通知を設定してあればさらに確実」とし (§0 成功の基準 1)、`agy` は `settings.json` の `notifications` を有効にしないと完了も検知できなかった (R11)。#112 はエージェント側の設定を編集しないゼロコンフィグをゴールにした (§2 ゴール 1)。後の #114 でも、`agy` の `AGY_CLI_OSC7501=on` を毎回手で打つことが負担だったため noriba が注入し、任意の環境変数を設定させる汎用の仕組みは非ゴールにした ([`2026-11-04-noriba-issue114-agy-osc7501-env-design.md`](../superpowers/specs/2026-11-04-noriba-issue114-agy-osc7501-env-design.md) §1.2、§2.2)。
- **推測と OSC 7501 を混ぜる**: D1 ③ で、OSC 7501 を受けたセッションではタイトル分類と BEL をバイパスすると決めた。設計書が挙げるのは、3 つの信号 (OSC 133、OSC 0 / 2、OSC 7501) を完全に整合させること (§2 ゴール 3) と、OSC 7501 が有効な間に届いたタイトル (`✳ Claude Code` など) が状態を狂わせないこと (§6 テスト計画 2) である。混ぜた場合の具体的な不具合の記録は無い。

## Consequences

- **良い点**: 対応したエージェントでは、設定なしで、待ちの種類 (承認 / 質問 / 認証 / 完了 / エラー) が遅れなく分かる。エージェントを抜けたときの不要な完了トーストと `🔺` が消えた。
- **Windows では最初は効かなかった**: OS 標準の conhost が端末からの OSC の返事を捨てるので、Claude Code が OSC 7501 を有効にせず、タイトルの推測に戻っていた。2026-10-26 に分かり、v0.5.23 で新しい ConPTY ホストを同梱して直した ([ADR 0012](0012-bundle-modern-conpty-host.md))。`agy` については v0.5.35 (#114) で、返事の成否にかかわらず送らせる `AGY_CLI_OSC7501=on` をすべての起動経路で注入する (ユーザーの値が勝つ。WSL には `WSLENV` で渡す)。
- **後から変わった表示**: `msg=` の文は v0.5.21 では OS 通知まで配線されておらず、v0.5.25 (#129) で繋いだ。待ちの種類はミラーでもリモートに運ぶ (`MirrorFrame::TerminalsV2`、v0.5.25)。D3 / D6 のカラー絵文字バッジは v0.5.32 (#158) でステータスのドットと単色の印に置き換えた。`SessionStatus::Running` はエージェント (OSC 7501 の working) とプロセスに分かれ (#144)、OSC 7501 の idle は待機中の青いドットになった (#177)。どれも「OSC 7501 を送ったセッションではそれだけで決める」は変えていない。
- **ルール**: `.agents/rules/invariants.md` の Running Splits into Agent and Process (#144)、Agent Standby (#177)、Wait Kind in the Planner (v0.5.25)、Wait Kinds on the Wire (v0.5.25)、Dead Sessions Run Nothing (#213)、Antigravity OSC 7501 Opt-In (#114)。

## References

- 設計書 [`2026-10-24-noriba-issue112-osc7501-program-status-design.md`](../superpowers/specs/2026-10-24-noriba-issue112-osc7501-program-status-design.md) (§1、§2、§3、D1 / D2、§5.3)
- 設計書 [`2026-10-06-noriba-v0.4.23-attention-design.md`](../superpowers/specs/2026-10-06-noriba-v0.4.23-attention-design.md) (§0、§2.4、§2.5、§7 R11)
- 調査 [`2026-10-05-agent-attention-signals-findings.md`](../superpowers/spikes/2026-10-05-agent-attention-signals-findings.md)
- 設計書 [`2026-11-04-noriba-issue114-agy-osc7501-env-design.md`](../superpowers/specs/2026-11-04-noriba-issue114-agy-osc7501-env-design.md) (§1、§2、D1-D4)
- [ADR 0012](0012-bundle-modern-conpty-host.md) (同梱 ConPTY ホスト)
- `docs/history.md` の v0.5.21 (#112)、v0.5.23 (#124)、v0.5.25 (#129)、v0.5.32 (#158)、v0.5.35 (#114)
