# spike-05 NSTextInputClient notes

## Crate versions

Checked against crates.io (`max_stable_version` via the crates.io API) on
2026-09-25 — unchanged from spike-01/02/03, no version drift since the PoC
started:

- `objc2 = "0.6.4"`
- `objc2-foundation = "0.3.2"`
- `objc2-app-kit = "0.3.2"`

`NSTextInputClient` (and every other API this spike uses — `NSStringDrawing`,
`NSBezierPath`, `NSFont`, `NSColor`, `NSAttributedString`) is included in
objc2-app-kit 0.3.2's **default feature set**, confirmed by reading
`objc2-app-kit-0.3.2/Cargo.toml`'s `default = [...]` list directly rather
than assuming — this Cargo.toml (like spike-01/02's) declares no `features =
[...]` override, so it gets everything.

## 実装メモ

- **NSTextInputClient protocol 実装で最も boilerplate 多かったメソッド**:
  `setMarkedText:selectedRange:replacementRange:` — it's the only method that
  has to (a) discriminate the `string` argument's runtime type (`NSString`
  vs `NSAttributedString` — both are legal per Apple's docs, and the IME
  actually does send both depending on context), (b) mutate ivar state, and
  (c) trigger a redraw + caret recompute. Everything else is either a pure
  getter (`hasMarkedText`, `markedRange`, `selectedRange`,
  `validAttributesForMarkedText`, `characterIndexForPoint:`) or a coordinate
  conversion (`firstRectForCharacterRange:actualRange:`). Total protocol
  surface implemented: 11 methods (all of NSTextInputClient's *required*
  members — none are `#[optional]` in the 0.3.2 binding's
  `extern_protocol!` block, confirmed by reading
  `objc2-app-kit-0.3.2/src/generated/NSTextInputClient.rs` directly).

- **alacritty / winit で参考にした箇所**: winit's
  `winit-appkit/src/view.rs` (fetched 2026-09-25 from
  `https://raw.githubusercontent.com/rust-windowing/winit/master/winit-appkit/src/view.rs`
  — winit moved macOS/AppKit code into a dedicated `winit-appkit` crate at
  some point after the plan's `src/platform_impl/apple/appkit/view.rs` path
  was written; the plan's path 404'd, `git/trees/master?recursive=1` via the
  GitHub API located the real path). This was the single most valuable
  reference in the whole spike, for one specific, non-obvious reason (see
  "詰まった箇所" below): **winit overrides `keyDown:` and forwards to
  `-interpretKeyEvents:`**, and that is what actually drives AppKit into
  calling `setMarkedText:`/`insertText:`/`doCommandBySelector:` on the
  `NSTextInputClient`. Apple's own `NSTextInputClient` documentation page
  does not make this connection explicit at all — it documents each method
  in isolation, as if conforming to the protocol were sufficient by itself.
  This file's `InputView::key_down` is adapted directly from winit's
  `key_down` (stripped down: no key-code translation, no `Ime` event enum,
  no input-source-change detection — just the `interpretKeyEvents:` call).
  alacritty's `input.rs` was also checked but only handles a thinner slice
  (it delegates most of the same NSTextInputClient boilerplate to winit,
  since alacritty is built on winit) — winit was the actual primary source.

- **marked text 描画方法: 自前 (NSAttributedString/NSDictionary attributes)
  を採用**, not OS delegation. Concretely: `NSString::drawAtPoint_withAttributes`
  (the `NSStringDrawing` category on `NSString`, not a hand-built
  `NSAttributedString`) with an `NSDictionary<NSAttributedStringKey,
  AnyObject>` holding `NSFontAttributeName` (+ `NSUnderlineStyleAttributeName`
  for the marked-text line). This was chosen over the fuller
  `NSMutableAttributedString`-based approach winit uses internally (winit
  actually stores the marked text *as* an `NSMutableAttributedString` ivar,
  since it has to hand it straight back out via
  `attributedSubstringForProposedRange:actualRange:`) because this spike
  deliberately returns `None`/no-op for that method (per the task's explicit
  simplification) and only needs the plain-`String` form for its own
  `drawRect:` rendering — carrying an `NSMutableAttributedString` ivar would
  have added ownership/thread-safety bookkeeping this spike doesn't need to
  prove anything.

- **firstRectForCharacterRange:actualRange: の座標変換 (view → window →
  screen)**: `self.convertRect_toView(view_rect, None)` — passing `None`
  for the target view is documented by Apple as "convert to window base
  coordinates" — followed by `window.convertRectToScreen(window_rect)`.
  This exact two-step chain is what winit does
  (`self.convertRect_toView(rect, None)` then
  `window.convertRectToScreen(view_rect)`), and it's also literally the
  chain named in the plan's own Task 4 description, so no surprises here —
  the only design decision this spike made on top of it is *what* view-space
  rect to feed in: since there's no real text-layout model, `caret_origin`
  is a `Cell<NSPoint>` ivar recomputed on every `setMarkedText:`/`insertText:`/
  `unmarkText` call from a crude fixed-14pt-per-character advance estimate
  (not real glyph metrics — see the `update_caret_and_redraw` doc comment in
  `main.rs`). This is enough to prove pass condition 4 (the candidate window
  *tracks* the caret as composition progresses) without needing CoreText
  integration (that's spike-03's job, not this one's).

- **詰まった箇所**:
  1. **The `interpretKeyEvents:` requirement** (see above) — this is the one
     piece of information that isn't in Apple's `NSTextInputClient` doc page
     at all, and the plan's skeleton code didn't mention it either (its
     `main()` skeleton had a bare `todo!("Bootstrap application and window
     with SpikeInputView as content view")`, with no hint that `keyDown:`
     needed overriding). Found by reading winit's `WinitView::key_down`
     method and its accompanying comment: *"The `interpretKeyEvents`
     function might call `setMarkedText`, `insertText`, and
     `doCommandBySelector`."* Without this override, `acceptsFirstResponder`
     returning `true` alone is not sufficient to make the view an active
     IME target for keyboard-originated composition.
  2. **`objc2-app-kit` 0.3.2's `NSTextInputClient` binding marks several
     required methods as `unsafe fn` in its Rust trait declaration**
     (`insertText_replacementRange`, `doCommandBySelector`,
     `setMarkedText_selectedRange_replacementRange`,
     `attributedSubstringForProposedRange_actualRange`,
     `firstRectForCharacterRange_actualRange` — confirmed by reading
     `objc2-app-kit-0.3.2/src/generated/NSTextInputClient.rs`'s
     `extern_protocol!` block directly), which raised a real question before
     writing any code: does `define_class!`'s `unsafe impl NSTextInputClient
     for InputView { ... }` block require the inner `fn`s to also be
     declared `unsafe fn` to satisfy that trait signature? Cross-checked
     against winit's actual, shipping implementation: it uses plain safe
     `fn` for every one of these (e.g. `fn set_marked_text(&self, ...)`, not
     `unsafe fn`), and this file does the same — confirmed this compiles
     clean (`cargo build` + `cargo clippy --all-targets -- -D warnings`,
     zero errors/warnings) with plain `fn`. Conclusion: `define_class!`
     resolves protocol conformance by matching the Objective-C selector
     declared in each method's `#[unsafe(method(...))]`/`#[unsafe(method_id(...))]`
     attribute against the protocol's required selector set — not by
     type-checking the inner Rust `fn`'s signature against the
     `extern_protocol!`-generated Rust trait method's signature word-for-word
     (safety keyword included). This is a real, load-bearing finding for
     v0.5.0-mac.1's Foundation work: **don't blindly mirror the "unsafe fn"
     markers on `extern_protocol!`-generated trait declarations into
     `define_class!` bodies** — check what actually compiles/what the
     ecosystem's flagship consumer (winit) does instead.
  3. Building the `NSDictionary<NSAttributedStringKey, AnyObject>` attribute
     dictionaries required realizing that `objc2`'s `extern_class!` macro
     generates a `Deref` chain (`NSFont: Deref<Target = NSObject>`,
     `NSObject: Deref<Target = AnyObject>` — confirmed by reading
     `objc2-0.6.4/src/runtime/nsobject.rs` and the `extern_class!` macro
     source directly, not assumed), so a plain `let font_obj: &AnyObject =
     &font;` triggers Rust's built-in multi-hop deref coercion at that `let`
     binding's coercion site. This avoids any unsafe pointer transmutation
     for heterogeneous attribute dictionaries (font + `NSNumber` for the
     underline style) — cleaner than the `std::mem::transmute` casts the
     plan's own skeleton code used for the `NSObject`/`NSAttributedString`/
     `NSString` discrimination in `setMarkedText:`/`insertText:` (this file
     uses `AnyObject::downcast_ref::<T>()` instead, which is both safe and
     already exposed directly by objc2 0.6.4 — no transmute needed anywhere
     in this file).

## 必達 pass 条件 verify

(洋一郎さん実機 verify 完了 2026-09-25 — Japanese IME で "nihon" → space → Enter flow で全 4 条件 pass 確認)

- [x] "にほん" marked text 表示 (下線付き、live composition 中に画面表示確認)
- [x] Space で候補ウィンドウ (macOS OS 標準候補ウィンドウ表示)
- [x] Enter で "日本" 確定 (insertText: 経由、console log `[spike-05] insertText: '日本'` 確認)
- [x] 候補ウィンドウがキャレット直下追従 (`firstRectForCharacterRange:` の view→window→screen 変換動作)

## 実行状況 (このサブエージェントが実施した範囲)

- `cargo build` — pass (clean build, no warnings)
- `cargo clippy --all-targets -- -D warnings` — pass (zero findings)
- `cargo fmt --check` — pass (after one `cargo fmt` pass to fix import-list
  wrapping and a couple of call-chain line breaks; re-verified clean)
- `cargo run` — **NOT executed by this subagent.** Per the task's HYBRID
  scope split, actual Japanese IME typing, visual verification of marked
  text underlining, candidate-window appearance/tracking, and
  screenshot/video capture are 洋一郎さん's part of Task 4. This subagent's
  responsibility ends at "compiles clean and the protocol surface is
  complete/logically sound by inspection + cross-reference against winit's
  shipping implementation."

## PIVOT trigger 発動状況

なし. `NSTextInputClient` boilerplate turned out to be entirely mechanical
(11 required methods, each 1-15 lines) once the `interpretKeyEvents:`
requirement was known — no winit fallback was needed or considered.

## Findings への転記対象

(Recorded here for 洋一郎さん to transcribe into
`docs/superpowers/spikes/2026-09-25-macos-tech-poc-findings.md` after manual
verification — this subagent deliberately did not edit that file, per scope.)

- **NSTextInputClient 実装難易度評価**: Moderate, not "最難関"-level once the
  `interpretKeyEvents:` requirement is known — most of the 11 required
  methods are simple getters or one-line state mutations. The genuine
  difficulty is entirely in the *undocumented* AppKit wiring
  (`keyDown:` → `interpretKeyEvents:`) and in the coordinate conversion for
  `firstRectForCharacterRange:`, not in the protocol surface itself. A
  from-scratch implementer following only Apple's official
  `NSTextInputClient` doc page (no winit/alacritty cross-reference) would
  very likely get stuck exactly where this spike would have, at "why is
  nothing being called even though I implemented every method."
- **marked text UI 描画方針 (自前 vs OS 委譲)**: 自前 (`NSStringDrawing` +
  attribute dictionaries). OS-native marked-text underline rendering isn't
  something `NSTextInputClient` delegates to the OS at all — the *candidate
  window* is OS-drawn (macOS handles that entirely once `hasMarkedText`/
  `markedRange`/`firstRectForCharacterRange:` are correct), but the
  in-document underlined preedit text is always the client's own
  responsibility to draw. This matches every reference implementation
  surveyed (winit, and by extension alacritty).
- **Windows IMM32 との対比**: Not directly evaluated by this subagent (no
  side-by-side IMM32 spike exists in this PoC), but structurally:
  `NSTextInputClient` is a single Cocoa protocol the view conforms to
  in-process, with AppKit calling back synchronously
  (`setMarkedText:`/`insertText:`/`firstRectForCharacterRange:` all called
  directly, no message-loop indirection). noriba's existing Windows IMM32
  handling (not reviewed as part of this spike — out of scope) uses Win32
  `WM_IME_*` messages routed through the window procedure instead, which is
  a fundamentally different integration shape (message-passing vs.
  protocol-conformance callbacks). This is a real porting-cost item worth
  flagging for v0.5.0-mac.1 Foundation planning: the IME abstraction layer
  cannot share a single "receive composition events" code path between
  Windows and macOS — it needs a platform-specific adapter on each side that
  both funnel into the same internal composition-state model.

## Adaptation notes vs. the plan's Task 4 skeleton

- The plan's `Cargo.toml` skeleton specified `objc2 = "0.5"` /
  `objc2-foundation = "0.2"` / `objc2-app-kit = "0.2"`. crates.io's actual
  latest stable versions (re-checked 2026-09-25, see top of this file) are
  0.6.4/0.3.2/0.3.2 — same versions already verified working by spike-01/02/03,
  so this file uses those instead, consistent with the rest of the PoC.
- The plan's `src/main.rs` skeleton used `unsafe { std::mem::transmute(...) }`
  to reinterpret the `string: &NSObject` argument as `&NSAttributedString`/
  `&NSString` depending on `isKindOfClass:`. This file uses
  `AnyObject::downcast_ref::<T>()` instead (safe, and matches the argument's
  actual 0.3.2-binding type of `&AnyObject`, not `&NSObject` as the plan's
  skeleton assumed) — see `ns_object_to_string()` in `main.rs`.
- The plan's skeleton had no `keyDown:`/`interpretKeyEvents:` override at
  all. This file adds `InputView::key_down` — see "詰まった箇所" #1 above for
  why this is not optional.
- The plan's skeleton left `main()` as a bare `todo!(...)`. This file's
  `main()` + `AppDelegate` follow spike-01/02's exact combined-delegate
  pattern (`NSApplicationDelegate` + `NSWindowDelegate` on one `AppDelegate`
  type), plus an explicit `window.makeFirstResponder(Some(input_view.as_super()))`
  call after `setContentView:` — without it, some unbundled `cargo run`
  launch paths leave the window key but not first-responder, silently
  dropping all keyboard/IME input.
- Rendering approach: the task brief offered a choice between "minimal draw"
  and "console-only (println! everything)". This file chose **minimal draw**
  (fill background + draw committed/marked text, underlined for marked) —
  every `[spike-05] ...` console log the plan/brief asked for is still
  printed, so the console-only evidence trail is a strict subset of what
  this file provides. The extra draw code is ~50 lines
  (`InputView::render`) and gives 洋一郎さん visual confirmation independent
  of the terminal, which is what pass conditions 1 and 4 explicitly ask to
  be verified "目視確認".
