# ADR 0032: Rules and skills live in agent-neutral places (rules are authoritative in `.agents/rules/`, development skills in `.agents/skills/`; `CLAUDE.md` / `AGENTS.md` are entry points, and `.claude/skills/` / `.codex/skills/` are only links)

**Status:** Accepted
**Date:** 2026-10-26
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Antigravity (the 2026-10-26 design spec, the #201 design spec), Claude Code (the #309 design spec)
**Supersedes:** —

## Context

As of 2026-10-26, noriba's rules were gathered in one `CLAUDE.md` of about 40,000 characters. Design spec [`2026-10-26-noriba-contributor-and-agent-workflow-design.md`](../superpowers/specs/2026-10-26-noriba-contributor-and-agent-workflow-design.md) §1 lists three problems. All of it goes into every conversation, and rules in the middle may be skipped. Agents such as Antigravity CLI look for `AGENTS.md` and `.agents/rules/`, not `CLAUDE.md`. There is no entry point for human contributors.

Yoichiro switches between Claude Code, Antigravity CLI (`agy`) and Codex CLI. Each CLI reads project skills from a different place (`.claude/skills/`, `.agents/skills/`, `.codex/skills/`; #201 design spec [`2026-11-10-noriba-dev-lifecycle-skills-design.md`](../superpowers/specs/2026-11-10-noriba-dev-lifecycle-skills-design.md) §1; measured on 2026-12-02 in #309 design spec §1.1).

## Decision

**Both rules and skills have one authoritative place. The per-CLI places are entry points or links.**

- **Rules**: the authoritative copies are the 4 files in `.agents/rules/` (`process.md`, `architecture.md`, `cross-platform.md`, `invariants.md`). `AGENTS.md` (Antigravity and generic agents) and `CLAUDE.md` (Claude Code) are entry points with short directives and an index, and point there for the detailed rules (2026-10-26 design spec §2 Goals, §3, §4.2, §4.3). The entry point for people is `CONTRIBUTING.md` (§4.1).
- **Development skills**: the authoritative copy is `.agents/skills/<name>/` (#201 §2 goal 4, §3.2). agy reads it directly. For Claude Code and Codex CLI, `cargo xtask sync-skills` creates links at `.claude/skills/<name>` and `.codex/skills/<name>` (junctions on Windows, symbolic links on Unix). The links are not tracked by git (`.gitignore`, `.agents/rules/process.md` §5).
- **One skill used by three CLIs**: the body is written in CLI-neutral wording, and the per-CLI differences are gathered in one mapping table (#309 design spec [`2026-12-02-noriba-issue309-autopilot-multi-cli-design.md`](../superpowers/specs/2026-12-02-noriba-issue309-autopilot-multi-cli-design.md) §3 option 1, §5.4).
- **End-user skills are separate**: development skills are not mixed into `skills/`, which teaches how to use `noriba-cli` (including the SDD skill) (#201 §2 non-goals). Users install them into their own skill folder by link or copy (`skills/README.md`).

## Alternatives considered

- **Keep one large `CLAUDE.md`**: it crowds the context and rules can be skipped. Other agents do not find it. It is not an entry point for people either (2026-10-26 design spec §1).
- **Copy rules and skills into each entry point**: to avoid drift between copies, there is one authoritative copy (end of §1 of the same spec, Single Source of Truth in §2). Skills are also shown through links, not copies (#201 §2 goal 4). In #309 too, no copies or forwarding files were left in the old places (#309 §5.1). The reason is that peers read the new place on `origin/main`, so they are not needed.
- **A separate skill per CLI** (#309 §3 option 2): the safety rules would be split across 3 places, and missed fixes would be likely.
- **A shared body and thin per-CLI entry points** (#309 §3 option 3): more files for little difference. There is also a risk that an entry point goes ahead without reading the body. At the rule layer, `CLAUDE.md` / `AGENTS.md` are entry points, but at the skill layer no entry-point files are made. The same folder is shown through file system links.
- **Keep Claude-Code-only skills as real files in `.claude/skills/`** (`noriba-issue-tracking`, the #302 autopilot; #302 design spec §5.1): Codex and agy cannot use them. In #309 both were moved to `.agents/skills/` with `git mv`, and the `.gitignore` exception was removed (cause 1 in #309 §1, §5.1).

## Consequences

- **Good**: every CLI reads the same rules and skills. A fix is made in one place.
- **Work per checkout**: `cargo xtask sync-skills` must be run once in each checkout. It must be run again after a pull that adds or moves a skill. Until then, Claude Code and Codex cannot see that skill (`process.md` §5, #309 §5.1). Windows junctions need neither developer mode nor admin rights (#309 §5.7).
- **CLI settings cannot share a place**: the "only a person can start it" setting differs per CLI, and so does the strength of the guarantee. Claude Code uses frontmatter, Codex uses `agents/openai.yaml`, and agy has no setting ([ADR 0034](0034-bugfix-autopilot-narrow-exception.md)). The mapping table must keep being updated as the CLIs change (#309 §3).
- **Where project-specific requirements go**: the SDD skill in `skills/` does not depend on a project (#257, v0.9.0). noriba-specific verification commands and conventions are written in `CLAUDE.md`, `AGENTS.md` and `.agents/rules/`, not in the skill (`process.md` §5, [ADR 0033](0033-sdd-on-visible-noriba-tabs.md)).
- **Size must be kept down separately**: even with the rules split, `invariants.md` is about 86 KB as of 2026-12-06. As with the entry points, rule files should keep only rules that are in effect (Rule File Hygiene in `process.md`).
- The 2026-10-26 design spec made a mechanical 1,000-line check a non-goal (§2). The 1,000-line guideline itself is covered in [ADR 0029](0029-source-files-about-1000-lines.md).

## References

- Design spec [`2026-10-26-noriba-contributor-and-agent-workflow-design.md`](../superpowers/specs/2026-10-26-noriba-contributor-and-agent-workflow-design.md) (§1, §2, §3, §4)
- Design spec [`2026-11-10-noriba-dev-lifecycle-skills-design.md`](../superpowers/specs/2026-11-10-noriba-dev-lifecycle-skills-design.md) (§1, goal 4 and non-goals in §2, §3.1, §3.2)
- Design spec [`2026-12-02-noriba-issue309-autopilot-multi-cli-design.md`](../superpowers/specs/2026-12-02-noriba-issue309-autopilot-multi-cli-design.md) (§1, §3, §5.1, §5.4, §5.7)
- Design spec [`2026-12-01-noriba-issue302-bugfix-autopilot-design.md`](../superpowers/specs/2026-12-01-noriba-issue302-bugfix-autopilot-design.md) (§5.1)
- `.agents/rules/process.md` §5, `xtask/src/sync_skills.rs`, `skills/README.md`
