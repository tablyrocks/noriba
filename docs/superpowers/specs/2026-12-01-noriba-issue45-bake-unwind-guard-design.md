# 設計仕様書: bake の描画クロージャが panic しても bake context を元に戻す

- **Issue**: [#45: Windows: a panic while baking a glyph leaves the bake context in the middle of a draw](https://github.com/tablyrocks/noriba/issues/45)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-01)
- **日付**: 2026-12-01
- **対象エリア**: area:render, os:windows
- **ブランチ**: `fix/45-bake-unwind-guard`

## 1. 不具合と原因

**再現手順** (失敗するテストが行うこと):

1. `GraphicsDevice` と `BakeContext` を作る。
2. `bake_scaled((16, 16), 2.0, ...)` を、必ず panic する描画クロージャで呼び、`catch_unwind` で panic を受け止める。
3. bake context の DPI を読むと `(192, 192)` のままで、96 に戻っていない。

**根本原因**: `BakeContext::bake_scaled` (`crates/noriba-render/src/d2d/bake.rs`) は `SetTarget`、`SetDpi`、`BeginDraw` を呼んでから `draw` クロージャを実行し、その後で `EndDraw`、`SetTarget(None)`、`SetDpi(96, 96)` を呼ぶ。後始末は通常の戻り道にしかないので、`draw` が unwind すると次の 3 つが残る。

- context が `BeginDraw` の途中のまま。
- ビットマップが target に結び付いたまま。
- DPI が変わったまま。

panic が捕まって描画が続いた場合、次の bake は描画中の context に `BeginDraw` を重ねることになる。

## 2. ゴールと非ゴール

**直すこと**

- `draw` が unwind しても、bake context が「描画の外、target なし、96 DPI」に戻ること。

**直さないこと**

- panic を捕まえること (panic はそのまま呼び出し元へ伝わる)。
- 通常の戻り道の挙動 (`EndDraw` の結果を `RenderError` にして返す、ビットマップを返す)。
- `ShadowStore`、メインの context、`glyph_cache.rs` や `layer_cache.rs` の呼び出し側。
- クロージャが途中で残した transform やクリップの積み残し (`glyph_cache.rs` と `layer_cache.rs` のクロージャは自分の最後で戻している)。Issue が挙げているのは描画の途中、target、DPI の 3 つだけで、guard が戻すのもこの 3 つだけ。
- bake したビットマップの見た目。ピクセルのベースラインは変わらない。
- Issue が述べていない周辺の改善すべて。

## 3. 直し方

**採用する修正**: `bake.rs` に drop guard `OpenDraw` を追加する (Issue 自身が挙げている直し方)。

- `BeginDraw` の直後に `OpenDraw { ctx, ended: false }` を作る。
- 通常の戻り道では `open.end()` が `EndDraw` を呼んで結果を返し、`ended` を立てる。その後 guard を drop する。
- `Drop` は、`ended` が立っていなければ `EndDraw` を呼び (結果は捨てる)、どちらの場合も `SetTarget(None)` と `SetDpi(96, 96)` を呼ぶ。

通常の戻り道で呼ばれる COM の順序は今と同じ (`EndDraw` → `SetTarget(None)` → `SetDpi`)。違いは、`draw` が unwind したときにも同じ後始末が走ることだけ。

**unwind 中の `EndDraw` の結果を捨てる理由**: 報告されるべきエラーは伝わっていく panic そのもので、`EndDraw` の結果を返す先もない。drop の中でもう一度 panic すると abort になるので、結果は見ない。

**検討して捨てた直し方**

- `bake_scaled` の中で `catch_unwind` して後始末し、`resume_unwind` する: 同じ効果だが、`draw` に `UnwindSafe` の扱いが要る。guard のほうが短く、戻り道が増えても漏れない。
- 次の bake の先頭で状態を直す (毎回 `SetTarget(None)` などを呼ぶ): `BeginDraw` の途中かどうかを Direct2D に問い合わせる手段がなく、開いたままの描画を閉じられない。

## 4. セキュリティ影響度判定

`Security Review: Not Required`

根拠: 変更は Direct2D の bake context の後始末だけ。PTY、ビューア、メッセージング、リンク、CLI、内蔵ブラウザ (`process.md` の Security Review Focus にあるサブシステム) には触れない。外部入力の経路も増えない。Issue に `security` ラベルもない。

## 5. 検証

**失敗するテスト**: `noriba-render[lib]::d2d::bake::tests::a_panic_in_the_draw_closure_leaves_the_context_ready_for_the_next_bake` (`crates/noriba-render/src/d2d/bake.rs` の `tests` モジュールに追加)

直す前の出力 (Windows、main `c0e3e68`)。1 つ目の panic は描画クロージャの意図した panic で、`catch_unwind` が受け止める。2 つ目が失敗した表明。

```
test d2d::bake::tests::bake_inside_an_open_frame_keeps_earlier_draws ... ok
test d2d::bake::tests::a_panic_in_the_draw_closure_leaves_the_context_ready_for_the_next_bake ... FAILED
panicked at crates\noriba-render\src\d2d\bake.rs:216:57:
the draw closure panics
panicked at crates\noriba-render\src\d2d\bake.rs:227:9:
assertion `left == right` failed: the DPI is reset
  left: (192.0, 192.0)
 right: (96.0, 96.0)
test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 101 filtered out
```

**テストが見ること**

1. panic の後、DPI が `(96, 96)` に戻っている。
2. panic の後、target が外れている (`GetTarget` が `Err` を返す。windows 0.62.2 のバインディングは null の target を `Err` にする)。
3. 開いたフレームの中での次の bake が成功し、bake したビットマップが期待どおりの画素で描かれる。

直す前に実行されるのは 1 だけ (そこで落ちる)。2 と 3 は、試作の修正を当てた状態で通ることを確認した。試作では `noriba-render` の `d2d::` のテスト 21 件が通り、`cargo clippy -p noriba-render --all-targets -- -D warnings` と `cargo fmt --all --check` も通った。試作は破棄済みで、実装は plan の Task 1 で書き直す。

**QA マニフェスト**: `docs/qa/render.toml` に `auto` の行を 1 つ追加する (`os = ["windows"]`)。

**この機械で検証できない OS**: macOS。`d2d` モジュールは Windows 専用なので、このテストは macOS では実行されない。macOS は `cargo check-mac` の型チェックと、bus にいる `mac` ロールの peer による `verify` (応答があれば) で、他への影響がないことを確認する。

**テストでは見ていない点** (レビューで見る)

- 通常の戻り道で、COM の呼び出し順と戻り値が今と同じであること。
- unwind 中の `EndDraw` がエラーを返しても、drop の中で panic しないこと。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| 直し方は drop guard にする | Issue 自身が挙げている直し方で、戻り道が増えても後始末が漏れない | `catch_unwind` 方式のほうが好みだった場合、書き方の違いだけ |
| unwind 中の `EndDraw` の結果は捨てる | 伝わっていく panic が報告されるエラーで、drop の中の panic は abort になる | デバイスロストなどの `EndDraw` のエラーが、panic の陰でログに出ない |
| panic は捕まえず、そのまま伝える | Issue は context の状態だけを問題にしている。捕まえるかどうかは呼び出し側の話 | なし (今の挙動と同じ) |
| テストは target が外れたことを `GetTarget().is_err()` で見る | windows 0.62.2 のバインディングは null を `Err` にする。バージョンは `=0.62.2` に固定されている | `windows` crate を上げたときに、この表明の書き直しが要る |
