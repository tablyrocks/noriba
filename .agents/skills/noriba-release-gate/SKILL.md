---
name: noriba-release-gate
description: "Execute noriba's Dual-Gate release process: workspace version bumping, Gate 1 mechanical QA (Windows/macOS), Gate 2 whole-branch code review, docs/history.md changelog, rule file hygiene pruning, and release PR."
argument-hint: "[<version> | gate1 | gate2 | history]"
allowed-tools: Bash(cargo *), Bash(cargo xtask qa *), Bash(git *), Bash(gh *)
---

# noriba Dual-Gate Release Automation

`noriba-release-gate` automates the release process for noriba version milestones. A release branch is ready to merge into `main` **only** when both Gate 1 (mechanical test matrix) and Gate 2 (whole-branch review) pass cleanly.

---

## 1. Dual-Gate Release Architecture

```text
[ Merged Feature PRs on Release Branch ]
                 │
                 ▼
┌────────────────────────────────────────┐
│ Phase 1: Workspace Version Bumping     │
│ • Bump versions in all Cargo.toml      │
└────────────────────────────────────────┘
                 │
                 ▼
┌────────────────────────────────────────┐
│ Gate 1: Mechanical QA Gate             │
│ • cargo xtask qa run --record <ver>   │
│   (Windows AND macOS: 0 failures)      │
│ • cargo xtask qa merge <ver>           │
│ • cargo xtask qa status <ver> (exit 0) │
│ • cargo xtask qa bless (if needed)     │
└────────────────────────────────────────┘
                 │ Passes
                 ▼
┌────────────────────────────────────────┐
│ Gate 2: Whole-Branch Review Gate       │
│ • Exhaustive branch-wide code audit    │
│ • docs/superpowers/reviews/<date>-ver  │
│ • Zero unresolved blocking defects     │
└────────────────────────────────────────┘
                 │ Approved
                 ▼
┌────────────────────────────────────────┐
│ Phase 4: Release Docs & Rule Hygiene   │
│ • Record release notes in history.md   │
│ • Prune ephemeral notes from rules/    │
└────────────────────────────────────────┘
                 │
                 ▼
┌────────────────────────────────────────┐
│ Phase 5: Release PR & Human Merge      │
│ • gh pr create / Human merge wait      │
└────────────────────────────────────────┘
```

---

## 2. Release Execution Protocol

### Phase 1: Workspace Version Bumping
0. Pick the version by the `vA.B.C` rule in `.agents/rules/process.md` ("Version Numbers"): C for fixes with no functional change, B for functional changes, A for large releases. Confirm the choice with the developer.
1. Create release branch:
   ```bash
   git checkout -b release/v<version>
   ```
2. Bump versions across all workspace crates (`crates/noriba-*/Cargo.toml`, root `Cargo.toml` if versioned).
3. Commit version bump:
   ```bash
   git commit -am "chore(release): bump version to <version>"
   ```

### Phase 2: Gate 1 Mechanical QA Gate
1. Execute the automated QA test suite on the current host:
   ```bash
   cargo xtask qa run --record <version>
   ```
2. Ensure test run exits 0 on both Windows and macOS (~4,000 tests, 0 failures).
   (If testing from one OS, fetch/merge test record from peer node or CI).
3. Merge OS test results:
   ```bash
   cargo xtask qa merge <version>
   ```
4. Verify overall manifest status:
   ```bash
   cargo xtask qa status <version>
   ```
   Must exit with status `0` and report zero automated failures or unproven items.
5. If visual pixel baselines changed with verified fidelity:
   ```bash
   cargo xtask qa bless
   ```
6. Commit test records:
   ```bash
   git add docs/qa/results/
   git commit -m "chore(qa): record Gate 1 QA results for v<version>"
   ```

### Phase 3: Gate 2 Whole-Branch Review Gate
1. Perform an exhaustive audit across the entire branch (`git diff origin/main..HEAD`).
2. Verify:
   - Zero invariant violations (`.agents/rules/invariants.md`).
   - Memory safety and no resource leaks.
   - UI responsiveness and no deadlock risks on the UI thread (`WM_NORIBA_WAKE` / `WakeFn`).
   - All files adhere to the ~1,000-line guideline (#77).
   - Zero compiler or Clippy warnings (`cargo check-win`, `cargo check-mac`).
   - ADRs are current: every spec in the release range that lists an ADR in its "ADR の要否" section has that ADR in `docs/adr/` and in the `docs/adr/README.md` index; a change that reverses or narrows an existing ADR (new dependency, protocol change, a rule dropped or loosened) has a new ADR or a "later changes" note on the old one. Missing ADRs are a Gate 2 finding.
3. Author the formal review record at `docs/superpowers/reviews/YYYY-MM-DD-v<version>-review.md`.
4. Fix any identified defects, verify clean build, and commit:
   ```bash
   git commit -m "fix(review): address Gate 2 whole-branch review findings for v<version>"
   ```

### Phase 4: Release Documentation & Rule File Hygiene
1. **`docs/history.md` Release Notes**:
   Record a comprehensive entry in `docs/history.md`:
   - Version number and release date.
   - Commit hash range.
   - Gate 1 QA verification summary (number of tests on Win & Mac).
   - Gate 2 review summary and architectural rationale.
   - User-visible features and bug fixes.
   Do not add a per-release status or "what's new" text to `README.md` / `README.ja.md`: the release notes live in `docs/history.md`, and the plans on the Issues and the project board.
2. **Rule File Hygiene (Cleaning Up Old Context)**:
   - Inspect active rule files (`.agents/rules/*.md`, `CLAUDE.md`, `AGENTS.md`).
   - Prune any temporary, release-specific migration notes, provisional workarounds, or obsolete checkboxes from prior versions.
   - Keep active rules strictly focused on permanent domain invariants and active workflows.
3. Commit release documentation and rule hygiene:
   ```bash
   git add docs/history.md .agents/rules/
   git commit -m "docs(history): record v<version> release notes and prune active rules"
   ```

### Phase 5: Release PR & Human Integration Gate
1. Push release branch to origin:
   ```bash
   git push -u origin release/v<version>
   ```
2. Create Release Pull Request:
   ```bash
   gh pr create --title "Release v<version>" --body "Closes release milestone v<version>.

### Release Summary
- Gate 1: PASSED (Windows & macOS test matrix clean)
- Gate 2: PASSED (Whole-branch review clean)
- Release notes recorded in \`docs/history.md\`."
   ```

<HARD-GATE>
Inform the developer (Yoichiro) that the release branch has passed both Gate 1 and Gate 2 and is ready for release merge:
"洋一郎さん、v<version> の Dual-Gate リリース検証（Gate 1 機械的QA、Gate 2 全量レビュー、docs/history.md 追記、ルールファイル衛生管理）が完了し、リリース PR を作成いたしました！最終マージをお願いいたします。"

STOP and WAIT INDEFINITELY.
NEVER autonomously run \`gh pr merge\` or merge to \`main\` (Zero Autonomous Merge Invariant).
</HARD-GATE>
