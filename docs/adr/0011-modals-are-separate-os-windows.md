# ADR 0011: モーダルは別の OS ウィンドウにする (Windows は owned window、macOS は sheet)。作るのは `&mut App` の外で、遅らせて行う

**Status:** Accepted
**Date:** 2026-10-02
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** [ADR 0001](0001-ui-framework-not-adopted.md) の spec v2 [`2026-09-11-noriba-ui-architecture-decision.md`](../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md) §3-6 の表のうち、「アプリ内モーダル」の行「自前オーバーレイ。別 HWND にしない (§1-1, §1-2 の理由がそのまま適用される)」(一部。OS 標準のダイアログに任せる行は変えない)

## Context

v0.4.18 まで、モーダル (New / Rename / Delete Project、Close Terminal、Exit App、ShellPicker、Terminal Settings) は、メインウィンドウの中にスクリム付きで、端末と同じ Direct2D の面に描いていた (spec v2 §3-6)。

ファイルビューアで WebView2 などの子ウィンドウを置く計画が出てきた。親の Direct2D の描画は子 HWND の背面になるので、モーダルとスクリムが WebView の下に隠れてしまう (Airspace 問題。[`2026-10-02-noriba-v0.4.19-native-modal-window-design.md`](../superpowers/specs/2026-10-02-noriba-v0.4.19-native-modal-window-design.md) §1 / §2)。macOS で WKWebView を置いても同じことが起きる ([`2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md) §1)。

spec v2 §3-6 が別 HWND を退けた理由の 1 つは、IMM32 の入力コンテキストが HWND ごとにあり、IME の経路が二重になることだった (§1-2)。

## Decision

**モーダルはメインウィンドウとは別の OS ウィンドウに出す。Windows はメインウィンドウが持つ owned window、macOS はメインウィンドウに付く sheet にする。`App` は宣言するだけで、ウィンドウを作ったり壊したりするのは `&mut App` の借用が終わった後に、遅らせて行う**

- **Windows (v0.4.19)**: `WS_CAPTION | WS_SYSMENU` の owned window にし、スクリムは使わない。開いている間は `EnableWindow(FALSE)` でオーナーへの入力を OS に止めさせる (v0.4.19 §1、Q2)。
- **macOS (v0.4.20)**: `beginSheet:completionHandler:` の sheet にし、シートごとに `ModalView` と `MetalBackend` を持つ (v0.4.20 Q1 / Q2)。
- **入力は 1 つの経路**: モーダルのウィンドウは入力を自分では解釈しない。メインの `wnd_proc` (Windows) や `TerminalView` の経路 (macOS) を通して `InputRouter` に渡す。これで IME、フォーカストラップ、ショートカットはインラインのときと同じになる。§1-2 の心配だった「IME の二重化」は起きない (v0.4.19 §4.1、v0.4.20 §4.1)。
- **宣言と遅延適用**: `App::push_modal` / `pop_modal` は `ModalSurfaceSpec` の一覧を `Window::set_modal_surfaces` に渡すだけ。実際に作ったり壊したりするのは、Windows では一番外側のハンドラから戻った後の `modal::flush_all`、macOS ではメインキューの別のターンの `apply_sheets` (v0.4.19 §3.2、v0.4.20 §3.2)。
- **ループは 1 つ**: 入れ子のモーダルループは作らない (v0.4.19 Q4)。
- `App` はモーダルの状態をただ 1 つ持つものであり続ける。OS 側は表示面だけを持ち、`App` に Win32 / AppKit の型は入れない。ウィンドウが作れなかったときは、スタックが空になるまでインラインで描く (v0.4.19 §6.1、v0.4.20 §6.1)。

## Alternatives considered

- **今までどおり窓の中に描く**: 退けた。WebView の子ウィンドウやビューの下にモーダルが隠れる (v0.4.19 §1)。今は、作れなかったときの代わりとしてだけ残している。
- **入れ子のモーダルループ / `runModalForWindow:`**: 退けた。今ある `run_event_loop` と `AppState.modal_stack` をつなぐ「ループは 1 つ」の方針に合わない (v0.4.19 Q4、v0.4.20 Q1)。
- **macOS で `NSPanel` を使う**: 退けた。見た目は Windows とそろうが、AppKit には `EnableWindow(FALSE)` に当たるものがない。親を止める、警告音を鳴らす、前後関係を保つ、といったモーダルの振る舞いを自分で作ることになる (v0.4.20 Q1)。
- **macOS で `TerminalView` を役割のフラグ付きで使い回す (案 2)**: 退けた。`view.rs` に分岐が散らばり、1,000 行を超える (v0.4.20 Q2)。
- **Metal のデバイスと pipeline を共有する (案 3)**: 退けた。`noriba-render` への変更が大きい。測ると、シートを開く時間はほとんど `beginSheet:` の中 (中央値約 310 ms) で、Metal の生成は約 1.4 ms だった (v0.4.20 Q2、§10 Q8)。
- **ハンドラの中で同期的に作る**: 退けた。`CreateWindowExW` / `ShowWindow` / `DestroyWindow` や `beginSheet:` / `endSheet:` は通知を同期的に送る。そのため再入した `wnd_proc` / delegate が `&mut App` を 2 本作ってしまう (未定義動作。v0.4.19 §3.2 / §8、v0.4.20 §3.2)。v0.4.19 の Rev.1 の実装で全体レビューが見つけ、Rev.2 で直した (§8)。

## Consequences

- **良い点**: ビューア (v0.5.0) と内蔵ブラウザ (v0.6.0) の WebView の上にもモーダルが出る ([ADR 0016](0016-viewer-shares-one-os-webview.md)、[ADR 0018](0018-in-app-browser-separate-subsystem.md))。DWM の影、ドラッグでの移動、親を止める動きは OS がやってくれる。
- **再入の規則が増えた**: 作ったり壊したりするのは `dispatch_depth() == 0` の `modal::flush_all`、または `Window::apply_sheets` だけ、という規則を `.agents/rules/invariants.md` §5 に書いた。閉じる順番 (先にオーナーを有効に戻してから `DestroyWindow`) や、自分のウィンドウ同士でアクティブが移ってもフォーカスの変化として扱わないことも同じ節にある。
- **コスト**: Windows はモーダルごとに D3D / D2D のデバイスを作る (開くたびに数十 ms。v0.4.19 §7)。フォントのローダーは両 OS ともメインウィンドウのものを共有するので、文字の形はメインと同じになる。
- 開くときのフェードはなくなった。macOS のシートにはタイトルバーと閉じるボタンがない (閉じるのは Esc / Cancel)。
- インラインで描く経路は、作れなかったときの代わりと、テスト (`Window::headless`、`App::test_force_inline_modals`) のために残っている。

## References

- Windows: [`2026-10-02-noriba-v0.4.19-native-modal-window-design.md`](../superpowers/specs/2026-10-02-noriba-v0.4.19-native-modal-window-design.md) §1 / §3.2 / §4.1 / §6.1 / §8
- macOS: [`2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.20-macos-native-modal-window-design.md) §1.1 / §3.2 / §4.1 / §10
- 覆した決定: [`2026-09-11-noriba-ui-architecture-decision.md`](../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md) §3-6、[ADR 0001](0001-ui-framework-not-adopted.md)
- 規則: `.agents/rules/invariants.md` §5 (Modal Windows and Sheets)
