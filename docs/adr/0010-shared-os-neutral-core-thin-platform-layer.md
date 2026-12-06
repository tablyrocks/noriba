# ADR 0010: OS に依存しない共通のコアと薄い OS 層に分ける (`Canvas` トレイト、共通の `App` + `InputRouter`)

**Status:** Accepted
**Date:** 2026-09-26 (描画、mac.1b。`App` と入力の共通化は 2026-09-28 の mac.3 Rev.2)
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** [ADR 0001](0001-ui-framework-not-adopted.md) (一部): Decision の「ターミナルと同一の Direct2D レンダリングパス」のうち、Direct2D が 1 本だけという部分。描画パスが 1 本であることは変えず、その描画先を OS ごとの backend にした

## Context

v0.5.0 で macOS 対応 (mac.0〜mac.5) に入ったとき、コードは Windows に縛られていた。

- `noriba-gallery` と `noriba-gui` の描画コードは `ID2D1DeviceContext` を引数で受け取っていた (mac.1b §1.1)。
- v0.4.5 で Win32 API は `platform/` と `Window` の後ろに隠した (v0.4.5 §3)。それでも入力のルーティングは、bin 側 `main_windows.rs` の非公開の `Runner` に閉じたままだった (mac.3 §0 Rev.2)。
- mac.3 の初版では、Cocoa View が入力処理を自前で書き直した。その結果、`App` のガードを迂回した。dead-session ガード、DECCKM、`scroll_to_live` が抜け、modal の TextField を出している間も `insertText:` がシェルへ漏れ、IME preedit の overlay が描かれなかった (mac.3 §0 Rev.2 欠陥 2)。
- 条件は、Windows の描画結果を 1 px も変えないことだった (mac.1b §1.1)。

## Decision

**OS に依存しないコア (描画コード、`App`、入力のルーティング) は両 OS で 1 つを共有する。OS 層は、OS のイベントとサービスを翻訳するだけにする。**

- **描画**: `noriba-render` に即時描画の `Canvas` トレイト (`&mut dyn Canvas`)、`FontLoader`、`RenderBackend` / `RenderFrame` を置く (mac.1b D3 / D4)。Direct2D と Metal / CoreText はその後ろの backend である。`Canvas` のメソッドは失敗を返さず、最初のエラーを `end_frame` で返す (D5)。テストは `RecordingCanvas` で行う。
- **`App` は 1 つ**: backend は型エイリアス `PlatformBackend` で選ぶ (Windows は `D2dBackend`、macOS は `MetalBackend`。mac.3 D1 / D3)。コンストラクタは `App::from_parts` に集め、OS ごとのコンストラクタは backend・`Window`・`WakeFn` を作るだけの薄いラッパーにする (D20)。
- **入力**: `Runner` の OS 中立な部分を `app/input/router.rs` の `InputRouter` に抜き出し、両 OS が同じ経路で `App` を動かす (D7、洋一郎さんの ruling)。OS 層は、仮想キー (Win32 VK) + `MOD_*` と物理ピクセル座標に翻訳するだけである。macOS は kVK → VK の純関数の表を持つ (D13)。
- **macOS の Cmd キー**: `performKeyEquivalent:` で先に router に渡す (`MOD_CMD`)。NSMenu はキー表示を持つが、`App` を呼ぶのはクリックされたときだけである (mac.4 Q10 案 1)。
- **OS 層の `Window`**: 公開メソッドのシグネチャを両 OS でそろえる。黙って成功するスタブは作らない (mac.3 D17)。

## Alternatives considered

- **display list 方式** (mac.1b D3 案 B): 即時描画なら既存の `ctx` 引数をほぼ機械的に置き換えられ、regression のリスクが一番小さい。テストのしやすさは `RecordingCanvas` で display list と同等にできる。仮想呼び出しのコストは 1 フレーム数千回で、無視できる。
- **generic backend (`Canvas<B>`)** (D3 案 C): 型パラメータが gallery / gui 全体に広がる。
- **bottom-up の移行 (`D2dCanvas::wrap(&ctx)`)** (D15): wrap した canvas からはフォント表・影・brush cache に届かない。`dyn Canvas` から ctx を取り戻すこともできない (adversarial review C1)。そこで top-down に、一時的な escape hatch を使って移行し、merge 前に hatch を全部消した。
- **`App<B>` ジェネリクス / `Box<dyn RenderBackend>`** (mac.3 D3): ジェネリクスは `ModalOnComplete` やテストにまで広がる。`dyn` は GAT の `Frame<'_>` があるため作れない。
- **OS ごとに入力を実装し直す** (mac.3 初版): Context に書いたとおり、ガードが抜けたり二重になったりした (§0 Rev.2、D7)。
- **新しい中間表現 `noriba-input::Key`** (roadmap §4 の mac.3 行の案。D13 で変更): `dispatch_key_maybe_modal` / `key_to_shortcut` / `record_key_down` / `vk_to_key_event` はすべて VK で書かれている。VK を共通語にすれば、既存のテストをそのまま使える。
- **NSMenu を唯一の窓口にする** (mac.4 Q10 案 2): ショートカットの表が二重になる。モーダル中の無効化を `validateMenuItem:` で書き直す必要があり、「platform 層でショートカットを再実装しない」原則とぶつかる。案 3 (案 1 からメニューのキー表示を外す) は、Mac アプリとして不自然なので採らなかった。

## Consequences

- **良い点**: 1 つの修正が両 OS に効く。Windows 側は振る舞いを変えない移動で済み、ピクセルスナップショット (許容差 0) で確かめた (mac.1b D2)。
- **[ADR 0001](0001-ui-framework-not-adopted.md) との関係**: UI フレームワークを使わない、ウィジェットは自作、レイアウトは `taffy`、描画パスは 1 本、という部分は今も成り立つ。変わったのは「Direct2D 1 本」だけで、今は OS ごとの backend が `Canvas` の後ろにある。部分フレームは Metal にだけある ([ADR 0007](0007-render-on-demand-on-ui-thread.md))。
- **両 OS のビルド確認が必須になった**: `size()` / `dpi_scale()` / `set_dpi()` などの backend の inherent メソッドは、トレイトでは保証されていない。`App` を `cargo check-win` と `cargo check-mac` の両方でコンパイルすることで担保している (mac.3 §2.2 / D18、CLAUDE.md の Directive 5)。トレイトへの格上げは Backlog のままで、今も inherent メソッドである。
- **「薄い」の意味**: OS 層の中身は少なくない (WebView のホスト、通知、トレイなど)。「薄い」とは、ルーティング、モーダルのフォーカストラップ、ショートカット表といったアプリの判断を持たない、という意味である (`.agents/rules/architecture.md` の「Platform layers must never re-implement routing logic, modal focus traps, or shortcut tables」)。
- v0.4.5 §3.2 の「`app/` は 100% OS 非依存」は字義どおりではない。`app/` にも `#[cfg(target_os)]` が残っている (例: `app/lifecycle/mod.rs` の Windows 用コンストラクタが使う `HWND`)。OS の API を呼ぶ処理そのものは `platform/` に置く。

## References

- [`2026-09-21-noriba-v0.4.5-refactoring-design.md`](../superpowers/specs/2026-09-21-noriba-v0.4.5-refactoring-design.md) §3
- [`2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md`](../superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1b-render-abstraction-design.md) §1.1、D2 / D3 / D4 / D5 / D11 / D15
- [`2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md`](../superpowers/specs/2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md) §0 Rev.2、§2.2、D1 / D3 / D7 / D13 / D17 / D18 / D20
- [`2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux-design.md`](../superpowers/specs/2026-09-28-noriba-v0.5.0-mac.4-cocoa-ux-design.md) §1.2 (Q10)
- [ADR 0001](0001-ui-framework-not-adopted.md)、[ADR 0007](0007-render-on-demand-on-ui-thread.md)
- `.agents/rules/architecture.md` (Input routing、platform layers)
