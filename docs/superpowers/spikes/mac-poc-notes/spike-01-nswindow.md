# spike-01 NSWindow notes

## 実装メモ

- 使用 crate versions: `objc2 = "0.6.4"`, `objc2-foundation = "0.3.2"`,
  `objc2-app-kit = "0.3.2"` (crates.io latest as of 2026-09-25; plan skeleton
  had assumed `objc2 ~0.5`, which is well behind current).
- boilerplate 実測行数 (main.rs): **168 行** (コメント込み、うち先頭の適応メモ
  コメントが約 39 行を占める) / **96 行** (コメント・空行を除く実コード行)。
  1 ウィンドウ + 1 delegate (NSApplicationDelegate + NSWindowDelegate 兼任)
  + resize/close イベントハンドラという最小構成でこの行数感。
- `NSApplicationDelegate` 実装で詰まった点:
  - 計画のスケルトンコード (`objc2` 0.5 系想定) は `define_class!` マクロの
    ivars をマクロ本体内に直接フィールド宣言する形 (`struct Delegate {
    window: OnceCell<...> }`) だったが、これは **objc2 リポジトリの `main`
    ブランチにある未リリースの新構文** だった。実際に crates.io から解決
    された `objc2 0.6.4` はこの構文を受け付けず、
    `error: no rules expected \`{\`` でコンパイルエラーになった。
  - 原因を切り分けるため、ローカルにダウンロードされた
    `~/.cargo/registry/src/.../objc2-0.6.4/src/macros/define_class.rs` の
    マクロ自身の doc example を直接読み、0.6.4 の実際の契約が
    「ivars は外部に別 struct として宣言し、`#[ivars = Ivars]` 属性で
    紐付け、`self.ivars()` でアクセスする」という旧来の形であることを
    確認して合わせた (`struct Delegate;` とセミコロン終端も必須)。
  - 教訓: `objc2` のような急速に API が動くクレートは、GitHub の `main`
    ブランチの examples とインストールされる crates.io 版の間にギャップが
    ありうる。実装時は **実際に `cargo build` して確認する**か、
    ローカルの `~/.cargo/registry/src/...` 配下にダウンロードされた
    crate 自身のソース/doc example を直接確認するのが最も確実。
- Window Delegate の Retain 保持で工夫した点 (Box::leak vs Ivar):
  - `Box::leak` は使わず、**単一の delegate クラス**が
    `NSApplicationDelegate` と `NSWindowDelegate` の両方を実装し、
    `NSWindow` 自体は delegate の ivar (`OnceCell<Retained<NSWindow>>`)
    として保持する設計にした (これは objc2 リポジトリの
    `examples/app/hello_world_app.rs` が採用しているパターンに倣った)。
  - delegate インスタンス自身 (`Retained<Delegate>`) は
    `app.setDelegate(...)` に渡した後、ローカル変数としてスコープを
    抜けると Rust 側の所有権は失われるように見えるが、`NSApplication`
    がプロセス生存期間ずっと生き続け、その `delegate` property
    (実体は weak ではあるものの Objective-C ランタイム上で
    `NSApp.delegate` として保持され続ける) 経由で参照が保たれる。
    スパイクの検証目的では `Box::leak` 相当の追加コードは不要だった。
  - 本番実装 (v0.5.0-mac.1 以降) では、複数ウィンドウ/複数 delegate を
    扱う場合、`Box::leak` よりも「所有者側 (App 構造体) が
    `Retained<T>` を保持し続ける」設計の方が dealloc タイミングを
    制御しやすく安全、という所感。
- main thread 制約 (MainThreadMarker) の取り扱い:
  - `main()` の冒頭で `MainThreadMarker::new().expect(...)` を一度だけ取得し、
    以降のすべての Cocoa 呼び出し (`NSApplication::sharedApplication`,
    `NSWindow::alloc` 等) にそのまま渡す。
  - `Delegate` は `#[thread_kind = MainThreadOnly]` で宣言しているため、
    delegate 内のメソッドでは `self.mtm()` で `MainThreadMarker` を
    再取得できる (delegate 自体が main-thread-only であることの型レベルの
    証拠になっている)。
  - `.unwrap()` は使わず `.expect("spike-01-nswindow must run on the main
    thread")` とし、Global Constraints (panic 系メッセージの必須化) に
    準拠した。

## 必達 pass 条件 verify

- [ ] 800x600 window 表示
- [ ] close ボタンで NSApp.terminate:
- [ ] resize event 受信

(目視確認が必要なため、この 3 項目は 洋一郎さんの手動 `cargo run` 実施後に
チェックしてください。上記以外の実装・ビルド確認はすべて完了しています。)

## PIVOT trigger 発動状況

なし。`cargo build` はクリーンビルドで 0 errors / 0 warnings。
`define_class!` の API 差分は一度の調査で解決でき、`objc2` 直叩きの
boilerplate 量も 168 行 (実コード 96 行) と、delegate 2 種類 (app +
window) を 1 クラスに統合できたこともあり許容範囲内と判断。
winit フォールバックへの切り替えは不要と考える。

## Findings への転記対象

- objc2 boilerplate 量: 168 行 (コメント込み) / 96 行 (実コードのみ) —
  NSApplicationDelegate + NSWindowDelegate 兼任 delegate 1 クラス、
  ウィンドウ生成・resize・close-terminate ハンドラすべて込み。
- Send + Sync 問題: 本 spike では特に問題にならなかった。`Delegate` ivars
  (`OnceCell<Retained<NSWindow>>`) は `MainThreadOnly` クラスの ivars
  であるため `Send`/`Sync` である必要がなく、素直に書けた。複数スレッドから
  Cocoa オブジェクトを触る設計になった場合は要注意 (spike-05 や本実装で
  再検証が必要)。
- Retain lifecycle 学び:
  - `Retained<T>` は Objective-C の retain count を Rust の所有権に
    マッピングするラッパー。`NSWindow::setReleasedWhenClosed(false)` を
    忘れると、ウィンドウ controller 抜きで生成した `NSWindow` が close
    時に二重解放されうる (upstream example のコメントに準拠して明示的に
    `false` を設定した)。
  - delegate クラス自身の生存期間は「`NSApp` が `delegate` property
    (weak) 経由で参照している間、Rust 側で `Retained<Delegate>` を
    どこかに保持し続ける必要がある」という点が最初分かりにくかった。
    本 spike では `main()` のローカル変数としてスコープが `app.run()`
    (ブロッキング呼び出し、実質プロセス終了までリターンしない) の前まで
    生存するため、これで十分だった。
