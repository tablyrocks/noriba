# ADR 0047: Dependency licenses are checked against an allow list with no exceptions, and generated third-party notices ship with the binaries

**Status:** Accepted
**Date:** 2026-12-22
**Deciders:** Yoichiro
**Consulted:** Claude Code (design spec, implementation, reviews)
**Supersedes:** —

## Context

noriba is published under Apache-2.0 ([ADR 0045](0045-apache-2-0-alone-copyright-tably.md)). Its binaries hold about 200
external crates and files added by hand (fonts, pdf.js, Mermaid, highlight.js, the console host, the WebView2 loader, the
passcode blocklist). Nothing checked the crate licenses, and neither the MSIX nor the macOS app carried a license or a notice
(Issue #363).

## Decision

- **Two allow lists, both without exceptions. Ask the maintainer before adding a license to either.**
  - `deny.toml` (crates; `about.toml` `accepted` is the same list): `Apache-2.0`, `MIT`, `BSD-2-Clause`, `BSD-3-Clause`,
    `Zlib`, `Unicode-3.0`, `Unicode-DFS-2016`, `CC0-1.0`, `Unlicense`.
  - `xtask/notices/assets.toml` (bundled assets): `MIT`, `Apache-2.0`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `OFL-1.1`,
    `CC-BY-4.0`, `CC0-1.0`, `LicenseRef-WebView2-SDK`, `Unlicense`, `MPL-2.0` (for the Public Suffix List data only), `Unicode-3.0`.
- **`cargo deny check licenses`** checks the crates. **cargo-about, pinned to 0.9.3** (its binary needs
  `--features cli`), writes the crates part of the notices; `assets.toml` adds the bundled files.
- **One committed file, `THIRD-PARTY-NOTICES.md`**, LF only. `cargo xtask notices` writes it and `--check` compares it byte for
  byte; it is the same on Windows and macOS.
- **The `licenses` QA gate** runs `cargo deny` and the freshness check. Both always run, and a missing tool fails the gate with
  the install command instead of skipping.
- **Both bundles ship `LICENSE`, `NOTICE` and `THIRD-PARTY-NOTICES.md`**: at the MSIX root and in `Contents/Resources`. The
  bundle command checks freshness first, and skips only that check when cargo-about is not installed, so that building from
  source needs neither tool.

## Alternatives considered

Where the notices can be read (design spec §3.1):

- **Also openable from inside the app** (embedded, shown from a menu or `noriba-cli`): deferred to its own Issue for Store
  distribution, because it adds UI work.
- **Only in the repository:** rejected. The distributed packages would carry no notice.

How they are made (design spec §3.3):

- **An xtask generator of our own** (from `cargo metadata` and the registry's `LICENSE*` files): rejected. SPDX expressions,
  crates without a license file and old forms such as `MIT/Apache-2.0` would all be our code, and a mistake drops a notice.

The alternatives for the one MPL-2.0 dependency are in [ADR 0046](0046-noriba-dirs-resolves-per-user-folders.md).

## What the work found, and how it was settled

- cargo-about silently falls back to a canonical text, without the real copyright lines, when a license file scores below the
  confidence threshold. `about.toml` has `clarify` entries with checksums for comrak, curve25519-dalek and finl_unicode
  (e0098769, 4de96ffe). A stale clarification only warns, so a run that logs WARN or ERROR fails (4de96ffe).
- The pdf.js standard fonts were Liberation Sans 1.07.4, which is GPL-2.0 with a font exception. They were replaced with
  Liberation Sans 2.1.5 (OFL-1.1) under the same file names, and a test pins the license (87ab491b, c966edba). Releases up to
  v0.14.0 and the git history still contain 1.07.4; see "The tags up to v0.14.0 and the history" below.
- Code inlined in bundled files does not appear in sourcemaps or package lists and was found by reading: heap and lodash in
  cytoscape and JamaJS in layout-base 2 (4df26ec1); deep-freeze-es6 in highlight.js, the Brotli decoder and wasm-bindgen in
  pdf.js, and the third-party parts of `OpenConsole.exe`, covered by Windows Terminal's `NOTICE.md` (3a953ba2).
- `ISC` and `Unlicense` were added to the asset list during the work, both approved by the maintainer on 2026-12-22.
  `Unlicense` is for wyhash inside `OpenConsole.exe` (b5cf5df7).
- The asset list also holds `BSD-2-Clause`, used by the two OpenJPEG entries (OpenJPEG and its pdf.js wasm wrapper). It was
  not in the list the design spec expected; the crate list already allows it. The maintainer confirmed it for the asset list
  on 2026-12-22, after the review of this ADR found it unrecorded.
- The crate check (cargo-deny, cargo-about) covers the licenses that crates declare, not data generated into a crate. The
  `psl` crate declares `MIT/Apache-2.0`, but its `src/list.rs` is generated from the Public Suffix List, which is MPL-2.0.
  The whole-branch review found this. The list is now an entry of the asset list, with `MPL-2.0` allowed there for it alone.
  The maintainer chose this on 2026-12-22 over removing `psl`. The reasons put to the maintainer for it: the list has no
  substitute, and the registrable-domain display is a safety feature of the in-app browser.
- The Rust standard library is linked statically and is not a Cargo dependency, so the tools do not see it. It is listed by
  hand in the asset list from the toolchain's `COPYRIGHT-library.html` and, for the crates that file omits (it is the same
  file in the Windows and macOS toolchains, and it lacks `addr2line`, `adler2`, `miniz_oxide`, `object` and the linked version
  of `memchr`), from the crate packages. Left out: `test`, `getopts`, `proc_macro`, `rustc_literal_escaper` and
  `profiler_builtins`, which have an rlib but are not linked into a normal binary, and everything else that has no rlib for our
  two targets. `compiler_builtins` is listed as `Apache-2.0` with the upstream expression
  (`MIT AND Apache-2.0 WITH LLVM-exception AND (MIT OR Apache-2.0)`) in its note; the maintainer chose this on 2026-12-22
  over adding `Apache-2.0 WITH LLVM-exception` to the list.

## The tags up to v0.14.0 and the history (Issue #415)

Forty tags, v0.5.8 to v0.14.0, hold the four Liberation Sans 1.07.4 files (added in d3ffba59, replaced in 87ab491b). Each of
them also holds `LICENSE_LIBERATION` beside the fonts: Red Hat's license agreement with its exceptions and the full GPL-2.0
text. The five files are byte for byte those of the `pdfjs-dist` 6.4.299 npm package (compared by SHA-1 on 2026-12-23). The
tags and the history become public with the repository.

On 2026-12-23 the maintainer chose to **leave the tags and the history as they are and to say so in the README**. The reasons
put to the maintainer for it:

- A repository that holds the font files next to Apache-2.0 code is mere aggregation (GPL-2.0 section 2), and the license
  text travels with the files in every tag.
- What Issue #363 fixed is a binary that embeds the fonts. No such binary is published: the GitHub Releases are deleted
  (Issue #408), and no binary built from those tags will be published.
- The commit hashes that the ADRs, the docs and the pull requests cite stay valid.

Not chosen:

- **Deleting the forty tags:** the files stay reachable from the history of `main`, and the release markers are lost.
- **Rewriting the history without the files** (`git filter-repo`): every commit hash from d3ffba59 on changes, the cited
  hashes and the commit links of the pull requests break, `main` needs a force push and every clone has to be made again.
- **Publishing a history squashed to one commit:** the history that the ADRs cite is lost.

One point was not settled. The font files are a built form, and their sources are not in the repository, as in `pdfjs-dist`.
Whether the source archives that GitHub makes for those tags meet GPL-2.0 section 3 was not checked with a lawyer, and the
upstream archive of the 1.07.4 sources was not found at `releases.pagure.org/liberation-fonts` on 2026-12-23.

## Known limits

- What the standard library links was read from the rlibs of the two targets; it is not proven at symbol level.
- The other crates were searched for copyleft texts by string search only.
- Ten MIT crates ship no license text (serial-windows has a `LICENSE` file that holds only the path `../LICENSE`), so their copyright line is the canonical placeholder: block2 0.6.2, objc2 0.6.4,
  objc2-encode 4.1.0, objc2-foundation 0.3.2, serial 0.4.0, serial-windows 0.4.0, taffy 0.9.2, webview2-com 0.39.1,
  webview2-com-macros 0.8.1, webview2-com-sys 0.39.1.
- A crate without a clarification whose text cargo-about cannot match falls back with a debug-level line only. It shows only
  in the diff of the notices.
- One point could not be verified. A comment in pdf.js `jpg.js` says "A port of poppler's IDCT method"; pdf.js distributes
  the file under Apache-2.0. It ships inside the upstream bundle as upstream distributes it. On 2026-12-22 the maintainer
  chose to keep it as it is and to record it here as a point that could not be verified.
- The four distance functions inside cytoscape (`shader-sdf.mjs`: circle, rectangle, round rectangle, ellipse; WebGL shader
  code) were listed here as a second such point until Issue #413. They link to
  <https://iquilezles.org/articles/distfunctions2d/> and <https://www.shadertoy.com/view/4lsXDN>. On 2026-12-23 they were
  compared with the articles of Inigo Quilez: three match the formulas of the first article, and the ellipse is the Newton
  solver of <https://iquilezles.org/articles/ellipsedist/>, which gives the Shadertoy link as the same code. The index of the
  articles, <https://iquilezles.org/articles/>, says "all technical code snippets you'll find are under the MIT license".
  The note in the notices now says this. What is still open: the Shadertoy page itself could not be read (it refuses automated
  requests), so its own license comment was not seen, and the articles carry no copyright line, so no MIT text with a
  copyright line is shipped for these functions. On 2026-12-23 the maintainer chose to record this in the note and not to
  ask upstream.
- A two-line Stack Overflow idiom (`RandomSeed` in layout-base) is noted with its link. CC BY-SA is not in the allow list and
  was not added for it. On
  2026-12-22 the maintainer chose to keep the note as it is.
- Windows Terminal's `NOTICE.md` is shipped unedited. It quotes licenses (for example CC BY-SA 4.0 for cmark's test spec) of
  parts that are not in noriba's binaries. On 2026-12-22 the maintainer chose to keep it unedited.
- The search for inlined code was by reading and string search. It does not prove completeness.

## Consequences

- A dependency update may need `cargo xtask notices` and a commit of the result, and a stale clarification in `about.toml`
  must be updated.
- An asset update follows the comments in `xtask/notices/assets.toml` (pdf.js, Mermaid, WebView2) and, for the console host,
  the steps in `crates/noriba-pty/conpty/README.md`; then `cargo xtask notices`.
- PCs that run QA need cargo-deny and cargo-about 0.9.3.
- The macOS app ([ADR 0015](0015-macos-distribution-adhoc-signed-bundle.md)) and the MSIX
  ([ADR 0044](0044-windows-msix-distribution.md)) carry three more files.

## References

- Issue #363, Issue #361, Issue #415, Issue #413
- Design spec [`2026-12-22-noriba-issue363-third-party-notices-design.md`](../superpowers/specs/2026-12-22-noriba-issue363-third-party-notices-design.md) (§3, §5, §7)
