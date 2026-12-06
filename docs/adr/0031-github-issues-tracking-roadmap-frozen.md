# ADR 0031: Planned work is tracked in GitHub Issues and the project board, the roadmap is frozen, and the long-term vision lives in `docs/vision.md`

**Status:** Accepted
**Date:** 2026-10-18
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** The practice of keeping the roadmap [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) updated as the place for plans and known issues (§5.3)

## Context

The roadmap was managed in one file, `roadmap-v2.md` (1,722 lines, about 400 KB). Yoichiro's problem was that every time he wanted the overall picture, he had to ask an agent "tell me the roadmap". It was too large for a person to read directly, and work not yet started (such as the known issues in §5.3) was buried in the same file as the records of finished work (design spec [`2026-10-18-noriba-roadmap-to-github-issues-design.md`](../superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md) §1).

## Decision

**Work still to be done goes into GitHub Issues (`tablyrocks/noriba`), `roadmap-v2.md` is frozen and kept, and the long-term vision is summarized briefly in `docs/vision.md`** (design spec §2).

- **What becomes an Issue (§2.1)**: bugs, clear feature additions, and obvious performance improvements. Resolved items are left out. 74 Issues were created (#4-#77): 70 from §5.3, 3 from v0.5.11+ in §4, and 1 Task that tracks files over 1,000 lines (#77, [ADR 0029](0029-source-files-about-1000-lines.md)).
- **Kinds are Issue Types (§2.2)**: the organization's `Task` / `Bug` / `Feature` are used as is. Performance improvements are `Feature` + `performance`.
- **Only 3 kinds of labels (§2.3)**: area (`area:`), OS (`os:`, for things that concern only one OS), and nature (`performance`, `security`). Rejections and duplicates are expressed by the close reason.
- **Body format (§2.4)**: the title is in English. The English body is authoritative, and Japanese is added in `<details>`.
- **Freeze (§2.5)**: a freeze notice is added at the top, and the body is not changed except for appending `→ #N` to rows that became Issues.
- **The board and the two transitions (2026-10-27, #136)**: the design spec put loading the board out of scope and named `orgs/tablyrocks/projects/2` as the existing board (§1). The board in use now is `orgs/tablyrocks/projects/3`, and the order of ToDo is the priority. #136 made it a rule that the Issue sits at the top of ToDo once the outline of the work is known, and that it moves to In Progress when the feature branch is created. The procedure was written in the project-local skill `noriba-issue-tracking`. Done is reached automatically when the PR is merged (Issue Tracking in `.agents/rules/process.md`).

## Alternatives considered

- **Keep maintaining the roadmap**: it was too large for a person to read directly, and every look at the overall picture needed an agent (§1).
- **Delete / rewrite `roadmap-v2.md`**: about 100 files (40 plans, 36 specs, and so on) refer to it with section numbers. Deleting it would make the history of past decisions and the links impossible to follow (Anti-goals in §1, §2.5).
- **Kind / priority labels**: kind is expressed by Issue Type, and existing labels such as `bug` / `enhancement` were deleted. Priority and version were left to Projects fields and milestones (§2.3). Today priority is expressed by the order of ToDo on the board.

## Consequences

- **Good**: Yoichiro can see planned work himself by opening GitHub. Records of finished work are still written in `docs/history.md`, and the Issue is closed (§2.7).
- **Mentions of "roadmap §5.3" in code and QA manifests were not rewritten**: the frozen `roadmap-v2.md` can still be read and followed through `→ #N`. They are rewritten when the matching Issue is fixed (Claude's judgment in §4).
- **One label was added later**: `no-autopilot`, which excludes an Issue from unattended bug fixing (section 6 of `.agents/rules/process.md`). `good first issue` / `help wanted` / `accessibility` were kept (§2.3).
- **The reason the board changed from 2 to 3 was not recorded.**
- **Rules**: "Vision, Roadmap, and Tracking" in `.agents/rules/process.md`. Creating an Issue is an outward-facing action, so a draft is shown and approval is awaited. The procedure is in `.agents/skills/noriba-issue-tracking/SKILL.md` (#136 put it in `.claude/skills/`). The procedure for adding new ideas to the Backlog is `noriba-backlog`.

## References

- Design spec [`2026-10-18-noriba-roadmap-to-github-issues-design.md`](../superpowers/specs/2026-10-18-noriba-roadmap-to-github-issues-design.md) (§1, §2, §4, appendix A)
- Roadmap [`2026-09-16-noriba-roadmap-v2.md`](../superpowers/specs/2026-09-16-noriba-roadmap-v2.md) (the freeze notice at the top, §5.3)
- [`docs/vision.md`](../vision.md)
- Issue #136 and PR #137 (commit `f0a90b66`, 2026-10-27)
