# noriba documentation

A map of what lives where. For building and running noriba, start with the
[README](../README.md) ([日本語](../README.ja.md)) and [CONTRIBUTING](../CONTRIBUTING.md).

## For users

| Path | What it holds |
|---|---|
| [`guide/en/`](guide/en/), [`guide/ja/`](guide/ja/) | User guides in English and Japanese: the viewer, the sidebar list, messaging between terminals, themes |
| [`history.md`](history.md) | Release notes for every version, with the reasons behind each change |
| [`security/threat-model.md`](security/threat-model.md) | What an attacker can and cannot do against noriba; how to report a vulnerability is in [`SECURITY.md`](../SECURITY.md) |

## How noriba is built

| Path | What it holds |
|---|---|
| [`architecture.md`](architecture.md) | Runtime architecture: the data flow from the OS message loop through `App` to the renderer |
| [`crate-structure.md`](crate-structure.md) | The workspace crates, their dependencies and platform boundaries |
| [`adr/`](adr/) | Architecture decision records: what was decided and why ([index](adr/README.md)) |
| [`qa/`](qa/) | QA manifests (`*.toml`), one per area, listing each behaviour and the test that proves it; `cargo xtask qa` runs them |
| [`qa/results/`](qa/results/) | The recorded QA verdicts of each release, one file per OS |
| [`readme-screenshot.md`](readme-screenshot.md) | How to stage and retake the screenshot in the README with `cargo xtask screenshot` |
| [`vision.md`](vision.md) | Long-term ideas that are not planned yet (Japanese) |

## Development records

noriba is developed with AI coding agents. The records of that work are kept
as they were written; most are in Japanese.

| Path | What it holds |
|---|---|
| [`superpowers/specs/`](superpowers/specs/) | Design specifications, written before each feature |
| [`superpowers/plans/`](superpowers/plans/) | Implementation plans, broken into small tasks |
| [`superpowers/reviews/`](superpowers/reviews/) | Code reviews of release branches |
| [`superpowers/spikes/`](superpowers/spikes/) | Findings of throwaway prototypes that checked whether something was feasible |
| [`archive/manual-qa/`](archive/manual-qa/) | Hand-written manual QA checklists used up to v0.5.0-mac.5b, replaced by the manifests in `qa/` ([ADR 0030](adr/0030-manifest-driven-local-qa-dual-gate.md)) |

Specs and plans are records of their time: later changes are in `history.md`
and the ADRs, and older documents may point at files that have since moved.

## Outside `docs/`

| Path | What it holds |
|---|---|
| [`../CLAUDE.md`](../CLAUDE.md), [`../AGENTS.md`](../AGENTS.md) | Instructions that AI coding agents read when working in this repository |
| [`../.agents/rules/`](../.agents/rules/) | The maintainers' rules for process, architecture, cross-platform work and subsystem invariants |
| [`../.agents/skills/`](../.agents/skills/) | The maintainers' development workflow as agent skills (spec, plan, QA, release); they assume the project's own GitHub board |
| [`../skills/`](../skills/) | Agent skills for noriba users, which drive noriba through `noriba-cli` (viewer, terminals, messaging, sidebar list) |
