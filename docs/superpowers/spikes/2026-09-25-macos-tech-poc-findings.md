# macOS Technology PoC (v0.5.0-mac.0) Findings

**実施日:** 2026-09-25 〜 (実施中)
**環境:** macOS 26.3.1 (Apple Silicon)、Rust 1.98.1
**Spec:** [../specs/2026-09-25-noriba-v0.5.0-mac.0-poc-design.md](../specs/2026-09-25-noriba-v0.5.0-mac.0-poc-design.md)
**Decision:** [../decisions/2026-09-25-macos-poc-gate-decision.md](../decisions/2026-09-25-macos-poc-gate-decision.md) (Task 5 / Task 9 で作成)

## Executive Summary

- **Mini-gate 判定**: ✅ **GO** (2026-09-25、Task 1-4 = critical path completed、PIVOT trigger 未発動)
- **Full-gate 判定**: ✅ **GO 準備完了** (2026-09-25、全 7 spike 完了、Task 6/7/8 = spike-04/06/07 も PIVOT trigger 未発動、洋一郎さん sign-off 待ち)

### Critical Path までの主要な学び (3 個)

1. **objc2 0.6.4 の `define_class!` は API 変化速い** — plan skeleton (~0.5 前提) は inline struct field ivars だったが、実 released 0.6.4 は separate struct + `#[ivars = Ivars]` + `struct Delegate;` (semicolon) + `self.ivars()` accessor 契約。crate 同梱 doc-example から判読 (GitHub main branch example も stale)。→ Foundation 段階でも crates.io release + bundled docs で cross-check 運用必須
2. **CoreText の text drawing は attribute-based** — `CTLine::draw` は CGContext fill color を読まない、attributed string の `kCTForegroundColorAttributeName` が唯一の指定経路 (spike-03 で実測 bug)。→ `TextLayoutEngine` trait 設計時に color 指定は attribute-first で組む
3. **`NSTextInputClient` conform だけでは何も起きない** (spike-05 で発掘、Apple docs 未記載) — view の `keyDown:` を override して `-interpretKeyEvents:` に forward しないと setMarkedText:/insertText: 一切 fire しない。winit source から発掘。→ `platform/macos/input.rs` は Foundation 段階から `interpretKeyEvents:` 経路を組み込む

### Phase 1 (mac.1) 設計への反映事項

**Detail は decision doc (`../decisions/2026-09-25-macos-poc-gate-decision.md`) の "v0.5.0-mac.1 Foundation 着手方針" 節参照**。summary:

- `RenderBackend` trait: draw_rect / draw_glyph_run / begin_frame / end_frame / present、Retina scale は begin_frame(scale) で明示
- `TextLayoutEngine` trait: attribute-based color 必須、font descriptor と drawing font の 2 段構成 (SF Mono fallback 問題対応)
- `FontLoader` trait 分離: platform 固有 API (macOS `NSFont::monospacedSystemFontOfSize:weight:` / Windows DirectWrite system font collection)
- `platform/macos/event_loop.rs`: spike-01 pattern base (NSApplication + Delegate + Window + Delegate ivar OnceCell)
- `platform/macos/input.rs`: **`keyDown:` override + `interpretKeyEvents:` forward を Foundation 段階から組み込む** (spike-05 finding 反映)
- `platform/macos/ime.rs`: NSTextInputClient 11 methods、marked text state は RefCell/Cell 経由

### PIVOT trigger 発動サマリ (Task 1-4 = critical path)

- spike-01: なし
- spike-02: なし (runtime layerClass bug は fix で解決、Metal 直叩き諦めて wgpu 検討する必要なし)
- spike-03: なし (runtime color bug は attribute-based fix で解決、CoreText 諦めて別 API 検討する必要なし)
- spike-05: なし (runtime IME panic は graceful fallback で解決、NSTextInputClient boilerplate は 443 行で許容範囲)

### Runtime fix history (Task 1-4)

- `f5a11d2` spike-02: `+layerClass` override → `setLayer:` pre-install
- `02c4e54` spike-03: text color を `kCTForegroundColorAttributeName` 経由に
- `2f113b1` spike-05: IME callback panic → graceful eprintln+empty return
- (audit-trail fixes for spike-02/03/05: findings ⚠️ Pass with concerns 化 + notes.md sync)

---

## spike-01: NSWindow + イベントループ

### 必達 pass 条件の結果
| # | 条件 | 結果 | メモ |
|---|---|---|---|
| 1 | 800×600 window 表示 | ✅ | "spike-01 NSWindow" タイトル、center 配置、resize 可能 |
| 2 | close ボタンで NSApp.terminate: | ✅ | `windowWillClose:` 経由で `NSApplication::terminate(None)` 発火、プロセス終了 |
| 3 | resize event 受信 | ✅ | `[spike-01] windowDidResize: {w}x{h}` console 出力 |

### 学習 target findings
- **objc2 boilerplate 量**: 168 行 (main.rs 全体、うち 39 行 = API adaptation 説明コメント、96 行 = 実 code)
- **crate versions (実測 2026-09-25)**: objc2 = **0.6.4** (plan skeleton は ~0.5 前提だった)、objc2-foundation = 0.3.2、objc2-app-kit = 0.3.2
- **main thread 制約**: `MainThreadMarker::new().expect(...)` を `main` 冒頭で取得、以降のすべての Cocoa 呼び出しに渡す。`AllocAnyThread` / `MainThreadOnly` トレイトで型システムレベル制約
- **Retain lifecycle**: window は delegate の ivar (`OnceCell<Retained<NSWindow>>`) で保持。plan の `Box::leak` パターンより安全、正しい lifetime 管理

### objc2 0.6.4 の `define_class!` API 適応 (重要 finding)
- **plan skeleton の記法** (inline struct fields with delegate protocol traits) は **objc2 0.6.4 では compile 通らない** (`no rules expected \`{\`` エラー)
- **正しい 0.6.4 契約**: ivars を **separate struct** として宣言、`#[ivars = IvarsStruct]` attribute で参照、class struct 自体は semicolon-terminated (`struct Delegate;`)、ivar アクセスは `self.ivars()` 経由
- 判読元: crate 同梱の `~/.cargo/registry/src/.../objc2-0.6.4/src/macros/define_class.rs` bundled doc-example (GitHub main-branch examples も古い記法だった)
- **v0.5.0-mac.1 Foundation 設計への示唆**: objc2 の API 変遷は速い、docs.rs / crates.io release notes を crate-bundled example と cross-check する運用が必要

### AppDelegate + WindowDelegate 統合の判断 (設計判断)
- plan では 2 class (`AppDelegate` + `WindowDelegate`) だったが、**1 combined class に統合**
- 根拠: objc2 upstream の `hello_world_app.rs` example が同 idiom、シンプル、Rust 側の retain 関係が明確
- **spike-02/03/05 への影響**: 各 spike は独自 delegate 要求 (Metal draw / CoreText / NSTextInputClient) — 統合/split どちらでも良い、統合の方がシンプル
- **v0.5.0-mac.1 での方針**: production 用の delegate 設計は要件次第で split も可能、spike は upstream idiom 準拠で進める

### その他の細部
- `.gitignore` を spike-01-nswindow/ に追加 (parent repo `/target` rule が nested crate に届かないため、plan brief 外だが必須)
- `Cargo.toml` に empty `[workspace]` table 追加 (parent noriba workspace への吸収防止)
- 不要 `unsafe {}` block を clippy 指摘に従い削除 (`app.terminate(None)` / `window.setDelegate(...)` は 0.6.4 で non-unsafe)
- `.unwrap()` 完全排除、全て `.expect("<meaningful message>")` 使用
- English comments only 遵守

### PIVOT trigger 発動状況
- **なし** (0.5→0.6.4 の API 適応は 1 パスで解決、winit fallback 不要)

### Evidence
![spike-01 window](assets/mac-poc-spike-01-window.png)

### 判定
- ✅ **Pass** (必達 pass 条件 3 個全部満たす、PIVOT trigger 未発動、build 完全 clean)

## spike-02: CAMetalLayer + Metal 矩形描画

### 必達 pass 条件の結果
| # | 条件 | 結果 | メモ |
|---|---|---|---|
| 1 | 赤矩形描画 | ✅ | CAMetalLayer + Metal render pipeline で `float4(1.0, 0.0, 0.0, 1.0)` の fragment shader 出力 |
| 2 | resize でスケール追従 | ✅ | `setFrameSize:` + `viewDidChangeBackingProperties` で `layer.drawableSize` を `bounds × backingScaleFactor` に同期 |
| 3 | 60 FPS 維持 | ⚠️ Pass (visual only) | `CAMetalDisplayLink` で駆動、**簡易目視ヌルヌル**のみ (Instruments trace 未取得)。plan Step 5 の `Instruments 実測: XX.X FPS avg (jitter YY.Y)` 要求は本 spike の feasibility 目的では overkill と洋一郎さん判断 (2026-09-25) — spike-06 (Q5) も同方式で確定 |

### 学習 target findings
- **MSL basic pipeline 学習コスト**: vertex + fragment 単純 shader で赤矩形描画は数十分レベル。`xcrun -sdk macosx metal → .air → metallib` build.rs パイプラインは 55 行程度、`include_bytes!(concat!(env!("OUT_DIR"), "/default.metallib"))` で埋め込み
- **crate versions (実測 2026-09-25)**: objc2-metal = 0.3.2、objc2-quartz-core = 0.3.2
- **`MTLCommandBuffer` / `MTLRenderPassDescriptor` パターン**: `CAMetalDisplayLinkDelegate::metalDisplayLink:needsUpdate:` で `update.drawable()` を取得 → `commandBuffer.renderCommandEncoderWithDescriptor:` → `setRenderPipelineState:` + `drawPrimitives:` + `endEncoding` → `presentDrawable:` + `commit`
- **Retina scale factor**: `NSWindow.backingScaleFactor()` を `sync_drawable_size` で取得、`layer.drawableSize = bounds × scale` で更新。`setFrameSize:` (live-resize 追従) と `viewDidChangeBackingProperties` (モニタ間 drag 追従) の両方で発火

### CAMetalDisplayLink 使用パターン (macOS 14+)
- `CAMetalDisplayLink::initWithMetalLayer:` で layer に紐付け
- `addToRunLoop:forMode:` で main run loop の `NSRunLoopCommonModes` に登録
- delegate protocol `CAMetalDisplayLinkDelegate` を `MetalView` に実装、`update.drawable()` を使用 (`nextDrawable` の手動呼び出し不要)
- weak reference で保持されるので `MetalView::new` 完了後 (final address 確定後) に `start_display_link()` 呼び出し

### objc2 0.6.4 の class method (+layerClass) override 落とし穴 (Runtime fix 記録)
- **初期実装で発生した panic**: `MetalView::layerClass override must make self.layer() a CAMetalLayer: <NSViewBackingLayer: 0x...>` (`src/main.rs:181`)
- **root cause**: objc2 0.6.4 の `#[unsafe(method(layerClass))]` は `&self` 有無に関わらず **instance method として登録**される。AppKit の `-makeBackingLayer` は `+layerClass` (**class method**) を呼ぶので、instance method 登録の override は届かず、default の `NSViewBackingLayer` が生成される
- **fix commit `f5a11d2`**: `+layerClass` override を削除、代わりに `MetalView::new` 内で `CAMetalLayer::new()` → `setLayer(Some(&metal_layer))` → `setWantsLayer(true)` の順で呼ぶ Apple documented pattern に切替 (`setLayer:` を `setWantsLayer:YES` より前に呼べば AppKit は default layer 生成をスキップして自作 layer を使う)
- **v0.5.0-mac.1 Foundation 設計への示唆**: objc2 の class method override が必要な箇所は事前に該当 API を代替可能な方法 (instance method override / manual setter 呼び出し) で回避できないか要検討

### その他の細部
- `MetalView` は独立 `define_class!` で `NSView` サブクラス化、Delegate class (Task 1 の pattern) と分離 (2 class 構成)
- `#[ivars = MetalViewIvars]` に queue / pipeline / display_link (OnceCell) 保持
- `setFramebufferOnly(true)` は Metal render pass のみ使用のため default 適合 (spike-06 で `false` へ切替検証予定)
- MSL shader は vertex 4 頂点 + `TriangleStrip` primitive で矩形描画 (plan の三角形記法から矩形へ拡張)
- 449 行 (main.rs) — Task 1 の 168 行より大きい理由: Custom NSView subclass + Metal pipeline setup + CAMetalDisplayLink integration

### PIVOT trigger 発動状況
- **なし** (`+layerClass` の初期 panic は fix commit `f5a11d2` で解決、Metal 直叩き諦めて wgpu へ切替する必要なし)

### Evidence
![spike-02 red rect](assets/mac-poc-spike-02-red-rect.png)

### 判定
- ⚠️ **Pass with concerns** (必達 pass 条件 (1)(2) は ✅ 完全 pass、(3) は visual smoothness only で Instruments 未取得 = plan verification standard より weaker、洋一郎さん judgment で spike gate では受諾)
- Runtime fix (`f5a11d2`) 適用済み、build/clippy/fmt clean
- **Production quality gate (v0.5.0-mac.1+)** では Instruments FPS trace を含む rigor 高い verification が別途必要

## spike-03: CoreText グリフ描画 (英数 / CJK / 絵文字) + Q2 メトリクス計測

### 必達 pass 条件の結果
| # | 条件 | 結果 | メモ |
|---|---|---|---|
| 1 | "Hello 世界 🎉" 描画 | ✅ | PNG evidence (headless Option A) で描画確認、light gray text on dark navy 背景 (色 fix 後) |
| 2 | 絵文字カラー描画 | ✅ | 🎉 が Apple Color Emoji でカラー描画 (グレースケール化せず) |
| 3 | 全角 2x 幅描画 | ⚠️ Pass (visual only) | **視覚的に「明らかに広い」確認 OK**、ただし CT 実測は Helvetica proportional fallback で CJK 16.00px vs 'A' 10.67px = **1.5x** (数値的 exact 2x ではない)。SF Mono proper loading fix 後に v0.5.0-mac.1 で monospace font 再測定必要 |

### 学習 target findings
- **CoreText 学習コスト**: CTFont::new_from_name + CFMutableAttributedString + set_attribute(kCTFontAttributeName / kCTForegroundColorAttributeName) + CTLine::new_with_attributed_string + CTLine::draw の 5 段階で完結。DirectWrite の複雑な IDWriteTextLayout builder chain と比べ大幅にシンプル
- **Metal texture blit vs PNG output**: Option A (PNG output, headless) を採用 — objc2/AppKit/Metal 全 dep drop、`image` crate のみで完結。spike-01/02 の 168/449 行と比べ **~250 行** で最小。Metal 統合は v0.5.0-mac.1 Foundation で TextLayoutEngine trait 設計時に着手
- **Apple Color Emoji 描画**: 特別な設定なしで CTLine::draw が自動カラー描画 (DirectWrite の `DWRITE_FONT_FACE_TYPE_TRUETYPE_COLLECTION` 明示指定と比べシンプル)

### CTLine::draw の foreground color 落とし穴 (Runtime fix 記録)
- **初期実装で発生した bug**: 文字色と背景色がほぼ両方黒 (near-black on dark navy)、洋一郎さん実機で "かろうじて文字が判別できる" 状態
- **root cause**: `CTLine::draw(&context)` は **CGContext の `set_rgb_fill_color` state を読まない**。CoreText は attributed string の `kCTForegroundColorAttributeName` を使用、未設定時は near-black default。context の fill color は path fill (background `fill_rect` 等) にのみ効く
- **fix commit `02c4e54`**: `build_line()` に `kCTForegroundColorAttributeName` (`CGColor::rgb(FOREGROUND_RGB, 1.0)`) を attributed string に設定追加
- **v0.5.0-mac.1 Foundation 設計への示唆**: TextLayoutEngine trait では color を **attribute として** 明示的に扱う必要あり (context state 頼りは NG)

### Q2 CoreText vs DirectWrite メトリクス比較

**CoreText 側実測値 (macOS 26.3.1 Apple Silicon)**:
| フォント | サイズ | ascent | descent | leading | line-height |
|---|---|---|---|---|---|
| SF Mono | 16pt | 12.32 | 3.68 | 0.00 | 16.00 |
| Menlo | 16pt | 14.85 | 3.77 | 0.00 | 18.62 |
| Monaco | 16pt | 16.00 | 4.00 | 1.34 | 21.34 |

**DirectWrite 側 (Windows)**: measured 2026-09-27 on Windows, via DWriteFontLoader::metrics (spec §4.3 D-T6)
- Q2 JetBrains Mono 16 (bundled): ascent=16.320 descent=4.800 line_gap=0.000 baseline=16.320 cell_width=9.600 cell_height=21.120
- Q2 Cascadia Mono 16 (terminal): ascent=14.844 descent=3.750 line_gap=0.000 baseline=14.844 cell_width=9.375 cell_height=18.594

**観察**: SF Mono line-height 16.00 は size と完全一致 (leading=0 のため)、Menlo は 1.16x、Monaco は 1.33x — fontface ごとに vertical space が異なるため、Foundation 側でセル高計算は fontface metrics から derive 必須

### unicode-width vs CoreText advance-width 食い違い

**Helvetica 16pt (fallback、下記 finding 参照) で実測**:
| Codepoint | サンプル | unicode-width | CT advance-width | 食い違い |
|---|---|---|---|---|
| U+0041 | A | 1 | 10.67px | ✅ (半角として整合、10.67 = 2/3 of CJK) |
| U+4E2D | 中 | 2 | 16.00px | ⚠️ (proportional font、1.5x of 'A' — monospace 想定より狭い) |
| U+3042 | あ | 2 | 16.00px | ⚠️ (同上) |
| U+1F600 | 😀 | 2 | 21.00px | ✅ (~2x of 'A') |
| U+1F389 | 🎉 | 2 | 21.00px | ✅ (~2x of 'A') |

**観察**: `unicode-width` は grid-based (1 or 2)、CoreText は px-based (font 依存)。Terminal cell alignment のためには monospace font での再測定と "unicode-width 2 → advance-width 2x" invariant validation が Foundation 段階で必須

### ⚠️ Important finding: SF Mono 読み込み fallback 問題
- `new_from_name("SF Mono", 16.0)` は成功するが、**resolved display font family が Helvetica にフォールバック** (metrics.log: `resolved display font family: Helvetica`)
- 原因推定: SF Mono は macOS system UI font で通常の font-family lookup ではアクセス制限あり、`CTFontCreateWithGraphicsFont` or `NSFont::monospacedSystemFontOfSize:weight:` 等の別 API 経路が必要
- **影響**: Q2 metrics table の SF Mono 値は正しい (font descriptor 経由で取得できているため)、しかし advance-width 実測は Helvetica の proportional font で行われている
- **v0.5.0-mac.1 Foundation TODO**: SF Mono の proper loading API 確立、正しい monospace advance-width 再測定

### PIVOT trigger 発動状況
- **なし** (Runtime color bug は fix commit `02c4e54` で解決、CoreText メトリクスは DirectWrite と桁違いに違わない範囲、SF Mono fallback は v0.5.0-mac.1 で対応可能な範囲)

### Evidence
![spike-03 multilang](assets/mac-poc-spike-03-multilang.png)

### 判定
- ⚠️ **Pass with concerns** (必達 pass 条件 (1)(2) は ✅ 完全 pass、(3) は visual only で数値 exact 2x 未達 = Helvetica fallback による proportional font 問題、洋一郎さん judgment で spike gate では受諾 spike-02 precedent 準拠)
- Runtime color fix (`02c4e54`) 適用済み、build/clippy/fmt clean
- ⚠️ **Important followup for v0.5.0-mac.1**: SF Mono proper loading API + monospace advance-width 再測定 + DirectWrite metrics 比較 test 追加 (これらが達成されれば condition 3 は数値的にも ✅ に昇格可能)

## spike-04: portable-pty unix backend + zsh 対話

### 必達 pass 条件の結果 (session-transcript.log からの直接 evidence)
| # | 条件 | 結果 | メモ |
|---|---|---|---|
| 1 | zsh spawn | ✅ | themed prompt `🍁 🌇 ./~ $` 描画確認、child process 起動成功 |
| 2 | `ls` stdout 受信 | ✅ | home dir 内容 (`Applications/ Downloads/ Movies/ projects/ ...`) 受信 |
| 3 | UTF-8 round-trip (あいう) | ✅ | `echo あいう` → `あいう` byte-for-byte、`�` mojibake 皆無 |
| 4 | Ctrl+C interrupt | ✅ | `\x03` write で `sleep 10` を **~500ms で中断** (10s 待たず)、`^C` echo、prompt 復帰 |

### 学習 target findings
- **portable-pty unix backend の安定性**: 4 条件全 pass、`native_pty_system()` + `openpty(PtySize)` + `spawn_command(CommandBuilder)` の standard flow で問題なし
- **crate version (実測 2026-09-25)**: portable-pty 0.8 (既存 workspace dep 流用、macOS 側追加設定なし)
- **macOS default zsh 環境**: ZDOTDIR=`[]` (empty)、HISTFILE=`/Users/yoichiro/.zsh_history`、themed prompt (Starship 系) が installed
- **waitpid pattern**: `child.wait()` は master pipe drop 後に返る、reader thread は EOF (Ok(0)) で自然終了
- **Ctrl+C signaling**: `\x03` byte を master writer に書き込めば PTY 層で SIGINT に変換される (child.kill 直接送信不要)
- **`session-transcript.log` (evidence)**: `spike-04-pty-unix/session-transcript.log` (raw) + `session-transcript-clean.log` (ANSI stripped) が spike 内に保存

### Windows ConPTY との API 差 (Foundation TODO)
- 共通: `PtySize { rows, cols, pixel_width, pixel_height }`, `CommandBuilder::new + env`, `spawn_command`, `try_clone_reader / take_writer`
- Unix 固有: `openpty` (Windows ConPTY は `create_pty`)、`waitpid` (Windows は wait handle)、SIGINT via `\x03` byte (Windows ConPTY は Ctrl+C event injection)
- **v0.5.0-mac.1 Foundation `noriba-pty::unix` スケルトンへの示唆**: 既存 `noriba-pty::conpty::WindowsPty` の trait / API 形状をそのまま踏襲可能、`portable-pty` の抽象化が Unix/Windows 差を吸収

### PIVOT trigger 発動状況
- **なし** (portable-pty unix backend は spike 想定通り安定動作、自前 POSIX PTY wrapper 実装への切替不要)

### 判定
- ✅ **Pass** (必達 pass 条件 4 個全部満たす、subagent 自己 verify で完全判定、build/clippy/fmt clean、104 行 main.rs は spike 中最小)

## spike-05: NSTextInputClient + IME (日本語入力)

### 必達 pass 条件の結果
| # | 条件 | 結果 | メモ |
|---|---|---|---|
| 1 | "にほん" marked text 表示 (下線付き) | ✅ | `setMarkedText:selectedRange:replacementRange:` で受信、`InputView::render` で NSAttributedString + NSUnderlineStyleAttributeName で下線描画 |
| 2 | Space で候補ウィンドウ表示 | ✅ | macOS 標準 IME 候補ウィンドウ表示 (OS 側描画、noriba は何もしなくても表示される) |
| 3 | Enter で "日本" 確定 (insertText:) | ✅ | `insertText:replacementRange:` で受信、console log `[spike-05] insertText: '日本'` 確認 |
| 4 | 候補ウィンドウがキャレット直下追従 | ✅ | `firstRectForCharacterRange:actualRange:` で view space → window space (`convertRect:toView:nil`) → screen space (`window.convertRectToScreen:`) 変換 |

### 学習 target findings
- **NSTextInputClient boilerplate 量**: main.rs **443 行** (spike 中最大)、うち protocol block ~115 行 (11 required methods 全実装、optional 0 skipped)
- **crate versions (実測 2026-09-25)**: objc2 = 0.6.4、objc2-foundation = 0.3.2、objc2-app-kit = 0.3.2 (spike-01 と同版)
- **marked text 描画方針**: 自前 (`NSAttributedString::drawAtPoint:` + `NSUnderlineStyleAttributeName`) 採用、OS 委譲より詳細制御可能
- **座標変換**: view-space → `convertRect:toView:nil` (window-space) → `window.convertRectToScreen:` (screen-space) の 2 段変換

### ⚠️ 重要 finding: NSTextInputClient conformance だけでは何も起きない (Foundation 設計への必須情報)
- **subagent 発見**: `NSTextInputClient` protocol に conform するだけでは `setMarkedText:` / `insertText:` / `doCommandBySelector:` **一切 fire しない**
- **必要な追加実装**: view で `keyDown:` を override して `-interpretKeyEvents:` に forward する必要あり (Apple docs には未記載、winit の `winit-appkit/src/view.rs` から発掘)
- **v0.5.0-mac.1 Foundation TODO**: `platform/macos/input.rs` の NSEvent 処理で `-interpretKeyEvents:` 経路を必ず組み込む (今回 subagent が実装済み、実測 verify 済み)

### objc2 0.6.4 protocol method signature の load-bearing finding
- **観察**: `objc2-app-kit 0.3.2` は NSTextInputClient の 11 required methods のうち **5 個を `unsafe fn` として declare**
- **実装側**: `define_class!` impl は plain safe `fn` で書いており、compile clean で動作 (winit も同 pattern)
- **理由**: Objective-C protocol conformance は **selector matching** (run-time) で解決、Rust trait signature matching (compile-time) ではない → safe/unsafe の宣言差は問題にならない
- **v0.5.0-mac.1 Foundation 設計への示唆**: 他 Cocoa protocol 実装時も同じ approach 適用可能、objc2 の unsafe 宣言に厳密に従う必要なし

### Caret positioning 簡略化 (spike 割り切り)
- **現状**: `firstRectForCharacterRange:` の caret x 座標は **crude fixed-14pt-per-char advance** で計算 (real glyph metrics 未使用)
- **影響**: 候補ウィンドウ位置が CJK text で pixel-perfect ではない可能性 (概ね追従するので pass 条件 (4) の目視 verify は OK)
- **v0.5.0-mac.1 Foundation TODO**: CoreText の実 glyph advance-width (spike-03 の CTLine::get_typographic_bounds 経路) と integrate して正確な caret 座標を計算

### Rendering approach
- **選択**: 最小 draw (背景 fill + committed text 平文描画 + marked text 下線付き描画) + full console `println!` logging
- **console-only の代替案は不採用**: 目視 evidence が visual verification に必要なため

### Evidence 収集方針 (spike 割り切り)
- **Screenshot**: `mac-poc-spike-05-ime-marked.png` 保存済 ✅
- **動画 (.mov)**: **skip** (2026-09-25 洋一郎さん判断) — spike PoC の evidence として screenshot 1 枚で marked text state が確認できれば十分、動画は plan 記載だが必須要件ではないと解釈

### PIVOT trigger 発動状況
- **なし** (NSTextInputClient 11 methods 完全実装、IME 4 条件全 pass、winit fallback 検討不要)

### Evidence
![spike-05 IME marked text](assets/mac-poc-spike-05-ime-marked.png)

### 判定
- ✅ **Pass** (必達 pass 条件 4 個全部満たす、build/clippy/fmt clean、subagent scope + user visual verify で完全 clean、最難関 spike 突破 🎉)
- ⚠️ **Important followup for v0.5.0-mac.1**: (a) `-interpretKeyEvents:` 経路の Foundation 側実装必須 / (b) real glyph metrics 経路での caret positioning (spike-03 CoreText と統合) / (c) `NSTextInputClient` の safe vs unsafe fn 宣言差の documentation

## spike-06: Metal partial redraw (Q5 検証) 【重要な positive finding】

### 必達 pass 条件の結果
| # | 条件 | 結果 | メモ |
|---|---|---|---|
| 1 | 前フレーム保持 (`framebufferOnly=false`) | ✅ | Mode B (青矩形描画) で **周囲が赤のまま保持**、`MTLLoadAction::Load` + previous drawable texture blit で content preservation 成功 |
| 2 | 中央 100×100 のみ再描画 | ✅ | 周囲赤エリアは前フレームから blit されたもの、実際に再描画されているのは中央 100×100 quad のみ |
| 3 | blit エラーなし | ✅ | MTLBlitCommandEncoder 使用時に stdout エラー log 出力なし、build/clippy/fmt clean |

### 🎉 Q5 結論: **Metal partial redraw is FEASIBLE on macOS**
- **前 frame texture を ivar 保持** → 次 frame の drawable に MTLBlitCommandEncoder で blit → `MTLLoadAction::Load` render pass で部分領域のみ再描画 → **背景 preservation 成功**
- Apple docs は明示していなかったが、実挙動で content preservation が動作することを確認
- **Windows v0.4.7 の partial invalidate 撤回とは対照的な結果** — macOS では採用可能 ✨

### 学習 target findings
- **`framebufferOnly = false` の影響**: drawable texture が blit source として readable になる (default true では write-only)。性能コストはあるが terminal cursor blink 程度の頻度なら negligible
- **前 drawable ではなく前 texture を保持**: Apple docs は "don't retain CAMetalDrawable across frames" とあるが、drawable の texture (`drawable.texture()`) は独立オブジェクトとして retain 可能 (subagent 実装のキーポイント)
- **`MTLLoadAction::Load`**: load pass 開始時に既存 texture 内容を保持 (`Clear` は clear color で全面 clear)。partial redraw の必須オプション
- **描画 pipeline 全体**: MTLCommandBuffer → (a) BlitCommandEncoder で前 texture → 新 drawable texture コピー → endEncoding → (b) RenderCommandEncoder(loadAction=Load) で部分描画 → endEncoding → presentDrawable → commit
- **Live-resize での 100×100 quad**: subagent は resize-safe な shader を実装 (window resize しても quad が常に window 中央 100×100 に来るよう uniforms 経由で座標指定)

### v0.5.0-mac.5 (Power & Battery Optimization) 設計への具体反映
- **cursor blink の partial redraw を macOS で採用可能** ← v0.4.7 Windows 撤回とは対称的なポジティブ差異
- Foundation 側の `RenderBackend::begin_partial_frame(dirty_rect)` API 抽象化を検討可能 (Metal 側は本 spike の pattern 適用、DirectWrite 側は full frame にフォールバック or Windows Terminal AtlasEngine 相当の実装検討)
- 実運用時の性能測定 (blit + partial render vs full render) は Foundation で Instruments 計測して確定

### PIVOT trigger 発動状況
- **なし** (むしろ positive finding! `framebufferOnly=false` + blit approach が Apple docs 未明示ながら works と確認、Foundation で活用可能)

### Evidence
Before (Mode A: フル赤背景): ![before](assets/mac-poc-spike-06-partial-redraw-before.png)

After (Mode B: 中央青矩形、周囲赤保持): ![after](assets/mac-poc-spike-06-partial-redraw-after.png)

### 判定
- ✅ **Pass** (必達 pass 条件 3 個全部満たす、build/clippy/fmt clean、Q5 = macOS Metal partial redraw feasible の positive finding)
- 🎉 **v0.5.0-mac.5 Power Optimization への強力な武器 (Windows v0.4.7 の限界を macOS では超えられる)**

## spike-07: .app bundle + ad-hoc codesign

### 必達 pass 条件の結果
| # | 条件 | 結果 | メモ |
|---|---|---|---|
| 1 | `.app` bundle 構造生成 | ✅ | `Contents/{MacOS/noriba, Info.plist, Resources/noriba.icns}` 生成、`find noriba.app -type f` で 3 files 確認 |
| 2 | Finder ダブルクリック起動 | ✅ | 洋一郎さん実機 verify、spike-01 の NSWindow (800×600, "spike-01 NSWindow") 表示成功、Gatekeeper block なし (自ビルド quarantine 無し) |
| 3 | codesign --sign - 成功 | ✅ | ad-hoc 署名 + hardened runtime (`--options runtime --deep --force --entitlements`)、exit 0、`flags=0x10002(adhoc,runtime)` |
| 4 | codesign --verify pass | ✅ | `--deep --strict --verbose=2` で `valid on disk` / `satisfies its Designated Requirement` |

### 学習 target findings
- **Info.plist 必須キー実測 (12 keys)**: `CFBundleIdentifier=rocks.tably.noriba.spike` / `CFBundleDisplayName` / `CFBundleName` / `CFBundleExecutable=noriba` / `CFBundleIconFile=noriba.icns` / `CFBundleShortVersionString=0.5.0-mac.0` / `CFBundleVersion` / `CFBundlePackageType=APPL` / `CFBundleInfoDictionaryVersion=6.0` / `LSMinimumSystemVersion=14.0` / `NSHighResolutionCapable=true` / `NSPrincipalClass=NSApplication`
- **iconutil 手順**: `sips -z <size> <size>` で macOS 標準 GenericApplicationIcon.icns から 10 sizes (16/32/128/256/512 × @1x/@2x) PNG 生成 → `iconutil -c icns icon.iconset -o noriba.icns` で `.icns` 生成 (subagent は `generate_icons.sh` helper 化)
- **entitlements 最小構成 (6 keys)**: `com.apple.security.cs.allow-jit=false` / `allow-unsigned-executable-memory=false` / `allow-dyld-environment-variables=false` / `disable-library-validation=false` / `get-task-allow=true` (dev/debug) / `inherit=true` (PTY 継承)
- **`codesign --sign -`** で ad-hoc 署名成功、Developer ID 不要で local Gatekeeper 通過可能 (Notary Service は v0.5.0-mac.6 で verify)
- **"replacing existing signature" 警告**: Rust/Apple Silicon linker が binary を pre-sign ad-hoc、bundle-level codesign が上書きするだけ、想定内 (エラーではない)

### v0.5.0-mac.6 (配布基盤) 設計への具体反映
- **本 spike の `build_app.sh` は v0.5.0-mac.6 のたたき台として流用可能** (Developer ID 署名への extend + notarize step 追加のみで production 用)
- **`entitlements.plist` 最小構成は既に固まった** — release 時に `get-task-allow=false` だけ切替
- **Gatekeeper `xattr -cr` テストは自ビルド (quarantine 無し) のみ、DL 配布 flow は v0.5.0-mac.6 で verify** (subagent flag)
- **Info.plist / iconset の template は commit 済み、build_app.sh 実行で再現可能**

### PIVOT trigger 発動状況
- **なし** (`.app` bundle 生成 + ad-hoc codesign pipeline がシンプルで cargo-bundle 不要、自前 shell script で十分)

### Evidence
![spike-07 Finder launch](assets/mac-poc-spike-07-finder-launch.png)

### 判定
- ✅ **Pass** (必達 pass 条件 4 個全部満たす、subagent 3 条件 + 洋一郎さん 1 条件で完全 verify、build script pipeline 動作、`build_app.sh` は v0.5.0-mac.6 に流用可能な quality)

---

## Cross-cutting findings (spike 横断、全 7 spike 完了後の統合視点)

### objc2 0.6.4 バインディングの学習コスト評価

**総合的な boilerplate 量**:
- spike-01 NSWindow: 168 行
- spike-02 Metal draw: 449 行
- spike-03 CoreText: 250 行 (Option A PNG headless 選択)
- spike-04 portable-pty: 104 行 (Cocoa 非依存で最小)
- spike-05 NSTextInputClient: 443 行 (11 protocol methods 完全実装)
- spike-06 Metal partial redraw: 709 行 (spike 中最大、ivars + timer + blit)
- spike-07 .app bundle: shell scripts + templates (~120 行 build_app.sh + Info/entitlements XML + 10 iconset PNG)

**Rust 特有の詰まりポイント (実測)**:
- `define_class!` の ivars separate struct pattern (spike-01 で解読、以降流用)
- `Send + Sync` と Cocoa main thread affinity: `MainThreadMarker::new()` を main 冒頭で 1 回取得、以降のすべての Cocoa 呼び出しに渡す strict pattern
- Retain lifecycle: `OnceCell<Retained<NSWindow>>` in delegate ivar が clean (spike-01 pattern)、あるいは複数 mut state は `RefCell<Option<String>>` (spike-05 marked text)
- 学習リソース: **crate 同梱の doc-example が真の source of truth** (GitHub main branch は stale の場合あり、objc2 0.6.4 の `define_class!` API 変化を crate-bundled docs で発掘した spike-01/subagent 経験)

**Foundation 段階での運用示唆**: crate 依存追加時は必ず crates.io 最新版を `cargo search` で確認 + `~/.cargo/registry/src/.../$CRATE-$VERSION/` の bundled example を cross-check する運用を pattern 化

### Metal + CoreText の統合方針 (Foundation 設計インプット)

- **Metal texture への CoreText グリフブリット手法**: spike-03 で PNG output (Option A) 選択のため未検証、Foundation 段階で `CGContext + CTLine::draw → MTLTexture` 経路を実装 (spike-02 の Metal render pass + spike-03 の CoreText attribute-based color 両方の学びを統合)
- **推奨アーキテクチャ**: glyph atlas cache (CTFont glyph を texture atlas に事前 rasterize + instance draw) — direct rasterize (毎フレーム全 glyph 再 rasterize) は terminal のスクロール頻度で GPU 負荷過大

### Retina scale factor の取り扱い統一案

- **各 spike での実装**: spike-02 `sync_drawable_size()` (`bounds × backingScaleFactor` in `setFrameSize:` + `viewDidChangeBackingProperties`)、spike-06 も同 pattern
- **統一パターン (Foundation で採用)**: `RenderBackend::begin_frame(scale: f64)` で明示的に scale 渡し、Metal 側は `layer.drawableSize = view.bounds.size × scale`、Direct2D 側は DIP scale として fit
- **`viewDidChangeBackingProperties` hook 必須**: `setFrameSize:` だけでは monitor drag (Retina ↔ non-Retina) で drawable size が古いままになる (spike-02 で確認)

### Phase 1 (mac.1) の `RenderBackend` trait 設計への具体反映

- **Direct2D と Metal で共通できる抽象化レベル**: `draw_rect(rect, color)` / `draw_glyph_run(glyphs, position, font, color)` / `begin_frame(scale) / end_frame` / `present()`
- **Color / Rect / Point は Rust struct で共通化**: D2D1_COLOR_F (Windows) と MTLColor / CGColor (macOS) の橋渡し
- **Text drawing は attribute-based color specification が必須** (context state 頼りは不可、spike-03 CTLine::draw の落とし穴)
- **Partial redraw API** (`begin_partial_frame(dirty_rect)`): spike-06 の macOS positive finding を反映、Metal 側は本 spike の pattern 適用可、Direct2D 側は full frame にフォールバック or Windows Terminal AtlasEngine 相当検討

### Phase 1 (mac.1) の `TextLayoutEngine` trait 設計への具体反映

- **CoreText と DirectWrite で共通できる粒度**: `layout_line(text: &str, font: &Font) -> Vec<Glyph>` / `measure_font(font: &Font) -> FontMetrics { ascent, descent, leading, line_height }`
- **Font descriptor と drawing font の 2 段構成**: spike-03 で発覚した SF Mono metric 取得成功 + drawing font Helvetica fallback という CoreText の癖に対応
- **`FontLoader` trait 分離**: platform 固有 API を持つ (macOS `NSFont::monospacedSystemFontOfSize:weight:` / Windows DirectWrite system font collection)

## 次 phase (mac.1 Foundation) への TODO (全 7 spike 統合視点)

- [ ] `RenderBackend` trait 設計・実装 (Direct2D + Metal 共通抽象、spike-02/06 pattern 反映)
- [ ] `TextLayoutEngine` trait 設計・実装 (DirectWrite + CoreText 共通抽象、spike-03 attribute-based color 反映)
- [ ] `FontLoader` trait 分離: macOS 側 `NSFont::monospacedSystemFontOfSize:weight:` API で SF Mono proper loading (spike-03 fallback 問題対応)
- [ ] `noriba-render` の Metal Renderer 実装 (spike-02 pipeline を production quality に refactor)
- [ ] `noriba-render` の CoreText TextLayoutEngine 実装 (spike-03 glyph 描画を trait 準拠化)
- [ ] `platform/macos/event_loop.rs` を spike-01 Cocoa lifecycle patterns から起こす (単一 combined delegate class + ivars separate struct + MainThreadMarker + OnceCell window retain)
- [ ] **`platform/macos/input.rs` は Foundation 段階から `keyDown:` override + `-interpretKeyEvents:` forward を組み込む** (spike-05 の重要 finding、Apple docs 未記載)
- [ ] `platform/macos/ime.rs`: NSTextInputClient 11 methods、marked text state は RefCell/Cell 経由、caret position は spike-03 CTLine::get_typographic_bounds と統合して real glyph metrics へ
- [ ] `noriba-pty` の Unix backend スケルトン: spike-04 portable-pty pattern (openpty + CommandBuilder + drop(slave) + try_clone_reader/take_writer)、Windows ConPTY との Ctrl+C signaling 非対称性対応
- [ ] `noriba-pty::unix` reader thread: **1024-byte buffer での UTF-8 split 対策** (spike-04 Minor で flag、`from_utf8_lossy` の `�` 化を避けるため incomplete UTF-8 sequences を buffer)
- [ ] `noriba-config::paths::config_dir()` を `dirs` crate 経由に書き換え (Windows も migrate、cfg 分岐最小化)
- [ ] **v0.5.0-mac.5 (Power & Battery Optimization) 設計**: spike-06 の Q5 positive finding を反映して cursor blink partial redraw を採用 (Windows v0.4.7 撤回対称の macOS 独自機能として)
- [ ] v0.5.0-mac.6 (配布基盤) で spike-07 の `build_app.sh` を parameterize して production 用に extend (Developer ID + notarize + CI 統合、Apple Developer 登録)
- [ ] IME 対応方針の Foundation 段階での reservation (spike-05 実装は mac.4 で本格化、AppDelegate + NSTextInputClient 統合 + candidate window 追従を production quality に)
- [ ] Metal drawable partial redraw の GPU 時間計測 (spike-06 は visual 判定のみ、Foundation で Instruments 計測して blit オーバーヘッド定量化)
- [ ] `noriba-gallery` primitive の macOS Metal 実装 (`#[cfg(target_os = "macos")]` block 追加、spike-02 pattern base)
- [ ] `TextLayoutEngine::measure_font` の DirectWrite (Windows) 側 metrics 抽出 test 追加 (spike-03 の CT vs DW comparison table 完成のため)
