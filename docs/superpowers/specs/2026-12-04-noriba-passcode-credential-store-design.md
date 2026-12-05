# 設計仕様書: プロジェクトのパスコードを OS の金庫に保存する

- **Issue**: #332: Messaging: keep project passcodes in the OS credential store instead of workspace.toml
- **ステータス**: 承認済み (2026-12-04)
- **日付**: 2026-12-04
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:messaging, security, os:windows, os:macos
- **前提の調査**: `docs/superpowers/spikes/2026-12-04-keychain-prompt-spike.md` (W1, M1〜M10)

## 1. 背景と課題

プロジェクトのパスコード (v0.5.4) は、メッセージングの鍵 (`MasterKey::derive(project_name, passcode)`, Argon2id) の元です。今は `workspace.toml` に平文で書かれています (`PersistedProject.passcode`)。ガイドにも「The passcode is stored in plain text」と注意書きがあります。

- `workspace.toml` をバックアップしたり、別の PC にコピーしたり、画面共有で開いたりすると、パスコードもいっしょに漏れます。
- このあと作るメモのパネル (#333) は、メモの内容をこのパスコードから作った鍵で暗号化します。パスコードが平文のファイルの横にあると、暗号化の意味がなくなります。#332 は #333 / #334 の前提です。

## 2. ゴールと非ゴール

### ゴール

1. パスコードを Windows では資格情報マネージャーに、macOS ではログインキーチェーンに保存する。`workspace.toml` にはパスコードを書かない。
2. 既存の `workspace.toml` の平文のパスコードは、起動時に自動で金庫へ移す。移せなかったら平文のまま残して知らせ、次の起動でやり直す。
3. macOS で金庫を読むときのダイアログは、起動 1 回につき最大 1 回 (1 回の読み取りで 2 回出ることはある、調査 M2 / M3)。
4. 金庫の読み取りで UI スレッドを止めない。macOS では人がダイアログに答えるまで読み取りが止まるため (調査で最大 12 分)。
5. 読み取りが拒否されたり失敗したりしたら、そのプロジェクトのメッセージングを止めて、理由を伝える。平文には戻さない。
6. 自動テストは本物の金庫に触らない。

### 非ゴール

- 同じユーザーで動く別のプロセスからパスコードを守ること。Windows の資格情報マネージャーは、同じユーザーのどのプロセスからも読めます。macOS でも、ユーザーが「常に許可」したアプリからは読めます。守るのは「ファイルのコピーや共有で漏れない」ところまでです。
- メモリ上のパスコードの消去 (zeroize)。今と同じく `String` で持ちます。
- Developer ID での署名と公証 (notarization)。後続の Issue として起票を提案します (§5.10)。
- macOS のデータ保護キーチェーン。entitlement が要り (調査 M5: -34018)、`xtask bundle` は entitlement を付けない決まりです (invariants §15)。
- 開発用に金庫を飛ばす仕組み (平文の経路を残さないため。§5.9 参照)。

## 3. アーキテクチャとアプローチ検討

| | **案 1: OS の API を直接呼ぶ (採用)** | 案 2: `keyring` クレート | 案 3: 金庫には鍵だけ、パスコードは暗号化ファイル |
|---|---|---|---|
| 中身 | Windows: `windows` =0.62.2 の `CredWriteW` / `CredReadW` / `CredDeleteW`。macOS: `objc2-security` 0.3.2 の `SecItemAdd` / `SecItemCopyMatching` / `SecItemUpdate` / `SecItemDelete` | 両 OS を 1 つの API で扱う | 金庫には 32 バイトの鍵 1 つ。パスコードの表はその鍵で暗号化してファイルに置く |
| macOS のダイアログ | 全プロジェクトを 1 項目にまとめ、起動 1 回につき 1 回 | 1 エントリ = 1 項目なので、まとめるなら自前の工夫が要る | 1 回 |
| 依存 | 増えない (`objc2-security` は Cargo.lock に既にある) | 増える。`windows` / `security-framework` の版がずれる心配 | 増えない |
| エラーの区別 | -128 (拒否) / -25300 (未登録) などを自分で区別できる | クレートのエラー型に丸められる | 案 1 と同じ |
| 複雑さ | 中 | 小 | 大 (ファイルと金庫の 2 つを整合させる) |

**採用は案 1**。理由:
- noriba はほかの部分も `windows` と objc2 を直接使っています。
- 調査で大事だとわかった 2 点、「-128 を拒否として扱う」「macOS では 1 項目にまとめる」を自分で制御できます。
- 案 3 も結局は金庫から鍵を取り出すので、守りの強さは案 1 と変わりません。ファイルが 1 つ増える分、壊れ方が増えるだけです。

## 4. セキュリティ影響度判定

`Security Review: Required (Areas: messaging の鍵の元となる秘密の保存と寿命、OS の資格情報ストア、workspace.toml の移行)`

監査の観点:

1. 移行が終わったプロジェクトの `workspace.toml` (および一時ファイル) に、パスコードが一切残らないこと。
2. 平文に戻る経路が、「移行が失敗したので元の toml にそのまま残す」以外にないこと。読み取りの拒否や失敗のあとに、toml へパスコードを書く経路がないこと。
3. ログ・通知・`noriba-cli` の応答・クラッシュレポートに、パスコードも金庫の値 (表) も出ないこと。エラーは OS の状態コードと UUID だけで表すこと。
4. macOS の 1 項目を、読めていない状態で上書きしないこと (ほかのプロジェクトのパスコードを消してしまう事故、§5.4)。
5. Windows の資格情報は `CRED_PERSIST_LOCAL_MACHINE` にする (ドメインのローミングに乗る `ENTERPRISE` にしない)。
6. 金庫の項目の名前 (サービス / ターゲット名) に、プロジェクト名など推測の手がかりを入れない。UUID だけにする。
7. テスト (unit / integration / QA gate) が、本物の資格情報マネージャー / キーチェーンを読み書きしないこと。

## 5. 詳細設計

### 5.1 保存の形

**Windows**: プロジェクトごとに 1 エントリ。
- `Type = CRED_TYPE_GENERIC`
- `TargetName = "noriba/passcode/<UUID>"` (UUID はハイフン付き小文字)
- `CredentialBlob` = パスコードの UTF-8 バイト列
- `Persist = CRED_PERSIST_LOCAL_MACHINE`
- `UserName` / `Comment` は空

1 エントリの上限が 2,560 バイト (`CRED_MAX_CREDENTIAL_BLOB_SIZE`) なので、まとめずに分けます。Windows はダイアログが出ないので、分けても困りません (調査 W1)。

**macOS**: 全プロジェクトで 1 項目 (汎用パスワード)。
- `kSecClass = kSecClassGenericPassword`
- `kSecAttrService = "noriba"`
- `kSecAttrAccount = "project-passcodes"`
- `kSecAttrLabel = "noriba project passcodes"`
- 値 (`kSecValueData`) は JSON: `{"version":1,"passcodes":{"<UUID>":"<passcode>", ...}}`
- `version` が知らない値なら「読めない」として扱い、上書きしません (将来の形式を壊さないため)。

### 5.2 `workspace.toml` の変化

`PersistedProject` (`crates/noriba-config/src/workspace.rs`) に印を足します。

```rust
/// #332: the passcode is kept in the OS credential store, not in this file.
#[serde(default, skip_serializing_if = "std::ops::Not::not")]
pub passcode_in_store: bool,
```

- `passcode` フィールドは残します。読むのは移行のため、書くのは移行がまだ済んでいないプロジェクトだけです。
- 金庫に入ったプロジェクトは、`passcode_in_store = true` だけが書かれ、`passcode` は書かれません。
- 印があるおかげで、次の 2 つができます。
  - 読み取りに失敗したとき、「パスコードがあるのに読めない」と「パスコードがない」を区別して表示できる。
  - 印のあるプロジェクトがひとつもなければ、金庫を読みに行かない (ダイアログも出ない)。
- 古い noriba で開くと `passcode` がないので、そのプロジェクトのメッセージングは止まります (知らないフィールドは無視されるだけで、起動は壊れません)。ガイドと history に書きます。

### 5.3 メモリ上の状態

`Project.passcode: Option<String>` (`crates/noriba-gui/src/state/project.rs`) を、状態を持つ型に置き換えます。

```rust
pub enum ProjectPasscode {
    /// No passcode: messaging is off ("no passcode configured").
    None,
    /// In the store, still being read (boot): messaging waits.
    Loading,
    /// Known: messaging runs with it.
    Set(String),
    /// In the store, but the read was denied or failed: messaging is off.
    Unreadable(StoreError),
}
```

- メッセージングの部分 (`sync_messaging_hosts` など) が見るのは、今の `Option<String>` に当たる `Set` の値だけです。`ProjectPasscode::as_set() -> Option<&str>` を用意して、差分を小さくします。
- `noriba-cli msg ...` に返す理由は状態で変えます。

| 状態 | `noriba-cli msg` の応答 |
|---|---|
| `None` | 今までどおり `no passcode configured for this project` |
| `Loading` | 新しい文言 `waiting for the passcode from the OS credential store (answer the keychain dialog), retry` (CLI はこれでは再試行しない。5 秒以上かかりうるため) |
| `Unreadable` | 新しい文言 `the passcode could not be read from the OS credential store; enter it again in the project settings` |

- 新しい文言は `noriba_viewer::protocol` に定数として置き、ガイドのエラー表にも足します。

### 5.4 金庫の層: `PasscodeStore`

`noriba-gui` に `passcode_store` モジュールを置きます。`noriba-config` は OS の API を持たない決まりなので、そこには入れません。

```rust
pub trait PasscodeStore: Send + 'static {
    /// Every passcode the store holds for `ids` (boot). Missing entries are absent from the map.
    fn load(&mut self, ids: &[Uuid]) -> Result<HashMap<Uuid, String>, StoreError>;
    /// Store or replace one passcode.
    fn set(&mut self, id: Uuid, passcode: &str) -> Result<(), StoreError>;
    /// Remove one passcode; a missing entry is not an error.
    fn remove(&mut self, id: Uuid) -> Result<(), StoreError>;
}

pub enum StoreError {
    /// The user denied access (macOS errSecUserCanceled -128).
    Denied,
    /// The stored data is in a form this noriba does not know (macOS table version).
    UnknownFormat,
    /// Any other OS failure, with its status code (never the value).
    Os(i32),
}
```

- `WindowsCredentialStore` (`#[cfg(windows)]`): `load` は `ids` の数だけ `CredReadW` を呼びます (未登録は `ERROR_NOT_FOUND`)。`set` は `CredWriteW`、`remove` は `CredDeleteW` (`ERROR_NOT_FOUND` は成功扱い)。
- `MacKeychainStore` (`#[cfg(target_os = "macos")]`): 最後に読めた表 `Option<HashMap>` を自分で持ちます。
  - `load`: `SecItemCopyMatching` で 1 項目を読み、表を覚えます。-25300 (未登録) は空の表として扱い、ダイアログは出ません。
  - `set` / `remove`: 覚えている表を更新して書きます (項目がなければ `SecItemAdd`、あれば `SecItemUpdate`)。書き込みではダイアログは出ません (調査 M2 / M3)。
  - **表を覚えていない (前の `load` が拒否・失敗した) ときは、書く前に `load` をもう一度呼びます** (ダイアログがもう一度出ます)。それでも読めなければ、`set` / `remove` は書かずにエラーを返します。読めていない表を上書きすると、ほかのプロジェクトのパスコードが消えるからです (§4 の 4)。
  - 表が空になったら項目ごと消します (`SecItemDelete`)。
- `FakeStore` (テスト用): メモリ上の表です。各メソッドに失敗や拒否を注入でき、呼ばれた回数を数えます。
- Windows / macOS 以外では、コンパイルが通るように「`Os(-1)` を返すだけ」の実装を置きます (noriba の対象は Windows と macOS だけです)。

### 5.5 金庫ワーカー (UI スレッドの外)

金庫の呼び出しはすべて、専用のスレッド `noriba-passcode-store` 1 本で順に実行します。順番が保たれるので、書き込みが追い越し合うことはありません。

- UI スレッドは `StoreJob` (`Load { ids }` / `Set { id, passcode }` / `Remove { id }` / `Migrate { entries }`) を送ります。
- 結果は `StoreOutcome` としてチャネルで受け取ります。ワーカーは結果を送ったあと `WakeFn` を呼びます。
- 受け取るのは Phase A の `sync_passcode_store` (新規) で、`Project.passcode` を更新します。そのあとの `sync_messaging_hosts` が、今までどおりホストを作ったり壊したりします (`messaging/startup.rs` の builder スレッドも今のままです)。
- `App` はワーカーへの入口を `Box<dyn PasscodeStore>` から作ります。本番は OS の実装、テストの `test_support` は `FakeStore` を渡します。

### 5.6 起動

1. `workspace.toml` を読み、`project_from_persisted` (`state/persist.rs`) が各プロジェクトの状態を決めます。
   - `passcode = "..."` がある (移行前、または前回の移行が失敗した): `Set(p)`。メッセージングはすぐ動きます。移行対象として覚えます。
   - `passcode_in_store = true` で `passcode` がない: `Loading`。
   - どちらもない: `None`。
2. `Loading` のプロジェクトがあれば `Load { ids }` を 1 回だけ送ります。macOS ではここで最大 1 回 (表示上は 1〜2 回) ダイアログが出ます。
3. 結果を受け取ったら:
   - 表にあるもの: `Set(p)`。
   - 表にないもの (印はあるのに値がない。金庫の項目が手で消された場合など): `Unreadable(Os(NOT_FOUND))` として、「入れ直してください」と案内します。
   - 拒否や失敗: すべての `Loading` が `Unreadable(e)` になります。
4. 移行対象があれば `Migrate { entries }` を送ります (§5.7)。
   - macOS で `Loading` もあるときは、`Load` が成功してから送ります。表を覚えていないと書けないからです (§5.4)。
   - `Load` が拒否されたら、移行は今回は見送ります。toml の平文はそのまま残り、次の起動でやり直します。
5. 起動時に金庫の中を片付けること (どのプロジェクトのものでもないエントリを消すこと) は**しません** (2026-12-05 決定)。`workspace.toml` が読めずに真っさらな状態で起動したときや、古いバックアップを戻したときに、ほかのプロジェクトのパスコードを全部消してしまうからです。金庫から消すのは、パスコードを空にしたときとプロジェクトを削除したとき (§5.8) だけです。そこで消せなかったエントリは、金庫に残ります (害はなく、資格情報マネージャーやキーチェーンアクセスから手で消せます)。

### 5.7 移行 (toml の平文 → 金庫)

- プロジェクトごとに `set` を呼びます。成功したら、そのプロジェクトに「金庫に入った」と記録し、`persist` の保存を依頼します。次の保存で `passcode` が消え、`passcode_in_store = true` が書かれます。
- 失敗したプロジェクトは `passcode` を toml に残します。状態は `Set(p)` のままなので、メッセージングは動きます。
- 失敗が 1 つでもあれば、OS の通知を 1 回だけ出します (`Couldn't move project passcodes to the OS credential store. They stay in workspace.toml; noriba tries again at the next start.`)。通知に UUID もパスコードも入れません。
- 次の起動では、toml に `passcode` が残っているので、自動でもう一度試します。

### 5.8 編集・削除 (プロジェクトのダイアログ)

`app/modal_ops.rs` の作成 (607 行付近) と編集 (632 行付近) で、パスコードを確定したときの動き:

| 操作 | メモリ | 金庫 | toml |
|---|---|---|---|
| パスコードを入れた / 変えた | すぐ `Set(new)` (メッセージングはすぐ新しい値で動く) | `Set { id, new }` | 送った時点から `passcode_in_store = true` (結果を待たない。失敗しても消さない。下の注を参照) |
| パスコードを空にした | すぐ `None` | `Remove { id }` | 印を消す (成功・失敗にかかわらず) |
| プロジェクトを削除した | プロジェクトごと消える | `Remove { id }` | プロジェクトごと消える |
| 変更なし (名前だけ変えた) | そのまま | 何もしない (金庫のキーは UUID なので名前の変更に影響されない) | そのまま |

- 書き込みが失敗したら、その回のパスコードはメモリ上でだけ有効です (この起動の間はメッセージングが動きます)。toml に平文は書きません。印 (`passcode_in_store = true`) は残します。OS の通知で、`Couldn't save the passcode of a project to the OS credential store; it is used until noriba quits. Enter it again in the project settings.` と知らせます。
- 次の起動では、金庫に前の値が残っていればその値に、無ければ「印あり・値なし」(`Unreadable`) になり、黙って `None` に戻ることはありません。
- (計画 D1 に合わせて改めた: 書き込みが済むまで `Pending`、失敗したら `SessionOnly` とし、どちらも印を保存します。)
- `Unreadable` のプロジェクトのダイアログでは、パスコード欄のプレースホルダーに `Couldn't read from the OS credential store. Type it again` と出します (計画 D2。読み込み中は `Reading from the OS credential store…`)。
  - そこへ入れ直すのが、読み直しの手段を兼ねます。
  - macOS ではこのとき §5.4 の再 `load` が走り、ダイアログがもう一度出ます。
- パスコード欄には、今までどおりマスクした値を表示します。`Set` のときは値を、`Loading` / `Unreadable` のときは空を出します。空のまま確定しても、`Loading` / `Unreadable` のパスコードは消しません。消すのは、ユーザーが欄を空にする操作をしたときだけです。この区別の具体的な方法は計画で決めます。

### 5.9 macOS の開発ビルドについて (洋一郎さんの判断: 案 c)

- `cargo run -p noriba-gui` のバイナリは ad-hoc 署名なので、再ビルドのたびに起動時のダイアログが出ます (調査 M2 / M3)。これは受け入れます。出るのは、印のあるプロジェクトがあるときに、起動 1 回につき 1 回だけです。
- 開発者向けの文書 (README の macOS ビルドの節) を直します。
  - 今は自己署名の証明書 (`noriba Local Signing`) を勧めていますが、自己署名では再ビルドごとにダイアログが出ます (調査 M6 / M7)。
  - 代わりに、Xcode で作れる無料の **Apple Development** 証明書を勧めます。`cargo xtask bundle --sign "Apple Development: ..."` か `NORIBA_CODESIGN_IDENTITY` に渡します。これなら最初の 1 回だけで済みます (調査 M10)。
  - `cargo build` の結果を `codesign -s "Apple Development: ..." -f <バイナリ>` で署名し直す手順も書きます。
  - 中間証明書 Apple WWDR CA G3 がないと証明書が有効にならない、という落とし穴と、その直し方も書きます。
- 平文を使う開発用の抜け道は作りません。

### 5.10 文書

- `docs/guide/en/messaging.md` と `docs/guide/ja/messaging.md`:
  - §9 の「stored in plain text」を、「OS の金庫に保存する」という説明に置き換えます。守れる範囲 (同じユーザーのプロセスからは読める) も書きます。
  - macOS のダイアログの説明 (配布版は最初の 1 回、ad-hoc の再ビルドでは毎回) を足します。
  - エラー表に、§5.3 の 2 つの文言を足します。
  - 古い noriba に戻すとパスコードが見えなくなることも書きます。
- README (英語・日本語): §5.9 のとおり。
- `.agents/rules/invariants.md` の §13 に「Passcode Store」の項を足します。中身は、平文に戻さないこと、読めていない表を書かないこと、UI スレッドで金庫を呼ばないこと、テストは `FakeStore` を使うことです。
- `docs/architecture.md` に、金庫ワーカーを足します。
- 後続 Issue の提案 (起票は別途確認): `macOS: sign release builds with a Developer ID and notarize them`。

### 5.11 ファイルの分け方 (目安)

| ファイル | 中身 |
|---|---|
| `crates/noriba-config/src/workspace.rs` | `passcode_in_store` フィールドとそのテスト |
| `crates/noriba-gui/src/passcode_store/mod.rs` | `PasscodeStore`、`StoreError`、`FakeStore` (cfg(test) と test_support 用) |
| `crates/noriba-gui/src/passcode_store/windows.rs` | `WindowsCredentialStore` |
| `crates/noriba-gui/src/passcode_store/macos.rs` | `MacKeychainStore` (表の JSON 化もここ) |
| `crates/noriba-gui/src/passcode_store/worker.rs` | ワーカースレッドと `StoreJob` / `StoreOutcome` |
| `crates/noriba-gui/src/app/passcodes.rs` | `sync_passcode_store`、起動時の `Load` / `Migrate` の組み立て、modal から呼ぶ入口 |
| `crates/noriba-gui/src/state/project.rs` / `state/persist.rs` | `ProjectPasscode` と、toml との変換 |

どのファイルも 1,000 行の目安に収めます。`windows` の features には `Win32_Security_Credentials` を、`objc2-security` には必要な features (`SecItem` など) を足します。

## 6. 検証戦略

### 自動テスト (本物の金庫に触らない)

- `noriba-config`:
  - `passcode_in_store` の往復。
  - 印だけのプロジェクトが `passcode` を書かないこと。
  - 古い形式 (印なし・平文) を読めること。
- `MacKeychainStore` の表の JSON: 往復、知らない `version` を `UnknownFormat` にすること。OS を呼ばない純粋な関数として切り出し、両 OS でテストします。
- `FakeStore` を使った AppState / App レベルのテスト:
  - 起動: 平文 → `Set`、移行の成功で toml から `passcode` が消えて印が付くこと。
  - 移行の失敗: toml に平文が残り、通知が 1 回出て、メッセージングは動くこと。
  - 印あり → `Loading` → `Set`、メッセージングのホストが `Set` のあとに作られること。
  - 拒否 → `Unreadable`: ホストが作られず、`noriba-cli` に新しい文言が返り、toml に平文が戻らないこと。
  - 印のあるプロジェクトがないときは、`Load` を送らないこと。
  - 編集 / 空にする / 削除で、`Set` / `Remove` が正しく送られること。書き込み失敗のときはメモリ上だけ有効で、toml に平文は無く印は残り (再起動では、ストアに前の値があればその値、無ければ `Unreadable`)、同じ文字を入れ直して確定すると保存をやり直すこと (計画 D1)。
  - macOS の挙動の模型: 読めていない表への `set` は、まず `load` をもう一度呼び、だめなら書かないこと (`FakeStore` に「1 項目モード」を持たせて検査します)。
  - 保存の内容に、パスコードの文字列が含まれないこと (toml 全体を検索する)。
- 既存のメッセージングのテスト (`app/tests/messaging_hosts.rs` など) は、`p.passcode = Some(..)` を `ProjectPasscode::Set(..)` に置き換えて、そのまま通すこと。

### 手動確認 (QA マニフェストに manual として登録)

- Windows: 資格情報マネージャーの UI で、`noriba/passcode/<UUID>` が作られ、変更で更新され、空にしたり削除したりで消えること。
- macOS (`xtask bundle` の ad-hoc): 起動時のダイアログが 1 回 (表示 1〜2 回) で、「許可」でメッセージングが動くこと。「拒否」で `Unreadable` の表示と CLI の文言が出ること。
- macOS (Apple Development 署名): 再ビルドしても、2 回目以降はダイアログが出ないこと。
- 移行: 平文の toml を置いて起動し、toml から `passcode` が消え、金庫に入ること。

### QA マニフェスト

`docs/qa/messaging.toml` (または新しい `passcode-store.toml`) に、上の主張を自動 / 手動に分けて登録します。`cargo xtask qa lint` を通します。

## 7. レビューと承認ゲート

- この spec を洋一郎さんがレビューし、承認したらコミットして `noriba-plan` に進みます。
- 実装後の Gate 2 では、§4 の監査の観点 1〜7 を確認します。
