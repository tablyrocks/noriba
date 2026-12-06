# ADR 0029: ソースファイルは約 1,000 行までに保つ (v0.4.5 の上限を、#77 で追いかける目安に緩めた)

**Status:** Accepted (v0.4.5 の「例外なく 1,000 行未満」は、2026-09-30 から目安として運用)
**Date:** 2026-09-21
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code (v0.4.5 の設計書、roadmap の移行)、Antigravity (2026-10-26 の contributor / agent workflow の設計書)
**Supersedes:** —

## Context

v0.3.0 から v0.4.4 までに機能を詰め込んだ結果、主なモジュールが 1,000〜4,000 行に膨らみ、VT の解釈、Win32 メッセージ、状態の同期、UI の描画、インラインのテストが 1 つのファイルに混ざっていた。次の v0.4.6 (OSC 133) と v0.4.7 (省電力) はそこに手を入れる予定で、その先には macOS 対応が控えていた (設計書 [`2026-09-21-noriba-v0.4.5-refactoring-design.md`](../superpowers/specs/2026-09-21-noriba-v0.4.5-refactoring-design.md) §1)。

v0.4.5 は振る舞いを変えないリファクタとして 6 つの長大ファイル (`terminal.rs` 4,377 行、`app.rs` 3,678 行など。数字は `docs/history.md` の v0.4.5 による) を分け、完了時には 1,000 行を超えるファイルは 0 件だった。

## Decision

**ソースファイルは約 1,000 行までに保つ。超えたら、振る舞いを変えずに、公開パスと import を保ったまま子モジュールに分ける。**

- **v0.4.5 の形 (§2 原則 3)**: 「例外なく全ファイル 1,000 行未満」をハードリミット、200〜500 行をソフトターゲットとした。テストも 1 ファイルにまとめず、トピックごとに分ける。
- **目安への緩和 (2026-09-30)**: macOS の各フェーズのあとで「0 件」が保てなくなった (mac.5a 完了時に `app/lifecycle.rs` 1,093 行、`state/shell_choice.rs` 1,446 行など)。この 2 つは mac.5b の最初に分けたが、ほかの超過ファイルは roadmap §5.3 に記録して「次にそのファイルに手を入れるときに分ける」運用に変わった (roadmap v2 §5.3、`CLAUDE.md` の当時の記述)。上限を止めるルールから、追いかける目安に変えた理由は記録していない。
- **追いかける場所 (2026-10-18、#77)**: roadmap の凍結に合わせて、超過ファイルの追跡を Type `Task` の Issue 1 件 (#77「Split source files over the 1,000-line guideline」) のチェックリストに移した。超えたら足し、分けたらチェックを付ける ([`2026-10-18-noriba-roadmap-to-github-issues-design.md`](../superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md) §2.8、[ADR 0031](0031-github-issues-tracking-roadmap-frozen.md))。
- 今のルールは `CLAUDE.md` Directive 4、`.agents/rules/architecture.md` の Source File Size Guideline、`.agents/rules/process.md` の Source File Size Guideline、`AGENTS.md`、`CONTRIBUTING.md` (PR のチェックリスト) にある。

## Alternatives considered

- **巨大なファイルのまま育てる**: v0.4.6 / v0.4.7 / macOS 対応で同じファイルに手を入れることになり、OS 固有のコードと OS に依らないコードも分けられない (v0.4.5 §1)。
- **hook / CI で機械的に強制する**: 2026-10-26 の contributor / agent workflow の設計書は、1,000 行の git hook などの機械的な検証を「この段階では入れない、将来の改善」とした ([`2026-10-26-noriba-contributor-and-agent-workflow-design.md`](../superpowers/specs/2026-10-26-noriba-contributor-and-agent-workflow-design.md) Non-Goals)。見送った理由は書いていない。CI そのものがない点は [ADR 0030](0030-manifest-driven-local-qa-dual-gate.md)。

## Consequences

- **良い点**: v0.4.5 で `platform/` の層を作れたことが macOS 対応の土台になった ([ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md))。分割はいつも振る舞いを変えず、公開パスを保つので、呼び出し側に波及しない。
- **目安なので超過は残る**: 2026-12-06 の時点で `crates/**/*.rs` のうち 1,000 行を超えるファイルは 13 個 (テストのファイルを含む)。#77 は Open のまま。
- **守る仕組みは人とエージェントの注意だけ**: 機械的な検査はなく、レビューと計画 (Plan) で拾う。超えたファイルは「次に触るとき」に分けるので、分割だけのブランチは原則作らない。

## References

- 設計書 [`2026-09-21-noriba-v0.4.5-refactoring-design.md`](../superpowers/specs/2026-09-21-noriba-v0.4.5-refactoring-design.md) (§1、§2)
- 設計書 [`2026-10-18-noriba-roadmap-to-github-issues-design.md`](../superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md) (§2.7、§2.8、付録 A.4 の T01)
- 設計書 [`2026-10-26-noriba-contributor-and-agent-workflow-design.md`](../superpowers/specs/2026-10-26-noriba-contributor-and-agent-workflow-design.md) (Non-Goals)
- ロードマップ [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) §5.3 (超過ファイルの行、→ #77)
- `docs/history.md` の v0.5.0-mac.5a / mac.5b
