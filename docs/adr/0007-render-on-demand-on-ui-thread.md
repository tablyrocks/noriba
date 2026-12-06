# ADR 0007: 描画は UI スレッドで、要求があったときだけ行う (描画スレッドを持たない)

**Status:** Accepted
**Date:** 2026-09-11
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** —

## Context

2026-09-11 の UI アーキテクチャ決定 ([ADR 0001](0001-ui-framework-not-adopted.md)) で、chrome もターミナルと同じ 1 本の描画パスで描くと決めた。このとき、何が描画を起こすかも決める必要があった。

- 自前の `WaitMessage()` ループは、`IFileDialog::Show()` / `TrackPopupMenu()` / `TaskDialogIndirect()` が回す OS のモーダルループの間は止まる。背景のターミナルが固まり、ダイアログを動かすと背景が黒く残る。`WM_PAINT` はモーダルループの間も届く (ui-arch §3-2)。
- noriba では `SetTimer` が黙って失敗することがあり、カーソルの点滅はすでに「専用スレッド + `PostMessageW`」で回していた。精度も 10 ms / 15.6 ms 刻みで粗い (§3-2)。
- 電池のために、何も変わらないときは描かない (§3-2)。この方向は v0.4.7 (省電力)、v0.5.10 (空振りフレーム)、#140 / #148 (周辺の更新) で積み上げてきた。

## Decision

**描画は UI スレッドだけで、何かが描画を要求したときだけ行う。専用の描画スレッドも、一定間隔で回る描画ループも持たない。時刻で決まる描画は `FrameDeadlines` の期限で起こす。**

- **入口**: Windows は `WM_PAINT` → `App::render`。PTY 読み取りスレッドなどの背景スレッドは `WakeFn` (`WM_NORIBA_WAKE`) で起こすだけで、自分では描かない (ui-reset §4.2)。macOS では layer-hosting view に `drawRect:` が来ないため、`RedrawScheduler` が GCD main queue に 1 本へ合流させた要求で `App::render` を直接呼ぶ (mac.3 D11)。
- **二段の描画**: Phase A (pump / reap / 通知) は要求のたびに必ず走る。Phase B (ウィジェットツリー + GPU + Present) は、ウィンドウが見えない間は飛ばす。v0.4.7 は最小化の間だけ飛ばし (§4.1)、他のウィンドウに隠れている間も飛ばすのは mac.5b からの macOS である (mac.5b Q3)。Windows で最小化しているときは、`WM_NORIBA_WAKE` が Paint を直接呼ぶ (v0.4.7 §9.2)。
- **時刻で決まる描画**: `DeadlineKind` ごとの期限を `FrameDeadlines` に置く。v0.5.10 §5 D で「1 本の condvar スレッドが一番近い期限まで眠って起こす」形を決め、名前は実装 (v0.5.10 の plan) で付いた。Windows ではそのスレッドが `WM_NORIBA_DEADLINE` を投げ、macOS は `dispatch_after` で要求する。Windows では `render` の中で呼んだ `invalidate` が `ValidateRect` に消されるので、続きのフレームは `request_frame_after_render` / `request_frame_at` で頼む。
- **ambient グリッド**: 周辺の更新 (裏のターミナルの出力、プレビューカードの更新、サイドバーの動き、リモートの到着) は 1 本の共通グリッドにそろえ、1 コマで描く。間隔は 100 ms で、非フォーカス + 省電力 + `battery_defer_background_ticks` のときは 250 ms (#140 D8 / D9、#148 D3 / D4)。ヘッダの経過時間も、後に #158 (`DeadlineKind::StatusLabel`) でこのグリッドに乗った。キー入力、アクティブなターミナルの出力、ポインタ、明示的な要求はすぐ描く (#148 D5)。
- **グリッドに乗らない期限は意図したもの**: 動きのコマ (`Bounce`、`Spin`)、決まった時刻に出すもの (`Tooltip` 500 ms、`EchoFallback` 32 ms)、Phase A だけが要るもの (`Mirror`、`Delivery`、`StatusItemAge`、`PageRequest`) など。
- 残る tick スレッドは点滅 (400 ms) とホバー / モーダルのアニメーション (16 ms) の 2 本だけである。どちらも要らないときは condvar で止まっている (v0.4.7 §3、mac.3 D12)。

## Alternatives considered

- **`WaitMessage()` ベースの描画ループ**: OS のモーダルループの間に止まる (ui-arch §3-2)。
- **`SetTimer` でアニメーションを回す**: 黙って失敗することがあり、精度も足りない (ui-arch §3-2)。
- **Windows Terminal AtlasEngine 型の専用描画スレッド + waitable swap chain**: YAGNI として見送った。「1 Present per `WM_PAINT`」が高頻度の出力とぶつかってフレーム落ちが観測されたら昇格する、という再検討条件を置いた (ui-arch §6、ui-reset §10)。最大化時のもっさり感も、ホットパスの効率化で足りるとして描画スレッドには移らなかった (render-perf §2 / §2.2)。
- **サイドバーの動きを 16 ms の tick スレッドで描く**: 採らず、`DeadlineKind::SidebarMotion` で 100 ms ごとに全画面を描くことにした (#140 D8)。理由の文は spec にない。Windows は毎フレーム全画面なので、1 フレームのコストを測って (4.17 ms) 間隔を決めた (#140 §4)。
- **Windows の部分描画 (`FLIP_SEQUENTIAL` のまま、clip して `Present`)**: v0.4.7 で入れた (§4.2〜§4.4) が、すぐに撤回した (§9.1)。キューが 2 段あるので、描かなかった領域に N フレーム前の内容が残り、点滅のたびにサイドバーなどが消えた。正しくやるには `Present1` + `pDirtyRects` が要る。#148 では「フレームを減らす」を先にし、「フレームを軽くする」(#70) は後に回した (D1、洋一郎さん「複雑なことを同時にやるのは避けたい」)。
- **macOS の `CAMetalDisplayLink` で tick を駆動する**: mac.3 で mac.5 に送り (D12)、mac.5b で Backlog に入れた (Q3)。tick スレッドはアイドル時にすでに止まっていて、display link の利点 (vsync 同期、ProMotion) は省電力への寄与が小さいと見込んだため。

## Consequences

- **良い点**: ダイアログを出しても背景が生きている。何も変わらなければフレームは 1 枚も出ない。
- **部分フレームは macOS だけ**: `RenderBackend::begin_partial_frame` は mac.1b で全 backend に入ったが、Direct2D の実装は `begin_frame` を呼ぶだけである (mac.1b D11、`noriba-render/src/d2d/backend.rs`)。Windows の `Window::supports_partial_redraw()` は `false` で、点滅も全画面を描き直す (`app/render.rs` の `invalidate_for_blink`)。v0.5.10 も Windows の部分フレームは入れていない (§0、§10「やらないこと」)。本物の部分フレームは mac.5b からの macOS (点滅だけのフレームで、`FramePolicy` が判定) だけである。
- Windows では時刻で起きるフレームが毎回全画面なので、その数を抑えることが電力に直結する。ambient グリッドや、`Spin` を 66 ms (15 fps) に抑えていることはそのためである。
- sync watchdog (50 ms) だけは `SetTimer` を使っている。取りこぼしても描画が遅れるだけ、と `platform/windows/timer.rs` に理由を残してある。
- ui-arch §6 の再検討条件 (60 fps を保てない、swap chain の競合) は今も有効である。
- 規則は `.agents/rules/invariants.md` §3 (Two-Phase Render Model、Windows Painting & Follow-up Frames、Ambient Tick、Delivery Deadline) にある。

## References

- [`2026-09-11-noriba-ui-architecture-decision.md`](../superpowers/specs/2026-09-11-noriba-ui-architecture-decision.md) §3-2 / §6
- [`2026-09-11-noriba-ui-reset-design.md`](../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) §4.2 / §10
- [`2026-09-16-noriba-render-perf-design.md`](../superpowers/specs/2026-09-16-noriba-render-perf-design.md) §2 / §2.2
- [`2026-09-23-noriba-v0.4.7-power-optimization-design.md`](../superpowers/specs/2026-09-23-noriba-v0.4.7-power-optimization-design.md) §1.1 / §4 / §9.1 / §9.2
- [`2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md`](../superpowers/specs/2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md) D11 / D12
- [`2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md`](../superpowers/specs/2026-09-30-noriba-v0.5.0-mac.5b-render-polish-design.md) Q3 (macOS の部分フレーム、`CAMetalDisplayLink` を Backlog へ)
- [`2026-10-17-noriba-v0.5.10-render-latency-design.md`](../superpowers/specs/2026-10-17-noriba-v0.5.10-render-latency-design.md) §5 D / §10
- [`2026-10-28-noriba-issue140-sidebar-motion-design.md`](../superpowers/specs/2026-10-28-noriba-issue140-sidebar-motion-design.md) D8 / D9 / §4
- [`2026-10-29-noriba-issue148-ambient-tick-design.md`](../superpowers/specs/2026-10-29-noriba-issue148-ambient-tick-design.md) D1〜D5
- [ADR 0001](0001-ui-framework-not-adopted.md)、[ADR 0010](0010-shared-os-neutral-core-thin-platform-layer.md)
