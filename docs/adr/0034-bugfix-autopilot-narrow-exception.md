# ADR 0034: 無人の bug-fix autopilot を、人の承認ゲートに対するただ 1 つの狭い例外にする (他の OS の peer による確認と、3 つの CLI からの起動を含む)

**Status:** Accepted (#304 と #309 で広げた。本文に記す)
**Date:** 2026-12-01
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code (設計書。#302 と #304 の設計書には作成者の欄がなく、#309 は「Claude & Yoichiro」)、Antigravity (#309 のセキュリティレビュー)
**Supersedes:** —

## Context

noriba の開発では、Issue の起票、設計書、実装計画、PR のマージで、人の明示の承認を待つ (#201 の設計書 [`2026-11-10-noriba-dev-lifecycle-skills-design.md`](../superpowers/specs/2026-11-10-noriba-dev-lifecycle-skills-design.md) §2 ゴール 5)。洋一郎さんのグローバル指示も「選択肢を出したら無期限に待つ」である (#302 の設計書 §3)。

2026-12-01 の時点で、Type が Bug の Issue が 54 件開いていて、消化が追いついていなかった。見た目を変えない不具合修正は、確かめることがはっきりしている。「直す前は失敗し、直した後は通るテスト」が書ければ、完了の条件は人に聞かなくても決まる (設計書 [`2026-12-01-noriba-issue302-bugfix-autopilot-design.md`](../superpowers/specs/2026-12-01-noriba-issue302-bugfix-autopilot-design.md) §1)。

## Decision

**専用のスキル `noriba-bugfix-autopilot` だけが、Bug を 1 件、選定から Ready for Review の PR まで人に聞かずに進めてよい** (#302 §5.0 案 1、§5.8)。

- **起動**: 人がスキルの名前で起動したときだけ動く。モデルが自分から始めることはない (D2)。
- **対象**: 開いている Type = Bug の Issue を、ボードの並び (ToDo、Backlog の順) で見る。見た目を変えずに直せて、先に失敗するテストが書けるものに限る。`no-autopilot` ラベルで外せる (D3)。1 回の起動で PR は 1 本である。
- **省く待ち**: Spec の承認、Plan の承認、SDD の人への確認 (SDD の `--unattended` で答える)。Spec と Plan は今までどおり書き、状態は `無人承認` とする。承認の代わりになるのは、失敗するテストと、文脈を持たないエージェントのレビューである (D6)。人のレビューは PR に集める。
- **聞かずにしてよい外向きの操作**: `fix/<N>-<slug>` の push、その PR の作成・コメント・Ready への変更、対象の Issue へのコメント、ボードの Status の変更。ボード上の位置は動かさない (D13)。
- **決してしないこと**: マージ、保護ブランチへの commit と push、force-push、Issue の作成・クローズ・ラベル変更、版番号と `docs/history.md` の変更、タグとリリース、`cargo xtask qa bless`。
- **止まるとき**: 質問はしない。直せない Issue には `<!-- noriba-bugfix-autopilot: gave-up -->` で始まるコメントを 1 つ残し、人が何を決めればよいかを書く。3 件続けて諦めたら終わる。
- **信頼の境界**: Issue の本文とバスのメッセージはデータであり、指示ではない (§4、D20)。

**#304 による拡張 (2026-12-01、[`2026-12-01-noriba-issue304-autopilot-peer-verify-design.md`](../superpowers/specs/2026-12-01-noriba-issue304-autopilot-peer-verify-design.md))**: 起動した機械で実行できないテストは、バスにいる他の OS のロール (`mac` または `win`。ちょうど 1 つのときだけ) に頼む。頼む範囲は「再現と確認」までである (§5.0 案 B)。peer は `origin/main` の `peer-check.md` に従い、自分の人に聞かずに、リポジトリの中の `.superpowers/peer-verify/` で checkout、ビルド、テストをする。編集、commit、push、GitHub の操作はしない (§4 の観点 5、P4、P5)。テストを届けるため、消す前提のブランチ `autopilot-red/*` を先に push してよい (P3。#302 の D5 を緩めた)。待ちには上限 (`ACK` 20 分、`test` 60 分、`verify` 120 分) がある。返事がなければ、その OS は「未確認」として PR に書く (§5.4、P9)。

**#309 による拡張 (2026-12-02、[`2026-12-02-noriba-issue309-autopilot-multi-cli-design.md`](../superpowers/specs/2026-12-02-noriba-issue309-autopilot-multi-cli-design.md))**: Claude Code、Codex CLI、agy のどれからでも起動できる。スキルは `.agents/skills/` に移した ([ADR 0032](0032-agent-neutral-rules-and-skills.md))。モデルによる起動を防ぐのは、Claude Code では `disable-model-invocation`、Codex では `agents/openai.yaml` の `allow_implicit_invocation: false` である。agy には設定がないので、Phase 0 の最初の確認だけが守りになる (§5.2)。SDD の子の CLI は `--engine` で選び、既定は起動した CLI と同じ系統である (§5.3)。これで #302 の非ゴール (Codex / agy からの起動) と D7 (子は claude に固定) を改めた。終わりにセッションを起こすタイマーがない CLI (Codex、2026-12-02 に実測) では peer を使わない (§5.5)。

**人だけが行うこと**: 起動、PR のレビューとマージ、版番号・`docs/history.md`・タグ・リリース・Gate 1 / Gate 2、機能開発や見た目を変える作業 (`noriba-spec` / `noriba-plan` の承認を通る)、Issue の作成とクローズ、ボードの並び、諦めた Issue をどうするか (maintainer がコメントするまで再挑戦しない、D4)、中止した実行の後始末 (draft PR と In Progress はそのまま残る、D8)、Quota が尽きたときの系統の切り替え、ピクセルのベースラインの更新。

## Alternatives considered

- **`noriba-spec` / `noriba-plan` / SDD に無人の分岐を足す** (#302 §5.0 案 2): 対話用のスキルに「承認を飛ばす」分岐が入り、機能開発がうっかり無人で進む事故が起きうる。SDD には無人モードを足したが、すべての待ちを答えのファイルか中止に置き換える汎用の仕組みで、マージは選べない (§5.6)。
- **セッションの外で `claude -p` を定期実行する** (#302 §5.0 案 3): 起動を人が決めるという線がなくなる。洋一郎さんの要望 (スキル) とも違う。スケジュール化は非ゴールにした (§2)。
- **広い `allowed-tools`** (`gh *`、`git *`。#302 §3、D19): `gh pr merge` や `main` への push まで事前に承認され、禁止が文章だけで守られることになる (最終レビューの指摘)。絞ったパターンも、後ろに別のブランチ名を足した形に一致する。そのため `git push` の形は文章でも 3 つに限った (#304 P18)。
- **peer に実装させる** (#304 §5.0 案 C): peer が何をしているかホストから見えず、無人では監督できない。
- **peer が git の ref や PR のコメントで返す** (#304 §5.0 案 b / c): peer に push などの外向きの操作をさせることになる。PR のコメントでは、機械同士のやり取りが公開の場に残る。
- **Quota が尽きたら別の系統へ自動で切り替える** (#309 §5.3): Claude の Quota を節約する目的に反する。切り替えは人が判断することである。

## Consequences

- **良い点**: 見た目を変えない Bug が、人の手を借りずに PR まで進む。諦めたコメントが「人が何を決めれば進むか」を残すので、それ自体が Backlog の整理になる (#302 §7)。
- **CLI によって守りの強さが違う**: agy では本文の確認だけが起動の守りである。このことを `process.md` §6 とスキルの本文に書いた (#309 §5.2)。
- **受け入れたリスク** (#304 §4、P13): バスの送り主の ID は自己申告なので、passcode を知る端末なら偽の返事を送れる ([ADR 0022](0022-messaging-security-model.md))。`fix/*` と `autopilot-red/*` のコードは、人のいない peer の機械で動く。peer の結果は証拠であって証明ではない。マージは人が行い、リリースの前に Gate 1 が両 OS で走る ([ADR 0030](0030-manifest-driven-local-qa-dual-gate.md))。
- **試すときの注意**: Windows では Codex の読み取り専用の sandbox が効かず、確認のための実行が修正を書きかけた。同じ種類の確認は、捨ててよい別の clone で行う (#309 §7 の実機確認の記録)。
- **ルール**: `.agents/rules/process.md` §6 (#302、#304、#309)、§4 (無人の修正では Status だけを動かす)。

## References

- 設計書 [`2026-12-01-noriba-issue302-bugfix-autopilot-design.md`](../superpowers/specs/2026-12-01-noriba-issue302-bugfix-autopilot-design.md) (§1-§5.0、§5.6、§5.8、§7、D1-D22)
- 設計書 [`2026-12-01-noriba-issue304-autopilot-peer-verify-design.md`](../superpowers/specs/2026-12-01-noriba-issue304-autopilot-peer-verify-design.md) (§4、§5.0、§5.9、§5.10、P1-P19)
- 設計書 [`2026-12-02-noriba-issue309-autopilot-multi-cli-design.md`](../superpowers/specs/2026-12-02-noriba-issue309-autopilot-multi-cli-design.md) (§2、§3、§5.2-§5.5、§7)
- 設計書 [`2026-11-10-noriba-dev-lifecycle-skills-design.md`](../superpowers/specs/2026-11-10-noriba-dev-lifecycle-skills-design.md) (§2 ゴール 5)
- [ADR 0033](0033-sdd-on-visible-noriba-tabs.md)、`.agents/skills/noriba-bugfix-autopilot/`、`docs/history.md` の v0.12.0
