# ADR 0031: 予定の作業は GitHub Issues とプロジェクトのボードで追い、ロードマップは凍結し、長期の構想は `docs/vision.md` に置く

**Status:** Accepted
**Date:** 2026-10-18
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** ロードマップ [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) を予定と既知の問題 (§5.3) の置き場として更新し続ける運用

## Context

ロードマップは `roadmap-v2.md` (1,722 行、約 400 KB) 1 つで管理していた。洋一郎さんの困りごとは、全体を見たいたびにエージェントに「ロードマップを教えて」と頼む必要があることだった。人が直接読める大きさではなく、まだ手を付けていない作業 (§5.3 の既知の問題など) が完了の記録と同じファイルに埋もれていた (設計書 [`2026-10-18-noriba-roadmap-to-github-issues-design.md`](../superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md) §1)。

## Decision

**これから手を付ける作業は GitHub Issues (`tablyrocks/noriba`) に置き、`roadmap-v2.md` は凍結して残し、長期の構想は `docs/vision.md` に短くまとめる** (設計書 §2)。

- **何を Issue にするか (§2.1)**: 不具合、明確な機能追加、明らかな性能改善。解決済みのものは除く。§5.3 から 70 件、§4 の v0.5.11+ から 3 件、1,000 行超のファイルを追う Task 1 件 (#77、[ADR 0029](0029-source-files-about-1000-lines.md)) の計 74 件を作った (#4〜#77)。
- **種類は Issue Type (§2.2)**: organization にある `Task` / `Bug` / `Feature` をそのまま使う。性能改善は `Feature` + `performance`。
- **ラベルは 3 種類だけ (§2.3)**: 領域 (`area:`)、OS (`os:`、片方の OS だけに関わるもの)、性質 (`performance`、`security`)。却下や重複はクローズ理由で表す。
- **本文の形 (§2.4)**: タイトルは英語、本文は英語が正本で日本語を `<details>` で併記する。
- **凍結 (§2.5)**: 冒頭に凍結の案内を足し、Issue にした行に `→ #N` を書き足す以外は本文を変えない。
- **ボードと 2 つの遷移 (2026-10-27、#136)**: 設計書はボードへの載せ込みを範囲外とし、作成済みのボードとして `orgs/tablyrocks/projects/2` を挙げていた (§1)。今使うのは `orgs/tablyrocks/projects/3` で、ToDo の並びが優先順位である。#136 で、作業の輪郭が分かった時点で Issue が ToDo の先頭にあること、feature ブランチを作ったら In Progress にすることをルールにし、手順を project-local のスキル `noriba-issue-tracking` に書いた。Done は PR のマージで自動に移る (`.agents/rules/process.md` の Issue Tracking)。

## Alternatives considered

- **ロードマップを保守し続ける**: 大きすぎて人が直接読めず、全体を見るたびにエージェントに頼む必要があった (§1)。
- **`roadmap-v2.md` を消す / 書き換える**: 約 100 ファイル (plans 40、specs 36 など) が節番号つきで参照しており、消すと過去の判断の経緯とリンクが追えなくなる (§1 の Anti-goals、§2.5)。
- **種類 / 優先度のラベル**: 種類は Issue Type で表し、`bug` / `enhancement` などの既存ラベルは消した。優先度とバージョンは Projects のフィールドとマイルストーンに任せることにした (§2.3)。今は優先度をボードの ToDo の並びで表す。

## Consequences

- **良い点**: 洋一郎さんが GitHub を開けば、予定の作業を自分で見られる。完了の記録は今までどおり `docs/history.md` に書き、Issue はクローズする (§2.7)。
- **コードと QA マニフェストの「roadmap §5.3」への言及は書き換えなかった**: 凍結した `roadmap-v2.md` は読め、`→ #N` で辿れるため。該当の Issue を直すときに書き換える (§4 の Claude の判断)。
- **ラベルはその後 1 つ増えた**: 無人のバグ修正から Issue を外す `no-autopilot` (`.agents/rules/process.md` の 6 節)。`good first issue` / `help wanted` / `accessibility` は残した (§2.3)。
- **ボードが 2 から 3 に替わった理由は記録していない**。
- **ルール**: `.agents/rules/process.md` の「Vision, Roadmap, and Tracking」。Issue の作成は外に見える操作なので、下書きを見せて承認を待つ。手順は `.agents/skills/noriba-issue-tracking/SKILL.md` (#136 では `.claude/skills/` に置いた)。新しい案を Backlog に積む手順は `noriba-backlog`。

## References

- 設計書 [`2026-10-18-noriba-roadmap-to-github-issues-design.md`](../superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md) (§1、§2、§4、付録 A)
- ロードマップ [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) (冒頭の凍結の案内、§5.3)
- [`docs/vision.md`](../vision.md)
- Issue #136 と PR #137 (commit `f0a90b66`、2026-10-27)
