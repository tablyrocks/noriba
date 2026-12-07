# 設計仕様書: プロジェクトのダイアログのパスコード欄では IME を切る

- **Issue**: [#354: UI: IME input typed into a clicked passcode field of the project modal is dropped](https://github.com/tablyrocks/noriba/issues/354)
- **ステータス**: 承認済み (2026-12-07)
- **日付**: 2026-12-07
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:ui, area:input (Windows と macOS の両方)
- **ブランチ**: `fix/354-passcode-field-ime`

## 1. 背景と課題

洋一郎さんの報告 (2026-12-07): 「プロジェクトの設定ダイアログにて、パスコードに文字入力ができなくなってしまっています。」 再現条件は、IME が日本語モードのまま、パスコード欄を**クリック**して入力すること (洋一郎さんに確認済み)。

根本原因: パスコード欄への入り方で内部状態が 2 通りに分かれ、IME の振り分けが片方しか知らない。

| 入り方 | `AppState::focused_widget` | `Modal::focused_ordinal` | 直接入力 (`WM_CHAR` / `insertText:`) | IME |
|---|---|---|---|---|
| Tab (`Modal::focus_next`) | `ModalTextField` のまま | 1 | パスコード欄に入る | パスコード欄に入る (未確定の文字は**平文で**表示) |
| クリック (`WidgetAction::ModalFocusPasscodeField`) | `ModalPasscodeField` | 1 | パスコード欄に入る | **捨てられる** |

- 直接入力は `handle_modal_key_with` (`state/modal/mod.rs`) が `focused_ordinal` だけを見るので、どちらの入り方でも入る。
- IME は `focused_field_in` / `App::focused_text_field` (`app/input/remote_input_ime.rs`) が `focused_widget` を見て、`ModalTextField` と `RemoteInputField` しか入力先と認めない。クリック後は入力先なしになり、`on_widget_ime_composition_with_clauses` / `on_widget_ime_result` (`app/input/keyboard.rs`) が `cancel_imm32_composition()` を呼んで消す。
- この振り分けは v0.5.17 (`c43a06e8`) から同じ形で、#332 などの最近の変更が原因ではない。

もう一つの問題 (Tab の経路): マスクされたパスコード欄でも、IME の未確定の文字は `TextField::draw_composition` (`noriba-gallery`) が平文で描く。OS の変換候補ウィンドウにも平文で出る。パスコードがのぞき見で漏れる。

## 2. ゴールと非ゴール

ゴール:
- プロジェクトのダイアログ (New Project / Rename Project) のパスコード欄にフォーカスがある間は、入り方 (クリック / Tab / Shift+Tab) によらず **IME を切る**。日本語モードのままでもキーは直接入力 (ASCII) として入り、伏せ字 (•) で表示される。未確定の文字も変換候補も出ない。Win32 の `ES_PASSWORD` のエディットや macOS の `NSSecureTextField` と同じふるまい。
- フォーカスがパスコード欄を離れたら (名前の欄、ボタン、ダイアログを閉じる) IME を元に戻す。名前の欄の IME はこれまでどおり使える。
- 万一 IME のイベントが届いても、パスコード欄には入れず、平文も描かない (防御)。

非ゴール:
- macOS の Secure Event Input (`EnableSecureEventInput`、他のアプリのキー取得を防ぐ)。Windows に同等のものがなく、今回の不具合とは別の話。必要なら別 Issue にする。
- 他のテキスト欄 (ブラウザのプロンプト、ターミナルの設定、リモートの返事の欄) の IME のふるまい。マスクされた欄はパスコード欄だけ。
- `TextField` のマスクの描き方 (確定した文字の伏せ字) の変更。
- クリックと Tab で `focused_widget` が 2 通りになる状態そのものの統合 (§3 案 D を参照)。

## 3. アプローチの比較と推奨案

| 案 | 内容 | 長所 | 短所 |
|---|---|---|---|
| A | クリック後も IME をパスコード欄に流す (`focused_field_in` に `ModalPasscodeField` を足す) | 共通コードだけで小さい | 未確定の文字と変換候補にパスコードが平文で出る |
| B (**採用**) | パスコード欄にフォーカスがある間は OS の IME を切る | 平文が一切出ない。OS 標準のパスワード欄と同じ | 両 OS にプラットフォームのコードが要る |
| C | A に加えて、マスクされた欄では未確定の文字を伏せ字で描く | 共通コード + gallery で済む | OS の変換候補ウィンドウには平文が残る。かなのパスコードは別の機械で打ち直しにくい |
| D | クリック時も `focused_widget` を `ModalTextField` + ordinal 1 にして Tab と同じ状態にする | 状態が 1 通りになる | IME の平文の問題は残る。`ModalPasscodeField` のヒットテストやフォーカス枠の描画への波及を洗い直す必要がある |

洋一郎さんの選択 (2026-12-07): **B**。

## 4. セキュリティ影響度判定

`Security Review: Not Required`。`process.md` の Security Review Focus に挙がる subsystem (IPC、PTY / シェル、P2P の暗号、WebView、正規化パス) には触れない。パスコードの保存先 (#332 の金庫) や鍵の導出も変えない。

変更はパスコードの**画面上の露出を減らす**方向のものだけ。レビューで見る点を挙げておく:
- 抑止中に届いた IME のイベントが、パスコード欄にも端末 (PTY) にも流れないこと。
- 未確定の文字がパスコード欄に描かれる経路が残っていないこと。

## 5. 詳細設計

### 5.1 App 側: 「IME を切るべきか」の判定と同期

- 判定 (純粋関数、`state/modal` に置く): `Modal::wants_ime_off(&self) -> bool` = フォームが `NewProject` / `RenameProject` で、`focused_ordinal == 1`。`focused_widget` は見ない。クリックと Tab のどちらでも ordinal は 1 になるので、2 通りの状態のどちらでも真になる。
- `App` が今 OS に適用している値を `ime_off_applied: bool` に持つ。`App::sync_ime_off(&mut self)` は、望む値 (`modal_stack.last()` があり `wants_ime_off()` が真) を計算する。適用値と違うときだけ、次の 3 つを行う:
  1. 切るときは、まず `App::composition` / 欄の `ime` を空にして `cancel_imm32_composition()` を呼ぶ。
  2. `Window::set_ime_allowed(!off)` を呼ぶ。
  3. 適用値を更新する。
- 呼ぶ場所 (フォーカスが変わりうる所すべて):
  - `App::set_focused_widget` の末尾。クリック、モーダルを開く、閉じたあとのフォーカスの復元が全部ここを通る。
  - `route_key_to_modal` の `FocusNext` / `FocusPrev` の後。Tab は `focused_widget` を変えないため。
  - `App::push_modal` / `App::pop_modal` の後。ordinal 1 のまま閉じた場合に IME を戻すため。
  - 描画の前に同じ関数を一度呼ぶ (安全網)。差がなければ何もしないので安い。
- 防御: `on_widget_ime_composition_with_clauses` / `on_widget_ime_result` / `update_composition_with_clauses` / `commit_composition` は、抑止中 (望む値が真) なら何も入れずに `cancel_imm32_composition()` だけを呼ぶ。Tab 経路で今起きている、パスコード欄への未確定の文字の平文表示もこれで止まる。

### 5.2 Windows

- `platform/windows/mod.rs` の `Window::set_ime_allowed(&self, allowed: bool)`:
  - 対象は `ime_hwnd()` (表示中のネイティブモーダルウィンドウ、v0.4.19)。
  - 切るときは `ImmAssociateContextEx(hwnd, HIMC::default(), 0)` で入力コンテキストを外す。その HWND では IME が働かず、日本語モードでもキーボード配列そのままの `WM_CHAR` が届く。`ES_PASSWORD` のエディットと同じ仕組み。
  - 戻すときは `ImmAssociateContextEx(hwnd, HIMC::default(), IACE_DEFAULT)`。
- モーダルを閉じるとウィンドウは破棄される。その後の `sync_ime_off` が戻す呼び出しはメインウィンドウに当たるが、`IACE_DEFAULT` は既定の状態への再設定なので無害。
- `windows` crate の `Win32_UI_Input_Ime` feature は既にある。依存の追加はない。

### 5.3 macOS

- `platform/macos/window.rs` の `Window::set_ime_allowed(&self, allowed: bool)`:
  - 対象は `cancel_ime_composition` と同じく、表示中のシート (`top_sheet_view()`) の、なければメインビューの `inputContext()`。
  - 切るときは `discardMarkedText()` の後、`setAllowedInputSourceLocales(Some([NSAllRomanInputSourcesLocaleIdentifier]))`。`NSSecureTextField` が使う仕組みで、ローマ字の入力ソースだけが使えるようになる。
  - 戻すときは `setAllowedInputSourceLocales(None)`。
- 確認すること: 既にアクティブな入力コンテキストに設定したとき、入力ソースがすぐ切り替わるか。切り替わらないなら、設定の直後に `deactivate()` → `activate()` を呼ぶ。plan の最初のタスクで mac ロールに実機で確かめてもらう。
- 結果 (2026-12-07): 洋一郎さんが macOS の実機で IME-014 を確かめ、パスコード欄にフォーカスするとすぐ Roman 入力になった。`deactivate()` / `activate()` は足さない。
- headless のウィンドウ (テスト用) は呼ばれた値を記録するだけにして、テストから読めるようにする。
- `objc2-app-kit` 0.3.2 の既定の features に `NSTextInputContext::setAllowedInputSourceLocales` と `NSAllRomanInputSourcesLocaleIdentifier` がある。依存の追加はない。

### 5.4 ファイルの大きさ

`keyboard.rs` / `remote_input_ime.rs` / `modal_ops.rs` は 1,000 行の目安に収まる見込み。超えそうなら同期の処理を `app/input/ime_gate.rs` (新規) に分ける。

## 6. 検証戦略

- 失敗するテストを先に書く (App レベル、`app/tests/passcode_dialog.rs` か新しい `passcode_ime.rs`):
  1. クリックでパスコード欄に入ると IME が切られ (`ime_off_applied`、またはテスト用のウィンドウの記録)、名前の欄に戻ると戻る。
  2. Tab / Shift+Tab でも同じ。
  3. パスコード欄にフォーカスがあるままダイアログを閉じる (Esc / 確定) と戻る。
  4. 抑止中に IME の composition と result を送っても、パスコード欄の `text` と `ime` は変わらず、端末にも何も送られない。
  5. 抑止中でも直接入力 (`on_char`) はパスコード欄に入る。
- プラットフォームのテスト:
  - Windows (`tests_windows` 系): モーダルウィンドウで `set_ime_allowed(false)` の後 `ImmGetContext` が無効、`true` の後は有効。
  - macOS (`tests/macos_events`): シートの `inputContext().allowedInputSourceLocales()` が抑止中は `[NSAllRomanInputSourcesLocaleIdentifier]`、戻した後は `None`。
- 両 OS で `cargo check-win` / `cargo check-mac`、`cargo test --workspace`、`cargo fmt --all --check`。
- QA マニフェスト: `docs/qa/ime.toml` に自動テストの行 (上の App レベル / プラットフォームのテスト) を足す。実機の IME での目視の行も足す (ATOK の日本語モードでクリック / Tab してパスコードを打つと伏せ字で入り、変換候補が出ない。名前の欄は IME が効く)。後者は `kind = "manual"` / `reason = "real-ime"`。
- gallery の先行確認: 見た目の変更がない (伏せ字の描き方は今のまま) ので不要。

## 7. ADR の要否

候補: **ADR 0035**「マスクされたテキスト欄にフォーカスがある間は OS の IME を切る (Windows `ImmAssociateContextEx`、macOS Roman-only input sources)」。

- 当てはまる基準: OS API の採用 (`ImmAssociateContextEx` / `allowedInputSourceLocales`) と、パスコードの画面上の扱いという小さなセキュリティ上の方針。退けた案 (A / C / D) がある。
- 反論: 1 つの機能の中の選択とも言える。
- 推奨: 書く。今後マスクされた欄が増えたとき (#333 のメモのパネルなど) に従う方針になるため。英語で、spec の承認後、PR を Ready にする前に書く。

既存の ADR との矛盾: `docs/adr/` に IME やパスコード欄の扱いを決めた ADR はない。

## 8. レビューと承認ゲート

- [x] 洋一郎さんによる spec のレビューと承認 (2026-12-07)
- [x] Issue #354 の本文の Items を案 B に合わせて書き直す (2026-12-07 承認、書き直し済み)
- [x] 承認後に spec をコミットし、`noriba-plan` で実装計画を書く
