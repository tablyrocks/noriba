---
name: noriba-backlog
description: "Brainstorm raw feature ideas, bug findings, or improvements through 1-at-a-time collaborative inquiry, draft formatted GitHub Issues, and register them to Backlog on the project board upon human approval."
argument-hint: "[<idea-or-topic>]"
allowed-tools: Bash(gh issue *), Bash(gh project *), Bash(gh label list)
---

# noriba Backlog Ideation & Issue Creation

`noriba-backlog` turns rough, unformed thoughts into crisp, actionable GitHub Issues on `tablyrocks/noriba` and registers them into the `Backlog` column on Project Board #3.

---

## 1. Core Principles

1. **One-at-a-Time Inquiry**: Never overwhelm the developer with a barrage of questions. Ask **one focused question per turn** to draw out intent, context, and requirements naturally.
2. **Hard Approval Gate**: Creating an issue is outward-facing. Never create, mutate, or label an issue without presenting the exact draft and receiving explicit human approval. Silence is never approval.
3. **Structured English Format**: All noriba issues must be in English with title `<Area>: <what>` and a standardized two-section body (`### Motivation` and `### Items`).
4. **Immediate Board Placement**: Newly registered issues must be added to Project Board #3 with status `Backlog`. (Whether and when it moves to `ToDo` or `In Progress` is decided separately).

---

## 2. Interactive Brainstorming Protocol

When invoked with an idea or topic, proceed as follows:

### Step 1: Context Exploration (1 Question at a Time)
Ask clarifying questions to understand:
- **Motivation**: What problem does this solve? What is painful or missing today?
- **User Goals**: What will the user be able to see or do that they couldn't before?
- **Scope & Non-Goals**: What is deliberately excluded from this specific issue?

*Tip: If the idea has 2–3 possible directions, proactively suggest 2–3 options with pros/cons and a brief recommendation.*

### Step 2: Draft the Issue
Formulate the draft strictly in this format:

```markdown
**Title:** `<Area>: <what changes as a concise sentence fragment>`
**Labels:** `area:<area>`, plus `os:windows` / `os:macos` / `performance` / `security` if applicable.

**Body:**
### Motivation
[1-2 paragraphs explaining the problem, context, and developer intent.]

### Items
1. [Concrete deliverable or property 1]
2. [Concrete deliverable or property 2]
3. [Concrete deliverable or property 3]
```

Valid `<Area>` prefixes: `Terminal`, `UI`, `Sidebar`, `Viewer`, `PDF`, `Links`, `msg`, `Messaging`, `Remote terminal view`, `Input`, `Render`, `Windows`, `macOS`, `Tooling`, `App`.

---

## 3. <HARD-GATE> Human Approval Gate

<HARD-GATE>
Before running any `gh` command, you MUST output the complete draft (Title, Labels, and Body) and ask:
"洋一郎さん、こちらの Issue 内容で Backlog に登録してよろしいでしょうか？"

STOP and WAIT INDEFINITELY for explicit confirmation. Never proceed autonomously or assume consent.
</HARD-GATE>

---

## 4. Issue Creation & Board Registration

Upon receiving explicit approval:

1. **Create the GitHub Issue**:
   ```bash
   gh issue create --title "<Title>" --label "<Label1>" --label "<Label2>" --body "<Body>"
   ```
   Note the returned Issue URL and number (e.g., `#201`).

2. **Add to Project Board #3 as Backlog**:
   Project Board details (from `.agents/skills/noriba-issue-tracking/SKILL.md`):
   - Project: number `3`, owner `tablyrocks`, id `PVT_kwDOA2cJY84BniYK`
   - Status field id: `PVTSSF_lADOA2cJY84BniYKzhmGhnE`
   - Backlog option id: `0b18494d`

   Add item and set status:
   ```bash
   gh project item-add 3 --owner tablyrocks --url "<issue-url>" --format json
   ```
   Extract the `id` (`PVTI_...`) from output, then set to Backlog:
   ```bash
   gh project item-edit --id <item-id> --project-id PVT_kwDOA2cJY84BniYK --field-id PVTSSF_lADOA2cJY84BniYKzhmGhnE --single-select-option-id 0b18494d
   ```

3. **Report to Developer**:
   Report the issue number, title, and Backlog placement. Remind the developer that the issue is safely recorded in Backlog and can be picked up whenever ready.
