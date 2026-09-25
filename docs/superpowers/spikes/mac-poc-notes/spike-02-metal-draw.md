# spike-02 CAMetalLayer + Metal 矩形描画 notes

## 実装メモ

- 使用 crate versions: `objc2 = "0.6.4"`, `objc2-foundation = "0.3.2"`,
  `objc2-app-kit = "0.3.2"` (spike-01 と同じ、`cargo info` で crates.io
  latest を再確認済み) / `objc2-metal = "0.3.2"`, `objc2-quartz-core = "0.3.2"`
  (plan skeleton の Cargo.toml コメントは `~0.2` を想定していたが、
  crates.io 実測では objc2 本体・app-kit と同じ 0.3.x 系列の最新版だった) /
  `dispatch2 = "0.3.1"` (`MTLDevice::newLibraryWithData_error` が要求する
  `DispatchData` を組み立てるために追加した直接依存)。
- boilerplate 実測行数: **main.rs 449 行** (コメント込み。うち adaptation
  ノートのモジュール先頭コメントが約 34 行) / **shaders 合わせて 33 行**
  (`vertex.metal` 24 行 + `fragment.metal` 8 行、コメント込み) / **build.rs
  55 行**。NSView サブクラス 1 個 (`MetalView`: layerClass override +
  setFrameSize: override + viewDidChangeBackingProperties override +
  CAMetalDisplayLinkDelegate 実装) + delegate クラス 1 個 (`AppDelegate`:
  spike-01 同様 NSApplicationDelegate + NSWindowDelegate 兼任) + Metal
  device/queue/library/pipeline のセットアップコードで、この行数感。
  spike-01 (168 行, 1 クラスのみ) と比べて `define_class!` ブロックが 2 個
  に増えたぶん増量したが、大半は Metal API 呼び出し (pipeline descriptor
  組み立て、render pass descriptor 組み立て) のボイラープレートで、
  `define_class!` 自体の複雑さはさほど増えていない。
- 参照した example: `objc2` リポジトリの examples ディレクトリには
  `objc2-metal` / `objc2-quartz-core` を使った公式サンプルが見当たらず
  (`madsmtm/objc2` の `examples/` は AppKit 中心)、代わりに
  **crates.io からダウンロードされローカルにキャッシュされた
  `objc2-metal-0.3.2` / `objc2-quartz-core-0.3.2` / `dispatch2-0.3.1` の
  header-translator 生成ソース自体** (`~/.cargo/registry/src/.../src/generated/*.rs`)
  を直接読んで API 形状 (メソッド名・引数型・`Option`/`Result` の有無・
  `#[cfg(feature = ...)]` ゲート) を確認する方式で実装した。spike-01 の
  教訓 (「GitHub の `main` ブランチの examples と crates.io 版にはギャップ
  がありうる」) をそのまま踏襲し、最初から生成ソースを一次情報とした。
- Custom NSView subclass での layerClass override 実装:
  - `objc2-app-kit` の生成バインディングには `+layerClass` 自体が
    (呼び出し用ではなく override 専用のメソッドのため) 一切生成されて
    いなかった。`define_class!` マクロは既存のバインディングに存在しない
    セレクタでも、`impl MetalView { #[unsafe(method(layerClass))] fn
    __layer_class() -> &'static AnyClass { ... } }` の形で「引数なしの
    class method」として素朴に override できる (`objc2` 本体の
    `define_class!` マクロ doc example が `#[unsafe(method(myClassMethod))]
    fn __my_class_method() -> bool` という同じ形の class method override
    パターンを示しており、これに倣った)。返り値の `&'static AnyClass` は
    `RefEncode` が `Encoding::Class` を返すため ObjC の `Class` 返り値と
    正しく対応する。
  - `-setFrameSize:` と `-viewDidChangeBackingProperties` も同様に
    `impl MetalView { ... }` ブロック内でこの形の override として実装し、
    どちらも `msg_send![super(self), ...]` で NSView 本来の実装への
    フォワーディングを行った後、自前の `sync_drawable_size()` を呼ぶ形。
  - `wantsLayer(true)` を呼んだ後の `self.layer()` は `Option<Retained<CALayer>>`
    を返すため、`Retained<T>::downcast::<CAMetalLayer>()` で
    `Retained<CAMetalLayer>` にダウンキャストして使う (`metal_layer()`
    ヘルパーに集約)。`layerClass` override により実体は必ず
    `CAMetalLayer` になっている前提。
- MTLDevice / MTLCommandQueue の main thread 制約:
  - `MTLCreateSystemDefaultDevice()` はフリー関数で main-thread 制約は
    バインディング上見当たらず、`applicationDidFinishLaunching:`
    (すでに main thread) から呼ぶ限り問題なし。`MTLDevice` /
    `MTLCommandQueue` / `MTLRenderPipelineState` はいずれも
    `NSObjectProtocol + Send + Sync` を要求するプロトコルとして
    生成されており (`pub unsafe trait MTLDevice: NSObjectProtocol + Send
    + Sync`)、Rust 型システム上はスレッド跨ぎも安全とマークされている。
    ただし本 spike では `MetalView` (MainThreadOnly) の ivars に
    `queue`/`pipeline` を保持し、生成もレンダーも全部 main thread 上で
    完結させているため、実際にスレッドを跨ぐ検証はできていない
    (将来 spike や本実装で複数スレッドから Metal を叩く設計になった
    場合は要再検証)。
- backingScaleFactor による layer.drawableSize 更新タイミング:
  - `sync_drawable_size()` が `self.window()` (Option) から
    `backingScaleFactor()` を取得し (`window` が未アタッチの間は
    `unwrap_or(1.0)` にフォールバック)、`self.bounds().size` (pt 単位)
    に掛けて `layer.setDrawableSize(...)` (px 単位) を呼ぶ、という
    1 メソッドに集約した。呼び出し箇所は 3 つ: (1) `MetalView::new` の
    末尾 (初期値、まだウィンドウにアタッチされていないので scale=1.0
    で近似), (2) `AppDelegate::did_finish_launching` が
    `window.setContentView(...)` した直後 (念のための明示呼び出し。
    `setContentView:` が実際に `setFrameSize:` を再発火させるかは
    未検証のため保険として入れた), (3) `MetalView::setFrameSize:` /
    `viewDidChangeBackingProperties` override 内 (通常の resize / 画面
    間移動での継続的な同期)。
- CAMetalDisplayLink での描画駆動パターン:
  - `CAMetalDisplayLink::initWithMetalLayer(alloc, &layer)` → `setDelegate`
    → `addToRunLoop:forMode:` (`NSRunLoop.mainRunLoop()` +
    `NSRunLoopCommonModes`) という 3 手順。`NSDefaultRunLoopMode` ではなく
    `NSRunLoopCommonModes` を選んだのは、ウィンドウのリサイズハンドルを
    ドラッグしている間は AppKit がメインスレッドのランループを
    `NSEventTrackingRunLoopMode` に切り替えるため、`NSRunLoopCommonModes`
    (両モードを横断する集合) に登録しないとリサイズ中に描画が止まって
    見えてしまう (=必達条件(2)が「技術的には真だが体感できない」状態に
    なる) ため。
  - delegate コールバック `metalDisplayLink:needsUpdate:` は
    `update.drawable()` で display link 自身が同期した
    `CAMetalDrawable` を返してくれるため、`layer.nextDrawable()` を
    自前で呼ぶ必要が一切ない (`MetalView::render` は `update` だけから
    描画に必要な `drawable`/`texture` を得ている)。
- 詰まった箇所:
  1. `OnceCell::set(value)` は `Result<(), T>` (エラー型が値そのもの) を
     返すため、`.set(metal_view).expect(...)` のような呼び出しは
     `Retained<MetalView>: Debug` を要求する。`MetalView` は
     `define_class!` で自作したクラスなので Debug は自動導出されず、
     `struct MetalView;` 宣言に `#[derive(Debug)]` を明示的に付与
     (ついでに ivars 側の `MetalViewIvars` にも同様に必要だった)。
     `AppDelegate` 側はこのパターンを踏んでいない (`window`/`metal_view`
     の値側の型だけが Debug を要求される) ため無印のまま。
  2. `CAMetalDisplayLink::alloc()` (thread-unconstrained = `AnyThread`)
     の呼び出しに `use objc2::AnyThread;` の import が必要だった
     (spike-01 は `MainThreadOnly` の `alloc(mtm)` しか使っていなかった
     ため気づかなかった差分)。`MainThreadOnly::alloc(mtm)` と
     `AnyThread::alloc()` は名前が同じだが引数の有無が違うだけで、
     実際にはそれぞれのクラスがどちらか片方の trait しか実装しないため
     (同じ型が両方実装することはない)、両方 import しても曖昧にならず
     共存できる。
  3. Xcode の Metal コンパイラ (`xcrun -sdk macosx metal` /
     `metallib`) が **このサンドボックス環境には存在しない**
     (`xcrun: error: unable to find utility "metal"`; Xcode 26.6 は
     入っているが、Metal コンパイラは Xcode 16 以降 "Metal Toolchain"
     という別ダウンロードコンポーネントに分離されており、
     `xcodebuild -downloadComponent MetalToolchain` を試みても
     `CoreSimulator.framework` 欠如でロードすら失敗する、壊れた/最小限の
     Xcode インストールだった)。このため `build.rs` を一時的に
     「`OUT_DIR/default.metallib` にダミーバイトを書くだけ」のスタブに
     差し替えて `cargo build` / `cargo clippy` / `cargo fmt --check` を
     通し、Rust/objc2 コード自体の型検査だけを分離して確認した。
     確認後、実物の `xcrun` ベースの `build.rs` (このリポジトリに
     コミットされているもの) に完全に戻し、それを使うと同じ
     `xcrun: error: unable to find utility "metal"` で
     **明示的な panic メッセージと共に**失敗することを確認済み
     (`assert!` による "no silent failure" の通り)。→ 洋一郎さんの実機
     (通常の macOS 開発機、Metal Toolchain 込みでフル Xcode がセット
     アップ済みのはず) では、コミット済みの `build.rs` がそのまま
     `xcrun -sdk macosx metal` を実行し、正常に `.metallib` を生成できる
     見込みが高い。もし実機でも同じエラーが出た場合は
     `xcodebuild -downloadComponent MetalToolchain` (要 Apple ID ログイン
     済み Xcode + ネットワーク) を一度実行する必要がある。

## Runtime fix: layerClass override → pre-created setLayer: approach

- 症状: `cargo build` / `cargo clippy --all-targets -- -D warnings` /
  `cargo fmt --check` は全てクリーンで、実機での `xcrun metal` も成功
  (metallib 6676 bytes 生成、GPU device も `Apple M1 Pro` として正しく
  取得できていた) にもかかわらず、実際に `cargo run` すると
  `applicationDidFinishLaunching` → metallib size ログ → GPU device ログ
  の直後、`MetalView::metal_layer()` の
  `downcast::<CAMetalLayer>().expect(...)` で以下の panic が発生した:
  ```
  thread 'main' panicked at src/main.rs:181:14:
  MetalView::layerClass override must make self.layer() a CAMetalLayer: <NSViewBackingLayer: 0xb252baa90>
  ```
  つまり `self.layer()` が `CAMetalLayer` ではなく AppKit のデフォルト
  `NSViewBackingLayer` を返していた。
- 何を試したか (元実装, 上記「詰まった箇所」節参照): `+layerClass` class
  method override。`define_class!` マクロの doc example
  (`#[unsafe(method(myClassMethod))] fn __my_class_method() -> bool`) に
  倣い、`impl MetalView { #[unsafe(method(layerClass))] fn __layer_class()
  -> &'static AnyClass { CAMetalLayer::class() } }` という形で実装し、
  型検査・ビルドは通っていた。
- なぜ失敗したか (root cause): objc2 0.6.4 の `define_class!` は、
  `#[unsafe(method(...))]` に付けたメソッドが `&self` 引数を持たない
  形であっても、生成される Objective-C セレクタを常に **instance
  method** として登録する。一方 AppKit の `-setWantsLayer:YES` →
  `-makeBackingLayer` がデフォルト実装の中で問い合わせるのは
  **class method** の `+layerClass` であり、instance method 側の
  `layerClass` セレクタは一切呼ばれない。そのため `__layer_class` は
  実際には一度も実行されず、`-makeBackingLayer` は常にデフォルトの
  `CALayer` 系 (`NSViewBackingLayer`) を作って返していた。
  型検査・`cargo build`/`clippy`/`fmt` はいずれも「メソッドが正しい
  シグネチャで実装されているか」しか見ないため、この class/instance
  method の取り違えを検出できず、実機での `cargo run` まで問題が
  顕在化しなかった。
- 採用したワークアラウンド: Apple の "Providing Your Own Layer" ドキュメント
  ([NSView](https://developer.apple.com/documentation/appkit/nsview#3020571))
  に記載されている、`-setWantsLayer:YES` を呼ぶ**前**に `-setLayer:` で
  自前のレイヤーを設定しておく、というパターンに切り替えた。この順序
  であれば、AppKit は既にレイヤーが設定されていることを検出して
  `-makeBackingLayer` (延いては `+layerClass`) を一切呼ばずにそのレイヤーを
  そのまま使う。`+layerClass` の class/instance method 問題を完全に
  回避できる。
  - `MetalView::new` の変更: `this.setWantsLayer(true)` の**前**に
    `let metal_layer = CAMetalLayer::new(); this.setLayer(Some(&metal_layer));`
    を追加。`CAMetalLayer::new()` は `objc2-quartz-core` の生成バインディング
    で `CAMetalLayer` 自身に対して (継承元 `NSObject` の `+new` から)
    直接生成されている safe fn (`unsafe` 不要)。`NSView::setLayer` は
    `Option<&CALayer>` を取るため `&metal_layer` (型は `&CAMetalLayer`)
    がそのまま superclass 参照として渡る。
  - `impl MetalView` ブロックからは `+layerClass` override
    (`#[unsafe(method(layerClass))] fn __layer_class() -> &'static
    AnyClass`) を削除し、それに伴い未使用になった
    `objc2::runtime::AnyClass` の import も削除。
  - `metal_layer()` ヘルパー自体 (「`self.layer()` を `CAMetalLayer` に
    downcast する」ロジック) は変更なしで維持。ただし doc comment と
    `.expect()` のパニックメッセージは「`layerClass` override が保証する」
    という誤った前提から「`setLayer:` で事前にインストール済みである
    ことを前提にした防御的アサーション」という説明に更新した。
  - ヘッダーコメント (ファイル冒頭) も同様に、`+layerClass` アプローチの
    説明から「`setLayer:` 事前インストール + その理由 (Apple 公式ドキュメント
    の指す挙動) + 元の `+layerClass` アプローチがなぜ失敗したか」の説明に
    書き換えた。
- 検証状況: `cargo build` / `cargo clippy --all-targets -- -D warnings` /
  `cargo fmt --check` はいずれもこの修正後も 0 errors / 0 warnings。
  実機での `cargo run` による目視確認 (赤矩形描画・resize追従・60FPS) は
  この修正の対応スコープ外 (洋一郎さんによる実機再検証待ち)。

## 必達 pass 条件 verify

- [x] 赤矩形描画 (洋一郎さん実機 verify、screenshot: `docs/superpowers/spikes/assets/mac-poc-spike-02-red-rect.png`)
- [x] resize でスケール追従 (`setFrameSize:` + `viewDidChangeBackingProperties` 両 hook 経由で drawable size 追従、実機目視 OK)
- [x] ⚠️ 60 FPS 維持 (**visual smoothness only**、Instruments trace 未取得、洋一郎さん判断で spike gate では簡易目視で OK と受諾。findings doc 側で annotation あり)

**FPS 検証方式の spike 割り切り**: plan Step 5 は Instruments.app 実測 (FPS avg + jitter) を要求するが、v0.5.0-mac.0 PoC の feasibility 目的では簡易目視 (ヌルヌル / カクつきなし) で十分と洋一郎さん判断 (2026-09-25)。**spike-06 (Q5 Metal partial redraw) も同方式** を precedent として固める。production quality の FPS 計測は v0.5.0-mac.1 以降で実施予定。

## PIVOT trigger 発動状況

なし。`cargo build` (Metal Toolchain 込みの実機を想定) /
`cargo clippy --all-targets -- -D warnings` / `cargo fmt --check` は
いずれもこのサンドボックス上で (`build.rs` を一時スタブに差し替えた状態で)
0 errors / 0 warnings のクリーンな結果だった。`objc2-metal` /
`objc2-quartz-core` の API は生成バインディングを直接読めば迷わず対応
でき、`define_class!` での非プロトコルメソッド (`layerClass` などの
override) も spike-01 で確立したパターンの延長で書けたため、Metal 統合
自体の学習コストは「見た目ほど怖くない」という所感。wgpu フォールバック
への切り替えは不要と考える。

## Findings への転記対象

- MSL basic pipeline 学習コスト: shader 自体 (`vertex.metal` 24 行 /
  `fragment.metal` 8 行) はごく単純。むしろ手間がかかったのは Rust 側の
  `MTLRenderPipelineDescriptor` / `MTLRenderPassDescriptor` の組み立て
  (color attachment 配列への `objectAtIndexedSubscript` アクセスが
  `unsafe fn` である、など) の方で、これは `build.rs` での
  `xcrun` 呼び出し込みで自動化できている。
- MTLCommandBuffer / MTLRenderPassDescriptor パターン: 1 フレームは
  `queue.commandBuffer()` → `renderCommandEncoderWithDescriptor(&pass_descriptor)`
  → `setRenderPipelineState` → `drawPrimitives_vertexStart_vertexCount`
  (unsafe) → `endEncoding()` → `presentDrawable(drawable.as_ref())` →
  `commit()` という一直線の手順に収まり、Swift 版 Metal チュートリアルと
  1 対 1 対応する形でそのまま Rust に移植できた。
- Retina scale factor: `NSWindow.backingScaleFactor()` を
  `view.bounds.size` に掛けて `layer.setDrawableSize(...)` する、という
  1 箇所のヘルパー (`sync_drawable_size`) に集約すれば十分だった。
  更新タイミングは `setFrameSize:` (通常の resize) と
  `viewDidChangeBackingProperties` (画面間移動によるスケール変化のみ)
  の 2 箇所の override で網羅できる。
- CAMetalDisplayLink での描画駆動パターン: `nextDrawable()` を自前で
  呼ぶ古典パターンより configuration が薄く (`initWithMetalLayer` +
  `setDelegate` + `addToRunLoop:forMode:` の 3 行)、delegate コールバック
  が同期済み drawable を渡してくれる。`NSRunLoopCommonModes` で登録しない
  とリサイズドラッグ中に描画が止まる、という落とし穴だけ要注意。
- Metal API の Rust binding 品質: header-translator 生成コードは
  `#[cfg(feature = ...)]` ゲートが細かいものの、`objc2-metal` /
  `objc2-quartz-core` はいずれもデフォルトフィーチャで必要な全機能
  (MTLDevice/MTLLibrary/MTLRenderPipeline/CAMetalLayer/CAMetalDisplayLink
  等) が有効になっており、Cargo.toml 側で追加のフィーチャフラグ指定は
  一切不要だった (`objc2-metal = "0.3.2"` / `objc2-quartz-core = "0.3.2"`
  と書くだけ)。`MTLDevice::newLibraryWithData_error` が生の `&[u8]` では
  なく `dispatch2::DispatchData` を要求する点だけ、事前に生成ソースを
  読んでおかないと気づきにくい落とし穴だった。
- 環境上の注意点 (findings docの「環境制約」節へ転記想定): このサンド
  ボックスには Xcode 26.6 本体はあるが Metal Toolchain コンポーネントが
  無く、`xcrun -sdk macosx metal` が動かない。実機検証時にもし同じ
  エラーが出たら `xcodebuild -downloadComponent MetalToolchain` の実行を
  検討すること。
