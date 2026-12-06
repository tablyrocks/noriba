# ADR 0004: GUI が別マシンの端末へ返事を送る (v0.5.15 の「読み取り専用」を広げる。ただし GUI からだけ)

**Status:** Accepted (2026-12-06 に「その後の変更」を追記)
**Date:** 2026-10-22
**Deciders:** 洋一郎
**Consulted:** Claude Code (brainstorming、コード調査、fact check / builder check の subagent)
**Supersedes:** v0.5.15 の設計書 [`2026-10-20-noriba-remote-terminal-view-design.md`](../superpowers/specs/2026-10-20-noriba-remote-terminal-view-design.md) の D3「読み取り専用。直接のキー入力は次の段」(読み取り専用の部分だけ。[ADR 0003](0003-gui-shows-remote-terminals.md) の表示の決定は変えない)

## Context

v0.5.15 で、別マシンの端末の画面が手元の GUI に映るようになった ([ADR 0003](0003-gui-shows-remote-terminals.md))。リモート端末へのキー入力・ペースト・ドロップは捨てる作りで、返事は `msg send` で送るしかなかった。

2026-10-22 の時点で、遠くの端末の前まで歩いて行って**直接打たないといけない場面**が残っている。洋一郎さんの CLAUDE.md は「GitHub への push は人が直接指示する」と決めているので、Claude Code が「Push は直接指示してください」で止まると、その端末で人が打つ必要がある。選択肢を出して止まったときも、↑↓ と Enter はその端末で押すしかない。欲しいのは待っている相手への**ちょっとした返事**で、SSH のようなフルの遠隔操作ではない (設計書 [`2026-10-22-noriba-v0.5.17-remote-input-design.md`](../superpowers/specs/2026-10-22-noriba-v0.5.17-remote-input-design.md) §0、D1 / D2)。

返事を送る口をどこに作るかで、安全性が変わる。`noriba-cli` / IPC に口を作ると、ある端末の Claude Code が別の端末の Claude Code に「プッシュしてください」と送れてしまい、「push は人が直接指示する」をエージェント同士ですり抜けられる。

## Decision

**リモート端末への返事 (文と、Enter / ↑ ↓ ← → / Esc / Tab / Ctrl+C のキー) は、noriba の GUI のパネルからだけ送れる。`noriba-cli` と IPC 要求には送る口を作らない** (設計書 D5 / D6)。

- **D5 (GUI だけ)**: 入口はリモート端末のヘッダの「⌨ 返事」から開く浮かぶパネルだけ。`noriba-cli` の引数表には返事を送るものが無く、その回帰テストを持つ。
- **D6 (理由)**: 人の手を経ない経路を作らないため。技術的に動いても、エージェントが返事を送れたら失敗 (anti-goal)。SKILL.md にも送る手順は書かない。
- **通り道 (D13)**: v0.5.15 のミラー接続 (見る側 → 公開側) に新しいフレーム (`Input` / `InputResult`) を足す。`MIRROR_VERSION` は 1 のまま、`Hello` も変えない。見る側は相手の `app_version` が 0.5.17 以上のときだけ `Input` を送る (D10 / D16)。
- **受け取る側 (D7 / D8 / D14 / D15 / D20)**: 同じ passcode で `msg join` している端末はどれでも受け付ける。`--no-screen` の端末と、その購読者が今 `Wants` で見ていない端末は受け付けない。キーは論理キーで運び、受け取る側がその端末のモードで encode する。文は 1 行にして `MAX_INPUT_TEXT` で検査してから入れる。
- v0.5.15 の不変条件は「返事の欄にフォーカスがある間を除き、リモート端末へのキー / 文字 / IME はどこにも行かない」に言い直した。

## Consequences

- **良い点**: 離れたマシンの前まで歩かずに、push の承認や選択肢の選択ができる。人が押したことが GUI の操作として残る。
- **打ち込める範囲が広がる** (設計書 R3): 同じ passcode を知っている人は、join 済みの端末に「書く」「読む」に加えて「打ち込む」こともできる。端末ごとの許可 (opt-in) は作らず (D7)、`--no-screen`、`skills/noriba-messaging/SKILL.md`、README に明記する。公開側のログには送り元の host を残し、中身は残さない。
- **エージェント向けの返事の口は無い**: 自動化したい人は従来どおり `msg send` を使う (送信者ヘッダ付きで、受け取る側の `--auto-enter` に従う)。返事を CLI から送りたい要望が来ても、この ADR を覆す判断として扱う。
- **古い相手には何も送らない**: v0.5.16 以前の公開側には `Input` を 1 フレームも書かないので、接続を切らない。
- 議論メモ §6.1 の「操作系は CLI」は、人の返事については GUI に移った。join / leave / role / `--no-screen` は引き続き CLI だけである。

## その後の変更 (2026-12-06 追記、Issue #349)

「返事は GUI からだけ、`noriba-cli` / IPC には口を作らない」(D5 / D6) は変わっていない。次の 3 点が足された。

- **返事の文も配信のキューを通る (#288、v0.11.0)**: 返事の文は、メッセージと同じ端末ごとのキューに入り、前の配信の Enter より前には貼らない。Enter は貼ってから `enter_delay` (300 ms + 1 文字 2 ms、最大 30 秒、#310、v0.12.0) あとに書く。キューが満杯なら `InputResult` は `Refused` になる ([`2026-11-28-noriba-issue288-msg-agent-delivery-design.md`](../superpowers/specs/2026-11-28-noriba-issue288-msg-agent-delivery-design.md)、`.agents/rules/invariants.md` §13 Remote Input)。配信の決定は [ADR 0023](0023-messages-arrive-as-keyboard-input.md)。キーの操作 (`InputAction::Key`) はキューを通らないので、キューにある文や Enter より先に着くことがある。これは #288 で受け入れた。
- **パネルの外から送るキーが増えた (v0.5.35、#174)**: スクロールのための PgUp / PgDn、Shift+PgUp / PgDn、ホイールは、パネルを開かずにメイン領域から `Input` フレームで送る。相手の `app_version` が 0.5.35 以上のときだけ送る ([`2026-11-05-noriba-remote-scrollback-design.md`](../superpowers/specs/2026-11-05-noriba-remote-scrollback-design.md) D2 / D9)。どれも人が GUI で押したときだけ送る点は D5 / D6 のままで、待ちを消すこともない。
- **`Seen` (v0.5.31、#155)**: 入力ではないが、同じく GUI からだけ送るミラーのフレームとして足された。PTY には届かない ([ADR 0003](0003-gui-shows-remote-terminals.md) の「その後の変更」)。
