# ADR 0032: ルールとスキルはエージェントに依存しない場所に置く (ルールの正本は `.agents/rules/`、開発用スキルの正本は `.agents/skills/`。`CLAUDE.md` / `AGENTS.md` は入口、`.claude/skills/` / `.codex/skills/` はリンクだけ)

**Status:** Accepted
**Date:** 2026-10-26
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Antigravity (2026-10-26 の設計書、#201 の設計書)、Claude Code (#309 の設計書)
**Supersedes:** —

## Context

2026-10-26 の時点で、noriba のルールは約 40,000 文字の `CLAUDE.md` 1 つに集まっていた。設計書 [`2026-10-26-noriba-contributor-and-agent-workflow-design.md`](../superpowers/specs/2026-10-26-noriba-contributor-and-agent-workflow-design.md) §1 は、困りごとを 3 つ挙げている。毎回の会話に全部が入り、途中のルールが読み飛ばされるおそれがある。Antigravity CLI などのエージェントは `CLAUDE.md` ではなく `AGENTS.md` と `.agents/rules/` を探す。人の貢献者のための入口がない。

洋一郎さんは Claude Code、Antigravity CLI (`agy`)、Codex CLI を使い分けている。プロジェクトのスキルを読む場所は CLI ごとに違う (`.claude/skills/`、`.agents/skills/`、`.codex/skills/`。#201 の設計書 [`2026-11-10-noriba-dev-lifecycle-skills-design.md`](../superpowers/specs/2026-11-10-noriba-dev-lifecycle-skills-design.md) §1。#309 の設計書 §1.1 で 2026-12-02 に実測)。

## Decision

**ルールもスキルも、正本は 1 か所に置く。CLI ごとの場所は、入口かリンクにする。**

- **ルール**: 正本は `.agents/rules/` の 4 ファイル (`process.md`、`architecture.md`、`cross-platform.md`、`invariants.md`)。`AGENTS.md` (Antigravity と汎用のエージェント) と `CLAUDE.md` (Claude Code) は、短い指令と索引を持つ入口で、詳しいルールはそちらを指す (2026-10-26 の設計書 §2 Goals、§3、§4.2、§4.3)。人の入口は `CONTRIBUTING.md` (§4.1)。
- **開発用スキル**: 正本は `.agents/skills/<name>/` (#201 §2 ゴール 4、§3.2)。agy はここを直接読む。Claude Code と Codex CLI には、`cargo xtask sync-skills` が `.claude/skills/<name>` と `.codex/skills/<name>` にリンクを張る (Windows はジャンクション、Unix はシンボリックリンク)。リンクは git で追跡しない (`.gitignore`、`.agents/rules/process.md` §5)。
- **3 つの CLI で使う 1 本のスキル**: 本文は CLI に依らない言い方で書き、CLI ごとの差は対応表 1 つにまとめる (#309 の設計書 [`2026-12-02-noriba-issue309-autopilot-multi-cli-design.md`](../superpowers/specs/2026-12-02-noriba-issue309-autopilot-multi-cli-design.md) §3 案 1、§5.4)。
- **エンドユーザー向けのスキルは別**: `noriba-cli` の使い方を教える `skills/` (SDD スキルを含む) には開発用スキルを混ぜない (#201 §2 非ゴール)。ユーザーは自分のスキルのフォルダにリンクかコピーで入れる (`skills/README.md`)。

## Alternatives considered

- **大きな `CLAUDE.md` を 1 つのまま使う**: 文脈を圧迫して読み飛ばしが起きうる。ほかのエージェントからは見つからない。人の入口にもならない (2026-10-26 の設計書 §1)。
- **入口ごとにルールやスキルを写す**: 写しの間でずれが起きるのを避けるため、正本を 1 つにした (同 §1 の最後、§2 の Single Source of Truth)。スキルも写さずにリンクで見せる (#201 §2 ゴール 4)。#309 でも、古い場所に写しや転送用のファイルを置かなかった (#309 §5.1)。peer は `origin/main` の新しい場所を読むので要らない、というのが理由である。
- **CLI ごとに別のスキルを持つ** (#309 §3 案 2): 安全のルールが 3 か所に分かれ、直し忘れが起きやすい。
- **共通の本体と、CLI ごとの薄い入口** (#309 §3 案 3): 差分が小さいわりにファイルが増える。入口が本体を読まずに進んでしまう危険もある。ルールの層では `CLAUDE.md` / `AGENTS.md` が入口になっているが、スキルの層では入口のファイルを作らない。同じフォルダをファイルシステムのリンクで見せる。
- **Claude Code だけで使うスキルを `.claude/skills/` に実体で置く** (`noriba-issue-tracking`、#302 の autopilot。#302 の設計書 §5.1): Codex と agy から使えない。#309 で 2 つとも `.agents/skills/` に `git mv` で移し、`.gitignore` の例外も消した (#309 §1 の原因 1、§5.1)。

## Consequences

- **良い点**: どの CLI でも同じルールとスキルを読める。直すのは 1 か所で済む。
- **checkout ごとの手間**: `cargo xtask sync-skills` を各 checkout で 1 回走らせる必要がある。スキルを足したり移したりした pull の後にも、もう一度走らせる。それまでは Claude Code と Codex からそのスキルが見えない (`process.md` §5、#309 §5.1)。Windows のジャンクションは、開発者モードも管理者の権限も要らない (#309 §5.7)。
- **CLI の設定は場所を共有できない**: 「人だけが起動できる」の設定は CLI ごとに違い、保証の強さも違う。Claude Code は frontmatter、Codex は `agents/openai.yaml`、agy には設定がない ([ADR 0034](0034-bugfix-autopilot-narrow-exception.md))。対応表は CLI の更新に合わせて直し続ける必要がある (#309 §3)。
- **プロジェクト固有の要件の置き場所**: `skills/` の SDD スキルはプロジェクトに依存しない (#257、v0.9.0)。noriba 固有の検証コマンドや規約は `CLAUDE.md`、`AGENTS.md`、`.agents/rules/` に書き、スキルには書かない (`process.md` §5、[ADR 0033](0033-sdd-on-visible-noriba-tabs.md))。
- **大きさは別に保つ必要がある**: ルールを分けても、`invariants.md` は 2026-12-06 時点で約 86 KB ある。入口と同じく、ルールファイルにも有効なルールだけを残す (`process.md` の Rule File Hygiene)。
- 2026-10-26 の設計書は、1,000 行の機械的な検査を非ゴールにした (§2)。1,000 行の目安そのものは [ADR 0029](0029-source-files-about-1000-lines.md) にまとめた。

## References

- 設計書 [`2026-10-26-noriba-contributor-and-agent-workflow-design.md`](../superpowers/specs/2026-10-26-noriba-contributor-and-agent-workflow-design.md) (§1、§2、§3、§4)
- 設計書 [`2026-11-10-noriba-dev-lifecycle-skills-design.md`](../superpowers/specs/2026-11-10-noriba-dev-lifecycle-skills-design.md) (§1、§2 ゴール 4 と非ゴール、§3.1、§3.2)
- 設計書 [`2026-12-02-noriba-issue309-autopilot-multi-cli-design.md`](../superpowers/specs/2026-12-02-noriba-issue309-autopilot-multi-cli-design.md) (§1、§3、§5.1、§5.4、§5.7)
- 設計書 [`2026-12-01-noriba-issue302-bugfix-autopilot-design.md`](../superpowers/specs/2026-12-01-noriba-issue302-bugfix-autopilot-design.md) (§5.1)
- `.agents/rules/process.md` §5、`xtask/src/sync_skills.rs`、`skills/README.md`
