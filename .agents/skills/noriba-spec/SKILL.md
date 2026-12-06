---
name: noriba-spec
description: "Author comprehensive, grounded Japanese design specifications (docs/superpowers/specs/) through 1-at-a-time collaborative brainstorming, 2-3 approach evaluations, security assessments, and strict human review gates."
argument-hint: "[<issue-number-or-topic>]"
allowed-tools: Bash(git *), Bash(gh *), Bash(cargo *)
---

# noriba Design Specification

`noriba-spec` authors authoritative, Japanese design specifications (`docs/superpowers/specs/YYYY-MM-DD-noriba-<feature>-design.md`) before writing any implementation code.

---

## 1. Core Principles

1. **Spec-First Rigor**: Architectural and feature tasks require an approved, written design specification before writing implementation plans or production code.
2. **One-at-a-Time Collaborative Inquiry**: Conduct brainstorming by asking 1–2 focused questions per turn.
3. **2–3 Approaches with Trade-offs**: Never dictate a single implementation path upfront. Formulate 2–3 viable architectural approaches with trade-off evaluations and a reasoned recommendation.
4. **Mandatory Security Impact Assessment**: Explicitly audit whether the feature touches IPC, PTY/Shell, P2P crypto, WebViews, or canonical paths. Declare `Security Review: Required` if touched.
5. **Hard Review Gate**: The design spec must be reviewed and explicitly approved by the developer before committing to Git and before plan authoring starts.

---

## 2. Specification Workflow

### Step 1: Issue Preparation & Branch Setup
When an issue is selected for development:
1. Transition Issue to `In Progress` on Project Board #3 (option id `41089fbf`).
2. Create dedicated topic branch:
   ```bash
   git checkout -b feature/issue-<number>-<slug>
   ```

### Step 2: Interactive Design Brainstorming
Explore the problem space iteratively (1–2 questions per turn):
- Background, user problems, and edge cases.
- Goals and Non-Goals.
- Cross-platform differences (Windows `windows-rs` / D2D vs macOS AppKit / Metal).
- Data flow, crate boundaries (`noriba-config`, `noriba-gui`, etc.), and ~1,000-line guidelines (#77).

### Step 3: Propose 2–3 Approaches
Present 2–3 distinct architectural options to the developer:
- **Approach 1**: Minimal / pragmatic approach.
- **Approach 2**: Idiomatic / extensible approach.
- **Approach 3** (if applicable): Alternative trade-off (e.g. higher performance vs complexity).
State your recommendation with clear justification, then align on the chosen direction.

### Step 4: Security Impact Assessment
Audit the feature against noriba's security invariants:
- Does it touch Windows Named Pipes, Unix Domain Sockets, or DACL / SDDL permissions?
- Does it execute shell commands, pass arguments, or modify environment variables?
- Does it use cryptography, nonces, or key lifecycles (`noriba-messaging`)?
- Does it expose local files to WebView2 / WKWebView, or load external web resources?
- Does it resolve terminal link file paths or process OSC 8 / OSC 7501 escape codes?

If ANY answer is YES, declare:
`Security Review: Required (Areas: [Specific subsystems])`
and define explicit audit criteria. Otherwise declare `Security Review: Not Required`.

### Step 5: Draft Design Specification (Japanese)
Write the specification to `docs/superpowers/specs/YYYY-MM-DD-noriba-<feature>-design.md` following this structure:

```markdown
# 設計仕様書: [機能名]

- **Issue**: #[Number]: [Issue Title]
- **ステータス**: ドラフト（レビュー中）
- **日付**: YYYY-MM-DD
- **作成者**: [AI Agent] & Yoichiro
- **対象エリア**: [area labels]

## 1. 背景と課題
## 2. ゴールと非ゴール (Goals & Non-Goals)
## 3. アーキテクチャとアプローチ検討 (2-3案の比較と推奨案)
## 4. セキュリティ影響度判定 (Security Impact Assessment)
## 5. 詳細設計 (データ構造、モジュール分割、Win/Mac プラットフォーム固有設計)
## 6. 検証戦略 (テスト方針、noriba-gallery 先行検証、QA マニフェスト)
## 7. ADR の要否 (要る決定と ADR 番号、または「なし」と理由)
## 8. レビューと承認ゲート
```

### Step 6: Does This Need an ADR?
Read `docs/adr/README.md` ("ADR が要るとき") and check every decision of the spec against it. A decision needs an ADR when it crosses crate / thread / process boundaries, adopts or drops a dependency, OS API, bundled component or toolchain, fixes a wire protocol, storage format or security model, sets a project-wide rule or process, or reverses / narrows an earlier ADR or spec, **and** a real alternative was rejected.
- Also search `docs/adr/` for ADRs of the same area: if the spec contradicts or narrows one, say so in section 7 and plan the "later changes" note on the old ADR.
- In section 7, list each such decision with the ADR number it will get (the next free number), or write `なし` with a one-line reason.
- Write the ADRs in English in the same branch, after the spec is approved and before the PR is ready (in the format of `docs/adr/README.md`, linking the spec), and add them to the README index.

---

## 3. <HARD-GATE> Human Review Gate

<HARD-GATE>
Open the draft spec in noriba's viewer:
```bash
noriba-cli view open "docs/superpowers/specs/YYYY-MM-DD-noriba-<feature>-design.md"
```
Present a concise summary in chat and explicitly ask the developer for review and approval.
STOP and WAIT INDEFINITELY for explicit confirmation. Never commit or proceed to planning without approval.
</HARD-GATE>

---

## 4. Commit & Transition

Upon receiving approval:
1. Commit the spec:
   ```bash
   git add docs/superpowers/specs/YYYY-MM-DD-noriba-<feature>-design.md
   git commit -m "docs: add design spec for <feature>"
   ```
2. Proceed to `noriba-plan`.
