# ADR 0006: Keep our own VT engine (one `VecDeque<Row>` + a live viewport, widths from our own grapheme cluster width)

**Status:** Accepted
**Date:** 2026-09-30
**Recorded:** 2026-12-06 (recorded after the fact in Issue #349)
**Deciders:** Yoichiro
**Consulted:** Claude Code
**Supersedes:** —

## Context

Since v0.0.1, `noriba-terminal` has been a pure Rust crate with its own VT parser and screen buffer (first design spec §5.3 / §5.4). This ADR records together the several later judgments on "do we keep building our own". The date matches v0.4.14, which compared replacing it with an existing engine head-on.

- **Buffer shape (v0.1.0 Feature 5)**: at first it was split into two structures, `Grid` (a fixed rectangle) and `Scrollback` (a `VecDeque` above it). To keep bottom alignment on every resize, rows had to be moved between the two, which collided with PSReadLine's redraw and behaved differently from Windows Terminal. So it was rewritten as one `VecDeque<Row>` ([v0.1.0 plan](../superpowers/plans/2026-09-05-noriba-v0.1.0.md) Feature 5, the top comment of `crates/noriba-terminal/src/terminal/mod.rs`).
- **Character width (v0.2.0 Feature 4, 2026-09-08)**: emoji in Claude Code's output broke: they spilled into the next cell, fell apart into their components, and VS16 took a cell. This was because cells were per scalar and widths came from `unicode-width` alone ([feature4](../superpowers/specs/2026-09-08-noriba-feature4-design.md) §1 / §3.1).
- **Scroll region (v0.4.14, 2026-09-30)**: scrolling in vim and similar broke on the raw macOS PTY. While adding DECSTBM and related sequences, we compared replacing the engine with an existing crate ([v0.4.14](../superpowers/specs/2026-09-30-noriba-v0.4.14-vt-scroll-region-design.md) §1.1 Q3 / §1.2).
- **DCS / APC strings (#4, 2026-11-20)**: garbage characters appeared when Claude Code started. Replacing the parser with `vte` was also compared ([#4](../superpowers/specs/2026-11-20-noriba-issue4-vt-string-payloads-design.md) §3).

## Decision

**Keep building the VT engine (parser, screen buffer, reflow, selection) ourselves in `noriba-terminal`, and do not replace it with an existing engine** (option A of v0.4.14 Q3, option 1 of #4).

- **Buffer**: each screen has one append-only `VecDeque<Row>` (primary has scrollback, alternate has none). The last `viewport_rows` rows are the live viewport, and coordinates for the shell are read relative to the top of the live area. The position the user is looking at (`viewport_top`) is kept separately. A height change only moves the viewport and does not touch the buffer.
- **Scroll region**: scrolling a partial region is done by removing / inserting rows inside the live screen, and nothing is pushed to scrollback. Only when the region is the whole screen are rows pushed to scrollback (v0.4.14 §1.3, `.agents/rules/invariants.md` §1).
- **Width**: a cell holds a grapheme cluster (`unicode-segmentation`), and its width is decided by `cluster_cell_width`: 1 for VS15, 2 for VS16, 2 if the first scalar is Emoji_Presentation, 2 for a flag (an RI pair), otherwise `unicode-width` (feature4 §4.1 / §4.2 / §7.4). **noriba (Unicode-conformant) decides the width; we do not follow the shell's wcwidth**. CPR returns the screen coordinates as they are (§2).

## Alternatives considered

- **Replace with an existing engine such as `alacritty_terminal`** (v0.4.14 §1.2 option C): rejected, because OSC 133 / OSC 7 / selection preservation / emoji clusters / reflow would have to be rebuilt on top of it, far beyond the scope of v0.4.14.
- **Replace the parser with `vte`** (#4 §3 option 3): it is proven and would prevent garbage from unsupported sequences all at once. But it would mean rewriting all of `Terminal`'s event handling, and the OSC limits and fast path performance would need measuring again, so it was rejected. The reason was "far beyond the scope of #4"; it was not that `vte` itself was evaluated and found wanting.
- **Split the live grid (ring buffer) and scrollback again** (v0.4.14 §1.2 option B): not adopted, because it goes back to a design we already dropped and would mean rewriting reflow and selection entirely. The v0.4.14 spec says "dropped in v0.2", but it was actually dropped in v0.1.0 Feature 5, and the reason then was that bottom alignment on resize collided with PSReadLine and behaved differently from Windows Terminal.
- **Follow the shell's wcwidth / convert CPR for the shell** (feature4 §2): out of scope, after choosing "noriba is the master (Unicode-conformant)" in Q1. The basis written in the spec is the policy of sticking to Unicode conformance, and that the main use is "reading" emoji in Claude Code's output (§3.1). Shells also differ from each other in how they interpret width (PS5 / PS7 / WSL bash, (e) of §3.1).
- **Push to scrollback even for a partial region whose top is row 0, as xterm does** (v0.4.14 §1.3): like alacritty / kitty, we decided not to push. No further reason is written.

## Consequences

- **Good**: OSC 133 / OSC 7 / OSC 7501, selection preservation, reflow and emoji clusters can be handled on one model. Being pure Rust, the same code runs on both OSes and is easy to test.
- **VT coverage is our own responsibility**: an unsupported sequence is simply a bug. The scroll region (v0.4.14), discarding DCS / SOS / PM / APC (#4), RIS (#5) and XTVERSION (#7) were all added after they were found. To answer DCS / APC queries, the parser will be changed in a new Issue (widening to option 2 of #4).
- **Width mismatches with the shell remain** (feature4 §11.5): bash readline's redraw can overlap with ZWJ emoji, VS16, flags and similar. This will not be fixed unless Q1 is reversed. BMP emoji that are not Emoji_Presentation (such as ❤) spilling over (§11.7) are also still width 1 in the current code.
- **The ambiguous width policy is not decided yet**: East Asian Ambiguous characters such as `※` follow the `unicode-width` default (1 cell). Only enclosed alphanumerics such as ① and ❶ are fixed to 1 cell, and their glyphs are shrunk to fit 1 cell (`invariants.md` §1 "Ambiguous Enclosed Alphanumerics"). How ambiguous width characters should be drawn is not decided, and this shrinking is not a final decision either.

## References

- [`2026-09-30-noriba-v0.4.14-vt-scroll-region-design.md`](../superpowers/specs/2026-09-30-noriba-v0.4.14-vt-scroll-region-design.md) §1.1 Q3 / §1.2 / §1.3
- [`2026-09-08-noriba-feature4-design.md`](../superpowers/specs/2026-09-08-noriba-feature4-design.md) §2 / §3.1 / §4 / §7 / §11
- [`2026-11-20-noriba-issue4-vt-string-payloads-design.md`](../superpowers/specs/2026-11-20-noriba-issue4-vt-string-payloads-design.md) §3
- [`2026-09-05-noriba-v0.1.0.md`](../superpowers/plans/2026-09-05-noriba-v0.1.0.md) (plan) Feature 5
- [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) §5.3 / §5.4
