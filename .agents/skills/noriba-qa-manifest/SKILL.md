---
name: noriba-qa-manifest
description: "Audit and register newly introduced behaviors to docs/qa/*.toml manifests under the strict Rule of Proof, and validate manifest syntax and test references with cargo xtask qa lint."
argument-hint: "[<area-name> | lint]"
allowed-tools: Bash(cargo xtask qa *), Bash(git *), Bash(gh *)
---

# noriba Manifest-Driven QA Registration

`noriba-qa-manifest` enforces noriba's declarative, manifest-driven quality assurance by registering verified properties into `docs/qa/<area>.toml` and validating test linkages with `cargo xtask qa lint`.

---

## 1. The Strict Rule of Proof for `auto` Items

An `auto` QA row is a solemn, permanent guarantee that automated tests prove every word of its title on every OS listed.

> [!CAUTION]
> **Strict Rule of Proof**:
> - A predicate or flag check, a default-valued round trip, or a simple string `contains` assertion in a script is **NOT** proof.
> - An `auto` row must prove every property its title claims, on every OS it lists.
> - If a test only covers a subset of the claimed behavior, you must either:
>   1. Narrow the title to strictly what is proven by the linked tests.
>   2. Split the unproven portion into a `manual` QA row.
> - Test references (`tests` and `tests_macos`) must point to existing, passing automated tests.
> - Test references must **NEVER** point into a test file gated `#![cfg(target_os = "windows")]` as a whole when verifying macOS or OS-neutral behaviors.

---

## 2. When to Use `manual` Rows

Use `manual` items only for behaviors that cannot be deterministically verified in headless CI (e.g. OS window server animations, physical multi-monitor docking, third-party IME quirks).
Every `manual` item requires:
- `reason`: Classification (e.g. `"os-event"`, `"hardware"`, `"ime-composition"`).
- `recheck`: Policy (`"when-touched"`, `"pre-release"`).
- `paths`: Code paths that trigger re-verification.
- `steps`: Step-by-step reproduction instructions.
- `expect`: Expected user-visible outcome.

---

## 3. Workflow

### Step 1: Identify Modified Functional Areas
Inspect the branch diff:
```bash
git diff --stat origin/main..HEAD
```
Identify which areas were modified (e.g. `crates/noriba-config` -> `docs/qa/appearance.toml`, `crates/noriba-viewer` -> `docs/qa/viewer.toml`, etc.).

### Step 2: Register Properties in `docs/qa/<area>.toml`
Add or update the manifest entries:
```toml
[[item]]
id = "AREA-012"
title = "Exact statement of proven property"
introduced = "v0.5.38"  # Current target version
os = ["windows", "macos"]
kind = "auto"
tests = [
  "noriba-config[lib]::appearance::tests::test_system_mode_resolution",
]
```

### Step 3: Run Manifest Linter
Run `cargo xtask qa lint`:
```bash
cargo xtask qa lint
```
The linter verifies TOML syntax, cross-references between tests and manifest entries, duplicate IDs, and required fields. Fix any reported errors immediately until it exits 0.

### Step 4: Commit and Push to PR
Commit the QA manifest updates and push to origin:
```bash
git add docs/qa/
git commit -m "docs(qa): register <AREA>-<NUM> for <feature>"
git push origin <branch>
```
Post a summary to the PR comment:
```bash
gh pr comment <PR_NUMBER> --body "### QA Manifest Registration: PASS
- Registered: \`<AREA>-<NUM>\` in \`docs/qa/<area>.toml\`
- \`cargo xtask qa lint\`: 0 errors"
```
Proceed to `noriba-doc-sync`.
