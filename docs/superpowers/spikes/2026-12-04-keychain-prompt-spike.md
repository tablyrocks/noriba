# Spike: OS の金庫 (Keychain / Credential Manager) の確認ダイアログ

- **Date**: 2026-12-04
- **Related Issue**: #332 (Messaging: keep project passcodes in the OS credential store instead of workspace.toml)
- **Status**: Completed (Feasible: Windows は無条件、macOS は署名の種類しだい)

## 1. Hypothesis & Objective

#332 はプロジェクトのパスコードを `workspace.toml` の平文から OS の金庫へ移す。設計の前に、次を実測で確かめたかった。

1. Windows の資格情報マネージャーは、再ビルドしたバイナリからでもダイアログなしで読めるか。
2. macOS のログインキーチェーンは、どんなビルドから読むとダイアログが出るか。「常に許可」は再ビルドに引き継がれるか。
3. 拒否されたとき、API は何を返すか。読み取りはどれだけ待たされるか。
4. データ保護キーチェーン (`kSecUseDataProtectionKeychain`) は entitlement なしで使えるか。

最後に立てた仮説: 「常に許可」が再ビルドで消えるのは、署名にチーム ID がなく、項目のパーティションが cdhash (バイナリのハッシュ) になるから。チーム ID 付きの Apple 発行の証明書なら引き継がれる。

## 2. Experiment & Methodology

使い捨ての probe (`spikes/keychain-probe`、ワークスペース外のクレート。このコミットで削除) を作った。1 つの秘密 (サービス `noriba-spike-332`、アカウント `probe`) を `write` / `read` / `delete` して、各呼び出しの時間を測る。`PROBE_TAG` を変えてビルドすると、コードハッシュの違うバイナリになる (= 再ビルドの再現)。

- Windows: `windows =0.62.2` の `CredWriteW` / `CredReadW` / `CredDeleteW` (`CRED_TYPE_GENERIC`, `CRED_PERSIST_LOCAL_MACHINE`)。
- macOS: `security-framework` 3 の `set_generic_password_options` / `generic_password` / `delete_generic_password_options`。`--protected` でデータ保護キーチェーンを使う。
- 環境: Windows 11 Pro 26300、macOS 27.0.1 (26A434)、Xcode 27.2 (27B52)。
- ms はダイアログに人が答えるまでの時間を含む。ダイアログの種類は「KC」(キーチェーン項目へのアクセス) と「鍵」(codesign が署名の秘密鍵を使う確認) を分けて記録した。

| 段 | 署名 | 内容 |
|---|---|---|
| W1 | なし | Windows: write → 再ビルド → read |
| M1 | linker の ad-hoc | 同じバイナリで delete → write → read |
| M2 | linker の ad-hoc | 再ビルドして read (許可 / 常に許可) → さらに再ビルドして read |
| M3 | `codesign -s - -i rocks.tably.noriba-spike` | ad-hoc に固定の identifier を付けて write → 再ビルドして read |
| M4 | Developer ID | 証明書がなく未実施 |
| M5 | linker の ad-hoc | `--protected` |
| M6 | 自己署名 (信頼なし) | 書いたビルドと別のビルドで read |
| M7 | 自己署名 (コード署名を「常に信頼」) | M7a: 署名済みで write → 再ビルド+署名して read、M7b: ad-hoc で write → 署名済みビルドで read |
| M8 | linker の ad-hoc | 同じバイナリで「常に許可」の後に read |
| M9 | linker の ad-hoc | 「拒否」 |
| M10 | Apple Development (無料の個人チーム、チーム ID あり) | M10a / M10b は M7a / M7b と同じ手順 |

## 3. Findings & Raw Evidence

### 3.1 Windows (W1)

ダイアログは一度も出ない。再ビルドしたバイナリからもそのまま読める。各呼び出しは 0〜12 ms。同じユーザーで動くプロセスならどれでも読める (ACL なし)。

### 3.2 macOS: linker の ad-hoc / 固定 identifier の ad-hoc (M1〜M3, M8, M9)

| 段 | 操作 | ダイアログ | 回数 | ボタン | ms | エラー |
|---|---|---|---|---|---|---|
| M1 | tag1 delete / write / read (同じバイナリ) | なし | 0 | - | 14 (read) | delete -25300 (未登録) |
| M2 | tag2 read 1 回目 | KC | 1 | 許可 | 22657 | - |
| M2 | tag2 read 2 回目 (同じバイナリ) | KC | 1 | 常に許可 | 74390 | - |
| M2 | tag3 read (常に許可の後に再ビルド) | KC | 2 | 2 回とも許可 | 15803 | - |
| M3 | tag4 write → tag5 read (`-i` 固定) | KC | 2 | 2 回とも許可 | 19777 | - |
| M8 | tag21 read 1 | KC | 1 | 常に許可 | 17875 | - |
| M8 | tag21 read 2 / 3 (同じバイナリ) | なし | 0 | - | 12 / 8 | - |
| M9 | tag22 read 1 | KC | 1 | 拒否 | 88502 | -128 `User canceled the operation` |
| M9 | tag22 read 2 (同じバイナリ) | KC | 2 | 2 回とも許可 | 29040 | - |

- 項目を書いたバイナリ自身は、ダイアログなしで読める (M1)。
- 「許可」は 1 回限り。同じバイナリでも次の read でまた聞かれる (M2)。
- 「常に許可」は同じバイナリには効く (M8) が、再ビルドしたバイナリには引き継がれない (M2, M3)。identifier を固定しても同じ。
- 1 回の read で 2 回聞かれることがある (M2 tag3, M3, M9)。
- 拒否は -128 で返り、記憶されない。次の read でまた聞かれる (M9)。
- 読み取りは、人が答えるまでブロックする (8〜740 秒を観測)。
- `write` (上書き) と `delete` は、別ビルドからでもダイアログが出ない (20〜40 ms)。
- `cargo build` の「署名なし」バイナリにも、リンカの ad-hoc 署名が付いている (`Identifier=keychain_probe-<hash>`, `Signature=adhoc`)。

### 3.3 macOS: データ保護キーチェーン (M5)

entitlement (`keychain-access-groups` / application-identifier) のない署名では使えない。write / delete は -34018 (`errSecMissingEntitlement`)、read は -25300。ダイアログは出ない。

### 3.4 macOS: 自己署名の証明書 (M6, M7)

| 段 | 操作 | ダイアログ | 回数 | ボタン | ms |
|---|---|---|---|---|---|
| M6a | tag11 read (tag10 で write、署名済み) | KC | 1 | 許可 | 5112 |
| M6a | tag12 read | KC | 1 | 許可 | 16312 |
| M6b | tag14 read (ad-hoc の tag13 で書いた項目) | KC | 1 | 常に許可 | 20527 |
| M6b | tag15 read (常に許可の後に再ビルド+同じ証明書で署名) | KC | 1 | 許可 | 22292 |
| M7a | tag30 署名 | 鍵 | 1 | 常に許可 | 12 s |
| M7a | tag31 / tag32 read | KC | 1 / 1 | 許可 | 739526 / 7625 |
| M7b | tag34 read (ad-hoc の tag33 で書いた項目) | KC | 1 | 常に許可 | 7821 |
| M7b | tag35 / tag36 read (再ビルド+署名) | KC | 1 / 1 | 許可 | 8201 / 8785 |

- M6 の証明書は `find-identity -p codesigning` に出るが `CSSMERR_TP_NOT_TRUSTED` (valid 0)。M7 では「コード署名」を「常に信頼」にして valid 1 になった。
- どちらも designated requirement は `identifier "rocks.tably.noriba-spike" and certificate leaf = H"<sha1>"` の形で、`TeamIdentifier=not set`。
- 信頼の有無にかかわらず、再ビルドのたびに KC のダイアログが出た。「常に許可」は引き継がれない。
- 「鍵」のダイアログ (codesign が秘密鍵を使う確認) は、M7 で「常に許可」を選んだ後は出なくなった。

### 3.5 macOS: Apple Development 証明書 (M10、仮説を支持)

| 段 | 操作 | ダイアログ | 回数 | ボタン | ms | エラー |
|---|---|---|---|---|---|---|
| M10a | tag40 delete | なし | 0 | - | 15 | -25300 |
| M10a | tag40 署名 | 鍵 | 1 | 常に許可 | 9 s | - |
| M10a | tag40 write | なし | 0 | - | 71 | - |
| M10a | tag41 署名 / read | なし / なし | 0 / 0 | - | 0 s / 35 | - |
| M10a | tag42 署名 / read | なし / なし | 0 / 0 | - | 0 s / 15 | - |
| M10b | tag42 delete / tag43 (ad-hoc) write | なし | 0 | - | 27 / 31 | - |
| M10b | tag44 署名 / read | なし / KC | 0 / 1 | - / 常に許可 | 0 s / 9037 | - |
| M10b | tag45 署名 / read | なし / なし | 0 / 0 | - | 0 s / 19 | - |
| M10b | tag46 署名 / read | なし / なし | 0 / 0 | - | 0 s / 20 | - |

- designated requirement: `identifier "rocks.tably.noriba-spike" and anchor apple generic and certificate leaf[subject.CN] = "Apple Development: <name> (<id>)" and certificate 1[field.1.2.840.113635.100.6.2.1] /* exists */`。`TeamIdentifier=<10 文字のチーム ID>`。
- tag40 で書いた直後の項目の ACL (`security dump-keychain -a` の該当ブロック):
  - decrypt などの entry: applications = probe バイナリ、requirement = 上の DR (cdhash ではなく証明書の条件)。
  - partition の entry: description `teamid:<チーム ID>`。
- 同じ証明書で署名していれば、再ビルドしたバイナリからダイアログなしで読める (M10a)。
- ad-hoc で書いた項目でも、最初の 1 回に「常に許可」を選べば、その後の再ビルドでは聞かれない (M10b)。
- 準備の落とし穴: 証明書を作った直後は `find-identity -v` が 0 valid だった。中間証明書 Apple WWDR CA G3 がなく、2023-02 に期限切れの旧世代しかなかったため。apple.com/certificateauthority から `AppleWWDRCAG3.cer` をログインキーチェーンに入れて 1 valid になった。

### 3.6 まとめ

| ビルドの種類 | 再ビルド後の read | 根拠 |
|---|---|---|
| Windows (署名不問) | ダイアログなし | W1 |
| macOS: `cargo build` / ad-hoc (今の `xtask bundle` の既定) | 毎回 KC ダイアログ (1〜2 回)、「常に許可」は引き継がれない | M2, M3 |
| macOS: 自己署名 (信頼あり / なし) | 毎回 KC ダイアログ | M6, M7 |
| macOS: Apple Development (チーム ID あり) | 最初の 1 回だけ | M10 |
| macOS: Developer ID (チーム ID あり) | 最初の 1 回だけ (推定) | M10 と同じ `teamid:` パーティションの仕組み。実測はしていない |

再ビルドで値が失われることはない。ダイアログで許可すれば、どのビルドからも読める。

## 4. Architecture Recommendation

1. **Windows は資格情報マネージャー** (`CredWriteW` / `CredReadW` / `CredDeleteW`、`CRED_TYPE_GENERIC`)。ダイアログも待ちもない。同じユーザーの別プロセスからは読めるので、守れるのは「設定ファイルのコピーや共有で漏れない」ところまで、と spec に書く。
2. **macOS はログインキーチェーンの汎用パスワード**。データ保護キーチェーンは entitlement が要るので使わない (M5)。
3. **macOS の項目は全プロジェクトで 1 つ**にまとめる (例: サービス `noriba`、アカウント `project-passcodes`、値はプロジェクト UUID → パスコードの表)。read 1 回ごとに最大 2 回ダイアログが出るので、プロジェクトごとの項目にすると起動時のダイアログがプロジェクト数だけ増える。
4. **読み取りは UI スレッドの外**で、起動時に 1 回だけ。人が答えるまでブロックする (最大 12 分を観測)。メッセージングはパスコードが読めてから始める。結果は `WakeFn` で UI に渡す。
5. **拒否 (-128) や失敗では、そのプロジェクトのメッセージングを止め、理由を UI に出す**。`workspace.toml` に戻さない。拒否は記憶されないので、次の起動でまた聞く。
6. **書き込みと削除は別ビルドからでもダイアログなし**なので、移行 (toml → 金庫) と編集 / 削除はいつでもできる。移行で金庫への書き込みが失敗したら、toml に残して通知し、次の起動でやり直す (#332 で決定済み)。
7. **ダイアログを減らす署名**: 配布物は Developer ID で署名すれば、ダイアログは最初の 1 回だけになる見込み。ソースからビルドする人は、Xcode で作れる無料の Apple Development 証明書を `cargo xtask bundle --sign "Apple Development: ..."` (または `NORIBA_CODESIGN_IDENTITY`) に渡せば同じ効果がある (M10)。これをガイドに書く。ad-hoc のままなら再ビルドごとに聞かれる。中間証明書 G3 の落とし穴も書く。
8. **テストは本物の金庫に触らない**。金庫を trait の向こうに置き、テストは偽物を使う。
9. 後続候補: Developer ID での配布と公証 (notarization) は別 Issue にする。
