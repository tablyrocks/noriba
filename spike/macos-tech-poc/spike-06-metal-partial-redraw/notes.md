# spike-06 Metal partial redraw notes

## スコープ

このファイルは HYBRID scope の subagent 担当分 (実装 + `cargo build` /
`cargo clippy` / `cargo fmt` の静的検証) までの記録。**`cargo run` による
実機目視確認は subagent のスコープ外** — 洋一郎さんが Step 3/4 (before/after
screenshot 込み) を実施する。したがって下の「必達 pass 条件 verify」節は
未検証のまま (`[ ]`) にしてあり、findings doc の spike-06 節も未更新。

## 実装メモ

- `framebufferOnly = false` 設定タイミング: `MetalView::new` 内、
  `layer.setDevice(...)` / `setPixelFormat(...)` の直後、
  `start_display_link` より前 — レイヤーが一度も描画に使われる前に固定。
  spike-02 はここが `true` (デフォルト) のままだった一点だけが差分。
- 採用アプローチ: **drawable-to-drawable blit (直接方式)**。off-screen
  intermediate texture は使わず、前フレームで実際に描画し終えた drawable
  の `MTLTexture` を `previous_texture: RefCell<Option<Retained<...>>>`
  として ivars に保持し、次の "PartialBlue" フレームで
  `MTLBlitCommandEncoder` によりそのまま新しい drawable の texture へ
  コピーする方式にした。理由: 「drawable 間で前フレームが保持されるか」
  という Q5 の問いに対して off-screen intermediate は別のリソースを経由
  してしまい、CAMetalLayer が自前で管理する drawable pool 自体の挙動を
  検証したことにならない。直接 blit の方が Q5 の問いにより忠実。
- `MTLBlitCommandEncoder` API (実際に使ったシグネチャ、`objc2-metal 0.3.2`
  の生成バインディングを `~/.cargo/registry/src/.../objc2-metal-0.3.2/src/generated/MTLBlitCommandEncoder.rs`
  で直接確認):
  ```rust
  unsafe fn copyFromTexture_sourceSlice_sourceLevel_sourceOrigin_sourceSize_toTexture_destinationSlice_destinationLevel_destinationOrigin(
      &self,
      source_texture: &ProtocolObject<dyn MTLTexture>,
      source_slice: NSUInteger,
      source_level: NSUInteger,
      source_origin: MTLOrigin,
      source_size: MTLSize,
      destination_texture: &ProtocolObject<dyn MTLTexture>,
      destination_slice: NSUInteger,
      destination_level: NSUInteger,
      destination_origin: MTLOrigin,
  );
  ```
  `copyFromTexture_toTexture` という mip 全体コピーの convenience 版も
  存在するが、resize で source/destination のサイズがずれた場合に
  範囲外アクセスになるリスクがあるため使わず、`source.width().min(destination.width())`
  / 同 height でクランプした明示的な `MTLSize` を渡す方式にした
  (`MetalView::blit_previous_frame`)。
  `MTLCommandBuffer::blitCommandEncoder()` は non-`unsafe` fn な一方、
  `copyFromTexture_..._toTexture_...` 呼び出し自体は `unsafe fn`
  (両テクスチャが有効な blit source/destination であることの保証が
  呼び出し側責任)。
- blit の成否確認方法: `copyFromTexture_...` 自体は戻り値なし・
  `NSError**` out-param もない (Metal のエラー報告は command buffer 単位で
  非同期)。そのため `command_buffer.commit()` 直後に
  `command_buffer.error() -> Option<Retained<NSError>>` を毎 PartialBlue
  フレームでログ出力するようにした (`MetalView::render` 末尾)。
- 前フレーム drawable の texture 参照保持方法: `CAMetalDrawable` 自体は
  Apple のドキュメント (`presentDrawable:` 後は保持しない) に従い一切
  保持せず、`drawable.texture()` で得た `Retained<ProtocolObject<dyn MTLTexture>>`
  だけを ivars に持ち越す。`MTLTexture` は `CAMetalDrawable` とは別の
  独立した参照カウント GPU リソースなので、drawable 自体の
  "not to be retained past present" 制約には抵触しない、という理解の
  もとで実装した — ただしこれ自体が Q5 の核心的な未確定要素であり、
  「保持したテクスチャの中身が実際に読み出し可能な状態で残り続けるか」
  はドキュメントで明言されておらず、今回の実測 (洋一郎さんの目視確認)
  が最初の裏付けになる。
- 部分領域サイズの実装: `center_quad_vertex_buffer` が
  `texture.width()/height()` (drawable の現在の物理ピクセルサイズ) を
  基準に clip space 上の半径を毎フレーム再計算しているため、ウィンドウ
  リサイズ・Retina スケール変更をまたいでも常に物理 100x100px を維持する
  (「中央 100x100」という pass 条件の文言に忠実)。
- FullRed モードはシェーダー draw call を一切使わず
  `MTLLoadAction::Clear` + 赤 `clearColor` のみで実現。spike-02 とは
  異なり `pipeline_red` を作らなかった (単色フルフレームに shader draw は
  不要なため) — shaders/fragment.metal は青用の `fragment_main` 一つだけ。
- モード切り替えは frame counter ではなく `std::time::Instant` による
  壁時計ベース (`MODE_INTERVAL = 3秒`)。ディスプレイのリフレッシュレートは
  spike の制御外のため。
- 詰まった箇所: 特になし。spike-02 のパターンをそのまま流用できたため、
  `define_class!` / NSView subclass 周りで新規に発生した問題はなかった。
  今回このサンドボックス環境には (spike-02 実装時と異なり) Metal
  Toolchain が最初から入っており (`xcrun -sdk macosx metal --version` が
  素通り)、`build.rs` を一時スタブに差し替える必要もなく
  `cargo build` がそのまま通った。

## 必達 pass 条件 verify

(洋一郎さん実機 verify 完了 2026-09-25 — 全 3 条件 pass、Q5 positive finding)

- [x] 前フレーム保持 (背景 red remain) — Mode B (青矩形描画) で **周囲が赤のまま保持** 確認
- [x] 中央 100x100 のみ再描画 — 周囲赤エリア変化なし、中央 quad のみ再描画
- [x] blit エラーなし — stdout に MTLBlitCommandEncoder エラー log なし

## PIVOT trigger 発動状況

**なし** — むしろ positive finding! `framebufferOnly=false` + 明示的 blit approach が **Apple docs 未明示ながら works** と確認。Foundation で活用可能。静的検証 (`cargo build` / `cargo clippy --all-targets -- -D warnings` / `cargo fmt --check`) はいずれも 0 errors / 0 warnings でクリーン。

## Findings への転記対象 (実測後の確定内容)

- **Q5 結論: Metal partial redraw is FEASIBLE on macOS** — 前 drawable の texture (`drawable.texture()`) を ivar 保持 → 次 drawable に MTLBlitCommandEncoder で明示 blit → `MTLLoadAction::Load` render pass で部分領域のみ再描画 → **背景 preservation 実測成功**
- Metal drawable semantics vs DXGI SWAP_EFFECT_FLIP_SEQUENTIAL: **非対称**。Windows は暗黙の swap chain contract に依存 (v0.4.7 で解釈違い判明・撤回)、macOS は本 spike の明示的 blit 方式で works
- framebufferOnly = false のオーバーヘッド: 未計測 (Instruments 等での GPU 時間比較は本 spike のスコープ外。目視での FPS smoothness 判定のみ、spike-02 notes.md 割り切り方針)
- v0.4.7 Windows 撤回の轍を踏まないための知見: **仮説 (実装時点) が実測で validated** — 明示的 blit 方式であれば「ドキュメントの解釈違いで動かなくなる」失敗モードは構造的に踏みにくい。macOS では採用可能、v0.5.0-mac.5 (Power & Battery Optimization) の cursor blink partial redraw に活用予定
- Foundation `RenderBackend::begin_partial_frame(dirty_rect)` API 抽象化検討: Metal 側は本 spike の pattern 適用、DirectWrite 側は full frame にフォールバック or Windows Terminal AtlasEngine 相当検討
