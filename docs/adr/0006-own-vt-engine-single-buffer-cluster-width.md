# ADR 0006: VT エンジンは自作 (`VecDeque<Row>` 1 本 + live viewport、幅は自前の書記素クラスタ幅)

**Status:** Accepted
**Date:** 2026-09-30
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** —

## Context

`noriba-terminal` は v0.0.1 から、自前の VT パーサーと画面バッファを持つ純粋な Rust のクレートである (最初の設計書 §5.3 / §5.4)。この ADR は、その後に何度かあった「このまま自作を続けるか」の判断をまとめて記録する。日付は、既存エンジンへの置き換えを正面から比べた v0.4.14 に合わせた。

- **バッファの形 (v0.1.0 Feature 5)**: 最初は `Grid` (固定の矩形) と `Scrollback` (その上の `VecDeque`) の 2 つの構造に分かれていた。リサイズのたびに下揃えを保つため 2 つの間で行を移す必要があり、PSReadLine の再描画とぶつかって、Windows Terminal と違う動きになった。そこで `VecDeque<Row>` 1 本に書き直した ([v0.1.0 plan](../superpowers/plans/2026-09-05-noriba-v0.1.0.md) Feature 5、`crates/noriba-terminal/src/terminal/mod.rs` の冒頭コメント)。
- **文字の幅 (v0.2.0 Feature 4、2026-09-08)**: Claude Code の出力に含まれる絵文字が、隣のセルにはみ出す・構成要素ごとにばらける・VS16 が 1 セルを取る、といった壊れ方をした。セルが scalar 単位で、幅を `unicode-width` だけで決めていたためである ([feature4](../superpowers/specs/2026-09-08-noriba-feature4-design.md) §1 / §3.1)。
- **スクロール領域 (v0.4.14、2026-09-30)**: macOS の生 PTY で vim などのスクロールが壊れた。DECSTBM などを足すにあたり、エンジンを既存のクレートに置き換えるかを比べた ([v0.4.14](../superpowers/specs/2026-09-30-noriba-v0.4.14-vt-scroll-region-design.md) §1.1 Q3 / §1.2)。
- **DCS / APC の文字列 (#4、2026-11-20)**: Claude Code の起動時にゴミ文字が出た。パーサーを `vte` に置き換える案も比べた ([#4](../superpowers/specs/2026-11-20-noriba-issue4-vt-string-payloads-design.md) §3)。

## Decision

**VT エンジン (パーサー、画面バッファ、reflow、選択) は `noriba-terminal` で自作を続け、既存のエンジンに置き換えない** (v0.4.14 Q3 の案 A、#4 の案 1)。

- **バッファ**: 画面ごとに追記していく `VecDeque<Row>` を 1 本持つ (primary はスクロールバックあり、alternate はなし)。末尾の `viewport_rows` 行が live viewport で、シェル向けの座標は live の上端からの相対で読む。ユーザーが見ている位置 (`viewport_top`) は別に持つ。高さの変更は viewport を動かすだけで、バッファには触らない。
- **スクロール領域**: 部分領域のスクロールは live 画面の中の行の remove / insert で行い、スクロールバックには積まない。画面全体が領域のときだけスクロールバックに積む (v0.4.14 §1.3、`.agents/rules/invariants.md` §1)。
- **幅**: セルは書記素クラスタ (`unicode-segmentation`) を持ち、幅は `cluster_cell_width` で決める: VS15 なら 1、VS16 なら 2、先頭が Emoji_Presentation なら 2、国旗 (RI の対) なら 2、それ以外は `unicode-width` (feature4 §4.1 / §4.2 / §7.4)。**幅を決めるのは noriba (Unicode 準拠) で、シェルの wcwidth には合わせない**。CPR は画面の座標をそのまま返す (§2)。

## Alternatives considered

- **`alacritty_terminal` などの既存エンジンに置き換える** (v0.4.14 §1.2 案 C): OSC 133 / OSC 7 / 選択の保持 / 絵文字クラスタ / reflow を載せ直す必要があり、v0.4.14 の規模を大きく超えるので却下した。
- **パーサーを `vte` に置き換える** (#4 §3 案 3): 実績があり、未対応の列によるゴミをまとめて防げる。しかし `Terminal` のイベント処理を全部書き換える規模で、OSC の上限や高速経路の性能も測り直す必要があるので却下した。却下の理由は「#4 の範囲を大きく超える」であり、`vte` そのものを評価して退けたわけではない。
- **live のグリッド (リングバッファ) とスクロールバックを分け直す** (v0.4.14 §1.2 案 B): 以前に捨てた設計に戻り、reflow と選択を全面的に書き直すことになるので採らなかった。v0.4.14 の spec は「v0.2 で捨てた」と書くが、実際に捨てたのは v0.1.0 Feature 5 で、そのときの理由はリサイズ時の下揃えが PSReadLine とぶつかり、Windows Terminal と違う動きになることだった。
- **シェルの wcwidth に合わせる / CPR をシェル向けに変換する** (feature4 §2): Q1 で「noriba がマスター (Unicode 準拠)」を選び、対象外にした。spec に書かれた根拠は、Unicode 準拠を貫く方針と、主な使い方が Claude Code の出力の絵文字を「読む」ことである点 (§3.1) である。シェル同士でも幅の解釈が違う (PS5 / PS7 / WSL bash、§3.1 の (e))。
- **xterm の流儀で、上端が 0 行目の部分領域でもスクロールバックに積む** (v0.4.14 §1.3): alacritty / kitty と同じく積まないことにした。これ以上の理由は書かれていない。

## Consequences

- **良い点**: OSC 133 / OSC 7 / OSC 7501、選択の保持、reflow、絵文字クラスタを 1 つのモデルの上で扱える。純粋な Rust なので両 OS で同じコードが動き、テストもしやすい。
- **VT の網羅は自分たちの責任になる**: 未対応の列はそのままバグになる。スクロール領域 (v0.4.14)、DCS / SOS / PM / APC の読み捨て (#4)、RIS (#5)、XTVERSION (#7) は、どれも見つかってから足した。DCS / APC の問い合わせに応答するには、新しい Issue でパーサーに手を入れる (#4 の案 2 へ広げる)。
- **シェルとの幅のずれは残る** (feature4 §11.5): ZWJ の絵文字・VS16・国旗などで bash の readline の再描画が重なることがある。Q1 を覆さない限り直さない。Emoji_Presentation でない BMP の絵文字 (❤ など) がはみ出す件 (§11.7) も、今のコードでは幅 1 のままである。
- **曖昧幅の方針はまだ決まっていない**: `※` などの East Asian Ambiguous は `unicode-width` の既定 (1 セル) に従う。①や❶などの囲み英数字だけは 1 セルに固定し、グリフを 1 セルに縮めて描いている (`invariants.md` §1 "Ambiguous Enclosed Alphanumerics")。曖昧幅の文字をどう描くかの方針は決まっておらず、この縮める描き方も最終的な決定ではない。

## References

- [`2026-09-30-noriba-v0.4.14-vt-scroll-region-design.md`](../superpowers/specs/2026-09-30-noriba-v0.4.14-vt-scroll-region-design.md) §1.1 Q3 / §1.2 / §1.3
- [`2026-09-08-noriba-feature4-design.md`](../superpowers/specs/2026-09-08-noriba-feature4-design.md) §2 / §3.1 / §4 / §7 / §11
- [`2026-11-20-noriba-issue4-vt-string-payloads-design.md`](../superpowers/specs/2026-11-20-noriba-issue4-vt-string-payloads-design.md) §3
- [`2026-09-05-noriba-v0.1.0.md`](../superpowers/plans/2026-09-05-noriba-v0.1.0.md) (plan) Feature 5
- [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) §5.3 / §5.4
