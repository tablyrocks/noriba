# 設計仕様書: Windows で AltGr+Shift+C / V がコピー / 貼り付けになる

- **Issue**: [#11: Windows: AltGr+Shift+V / C (Ctrl+Alt+Shift+V / C) trigger paste / copy](https://github.com/tablyrocks/noriba/issues/11)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-03)
- **日付**: 2026-12-03
- **対象エリア**: input (Windows)
- **ブランチ**: `fix/11-altgr-clipboard-chord`

## 1. 不具合と原因

Windows では AltGr は Ctrl+Alt としてウィンドウに届くので、AltGr+Shift+C / V は `Ctrl+Alt+Shift+C` / `V` のキー押下になる。これがターミナルのコピー / 貼り付けの chord (`Ctrl+Shift+C` / `V`) として扱われ、選択範囲がクリップボードにコピーされたり、クリップボードの中身が貼り付けられたりする。配列がその組み合わせに文字を割り当てている場合、その文字を打ちたかった利用者にとっては誤動作になる。

再現 (テスト内): Windows 方式の `InputRouter` に 2 行を選択した状態で `VK_C` を `MOD_CTRL | MOD_ALT | MOD_SHIFT` で送ると、クリップボードが選択内容に置き換わる。`VK_V` を同じ修飾子で送ると、クリップボードの中身がシェルに送られる。

根本原因: `crates/noriba-gui/src/shortcut.rs` の `clipboard_mods_match` は Windows 方式で `mods.ctrl && mods.shift` だけを見ていて Alt を除外していない。そのため `is_copy_chord` / `is_paste_chord` が Ctrl+Alt+Shift+C / V にも一致し、`InputRouter::route_key` (`crates/noriba-gui/src/app/input/router.rs`) がクリップボード操作を実行する。macOS 方式 (`Cmd` 単独、`!mods.alt` を含む) にはこの問題はない。

## 2. ゴールと非ゴール

ゴール:
- Windows 方式で、Alt を伴う `Ctrl+Shift+C` / `V` (AltGr+Shift+C / V を含む) がコピー / 貼り付けの chord に一致しない。
- `Ctrl+Shift+C` / `V` (Alt なし) は今まで通りコピー / 貼り付けになる。

非ゴール:
- chord に一致しなくなった Ctrl+Alt+Shift+C / V のキーがその後どう処理されるか (エンコードされてシェルに送られるか、`WM_CHAR` の文字が入力されるか) は、ほかの AltGr の組み合わせと同じ既存の経路に任せ、変えない。
- macOS 方式の chord、メニューのショートカット表示、ほかのショートカットは変えない。

## 3. 直し方

採用: `clipboard_mods_match` の Windows の腕を `mods.ctrl && mods.shift && !mods.alt` にする (Issue が示した直し方、macOS 方式と同じ考え方)。関数の doc comment の「(Alt not inspected, as before mac.4)」を、Alt を伴う組み合わせは一致しないという説明に直す。

`is_copy_chord` / `is_paste_chord` を使うほかの呼び出し元 (`viewer/keys.rs` のビューア側の chord 判定、`app/menu.rs` のテスト) も同じ関数を通るので、ビューアでも AltGr+Shift+C / V は noriba の chord として扱われなくなる。これは同じ不具合の別の現れなので、合わせて直るのが正しい。

検討して捨てた直し方: `InputRouter` 側で AltGr を判定して chord の前に除外する案。chord の定義が 2 か所に分かれ、ビューア側の判定が直らないので捨てた。

## 4. セキュリティ影響度判定

`Security Review: Not Required`。キーの修飾子の比較に 1 条件を足すだけで、入力の解析、IPC、ファイル、ネットワーク、権限に関わる経路を変えない。`.agents/rules/process.md` の Security Review Focus に挙がる subsystem に触れない。

## 5. 検証

- 失敗するテスト: `crates/noriba-gui/tests/mouse_clipboard_router.rs` の `altgr_shift_c_does_not_copy_on_windows` と `altgr_shift_v_does_not_paste_on_windows` (後者は同じ fixture で `Ctrl+Shift+V` が貼り付けることも確かめる)。直す前の出力:

  ```
  test altgr_shift_v_does_not_paste_on_windows ... FAILED
  test altgr_shift_c_does_not_copy_on_windows ... FAILED
  panicked at crates\noriba-gui\tests\mouse_clipboard_router.rs:236:5:
  AltGr+Shift+V must not paste, sent "pasted"
  panicked at crates\noriba-gui\tests\mouse_clipboard_router.rs:220:5:
  assertion `left == right` failed: AltGr+Shift+C must not copy
    left: Some("alpha\nbeta")
   right: Some("keep")
  ```

- 既存の単体テスト `shortcut.rs` の `clipboard_chords_follow_the_scheme` は Windows で Ctrl+Alt+Shift+V が貼り付けの chord になることを確かめている (mac.4 以前の挙動の記録)。これを「一致しない」に反転し、コピーの側も同じく確かめる。
- QA マニフェスト: `docs/qa/mouse-clipboard.toml` に新しいテストを証拠とする行 `CLIP-039` を足す (`CLIP-038` は未マージの PR #329 が使っているので避ける)。
- テストは Windows 方式を引数で選ぶので両 OS で走る。この機械 (Windows) で全検証、macOS は peer に依頼する。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| 既存の単体テストの「Ctrl+Alt+Shift+V は貼り付け」の主張を反転する | Issue がこの挙動を不具合と述べ、直し方 (`!alt`) まで示している。旧テストは mac.4 以前の挙動をそのまま記録したもの | AltGr を使わない利用者が Ctrl+Alt+Shift+V で貼り付けていた場合、それが効かなくなる (Ctrl+Shift+V は引き続き効く) |
| QA の id を `CLIP-039` にする | `CLIP-038` は未マージの PR #329 が使っており、両方マージされたときの衝突を避ける | id が 1 つ飛ぶだけ |
| 新しいテストを単体テストではなく `mouse_clipboard_router.rs` の router 経由の 2 本 (コピー / 貼り付け) にする | Issue が述べる現象 (コピー / 貼り付けが動く) をそのまま確かめられる | なし (単体テストの反転も合わせて行う) |
