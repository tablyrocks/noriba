# macOS Technology PoC (v0.5.0-mac.0)

**Spec:** [../../docs/superpowers/specs/2026-09-25-noriba-v0.5.0-mac.0-poc-design.md](../../docs/superpowers/specs/2026-09-25-noriba-v0.5.0-mac.0-poc-design.md)
**Plan:** [../../docs/superpowers/plans/2026-09-25-noriba-v0.5.0-mac.0-poc.md](../../docs/superpowers/plans/2026-09-25-noriba-v0.5.0-mac.0-poc.md)

## Spikes

| # | Name | Purpose |
|---|---|---|
| 01 | spike-01-nswindow | NSWindow + event loop with objc2 |
| 02 | spike-02-metal-draw | CAMetalLayer + rectangle rendering |
| 03 | spike-03-coretext | CoreText glyph rendering (英数/CJK/emoji), Q2 metrics |
| 04 | spike-04-pty-unix | portable-pty unix backend + zsh dialogue |
| 05 | spike-05-nstextinput | NSTextInputClient + Japanese IME |
| 06 | spike-06-metal-partial-redraw | Metal drawable semantics (Q5) |
| 07 | spike-07-app-bundle | .app bundle + ad-hoc codesign |

## How to run

Each spike is an independent Cargo project:

```bash
cd spike-01-nswindow
cargo run
```

## Branch

This directory only exists on `spike/macos-tech-poc` branch.
It is never merged to main. Only findings/decision docs are cherry-picked.
