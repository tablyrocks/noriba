# ADR 0035: A masked field turns the OS IME off while it has the focus

**Status:** Accepted
**Date:** 2026-12-07
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** —

## Context

Issue #354: with the IME in Japanese mode, text typed into the passcode field of the project modal (New Project / Rename Project) was lost when the field was reached by a click. A click leaves `focused_widget` on `ModalPasscodeField`, which is not an IME target, so the IME routing in `keyboard.rs` cancelled the composition. Direct input worked because the modal key handler only looks at the focused ordinal.

Reaching the field with Tab was worse in a different way: the field is masked, but the IME preedit is drawn by `TextField::draw_composition` in plain text, and the OS candidate window shows plain text too. A passcode could be read over a shoulder.

The routing has had this shape since v0.5.17; it is not a regression from the passcode store of #332.

## Decision

**A masked field turns the OS IME off while it has the focus**, as a Win32 `ES_PASSWORD` edit or an `NSSecureTextField` does. In Japanese mode the keys are typed as direct (ASCII) input and shown as `•`; there is no preedit and no candidate window.

- **Predicate**: `Modal::wants_ime_off` is true on the passcode field of the project modal, however the focus got there (click, Tab, Shift+Tab).
- **One decision, one sync**: `App::ime_should_be_off` (the top modal's `wants_ime_off`) decides it. `App::sync_ime_off` applies it only when the answer changes, and drops any live preedit when it turns the IME off. The target is the window the user types into: the top modal window or sheet, else the main window (Windows `ImmAssociateContextEx` with no context; macOS Roman-only `allowedInputSourceLocales` on the sheet's input context).
- **Re-apply on window changes**: the OS state is per window, and modal windows and sheets are made and ended after the stack changes, so `on_modal_surfaces_changed` calls `reapply_ime_gate`, which runs `sync_ime_off` and then applies the value again to the window now on top, whether or not it changed.
- **Guard**: the IME entry points of `keyboard.rs` drop composition and commit while the IME is off, so a stray IME event neither fills the passcode, nor draws plain text, nor reaches a terminal.

## Alternatives considered

- **A: route the IME into the field** (add `ModalPasscodeField` to the IME targets): small, but the preedit and the candidate window show the passcode in plain text.
- **C: A plus a masked preedit**: the OS candidate window still leaks the text, and a passcode typed as kana is hard to re-type on another machine.
- **D: unify the focus state** (a click sets the same `focused_widget` as Tab): the plain-text leak stays, and the hit testing and focus ring of `ModalPasscodeField` would need to be re-checked.

Yoichiro chose B (turn the IME off) on 2026-12-07.

## Consequences

- New masked fields (for example the memo panel of #333) follow the same rule: report it through the predicate, and the existing sync point does the rest.
- Passcodes are typed as direct input, so a kana passcode cannot be *typed* (it can still be pasted, and Rename Project keeps an existing one). It could never be typed reliably on another machine anyway.
- macOS Secure Event Input is not used (a non-goal; Windows has no equivalent).
- The macOS immediate switch of the input source cannot be checked by an automated test, so it is checked by hand (IME-014); the sheet's allowed input sources are covered by MEV-047.

## References

- Issue #354, PR #355
- Design spec [`2026-12-07-noriba-issue354-passcode-field-ime-off-design.md`](../superpowers/specs/2026-12-07-noriba-issue354-passcode-field-ime-off-design.md)
- Plan [`2026-12-07-noriba-issue354-passcode-field-ime-off.md`](../superpowers/plans/2026-12-07-noriba-issue354-passcode-field-ime-off.md)
- `.agents/rules/invariants.md` §5 (Masked Field IME), QA items IME-013, IME-014, MEV-047
