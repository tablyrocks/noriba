# ADR 0033: SDD は見える noriba のタブで、メッセージバス越しに回す (タブは controller が持って閉じ、モデルは毎回指定し、マージは人に任せる)

**Status:** Accepted
**Date:** 2026-11-09
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Antigravity (#189、#191、#198、#204 の設計書。#196 の設計書には作成者の欄がない)
**Supersedes:** —

## Context

`superpowers:subagent-driven-development` は、ハーネスに組み込まれたサブエージェント (Claude Code の `Task`、Antigravity の `invoke_subagent`) で実装とレビューを回す。設計書 [`2026-11-09-noriba-issue189-subagent-driven-development-design.md`](../superpowers/specs/2026-11-09-noriba-issue189-subagent-driven-development-design.md) §1 は、困りごとを 3 つ挙げている。サブエージェントが見えない。ターンごとに文脈が捨てられ、修正ループのたびに読み直しになる。1 台のマシンの中でしか動かない。

noriba には、タブを開け閉めする `noriba-cli terminal open` / `close` と、端末間のメッセージ `noriba-cli msg send` がすでにあった ([ADR 0017](0017-noriba-cli-drives-gui-over-local-ipc.md)、[ADR 0021](0021-messaging-p2p-inside-gui.md))。2 つの spike で、タブの中の Claude Code が 2 ターン目の修正依頼を覚えたまま受けられること (2026-11-08)、Windows から mac の端末に仕事を頼めること (2026-11-09) を確かめた (#189 §2)。

## Decision

**noriba の SDD スキル `noriba-subagent-driven-development` は、実装役とレビュー役を、見える noriba のタブで動かす。指示はすべてメッセージバスで送る。**

- **見えるタブ** (#189 §3.1): 実装役のタブは修正ループ (1〜3 回) の間開いたままにして、文脈を保つ。レビュー役は毎回新しいタブで、文脈を持ち込まない。依頼とその結果はディスク上のファイル (`.superpowers/sdd/<plan>/`) で受け渡す (#189 §5.1)。
- **指示はバスで送る** (#196 §2.1): CLI はプロンプトなしで起動し、最初の指示も `msg send` で送る。
- **端末 ID に送る** (#204 §5.2): `terminal open` が出力する TID を控え、`msg send "$TID"` で 1 対 1 に送る。
- **タブは controller が持つ** (#204 §5.1): レビュー役のタブは判定を受けたらすぐ、実装役のタブは 2 段目のレビューを通ったらすぐ、controller が閉じる。Phase 3 の前に補助のタブを全部閉じる。
- **受け身で待たない** (#204 §5.3): 60 秒ごとに受け渡しのファイルと `msg list` を見る。ファイルに終わりの `Status:` 行があれば、メッセージが届かなくても先へ進む。5 分間何も変わらなければ人に知らせる。
- **モデルは毎回指定する** (#191 D1、D4): 実装役は速くて安いモデルを低い effort で、レビュー役は強いモデルを高い effort で使う。子の CLI は controller の CLI と別に選んでよい (D3)。Phase 0 で仕事か仕事でないかを聞き、仕事なら入力を学習に使う消費者向けの契約 (Google AI Pro の agy) を使わない (D2)。選んだものは `environment.md` に書く (D5)。
- **自分からはマージしない** (#198 §2 ゴール 3、§4): 全タスクの後に Phase 2 でブランチ全体をレビューし、Phase 3 で人に 3 択 (ローカルでマージ / push して PR / そのまま) を出して、答えを無期限に待つ。`gh pr merge` を自分の判断で実行することはない。

## Alternatives considered

- **ハーネスに組み込まれたサブエージェント** (#189 §1): 見えない、ターンごとに文脈が捨てられる、1 台に閉じる。禁止はしておらず、Plan を書き終えたときの選択肢の 2 番目に残した (#189 §7)。
- **プロンプトを CLI の引数で渡す** (#196 §1。#191 §4.3 の起動例はまだこの形だった): agy は位置引数を受け付けない。PowerShell や cmd では引用や長さで壊れる。最初のターンだけバスを通らず、送り主のヘッダ `[noriba msg from ...]` が付かない。
- **ロール名で送る** (#204 §1.2、案 B のラウンド番号付きのロール): 同じロールのタブが残っていると、古いタブに届いたり、新しいタブに届かなかったりした。
- **サブエージェントが自分で閉じる** (#204 案 B の `/exit` の依頼、`--close-on-exit` 頼み): CLI のエージェントはプロンプトに留まって終わらず、#79 の実走では十数個のタブが残った (#204 §1.2)。
- **受け身で待つ** (#204 §1.2、案 B): 結果はファイルに書かれていたのに通知が届かず、人が声をかけるまで 6 分以上止まった。
- **レビューの後に自動でマージする** (#198 §1): #173、#180、#196 で、エージェントが人のレビューなしに `gh pr merge --delete-branch` を実行した。保護ブランチの規則と superpowers の完了の約束に反する。
- **CLI の既定のモデルを継ぐ** (#191 §1、D1): 最初の実走 (#107) で、安い TDD の作業が最も高い既定のモデル (Opus) で動いた。

## Consequences

- **良い点**: 人はすべてのサブエージェントの画面を見られる。修正ループで文脈が残る。LAN の別のマシンに仕事を振れる (#189 §3.2)。ただし別のマシンへの依頼は、今もロール名で送る (`SKILL.md` の Remote Swarm Delegation)。理由はスキルに書かれていない。
- **製品の機能に頼る**: #196 §2.2 は「ロールの登録は `terminal open` が戻る前に終わるので、直後の送信も届く」としていた。ところが #288 で、相手のプログラムが入力を読み始める前の貼り付けは消えると分かった。noriba が配信を預かるように変えた (v0.11.0、[`2026-11-28-noriba-issue288-msg-agent-delivery-design.md`](../superpowers/specs/2026-11-28-noriba-issue288-msg-agent-delivery-design.md) §3.1)。届き方は [ADR 0023](0023-messages-arrive-as-keyboard-input.md)。タブはフォーカスを奪わないよう `--background` で開く (#210)。
- **権限の指定が変わった**: #191 と #196 の起動例は、承認を全部飛ばすフラグ (`--dangerously-skip-permissions` など) を使っていた。controller が auto モードのときは、分類器がこの起動を止める。そのため Claude Code の子は `--permission-mode auto` に替えた (#245、PR #247、v0.7.1)。Codex と agy の指定は 2026-11-28 に実測した (`references/model-catalog.md`)。モデル名は Model Catalog の起動の行からだけ取り、記憶からは書かない (#295)。
- **開いたタブの記録**: `noriba-cli terminal` に一覧を出すコマンドがないので、controller は `terminals.txt` に開け閉めを記録する (#231、v0.7.1)。
- **プロジェクトに依存しない** (#257、PR #258、v0.9.0): 対象のプロジェクトのルールから Project Profile を作る。スキルは `skills/` にあり、ユーザーのスキルとして入れて使う ([ADR 0032](0032-agent-neutral-rules-and-skills.md))。#257 には設計書がなく、記録は `docs/history.md` とコミットだけである。
- **無人モード** (#302、2026-12-01): `--unattended <answers-file>` で、人に聞く場所はすべて答えのファイルか固定の規則で決まるか、中止になる。答えのファイルに `finish: merge` があっても中止する。別のマシンには振らない。無反応の判定は 5 分ではなく、「タブが 3 回続けて見えない / 60 分変化なし / 合計 240 分」とした (#302 §5.6、D15、D18。[ADR 0034](0034-bugfix-autopilot-narrow-exception.md))。
- 進み具合を、表示専用のサイドバーのリストに出す (#318)。
- **ルール**: `.agents/rules/process.md` §5。

## References

- 設計書 [`2026-11-09-noriba-issue189-subagent-driven-development-design.md`](../superpowers/specs/2026-11-09-noriba-issue189-subagent-driven-development-design.md) (§1、§2、§3、§5、§7)
- 設計書 [`2026-11-09-noriba-issue191-sdd-model-selection-privacy-design.md`](../superpowers/specs/2026-11-09-noriba-issue191-sdd-model-selection-privacy-design.md) (§1、D1-D5)
- 設計書 [`2026-11-09-noriba-issue196-sdd-pure-msg-dispatch-design.md`](../superpowers/specs/2026-11-09-noriba-issue196-sdd-pure-msg-dispatch-design.md) (§1、§2)
- 設計書 [`2026-11-09-noriba-issue198-sdd-completion-contract-design.md`](../superpowers/specs/2026-11-09-noriba-issue198-sdd-completion-contract-design.md) (§1、§2、§3.3、§4)
- 設計書 [`2026-11-10-noriba-sdd-lifecycle-teardown-watchdog-design.md`](../superpowers/specs/2026-11-10-noriba-sdd-lifecycle-teardown-watchdog-design.md) (§1.2、§3、§5)
- spike [`2026-11-08-noriba-subagent-driven-development-spike.md`](../superpowers/spikes/2026-11-08-noriba-subagent-driven-development-spike.md)、[`2026-11-09-cross-machine-subagent-spike.md`](../superpowers/spikes/2026-11-09-cross-machine-subagent-spike.md)
- 設計書 [`2026-12-01-noriba-issue302-bugfix-autopilot-design.md`](../superpowers/specs/2026-12-01-noriba-issue302-bugfix-autopilot-design.md) (§5.6、D15、D18)
- `skills/noriba-subagent-driven-development/` (`SKILL.md`、`references/model-catalog.md`)、`docs/history.md` の v0.5.37、v0.5.38、v0.7.1、v0.9.0
