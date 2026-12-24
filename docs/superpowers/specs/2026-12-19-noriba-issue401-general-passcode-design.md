# 設計仕様書: General プロジェクトにもパスコードを設定できるようにする (名前は固定のまま)

- **Issue**: [#401: UI: let the General project set a passcode while keeping its name fixed](https://github.com/tablyrocks/noriba/issues/401)
- **ステータス**: 取りやめ（2026-12-19、Issue #401 は Not planned で close）
- **日付**: 2026-12-19
- **作成者**: Claude (Opus 5.5) & Yoichiro
- **対象エリア**: area:ui, area:messaging
- **ブランチ**: `feature/issue-401-general-passcode`

> **取りやめの理由（2026-12-19）**: General は他の PC につながらない安全なプロジェクトとして残す（パスコードなし、メッセージングもリモート表示もなし）。どの noriba の General も同じ名前なので mDNS の project tag も同じになり、共有 LAN では無関係な利用者の General どうしが接続を試みて認証に失敗し、OS の通知とサイドバーの警告マークを出し、互いの受信側の推測回数の上限を使ってしまう（ADR 0038 の残るリスク）。メッセージングには固有の名前を付けたプロジェクトを使う。以下の本文は検討時点のドラフトのまま残す。

## 1. 背景と課題

既定のプロジェクト「General」(`Project::is_default`) では、PC をまたぐメッセージングが使えない。パスコードは「Edit project」画面 (`ModalForm::RenameProject`) にしか入力欄がなく、General ではこの画面が開かないからである。

画面が開かないのは、v0.3.3 の手動 QA (finding S1) で「General は名前を変えられないようにする」と決めたためである (`docs/superpowers/specs/2026-09-16-noriba-v0.3.3-project-crud-design.md` 510〜512 行)。当時この画面は名前を変えるだけの画面だったので、名前の変更を止めることと画面を開かないことは同じ意味だった。その後、パスコード (v0.5.4)、「Other PCs」の一覧 (#375) が同じ画面に加わったが、General で開かない扱いはそのまま残った。**General にパスコードを付けないと決めた記録はどこにもない**。

いま General で画面を開かないようにしている箇所は 4 つある。

| 箇所 | 内容 |
|---|---|
| `noriba-gallery` `widgets/project_header.rs` `rename_button` / `delete_button` / `name_rect` | `is_default` なら編集・削除ボタンを出さず、ボタン 2 つ分の幅も空けない |
| `noriba-gui` `app/widget_dispatch.rs` `WidgetAction::EditProject` | `is_default` なら何もしない |
| `noriba-gui` `app/menu.rs` `menu_item_enabled` | `RenameActiveProject` (メニュー表示は「Edit Project」) と `DeleteActiveProject` を、General がアクティブなら無効にする |
| `noriba-gui` `state/app_state.rs` `AppState::rename_project` | `is_default` なら `Err` を返す |

画面を開く入口 (鉛筆ボタン、メニュー「Edit Project」、そのショートカット、サイドバーの注意マーク) は、すべて `WidgetAction::EditProject` を通る。

メッセージングの側には General を特別に扱うコードはない。鍵は `MasterKey::derive(project_name, passcode)` (`messaging/host.rs`) で作られ、General はどの PC でも名前が「General」なので、同じパスコードを付ければ PC をまたいでつながる。

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール

1. General でも「Edit project」画面を開ける。入口は他のプロジェクトと同じ (ヘッダーの鉛筆ボタン、メニュー「Edit Project」とそのショートカット、サイドバーの注意マーク)。
2. General の画面では、名前欄を読み取り専用にする。欄の中の右端に、控えめな色で `Name can't be changed` と出す。
3. パスコード欄、Generate ボタン、「Other PCs」の一覧は、他のプロジェクトとまったく同じに使える。
4. General の名前は今までどおり変えられない。画面の側で止めるだけでなく、`AppState::rename_project` も今までどおり断る (二重の守り)。
5. General は今までどおり削除できない (削除ボタンは出さず、メニュー「Delete Project」も無効のまま)。

### 非ゴール

- General の名前を変えられるようにすること。
- 新しいプロジェクトの作成画面 (New project) を変えること。
- 「Edit project」画面の配置 (欄やボタンの位置、画面の大きさ) を変えること。General も他のプロジェクトと同じ配置で描く。
- メッセージングの鍵、パスコードの保存先、パスコードの決まり (10 文字以上など) を変えること。
- `noriba-cli` からパスコードを設定できるようにすること (invariants「Master Key & Passcode Security」により、CLI はパスコードに触れない)。

## 3. アーキテクチャとアプローチ検討 (2-3案の比較と推奨案)

### 案 A: 読み取り専用の名前欄 (採用)

今の「Edit project」画面をそのまま General でも開き、名前欄だけを読み取り専用にする。`noriba-gallery` の `TextField` に「読み取り専用」の状態を足し、その状態では入力・削除・貼り付け・切り取り・IME の確定を受け付けない。画面の側でも、Tab の順番から名前欄を外し、最初のフォーカスをパスコード欄に置き、名前欄のクリックでフォーカスを移さない。

- 良い点: 画面の形が他のプロジェクトと同じ。名前を変えない守りが、欄 (`TextField`)、画面 (`Modal`)、状態 (`AppState::rename_project`) の 3 段になる。
- 悪い点: `TextField` という共通の部品に状態が 1 つ増える。

### 案 B: 名前欄の代わりに文字だけ

General のときは名前欄を消し、「General」を普通の文字として描く。

- 良い点: 編集できないことが一目でわかる。
- 悪い点: General だけ配置とクリック判定の計算が分かれる (`name_entry_view`、描画、hit test のそれぞれに分岐が入る)。案 A より変更が広い。
- 不採用の理由: 洋一郎さんの選択 (2026-12-19、案 A を選んだ)。

### 案 C: パスコード専用の画面

General 用に、パスコードと「Other PCs」の一覧だけの小さな画面 (`ModalForm` の新しい種類) を作る。

- 良い点: 今の画面に手を入れない。
- 悪い点: 同じ部品を 2 つの画面で持つことになり、今後「Edit project」に機能を足すたびに General 用の画面にも足す必要がある。「他のプロジェクトと変わらない機能を持たせる」という目的に反して、差が生まれやすい。
- 不採用の理由: 洋一郎さんの選択 (2026-12-19、案 A を選んだ)。

### 「名前は変えられない」の説明の位置

| 案 | 内容 | 判断 |
|---|---|---|
| 欄の中の右端 | 読み取り専用の名前欄の中、右寄せで `Name can't be changed` | **採用** (2026-12-19、洋一郎さんの選択)。名前のすぐ横で伝わり、配置は変わらない |
| 名前欄の下に 1 行足す | General のときだけ画面を 1 行分高くする | 不採用。名前欄とパスコード欄の間は 8 DIP しかなく、General だけパスコード欄や一覧の位置がずれ、配置とクリック判定に分岐が増える |
| 「Other PCs」見出しの右 | 名前が重なったときの警告の行 (`error_rect`) に出す | 不採用。名前欄から遠く、パスコードのエラーが出ると消える |

## 4. セキュリティ影響度判定 (Security Impact Assessment)

**Security Review: Required (Areas: Messaging — 既定プロジェクトのパスコードと鍵)**

この変更自体は暗号、IPC、PTY、WebView、パスに触れない。ただし、これまでメッセージングに参加できなかった General が参加できるようになるので、メッセージングの守りが General でも成り立つかを確かめる。

| 観点 | 判定 |
|---|---|
| 鍵の作り方 | 変えない。General も `MasterKey::derive("General", passcode)` で作る。名前とパスコードは今までどおり `normalize_secret_input` を通る |
| パスコードの保存 | 変えない。General の id (UUID) で OS の資格情報ストアに保存される (`noriba/passcode/<uuid>`、ADR 0026)。保存は `App::save_passcode` を通る |
| パスコードの決まり | 変えない。10 文字以上、よくあるものでない、プロジェクト名を含まない (`passcode_policy::check`)。General では「general」を含むパスコードが断られる |
| CLI と IPC | 変えない。パスコードや名前を設定する IPC も CLI もない |
| 名前が全員同じであること | 下記 |

**名前が全員同じであること (鍵)**: Argon2id の salt は `"noriba-master-key/v1/" + プロジェクト名` (`noriba-messaging` `crypto.rs` `KDF_SALT_PREFIX`) なので、すべての noriba の General が同じ salt を使う。salt が同じだと、事前に計算した辞書を全員に使い回せる。ただし ADR 0038 の CPace ハンドシェイクでは、通信を盗み見てもオフラインで辞書攻撃はできず、推測は 1 回の接続で 1 回だけで、推測の回数 (budget) で抑えられる。マスター鍵がプロセスの外に出ることもない。「work」「dev」のような、よくある名前のプロジェクトも今すでに同じ条件にある。したがって General だけの新しい弱点にはならないと判断する。

同じパスコードを付けた General 同士は、PC をまたいでつながる。これは他のプロジェクトと同じ仕組みであり、パスコードの決まりによって偶然の一致は起きにくい。

**レビューで確かめること**:

1. General の画面から保存したパスコードが、他のプロジェクトと同じ経路 (`App::save_passcode`) だけを通ること。
2. 名前欄が読み取り専用のとき、キー入力、貼り付け、切り取り、IME の確定、クリックのどれでも名前が変わらないこと。`AppState::rename_project` は General の名前の変更を今までどおり断ること。
3. 最初のフォーカスがパスコード欄なので、画面が開いた時点で IME がオフになること (invariants「Masked Field IME」、#354)。

## 5. 詳細設計 (データ構造、モジュール分割、Win/Mac プラットフォーム固有設計)

### 5.1 `noriba-gallery`: `TextField` の読み取り専用 (`primitives/text_field/mod.rs`)

- `TextField` に `read_only: bool` (既定 `false`) と、読み取り専用のときに欄の右端に出す文 `read_only_note: String` (既定は空) を足す。
- `read_only` のとき、`insert_char` / `delete_backward` / `delete_forward` / `cut` / `paste` / `on_composition_update` / `on_composition_commit` は何もしない。`cut` は `None` を返す。`move_cursor` / `select_all` / `copy` は今までどおり動く。
- **この守りが名前を守る本体である。** 画面の `Modal::text_field_mut` / `text_field` は、ordinal 1 (パスコード欄) 以外のすべての ordinal で名前欄を返す (`state/modal/mod.rs`)。フォーカスが Save / Cancel / Generate / 一覧にあるとき IME はオンなので、IME の途中経過と確定 (`app/input/remote_input_ime.rs` の `focused_text_field`、macOS の `marked_text` の経路) は名前欄に届く。画面の側でフォーカスを外すだけでは名前を守れない。
- 描画: `read_only` のとき、フォーカスがあっても強調の枠を描かず、背景を控えめな色、文字を `on_surface_variant` で描く。`read_only_note` が空でなければ、欄の中の右端に右寄せで、`on_surface_variant` の小さな文字で描き、名前の文字はその手前で切る。
- `TextField` の構造体リテラルは `noriba-gui` `widget_tree/draw/modal.rs` `draw_modal_text_field` の 1 か所だけである。ここに 2 つの欄を足す。
- `primitives/text_field/mod.rs` は 707 行なので、1,000 行を超えない範囲で収める。描画の追加が大きくなるときは、描画を別のファイルに分ける。

### 5.2 `noriba-gallery`: プロジェクトのヘッダー (`widgets/project_header.rs`)

- `is_default` のとき、編集ボタン (`rename_button`) を出し、削除ボタン (`delete_button`) は出さない。
- `name_rect` が空ける幅は、`is_default` ならボタン 1 つ分、それ以外は今までどおり 2 つ分にする。編集ボタンの位置は今までどおり名前のすぐ右 (slot 0)。
- フラグの意味は「削除できず、名前を変えられない」になる。`with_default_flag` の説明文もそれに合わせる。

### 5.3 `noriba-gui`: 「Edit project」画面 (`state/modal/`)

- `ModalForm::RenameProject` に `name_locked: bool` を足す。`Modal::rename_project` は 12 ファイルの 21 か所から呼ばれているので、引数は増やさず、`Modal::rename_project(...).with_name_locked()` のような後付けのメソッドで設定する (`WidgetAction::EditProject` で `project.is_default` のときに付ける)。
- `name_locked` のとき:
  - 名前欄の `TextField` を `read_only = true`、`read_only_note = "Name can't be changed"` にし、選択 (`selection`) は付けない。
  - 最初のフォーカスはパスコード欄にする。`focused_ordinal = 1` に加えて、今は `RenameProject` で `WidgetId::ModalTextField` に固定されている `Modal::initial_focus` を、`name_locked` なら `WidgetId::ModalPasscodeField` を返すように変える。`Modal::wants_ime_off` は今のまま (`focused_ordinal == 1` で `true`) で、`push_modal` が `sync_ime_off` を呼ぶので、開いた時点で IME がオフになる。
  - Tab / Shift+Tab (`step_project_focus`) は名前欄 (ordinal 0) を飛ばす。空の一覧を飛ばしている同じループの中で飛ばす。
  - 名前欄のクリック (`WidgetAction::ModalFocusTextField`) では何もしない。この action はブラウザーの prompt の入力欄と共用なので、`RenameProject` で `name_locked` のときだけ止め、prompt の経路は変えない。クリック判定の領域は今までどおり登録し、クリックがその下へ抜けないようにする。
  - `TextFieldView` に `read_only` と `read_only_note` を足して、描画に渡す。`TextFieldView` のリテラルは 6 か所 (`name_entry_view.rs` に 2、`browser.rs` に 1、`view_build.rs` に 3) あり、名前欄のもの以外は `read_only = false` を渡す。`draw_modal_text_field` は自分で `FocusRing` を描くので、`read_only` なら描かない。
- Save の判定 (`primary_enabled`) と名前の重なりの警告は変えない。General と名前が重なるプロジェクトが古い版で作られていた場合、今までどおり Save は無効で、`OWN_NAME_COLLIDES` (「どちらかの名前を変えるまでメッセージングは止まる」) が出る。General の名前は変えられないので、もう一方の名前を変えることになる。この文は今のままで正しい。
- `state/modal/mod.rs` は 944 行なので、追加は `project_crud.rs` と `project_peers.rs` (または新しいファイル) に置き、`mod.rs` はほとんど増やさない。

### 5.4 `noriba-gui`: 入口と確定 (`app/`)

- `WidgetAction::EditProject` (`widget_dispatch.rs`): `is_default` で断る分岐をなくし、`name_locked` を渡して画面を開く。`WidgetAction::DeleteProject` の分岐は残す。
- `menu_item_enabled` (`menu.rs`): `RenameActiveProject` はアクティブなプロジェクトがあれば有効にする。`DeleteActiveProject` は今までどおり General なら無効。
- 確定 (`modal_ops.rs` の `ModalForm::RenameProject`): 今のコードは `AppState::rename_project` の結果を `let _` で捨てているので、変更しなくても General のパスコードは保存される。そのうえで、意図をはっきりさせるため、名前が変わったときだけ `AppState::rename_project` を呼ぶように直す (必須ではない補強)。パスコードの扱い (#332 D2 の判定、`save_passcode`) は変えない。名前が変わらずパスコードも変わらないときは、今までどおり何もせずに閉じる。
- `AppState::rename_project` は変えない (General の名前の変更を `Err` で断る)。

### 5.5 Windows と macOS

OS ごとの違いはない。画面の組み立て、描画、クリック判定、メニューの有効・無効は両 OS で同じコード (`noriba-gui` の共通部分と `noriba-gallery`) を使う。IME のオフは #354 の仕組み (Windows `ImmAssociateContextEx`、macOS `allowedInputSourceLocales`) がそのまま効く。`cargo check-win` と `cargo check-mac` の両方で確かめる。

## 6. 検証戦略 (テスト方針、noriba-gallery 先行検証、QA マニフェスト)

### 6.1 noriba-gallery 先行検証

- `TextField` のテスト (`primitives/text_field/tests.rs`): `read_only` のとき、`insert_char` / `delete_backward` / `delete_forward` / `paste` / `cut` / IME の確定で文字が変わらないこと。`read_only` でなければ今までどおり。
- `ProjectHeader` のテスト: `is_default` で編集ボタンがあり削除ボタンがないこと、名前の幅がボタン 1 つ分だけ空くこと。
- ショーケース: `viewer/modal_sections/edit_project.rs` に「Edit project — General (#401, name can't be changed)」の見本を足す。名前欄が読み取り専用で右端に説明があり、パスコード欄にフォーカスがある姿。`EDIT_PROJECT_SECTION_LABELS` は「Edit project — Other PCs」で始まる 3 つであることをテスト (`section_list_contains_edit_project_other_pcs`) が求めているので、新しい見本の見出しは別の定数に置く。全体の高さを固定しているテスト (`calculate_total_height_includes_terminal_settings`) は見本の分だけ直す。ヘッダーの見本があれば、General の編集ボタンだけの姿も足す。
- 既存のテストで期待を変えるもの: `widgets/project_header.rs` の `default_project_hides_rename_and_delete` (編集ボタンは出る) と `a_default_project_reclaims_the_action_button_space_for_its_name` (空くのはボタン 1 つ分)。

### 6.2 noriba-gui のテスト

- `Modal::rename_project` で `name_locked = true`: 最初のフォーカスがパスコード欄、`wants_ime_off` が `true`、Tab と Shift+Tab で名前欄に止まらない、名前欄の `TextField` が `read_only`。
- App のテスト (General を作った App で): `WidgetAction::EditProject(general)` で画面が開くこと。名前欄のクリックでフォーカスが移らないこと。文字の入力と貼り付けで名前が変わらないこと。パスコードを入れて Save すると、名前は「General」のままパスコードが保存されること。
- メニュー: General がアクティブで「Edit Project」が有効、「Delete Project」が無効。既存のテスト `tests/menu_commands.rs::seeded_app_without_terminals_enables_only_what_has_a_target` と、Windows だけの `tests/win_menu_bar.rs::init_menu_popup_greys_what_the_app_cannot_run` の期待を変える。
- ピクセルの基準画像: テストの App はアクティブなプロジェクトが General なので (`pixel_snapshots.rs` の `scene_base`)、General のヘッダーに鉛筆ボタンが出ると、メイン画面のほとんどの場面の基準画像が変わる。両 OS で `cargo xtask qa bless` をやり直し、差がヘッダーの鉛筆ボタンだけであることを目で確かめる。
- `AppState::rename_project` が General の名前の変更を断るテスト (`modal_project_crud.rs`、`app_state.rs`) はそのまま残す。
- 全体: `cargo test --workspace`、`cargo check-win`、`cargo check-mac`、`cargo fmt --all --check`。

### 6.3 QA マニフェスト

`noriba-qa-manifest` の段で登録する。候補:

- `docs/qa/modal-window.toml` (または同じ種類の項目がある manifest): General の「Edit project」画面 (読み取り専用の名前、説明、最初のフォーカス、Tab、クリック、パスコードの保存)。
- `docs/qa/sidebar.toml`: General のヘッダーに編集ボタンがあり削除ボタンがないこと。
- `docs/qa/menu-dnd.toml` MENU-003 と `docs/qa/windows-events.toml` 188〜193 行の項目: 「General project」で灰色になる項目の意味が変わる (Edit は有効、Delete は無効) ので、題名とテストの一覧を直す。

### 6.4 ドキュメント

`noriba-doc-sync` の段で直す。`docs/guide/{en,ja}/messaging.md` の「Give the project a passcode」に、General でもパスコードを付けられること、General の名前は変えられないこと、General のパスコードには「general」を含められないことを書く。`.agents/rules/invariants.md` に、既定のプロジェクトの扱い (名前は固定、削除できない、Edit project は名前欄を読み取り専用にして開く) を 1 行足す。

## 7. ADR の要否 (要る決定と ADR 番号、または「なし」と理由)

**要る: ADR 0045** (取りやめのため、この ADR は書いていません。0045 の番号はライセンスの ADR に使いました) — 「既定のプロジェクトも『Edit project』画面を開き、名前欄だけを読み取り専用にする (パスコードと Other PCs は他のプロジェクトと同じ)」。

理由: v0.3.3 の spec の決定「General は Edit project を開かない (名前を変えられない)」を狭める決定であり、本当に検討して退けた案 (案 B、案 C) がある。ADR は英語で、spec の承認後、PR を Ready にする前に書き、`docs/adr/README.md` の一覧に足す。General の扱いを決めた既存の ADR はない (0001〜0044 を確認) ので、「Later changes」を足す ADR はない。

## 8. レビューと承認ゲート

- [ ] 洋一郎さんによる spec のレビューと承認
- [ ] 承認後に spec をコミットし、`noriba-plan` で実装計画を書く
- [ ] Security Review: 4 章の「レビューで確かめること」を Gate 2 のレビューで確認する
