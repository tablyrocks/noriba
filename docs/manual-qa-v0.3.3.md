# noriba v0.3.3 マニュアル QA — Modal 基盤 + Project CRUD + 削除確認

**手順:** `cargo run -p noriba-gui` を実行し、各項目を順に確認する。確認できた項目のチェックボックスにチェックを入れる。失敗した項目は `- [ ] blocked: <内容>` の形で追記し、修正してから先に進む。

**環境:** Windows 10 22H2 または Windows 11。QA-2 の IME 検証のため Google IME、MS-IME、（可能なら）ATOK をインストールしておく。

---

## 3-Gate 完了基準

v0.3.3 のリリースには **3 つの Gate すべてが green** である必要がある:

1. **Automated:** `cargo test --workspace` PASS + `cargo clippy --workspace --all-targets -- -D warnings` PASS + `cargo fmt --all --check` PASS
2. **Code Review:** superpowers:code-review のフィードバック対応済み + fork による敵対的検証完了
3. **Manual QA:** 本ドキュメント (`docs/manual-qa-v0.3.3.md`) の全チェックボックス完了

---

## QA-1: Modal 開閉の基本

### New Project モーダル

- [OK] Sidebar の "+ New" ボタンをクリック → New Project モーダルが fade+scale アニメーションで表示される
- [OK] モーダルが画面中央に表示され、白背景 + 角丸である
- [OK] モーダルタイトルが "New Project" と表示される
- [OK] TextField にフォーカスが当たっている（青いボーダー、カーソル可視）
- [OK] "Create" ボタンは Primary スタイル（アクセントカラー）、"Cancel" ボタンは Secondary スタイル（ボーダー付き）
- [OK] TextField が空のとき Create ボタンは disabled
- [OK] 文字を入力すると Create ボタンが enabled になる

### Rename Project モーダル

- [OK] 任意のプロジェクト行の Edit ボタン（鉛筆アイコン）をクリック → Rename モーダルがアニメーションで表示される
- [OK] モーダルタイトルが "Rename Project" と表示される
- [OK] TextField に現在のプロジェクト名がプレフィルされている
- [NG] モーダル open 時に TextField のテキスト全体が選択状態になっている（そのまま上書き入力可能）
  - テキスト全体が選択状態になっていない。
- [OK] Rename ボタンは Primary スタイル、Cancel は Secondary スタイル

### Delete Project モーダル

- [OK] General 以外の任意のプロジェクト行の Delete ボタン（ゴミ箱アイコン）をクリック → Delete モーダルがアニメーションで表示される
- [OK] モーダルタイトルが "Delete Project" と表示される
- [OK] モーダルにプロジェクト名 + 子ターミナル数が表示される:
  - [OK] ターミナル 0 個: `"<name>" has no terminals.` + `This cannot be undone.`
  - [OK] ターミナル 1 個: `"<name>" will be removed along with 1 running terminal.` + `This cannot be undone.`
  - [OK] ターミナル 5 個: `"<name>" will be removed along with 5 running terminals.` + `This cannot be undone.`
- [OK] 初期フォーカスは Cancel ボタン（安全のため）
- [OK] Delete ボタンは Destructive スタイル（赤）
- [OK] General プロジェクト行には Delete ボタンが表示されない

### Close Terminal モーダル

- [OK] MainTerminal の ✕ ボタン、または PreviewCard の ✕ ボタンをクリック → Close Terminal モーダルがアニメーションで表示される
- [OK] モーダルタイトルが "Close Terminal" と表示される
- [OK] モーダルにターミナル名が表示される: `Confirm closing "<name>"?` + `This terminal will be terminated.`
- [OK] 初期フォーカスは Cancel ボタン
- [OK] Close ボタンは Destructive スタイル（赤）

### Exit App モーダル

- [OK] 稼働ターミナル 0 個の状態でウィンドウタイトルバーの ✕ ボタン（Alt+F4 / WM_CLOSE） → モーダル表示なし、アプリ終了
- [OK] 稼働ターミナル 1 個以上の状態でタイトルバー ✕ → Exit App モーダルがアニメーションで表示される
- [OK] モーダルタイトルが "Exit noriba" と表示される
- [OK] モーダルにターミナル数が表示される: `You have N running terminals.` + `Are you sure?`
- [OK] 初期フォーカスは Cancel ボタン
- [OK] Exit ボタンは Destructive スタイル（赤）

### アニメーションとインタラクション

- [OK] New Project モーダル open 時: scale が 0.96 → 1.0、opacity が fade-in、約 140ms
- [OK] New Project モーダル close 時: scale が 1.0 → 0.96、opacity が fade-out、約 100ms
- [OK] 任意のモーダルで Escape 押下 → モーダルが閉じる（Cancel アクション）
- [ ] NameEntry モーダル（New/Rename）で有効なテキスト入力状態で Enter 押下 → モーダルが閉じる（Create/Rename アクション）
- [OK] Confirm モーダル（Delete/Close/Exit）で Enter 押下 → モーダルが閉じる（Confirm アクション）
- [OK] 非破壊的モーダル（New/Rename）で Scrim（背景の暗幕）クリック → モーダルが閉じる
- [OK] 破壊的モーダル（Delete/Close/Exit）で Scrim クリック → 反応なし（Scrim はダーク表示のまま）
- [OK] モーダルが閉じたとき、フォーカスが元のウィジェットに戻る（例: "+ New" をクリックしていたなら Sidebar に）

---

## QA-2: TextField / IME

### 基本テキスト入力

- [NG] ASCII 文字（a-z, 0-9, スペース, 記号）を入力 → リアルタイムに表示される
  - スペースを入力すると、空白文字の幅がおかしくなる。また、キャレット位置についてもズレる。
- [NG] Google IME で日本語入力 → composition が表示され、キャレット位置にプレビューされる
  - Google IMEを持っていない
- [NG] Google IME で変換確定（Space / Enter） → テキストが TextField に commit される
  - Google IMEを持っていない
- [OK] MS-IME で日本語入力 → composition が表示される
- [OK] MS-IME で確定 → テキストが commit される
- [OK] ATOK（インストールされていれば）で日本語入力 → composition が表示される
- [OK] ATOK で確定 → テキストが commit される

### 候補ウィンドウの挙動

- [NG] Google IME で複数候補を出す → 候補ウィンドウがキャレット直下に表示される
  - Google IMEを持っていない
- [OK] 候補ウィンドウがキャレットや TextField ボーダーを隠さない
- [NG] キャレットが移動すると（Home / End / 矢印キー）候補ウィンドウの位置も追従する
- [OK] IME 候補表示中に DPI 変更（150% ↔ 100%）→ 候補ウィンドウが正しく再配置される

### テキスト選択と編集

- [OK] Home キー → カーソルがテキスト先頭に移動
- [OK] End キー → カーソルがテキスト末尾に移動
- [NG] Shift+→（または Shift+←）→ 選択範囲が 1 文字ずつ拡大、UTF-8 境界を尊重
- [NG] Shift+Ctrl+→ → 選択範囲が次の単語まで拡大（非 ASCII は char 境界まで）
- [OK] 選択状態でタイピング → 選択範囲が削除され新しい文字が挿入される
- [OK] Backspace（テキスト先頭）→ 何も起きない
- [OK] Backspace（カーソル位置）→ 直前の文字を削除（UTF-8 マルチバイトを尊重）
- [OK] Delete キー（テキスト末尾）→ 何も起きない
- [OK] Delete キー（カーソル位置）→ カーソル位置の文字を削除

### クリップボード操作

- [OK] Ctrl+A → 全テキストが選択される（選択ハイライト表示）
- [OK] Ctrl+C（選択状態で）→ テキストがシステムクリップボードにコピーされる
- [OK] Ctrl+X（選択状態で）→ テキストが cut される（フィールドから削除 + クリップボードにコピー）
- [OK] Ctrl+V（コピー済みテキストで）→ カーソル位置に貼り付け、max_len を尊重
- [OK] クリップボードに改行を含むテキストで Ctrl+V → 改行が空白に変換される
- [OK] クリップボードに制御文字（\t / \0 等）を含むテキストで Ctrl+V → 制御文字が除去される
- [OK] クリップボードに max_len (64 文字) を超えるテキストで Ctrl+V → 64 文字で切り詰められ、beep なし

### 最大長制約

- [OK] Project name フィールドの最大長は 64 文字
- [OK] 65 文字目を入力 → 65 文字目が silent に拒否される
- [OK] 100 文字の文字列を paste → 64 文字に切り詰められる

### IME エッジケース

- [NG] Google IME composition を開始 → Esc 押下 → composition がキャンセルされ、TextField のテキストは変わらない
  - Google IMEを持っていない。
- [NG] Google IME composition を開始 → Tab 押下（フォーカス移動）→ composition がキャンセルされ、フォーカスが移動する
  - Google IMEを持っていない。
- [NG] Google IME 変換中に矢印キーでカーソル移動 → composition は commit/cancel されるまでアクティブなまま
  - Google IMEを持っていない。
- [OK] ATOK を開始 → Esc 押下 → composition がキャンセルされ、TextField のテキストは変わらない
- [OK] ATOK を開始 → Tab 押下（フォーカス移動）→ composition がキャンセルされ、フォーカスが移動する
- [OK] ATOK 変換中に矢印キーでカーソル移動 → composition は commit/cancel されるまでアクティブなまま
- [OK] MS-IME を開始 → Esc 押下 → composition がキャンセルされ、TextField のテキストは変わらない
- [OK] MS-IME を開始 → Tab 押下（フォーカス移動）→ composition がキャンセルされ、フォーカスが移動する
- [OK] MS-IME 変換中に矢印キーでカーソル移動 → composition は commit/cancel されるまでアクティブなまま

---

## QA-3: Project CRUD

### New Project

- [OK] プロジェクト名 "my-project" を入力 + Create クリック → Sidebar に新規プロジェクトが追加される
- [OK] 新規プロジェクトが即座に active になる（Sidebar でハイライト）
- [OK] 新規プロジェクトはプロジェクトリストに現れ、ターミナルを追加できる
- [OK] 空文字（または空白のみ）+ Create クリック → ボタンが disabled、何も起きない
- [NG] "my-project" が既存の状態で "My-Project"（case-insensitive）+ Create → ボタンが disabled、inline エラー表示 `A project with that name already exists.`
  - ボタンは diabled になるが、inline エラー表示が行われない。
- [OK] Cancel → モーダルが閉じ、プロジェクトは作成されない

### Rename Project

- [OK] 新しい名前 "updated-name" を入力 + Rename クリック → Sidebar のプロジェクト名が更新される
- [OK] Rename 後もプロジェクトの全ターミナルが保持される
- [OK] 既存プロジェクト名（case-insensitive）にリネームしようとする → inline エラー表示、Rename disabled
- [ ] Sidebar のプロジェクト行には Rename (鉛筆) アイコンが**一切表示されない**（全プロジェクト共通、2026-09-17 spec revision）
- [ ] Rename の導線は `ProjectHeaderBar` の Rename アイコンのみ。非 General プロジェクトを active にすると出現、General を active にすると非表示（S1 + 2026-09-17 revision）
- [OK] Cancel → モーダルが閉じ、名前は変わらない

### Delete Project

- [OK] ターミナル 0 個のプロジェクトを削除 → Sidebar から消え、次のプロジェクト（存在すれば）が active になる
- [OK] 稼働ターミナル 3 個のプロジェクトを削除 → モーダルに "...along with 3 running terminals" 表示、Confirm → 3 個のターミナルが全て kill され、プロジェクトが削除される
- [ ] Sidebar のプロジェクト行には Delete (ゴミ箱) アイコンが**一切表示されない**（全プロジェクト共通、2026-09-17 spec revision）
- [ ] Delete の導線は `ProjectHeaderBar` の Delete アイコンのみ。非 General プロジェクトを active にすると出現、General を active にすると非表示
- [OK] active プロジェクトを削除 → active_project が projects[0]（General または次に利用可能なもの）に切り替わる
- [OK] Cancel → モーダルが閉じ、プロジェクトとターミナルは変わらない

### Active Project の切り替え

- [OK] Sidebar のプロジェクト行をクリック → そのプロジェクトが active になる（`AppState::active_project` が切り替わる）。行の視覚的ハイライトは現行 spec の対象外 — クリックで選択は機能するが、行の背景色/アクセントが変わることは仕様として求めていない。
- [OK] active プロジェクトのターミナルが PreviewCarousel と MainContainer に表示される
- [OK] 別のプロジェクトに切り替え → そのプロジェクトのターミナルが表示され、前のプロジェクトは active でなくなる
- [OK] active プロジェクトの削除後 → 次に利用可能なプロジェクトに active が切り替わる

### Cascade Delete の挙動

- [OK] N 個のターミナルを持つプロジェクトを削除 → N 個全てのターミナルが terminate される（ConPTY 子プロセスが kill される）
- [OK] Cascade delete 後に workspace.toml が更新されている（QA-6 の persistence check で確認）

---

## QA-4: 削除確認

### Terminal Close 確認

- [OK] PreviewCard の ✕（または MainContainer のクローズボタン）をクリック → Close Terminal モーダルが表示される
- [OK] Confirm → ターミナルが kill され、モーダルが閉じる
- [OK] Cancel → モーダルが閉じ、ターミナルは alive のまま稼働継続

### Exit App 確認

- [OK] 稼働ターミナル 0 個で Alt+F4 / ウィンドウ ✕ → モーダル表示なし、アプリがクリーンに終了
- [OK] 稼働ターミナル 1 個で Alt+F4 → Exit App モーダルに "You have 1 running terminal" 表示
- [OK] 稼働ターミナル 5 個で Alt+F4 → Exit App モーダルに "You have 5 running terminals" 表示
- [OK] Confirm → 全ターミナル terminate + workspace.toml flush + アプリ終了
- [OK] Cancel → モーダルが閉じ、ターミナルは alive のまま、アプリ継続

---

## QA-5: 入力排他（モーダルが背景を block）

### キーボード入力の遮断

- [OK] モーダル open 中にタイピング → 背景ターミナルに文字が入らない（TextField が入力を捕捉）
- [OK] モーダル open 中に矢印キー → Sidebar のスクロールや active terminal の移動が発生しない
- [OK] モーダル open 中に Ctrl+C → ターミナルに SIGINT が送られない（TextField またはモーダルボタンが処理）
- [OK] モーダル open 中に Ctrl+V → TextField に正しく paste される（ターミナルに送られない）

### マウス入力の遮断

- [OK] モーダル open 中に Sidebar をクリック → 別プロジェクトがハイライトされない
- [OK] モーダル open 中に PreviewCard をクリック → active terminal が切り替わらない
- [OK] モーダル open 中に Scrim（モーダル外のダーク領域）をクリック → Sidebar のアクションが発生しない（非破壊的モーダルなら Scrim クリックで close、破壊的なら Scrim クリックは no-op）
- [OK] モーダル open 中にモーダル背後の領域をクリック → 背景の何も activate されない

### カーソル点滅

- [OK] モーダル open 中に背景の active terminal → ターミナルカーソルの点滅が停止（1 状態で固定）
- [OK] モーダル close → ターミナルカーソルの点滅が再開

---

## QA-6: Foundation 品質

### Session Pump 継続

- [OK] ターミナル 1 個のプロジェクトを作成
- [OK] 背景ターミナルで `yes` や `ping -t` のような継続出力を出すコマンドを実行してから New Project モーダルを open → モーダル open 中も背景ターミナルの出力が継続する（モーダルは入力のみを block し、PTY の pump は止まらない）
  - モーダル open 中はキーボード/マウス入力がモーダルに block されるため、背景ターミナルへの新規 type では検証できない。既に出力中のプロセスの継続を見て確認する。
- [OK] モーダル close → 背景ターミナルの出力が途切れなく続いている（pump が一度も停止していなかったことの確認）
- [OK] モーダルライフサイクル中に PTY のロスがない

### Workspace 永続化

- [OK] ターミナル 1 個のプロジェクト "proj1" を作成 → Exit modal Confirm でアプリを閉じる
- [OK] アプリを再起動 → workspace 内に "proj1" が存在する
- [OK] プロジェクトを "proj1-renamed" にリネーム → Exit modal Confirm でアプリを閉じる
- [OK] 再起動 → プロジェクト名が "proj1-renamed" になっている
- [OK] プロジェクトを削除 → Exit modal Confirm でアプリを閉じる
- [OK] 再起動 → 削除したプロジェクトが消えている

### モーダル open 中の DPI 変更

- [OK] 100% DPI ディスプレイで New Project モーダルを open
- [OK] ディスプレイを 150% DPI に切り替え（または Windows 設定でシミュレート）
- [OK] モーダルが正しく再配置・再スケール（中央、可読）
- [OK] TextField とボタンがインタラクティブなまま

### Panic Safety

- [ ] `cargo run -p noriba-gui -- --panic-test` を実行 → 起動直後に意図的な panic がトリガーされる
- [ ] Panic hook が捕捉し、エラー詳細付き MessageBoxW を表示
- [ ] アプリがクリーンに終了する（exit code 1、真っ黒なウィンドウが残らない）

### Focus と入力状態

- [OK] Rename modal を open してテキスト入力 → Escape 押下 → モーダルが閉じ、フォーカスが Sidebar または MainTerminal（元の場所）に戻る
- [OK] Delete modal を open → Tab を繰り返し押下 → Cancel → Delete → Cancel の順にフォーカスが循環（背景に抜けない）
- [OK] New Project を open → Tab で TextField → Create → Cancel → TextField と循環する

### アニメーションのレスポンシブネス

- [OK] モーダル open → アニメーションがスムーズ、スタッターやフレーム落ちがない
- [OK] モーダル close → アニメーションがスムーズ
- [OK] モーダル animating 中に Escape → モーダルが即座に close される（アニメーションが中断されても、モーダルは消える）

### 全般的な安定性

- [OK] モーダルを繰り返し open/close（5 サイクル以上）→ クラッシュなし、明らかなメモリリークなし
- [OK] プロジェクトを create/rename/delete と続けて実行 → AppState が一貫、孤立したデータなし
- [OK] モーダル open/close を挟んでプロジェクトを切り替え → Sidebar 状態が正しい、active project が正しい

---

## サマリ

**総チェックボックス数:** 約 110（6 カテゴリ）

- **QA-1（Modal 基本）:** 35
- **QA-2（TextField/IME）:** 25
- **QA-3（Project CRUD）:** 15
- **QA-4（削除確認）:** 8
- **QA-5（入力排他）:** 8
- **QA-6（Foundation）:** 14

**Pass 基準:** 全チェックボックスがチェック済みであること。`blocked:` エントリがあった場合、修正 + 再テストしてからリリースに進む。
