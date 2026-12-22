# SECURITY.md and Threat Model Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use noriba-subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the repository a private way to report vulnerabilities (`SECURITY.md`) and one page that says what an attacker can and cannot do (`docs/security/threat-model.md`).

**Architecture:** Documents only; no code changes. Every claim of the threat model is first collected into a fact sheet with its source (ADR, rule section or code), and only claims with a source are written. An independent reviewer then checks the finished page claim by claim.

**Tech Stack:** Markdown; `cargo xtask qa lint`; `gh`.

**Spec:** [`docs/superpowers/specs/2026-12-22-noriba-issue366-security-policy-design.md`](../specs/2026-12-22-noriba-issue366-security-policy-design.md)

**Security Review:** Not Required (no code change). The threat model gets a fact-check review instead (spec §4).

## Global Constraints

- English for `SECURITY.md`, the threat model, the ADR, comments, commits and the PR.
- No claim without a source. A claim of spec §5.2 that cannot be backed is left out and named in the PR.
- Never write a defence stronger than the implementation; write what remains possible as plainly as what is prevented.
- No e-mail address in any file.
- No code, test or QA manifest changes.
- Commits end with `(#366)`; files are staged by explicit path.

---

### Task 1: Fact sheet and the threat model

**Files:**
- Create: `docs/security/threat-model.md`
- Read: `docs/adr/0014`, `0015`, `0017`, `0018`, `0019`, `0022`, `0023`, `0026`, `0038`-`0041`, `0044`; `.agents/rules/invariants.md` sections 13 and 18; the local IPC code (pipe / socket permissions) and the credential store code.

- [x] **Step 1: Collect the facts.** For every row of spec §5.2 write the claim and its source (file and section, or file and function). For "another OS user on the same PC", read the code that creates the Windows named pipe and the macOS socket and the credential store calls, and write what the OS boundary is. Keep the sheet out of the repository (scratch folder).
- [x] **Step 2: Drop or reword** every claim whose source says less than the claim.
- [x] **Step 3: Write `docs/security/threat-model.md`** in the structure of spec §5.2: scope and version line ("describes the design as of v0.14.x; not a guarantee"), what is protected, trust boundary, one table per attacker (can / cannot / source), other subsystems (one or two lines each with the ADR link), not defended and known limits. One to two pages.
- [x] **Step 4: Check every link** in the file resolves to an existing file.
- [x] **Step 5: Commit, push and create the draft PR.**
  Commit: `docs: add the threat model for messaging and the remote terminal view (#366)`
  Push: `git push -u origin feature/issue-366-security-policy`
  Draft PR: `gh pr create --draft`, title `Tooling: add SECURITY.md and a threat model`, body starting `Closes #366. Part of #361.`

### Task 2: SECURITY.md, ADR 0048 and the links

**Files:**
- Create: `SECURITY.md`, `docs/adr/0048-vulnerability-reports-through-github-only.md`
- Modify: `docs/adr/README.md` (index row), `README.md`, `README.ja.md`, `CONTRIBUTING.md`, `docs/README.md`, `.agents/rules/process.md`

- [x] **Step 1: Write `SECURITY.md`** as spec §5.1: supported versions (latest release only while v0.x), reporting (GitHub "Report a vulnerability" only; not in public Issues, Discussions or PRs; what to include), what to expect (aim to answer within 7 days; fix timing by severity; please do not disclose before a fix; credit on request; no bounty), scope (link to the threat model and the short out-of-scope list).
- [x] **Step 2: Write ADR 0048** in the format of `docs/adr/README.md`: reports only through GitHub private vulnerability reporting, fixes only for the latest release; alternatives: an e-mail address as well, e-mail only, promised deadlines, no stated target; consequence: the channel works only after the repository is public and the setting is turned on. Add the index row.
- [x] **Step 3: Add the links**: one line in `README.md` and `README.ja.md`; one line in `CONTRIBUTING.md` ("do not open an Issue for a vulnerability; see `SECURITY.md`"); `docs/security/` in `docs/README.md`; one line in `.agents/rules/process.md` ("a change to a property the threat model states updates `docs/security/threat-model.md` in the same PR").
- [x] **Step 4: Verify**: `cargo xtask qa lint`, `cargo fmt --all --check`, every new link resolves.
- [x] **Step 5: Commit and push.**
  Commit: `docs: add SECURITY.md, ADR 0048 and the links to them (#366)`

### Task 3: Fact-check review

- [x] **Step 1: Dispatch an independent reviewer** (fresh context) with the two new documents and the list of sources of Task 1. It checks each claim against its source and reports: unsupported claims, claims stronger than the implementation, missing known limits that an ADR records, and broken links.
- [x] **Step 2: Fix every finding**, re-run Task 2 Step 4, commit (`docs: correct the threat model after the fact check (#366)`), push, and post the verdict as a PR comment.

### Task 4: Look, and the note on the parent Issue

- [x] **Step 1: Look.** Open `SECURITY.md` and `docs/security/threat-model.md` in the noriba viewer for the maintainer to read. Expected: both render with their tables, every link opens, and the text says nothing the maintainer does not want to state publicly.
- [x] **Step 2: After the maintainer's approval**, add to the body of #361 one item: "Right after the repository becomes public, enable private vulnerability reporting and check that the link in `SECURITY.md` works" (spec §5.3).
- [ ] **Step 3: Tick the plan, commit, push, and mark the PR ready** on the maintainer's word.
