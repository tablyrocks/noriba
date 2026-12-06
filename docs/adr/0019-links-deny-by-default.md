# ADR 0019: Links are denied by default (anything leaving noriba is confirmed, other files only from an allowlist, nothing is executed, clicks are not passed to the app, no links on remote terminals)

**Status:** Accepted (partly narrowed by the #169 design)
**Date:** 2026-10-23
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** —

## Context

Yoichiro uses Claude Code inside noriba. To see the content of a file Claude Code updated, or to open a URL in its output, the only way was to copy the path or URL and paste it into `noriba-cli view open` or a browser. The goal was to remove this copy and paste (design spec [`2026-10-23-noriba-issue3-clickable-links-design.md`](../superpowers/specs/2026-10-23-noriba-issue3-clickable-links-design.md) §1).

Terminal output cannot be trusted. If a mere click on text printed by a program suddenly opened a browser or a default app, or ran a script, it would cause accidents. The design spec set these 4 anti-goals (§4): something outside the viewer opens without confirmation on Ctrl+click; something executable is opened / executed (even after "Open" is pressed in the confirmation); one click opens twice (a bug reported with Windows Terminal + Claude Code); selection, copy, or the operation of mouse-using apps breaks.

## Decision

**Links default to "open only what is known to be safe to open"** (design spec §5.2, §5.4, §6).

- **Gesture**: Ctrl+left click on Windows, Cmd+left click on macOS. A click without modifiers and drag selection work as before (§5.1).
- **Everything that leaves the viewer is confirmed** (§5.2): URLs, images, folders and other files open only when "Open" is pressed in a confirmation modal. The modal shows the full target and what it will be opened with. The initial focus is Cancel (§6.2). In the implementation this modal was named `OpenExternal`.
- **Other files only from an allowlist** (§5.2, §7): only types that are just viewed / played / extracted and never executed, mounted or installed (`.docx` `.zip` `.mp4` and so on) are opened with the OS default app. Adding a type needs Yoichiro's approval (§7). The implementation's `OPEN_ALLOWLIST` is still the design spec's first version.
- **Nothing is executed** (§6.1): bundles such as `.app` are not opened. Text such as `.ps1` or `.sh` is only shown in the viewer.
- **No confirmation for what will not open** (§6.1): only a notice is shown.
- **Clicks on a link are not passed to the app** (§5.4): even while a mouse-using app is running, noriba takes both the press and the release of a Ctrl / Cmd+click on a link. Clicks elsewhere are passed to the app as before. Under a mouse-using app, only paths whose existence was confirmed count as links (§6.4).
- **Links on a remote terminal do not open** (§6.10): the paths belong to the other machine.

## Alternatives considered

- **A denylist (refuse only dangerous types)**: rejected. Each gap in a denylist breaks "never execute". Yoichiro decided to err on the safe side (§5.2).
- **Pass clicks to mouse-using apps too**: rejected. There are reports that Claude Code, in its mouse mode, opens links itself on Ctrl+click without confirmation. Passing the click would break the confirmation rule and also cause the double-open bug (§5.4). In exchange, losing vim's `<C-LeftMouse>` and micro's `Ctrl-MouseLeft` on links was accepted (§5.4).
- **Show a confirmation even for types that will not open**: rejected. Pressing "Open" by mistake is the most dangerous case (§6.1).
- **A setting to skip confirmation ("don't ask again")**: made a non-goal (§3). The reason was not recorded.
- **Open links on remote terminals**: rejected, because the paths belong to the other machine (§6.10).

## Consequences

- **Good**: paths and URLs in output open without copying. Files the viewer can open open without confirmation, and with a line number they jump to that line.
- **Path checks were hardened**: only the probe off the UI thread reads the file system (§6.1). UNC / device paths are refused so that SMB is not touched before the confirmation (v0.5.19 implementation). In the v0.5.19 whole-branch review, classification, confirmation, the viewer and `open_path` were made to decide on the path normalized by the probe, and paths that normalize to a UNC share (including mapped network drives), `\??\`, bidi characters, and `/net` / `/Network` were also refused (`docs/history.md` v0.5.19). The current rules are in `.agents/rules/invariants.md` §14.
- **The refusal notice changed**: the design spec used a toast, but #213 (v0.5.38) removed toasts and changed it to a notice shown in the terminal header for 4 seconds ([ADR 0020](0020-os-notifications-no-in-app-toasts.md), #213 design spec §5.3).
- **noriba's browser does not count as "leaving" (#169, v0.6.0)**: links open in noriba's browser by default, and `[browser] open_links_in` can send them back to the OS browser. A link whose shown text matches its destination opens without confirmation; a link that differs (OSC 8, Markdown, PDF, no shown text) and `xn--` hosts open after a confirmation that shows the destination host name. Leaving for the OS browser still goes through the `OpenExternal` confirmation as before (#169 design spec D4 / D10 / D14, §5.3). According to the #169 design spec, until then Markdown links left noriba without confirmation (§2.1). The rule that Shift swaps the destination only for terminal links was settled in the implementation (invariants §18 Link Routing).
- **Later small changes**: paths starting with `~/` are expanded to the home folder, and the expanded path gets the same checks (#107, v0.5.37). A click on the same link while its confirmation is closing shows a new confirmation (#105, v0.12.0). Rows of the sidebar list (#298) also open through the same probe and confirmation path (invariants §19).

## References

- Design spec [`2026-10-23-noriba-issue3-clickable-links-design.md`](../superpowers/specs/2026-10-23-noriba-issue3-clickable-links-design.md) (§3, §4, §5.1-§5.4, §6.1 / §6.2 / §6.4 / §6.10, §7)
- #169 design spec [`2026-11-13-noriba-issue169-in-app-web-browser-design.md`](../superpowers/specs/2026-11-13-noriba-issue169-in-app-web-browser-design.md) (§2.1, D4 / D10 / D14, §5.3)
- #107 design spec [`2026-11-09-noriba-issue107-expand-home-link-design.md`](../superpowers/specs/2026-11-09-noriba-issue107-expand-home-link-design.md)
- #105 design spec [`2026-12-02-noriba-issue105-link-click-during-modal-close-design.md`](../superpowers/specs/2026-12-02-noriba-issue105-link-click-during-modal-close-design.md)
- #213 design spec [`2026-11-12-noriba-issue213-replace-toasts-design.md`](../superpowers/specs/2026-11-12-noriba-issue213-replace-toasts-design.md) (§5.3)
- [ADR 0011](0011-modals-are-separate-os-windows.md) (the confirmation modal is a separate OS window), [ADR 0018](0018-in-app-browser-separate-subsystem.md) (in-app browser), [ADR 0020](0020-os-notifications-no-in-app-toasts.md) (how notices are shown)
- `docs/history.md` v0.5.19 (hardening in the whole-branch review)
