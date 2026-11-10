---
name: noriba-doc-sync
description: "Audit and synchronize all affected repository documentation (user guides, architecture docs, invariants, and agent skills), mark the Pull Request Ready for Review, and await human merge."
argument-hint: "[audit | sync]"
allowed-tools: Bash(git *), Bash(gh *)
---

# noriba Documentation Synchronization & PR Finalization

`noriba-doc-sync` eliminates drift between code and documentation by auditing all affected guides, rules, and skills, updating them before merging, and transitioning the Pull Request to `Ready for Review`.

---

## 1. Documentation Audit Checklist

When functional code changes, audit the following documentation tiers:

1. **User Guides & Manuals**:
   - `docs/guide/`: Did configuration options, keybindings, or CLI flags change?
   - `README.md`: Did installation steps, supported platforms, or major capabilities change?
2. **Architecture & Invariant Documentation**:
   - `docs/architecture.md`: Did crate boundaries, threading models, or data structures change?
   - `.agents/rules/invariants.md`: Did any of the 13 subsystem invariants expand or shift?
3. **Agent Skill Definitions**:
   - `skills/<skill-name>/SKILL.md`: Did user-facing CLI commands (`noriba-cli view`, `noriba-cli msg`, `noriba-cli terminal`) gain new flags or arguments? (Directive: Any CLI command change must update its matching skill definition in the same release).
4. **Pruning Obsolete Text**:
   - Remove stale TODOs, temporary migration guides, or obsolete workarounds.

---

## 2. Synchronization Workflow

### Step 1: Scan and Update Affected Documents
Inspect all changed files in the branch:
```bash
git diff --stat origin/main..HEAD
```
Update relevant documentation files cleanly and consistently.

### Step 2: Commit and Push Documentation Updates
Commit and push the synchronized docs:
```bash
git add docs/ README.md .agents/ skills/
git commit -m "docs: synchronize documentation and skill definitions for <feature>"
git push origin <branch>
```

### Step 3: Transition PR to Ready for Review
If the PR is in draft state, convert it to Ready for Review:
```bash
gh pr ready <PR_NUMBER>
```

Post a comprehensive completion summary comment to the PR:
```bash
gh pr comment <PR_NUMBER> --body "### Feature Implementation Complete & Ready for Review

- **Implementation**: All tasks verified via TDD and noriba-subagent-driven-development.
- **Reviews**: Spec Compliance, Code Quality, Security, and Whole-Branch reviews PASSED.
- **QA Manifest**: \`cargo xtask qa lint\` passed with 0 errors.
- **Documentation**: All affected user guides, invariants, and agent skills synchronized.
- **Status**: Ready for maintainer review and merge."
```

---

## 3. <HARD-GATE> Human Integration Gate

<HARD-GATE>
Inform the developer (Yoichiro) that the feature branch is complete, all quality gates have passed, and the PR is ready for review:
"洋一郎さん、全タスクの実装、レビュー、QAマニフェスト登録、およびドキュメント同期が完了し、PR を Ready for Review に設定いたしました！ご確認とマージをお願いいたします。"

STOP and WAIT INDEFINITELY.
NEVER autonomously run \`gh pr merge\` or merge into \`main\` (Zero Autonomous Merge Invariant).
</HARD-GATE>
