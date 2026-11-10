---
name: noriba-spike
description: "Formulate and execute isolated technical spikes (PoC / throwaway prototypes) to validate feasibility, unfamiliar OS APIs, or risky threading architectures, and record findings in docs/superpowers/spikes/."
argument-hint: "[<topic-or-hypothesis>]"
allowed-tools: Bash(cargo *), Bash(git *), Bash(gh *)
---

# noriba Spike / PoC Technical Validation

`noriba-spike` is an exploratory research skill for answering technical feasibility questions ("Can we...", "Is it possible to...", "Does API X work on OS Y?") before writing formal design specs.

The primary output of a spike is **knowledge and architectural recommendations**, NOT production code. All code produced during a spike is strictly labeled throwaway.

---

## 1. When to Spike

Run `noriba-spike` when an issue or idea touches:
- Unfamiliar Windows COM/WinRT or macOS AppKit/Metal APIs.
- Novel threading or cross-process IPC models.
- WebView2 / WKWebView event bindings or sandbox escape risks.
- Third-party Rust crate evaluations for size, performance, or cross-target compatibility.
- Any technical uncertainty where writing a full spec upfront would involve excessive guesswork.

---

## 2. Spike Protocol

### Step 1: Formulate the Hypothesis & Probe Plan
Frame the question in 2–3 sentences:
- **Question**: What exact uncertainty are we testing?
- **Probe Plan**: What is the minimal, cheapest experiment to prove or disprove it?
- **Target OS**: Windows, macOS, or both?

### Step 2: <HARD-GATE> Human Approval Gate
<HARD-GATE>
Present the question and probe plan to the developer. STOP and wait for an explicit nod before writing or compiling any experiment.
</HARD-GATE>

### Step 3: Execute in Isolation
Execute as cheaply and cleanly as correctness allows:
- Use isolated scratch files (e.g. temporary binaries or test functions in `crates/<crate>/tests/`).
- Never touch production logic or pollute workspace Git history.
- Run tests or builds: `cargo check-win`, `cargo check-mac`, `cargo test`.

### Step 4: Document Findings
Record the findings in `docs/superpowers/spikes/YYYY-MM-DD-<topic>-spike.md` using this template:

```markdown
# Spike: [Topic Name]

- **Date**: YYYY-MM-DD
- **Related Issue**: #[Number] (if applicable)
- **Status**: Completed (Feasible / Infeasible / Alternative Recommended)

## 1. Hypothesis & Objective
[What we sought to prove]

## 2. Experiment & Methodology
[What probe was executed and what APIs were called]

## 3. Findings & Raw Evidence
[Compiler output, runtime behavior, benchmark figures, or API quirks observed]

## 4. Architecture Recommendation
[Concrete advice for the subsequent Design Spec: recommended data structures, crates, or trade-offs]
```

### Step 5: Clean Up & Report
Revert or discard throwaway experimental files. Commit the spike document:
`docs(spike): record findings for <topic>`

Report conclusion to the developer and transition to `noriba-spec`.
