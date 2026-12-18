# 設計仕様書: Windows の MSIX パッケージ

- **Issue**: #399: Windows: package noriba as an MSIX that can go to the Microsoft Store, verified by sideloading with a self-signed certificate
- **ステータス**: 承認済み・実装済み (PR #400)
- **日付**: 2026-12-18
- **作成者**: Claude Code & Yoichiro
- **対象エリア**: area:tooling, os:windows
- **前提の spike**: [`2026-12-18-msix-packaging-spike.md`](../spikes/2026-12-18-msix-packaging-spike.md) (H1〜H8 の結果、最後に使った manifest)

## 1. 背景と課題

Windows の noriba は、今はソースからのビルドでしか入れられない (README の Run from source)。macOS には `cargo xtask bundle` があり、`noriba.app` を作って `/Applications` に入れられる ([ADR 0015](../../adr/0015-macos-distribution-adhoc-signed-bundle.md))。`docs/vision.md` は Windows Store のインストーラを長期の目標に挙げていて、Store が受け付ける形式は MSIX である。

spike で、今の noriba を MSIX にすると次のことが起きると分かった。

1. **noriba 本体の書き込みが、人によって隠れたコピーに入る**。パッケージの中のプロセスが `%APPDATA%` / `%LOCALAPPDATA%` の直下に新しいフォルダーを作ると、`%LOCALAPPDATA%\Packages\<pfn>\LocalCache\...` に振り分けられる。今の noriba から乗り換えた人は `%APPDATA%\noriba` がもうあるので本物に書かれる。一方、初めて入れた人は設定・ConPTY・WebView2 のデータが隠れたコピーに入り、外の `noriba-cli` やパッケージでない noriba からは見えない。シェルと `OpenConsole.exe` はパッケージの外で動くので、この影響を受けない。
2. **通知が出ない**。今は HKCU に独自の AUMID `rocks.tably.noriba` を登録し、`CreateToastNotifierWithId` で通知を出している。パッケージの中からだと、この通知はエラーなしで捨てられる。パッケージ自身の ID なら出る。
3. **版を上げるたびにファイアウォールの確認画面が出る**。規則は版番号入りの exe のパス (`C:\Program Files\WindowsApps\<name>_<ver>_x64__<hash>\noriba.exe`) に結びつく。そのため、版を上げるたびに「noriba-gui / 発行元 不明」の確認画面が出直し、古い規則がたまる。
4. **exe のパスから作るキーが版ごとに変わる**。単一インスタンスのキー、tray アイコンの GUID、通知のグループ、`noriba-cli` の IPC の endpoint 名は exe のパスから作る (spike H7)。版を上げると tray アイコンが別の GUID になるので、「タスクバーに常に表示」の設定が引き継がれないと見込まれる (spike では確かめていない推測。§6.2 で確かめる)。
5. **確認画面やタスクマネージャーに「noriba-gui」と出る**。exe の FileDescription がクレート名のままだから。

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール

1. `cargo xtask bundle` を Windows でも動かし、Store に出せる形の `target/bundle/noriba-<A.B.C>-x64.msix` を作る。署名は自己署名の証明書で、証明書がなければ xtask が作る。
2. `cargo xtask bundle --install` で、作った MSIX をこの PC に入れる (サイドロード)。
3. MSIX で入れた noriba が、パッケージでない noriba と同じように動く。具体的には次のとおり。
   - 設定・ConPTY・WebView2・クラッシュレポート・パスコードは、パッケージでない noriba と同じ本物の場所を使う。
   - 通知が出て、クリックで noriba が前に出る。
   - 版を上げてもファイアウォールの確認画面が出ない。
   - 版を上げても tray アイコンの設定が残る。
4. `noriba` と `noriba-cli` は実行エイリアスで、どのシェルからも PATH で呼べる。noriba の中のシェルからも、今と同じように `noriba-cli` が見つかる。
5. exe の FileDescription / ProductName を `noriba` にする (パッケージでないときも)。
6. README に、MSIX の作り方、証明書を信頼する手順、インストールとアンインストールの方法を書く。

### 非ゴール

- **Store への登録と提出** (開発者アカウント、名前の予約、審査、Partner Center が決める Identity / Publisher への切り替え)。別の Issue にする。#365 (名前の確認) と一緒に扱う。
- **exe 自体の Authenticode 署名**。パッケージの規則でファイアウォールの確認画面が出なくなるので、「発行元 不明」が見える場面は残らない。
- **自動更新** (`.appinstaller`)、winget、CI でのビルドと署名。
- **ARM64 のパッケージ**、Windows 10 の実機での確認。MinVersion は spike と同じ `10.0.19045.0` (Windows 10 22H2、README の動作要件と同じ) にするが、実機の確認はしない。
- **アンインストール時のデータの削除**。設定などは本物の `%APPDATA%\noriba` にあり、パッケージでない noriba と共有するので残す。
- **macOS の変更**。`cargo xtask bundle` の macOS の動きは変えない。
- **パッケージでない noriba の配り方 (zip など)** は作らない。

## 3. アーキテクチャとアプローチ検討

### 3.1 3 つの案

| 案 | 中身 | 良い点 | 気になる点 |
|---|---|---|---|
| **1: `cargo xtask bundle` を Windows に広げる** (採用) | Windows では MSIX を作る。manifest は Rust のコードで組み立てて単体テストで確かめる (macOS の `plist.rs` と同じ形)。使う外部ツールは Windows SDK の `makeappx` / `signtool` と、PowerShell の証明書コマンドだけ | macOS と同じコマンドで覚えやすい。ADR 0015 の「xtask が組み立てから署名まで全部やる」とも揃う。仮想化を切る、ファイアウォール規則、エイリアスなど、Store で大事な manifest の中身をテストで固定できる | xtask に Windows 用のコードがテスト込みで 800〜900 行増える (§5.7) |
| 2: 別コマンド `cargo xtask msix` + テンプレートファイル | `packaging/windows/AppxManifest.xml` に `{{VERSION}}` などを書いて置き換える | manifest をそのまま読める | テンプレートと置き換えのずれが実行時まで分からない。コマンドが OS ごとに分かれる |
| 3: 既存のツール (`cargo-packager` など) | 設定ファイルを書くだけ | 書く量が少ない | 依存が増える。`unvirtualizedResources` / `desktop6` / `desktop2:FirewallRules` / 2 つ目の `Application` に対応しているか分からない |

案 1 を採用する。manifest のうち Store の審査とふるまいに効く部分 (§5.2) を、テストで 1 行ずつ固定できることが一番の理由。

### 3.2 洋一郎さんと決めたこと

| 論点 | 決定 | 理由 |
|---|---|---|
| 形式 | MSIX | Store への近道 (Issue の段階で決定) |
| 範囲 | 自己署名のサイドロードまで。Store は別の Issue | 同上 |
| ファイアウォール規則 | TCP / UDP の全ポート、全プロファイルで受信を許す | TCP ポートは OS が決め、UDP の lookup ポートは設定で変わるので、ポートでは絞れない。今の Windows 11 の確認画面も「許可」1 つで両方のプロファイルを許す。守りは CPace の認証で、ファイアウォールではない ([ADR 0038](../../adr/0038-cpace-handshake-tickets-and-guess-budgets.md)) |
| 実行エイリアスの名前 | `noriba` / `noriba-cli` (今と同じ) | スキルや手順の `noriba-cli` という名前を変えない。`cargo install` 版と両方ある PC では PATH の先の方が使われることを README に書く |
| 自己署名の証明書 | xtask が作る | manifest の Publisher と証明書のサブジェクトの一致を、xtask が証明書から読んで保証する |

## 4. セキュリティ影響度判定 (Security Impact Assessment)

**Security Review: Required (Areas: Windows Firewall の受信規則、コード署名の鍵と信頼、パッケージの仮想化を切る restricted capability、PATH のエイリアス)**

| 観点 | 判定 | 内容 |
|---|---|---|
| IPC (Named Pipe / DACL) | 一部変わる | `noriba-cli` の IPC の仕組みは変えない。エイリアスで呼んでも、noriba の中のシェルからは `NORIBA_IPC` などの環境変数が今と同じに渡る (spike H4)。変わるのは、パッケージの通知クリックの受け取り方だけ: パッケージの noriba は COM のクラス (`ToastActivatorCLSID`、`noriba.exe` のローカルサーバー) を起動時に登録し、Windows が通知のクリックでその `Activate` を呼ぶ。このクラスは同じ利用者のプロセスなら呼べるので、受け取り側は引数を 64 バイトまでの正規の `NotifyKey` の識別子に限り、それ以外は無視して S_OK を返す。COM のスレッドで動くので `App` には触れず、キューに積んで `WM_NORIBA_OS_NOTIFY` を投げるだけにする。効果は本物のクリック (前に出す、既存の端末を選ぶ) と同じ範囲に限る |
| PTY / シェル / 環境変数 | 一部変わる | シェルはパッケージの外で動く (spike H1)。子の PATH の作り方 (`viewer/session_env.rs`、フォルダーを末尾に足す) と WSL に渡す `NORIBA_CLI=<フォルダー>\noriba-cli.exe` の形は変えない。変わるのはフォルダーだけ: パッケージでは `%LOCALAPPDATA%\Microsoft\WindowsApps` (エイリアスのフォルダー) にする。exe のある版番号入りの `Program Files\WindowsApps` の下は WSL から実行できない (`Permission denied`、実測) が、エイリアスは WSL から動く。パッケージでなければ今まで通り exe のフォルダー |
| 暗号 (`noriba-messaging`) | 変更なし | |
| WebView2 | 変更なし | `msedgewebview2.exe` は noriba と同じパッケージ ID で動き、ビューアは今と同じく動く (spike H6) |
| リンク / OSC | 変更なし | |
| **ファイアウォール** | **変わる** | MSIX は `noriba.exe` の受信を TCP / UDP の全ポート・全プロファイルで、インストール時に許す。今のパッケージでない noriba では、利用者が確認画面で「許可」を押したときと同じ状態。違いは、確認画面なしに開くこと |
| **コード署名の鍵** | **新規** | xtask が `Cert:\CurrentUser\My` に自己署名の証明書を作る。この鍵で署名したパッケージは、証明書を `LocalMachine\TrustedPeople` に入れた PC で信頼される |
| **restricted capability** | **新規** | `runFullTrust` と `unvirtualizedResources`。パッケージでない noriba と同じ権限で、それ以上ではない |
| **PATH のエイリアス** | **新規** | `%LOCALAPPDATA%\Microsoft\WindowsApps\noriba-cli.exe` ができる |

レビューで確かめること:

1. ファイアウォールの規則は `noriba.exe` だけに付く (`Executable="noriba.exe"`)。`noriba-cli.exe` には付かない。方向は受信だけで、送信の規則は足さない。
2. 待ち受けるのは、今と同じメッセージングの TCP、mDNS、UDP の lookup ポートだけ。どの受信も CPace の認証 (ADR 0038) を通るまで、何も受け付けない。これは変えない。
3. xtask が作る証明書は、キーの用途が `DigitalSignature`、拡張キー用途がコード署名 (`1.3.6.1.5.5.7.3.3`) だけ、`Basic Constraints` は CA でない。秘密鍵は書き出せない (`-KeyExportPolicy NonExportable`)。ファイルにも書き出さず (`.pfx` を作らない)、書き出すのは公開鍵の `.cer` だけ。
4. xtask は `LocalMachine` の証明書ストアに書かない (管理者の操作は、コマンドを表示するだけ)。README に、spike 用でない限り証明書を信頼に入れたままにする意味と、消し方を書く。
5. 仮想化を切る理由が、noriba 本体のデータをパッケージでない noriba と同じ場所に置くことだけであること (シェルのためではない)。
6. `noriba-cli` のエイリアスは、パッケージの `noriba-cli.exe` だけを指す。noriba が子の PATH に足すフォルダーは、パッケージでは `%LOCALAPPDATA%\Microsoft\WindowsApps` で、末尾に足すだけ。
7. COM の通知アクティベーター (`platform/windows/toast_activator.rs`) の `Activate` は、引数を 64 UTF-16 単位までしか受け付けず、正規の綴りの `NotifyKey` だけを通す。キューに積んで `WM_NORIBA_OS_NOTIFY` を投げるだけで、`App` には触れない。登録するのはパッケージの noriba だけで、パッケージでない noriba は何も登録しない。2 つ目の起動の引数は捨てる (パッケージでは `-ToastActivated` だけが不明な引数にならない)。
8. PowerShell は `-NoProfile -NonInteractive` で呼び、利用者のプロファイルや履歴に触らない。

## 5. 詳細設計

### 5.1 `cargo xtask bundle` (Windows)

```
cargo xtask bundle [--install] [--sign <thumbprint>]
```

macOS の動きはそのまま。Windows では次の順に進む。どこかで失敗したら、メッセージを出して終了コード 1 で終わる。

1. **Windows SDK を探す**。`%ProgramFiles(x86)%\Windows Kits\10\bin\` の下の `10.*` フォルダーのうち、`x64\makeappx.exe` と `x64\signtool.exe` の両方がある一番新しい版を使う。なければ「Windows SDK (MSIX Packaging Tools / Signing Tools) を入れてください」と出して終わる。
2. **版を決める**。`read_gui_version` (今の `plist.rs`) → `bundle_version` で pre-release を落とし (`0.14.0-rc.1` → `0.14.0`)、`A.B.C.0` にする。数字でない部分や 4 つ以上の部分があれば終わる。
3. **release ビルド**。`cargo build --release -p noriba-gui` (`noriba.exe` と `noriba-cli.exe` の両方)。
4. **証明書を決める** (§5.4)。
5. **レイアウトを作る**。`target/bundle/msix/` を作り直し、`noriba.exe`、`noriba-cli.exe`、`Assets\*.png` (§5.3)、`AppxManifest.xml` (§5.2) を置く。
6. **パックする**。`makeappx pack /o /d target\bundle\msix /p target\bundle\noriba-<A.B.C>-x64.msix`。
7. **署名する**。`signtool sign /fd SHA256 /sha1 <thumbprint> /s My <msix>` (CurrentUser の My ストア)。
8. **公開鍵を書き出す**。`target/bundle/noriba-msix-signing.cer`。
9. **信頼を確かめる**。証明書が `LocalMachine\TrustedPeople` か `LocalMachine\Root` にあるかを読む。なければ、管理者の PowerShell で実行する 1 行 (`Import-Certificate -FilePath <cer> -CertStoreLocation Cert:\LocalMachine\TrustedPeople`) を表示する。
10. **`--install` のとき** (invariants §15 の App Bundle Installation「noriba と確かめられないものや、動いているものは置き換えない」を Windows でも守る)。
    - 同じ PackageFamilyName の noriba が動いていたら、入れずに「noriba (MSIX) を終了してから実行してください」と出して終わる。動いている間は、`Add-AppxPackage` 自体が `0x80073D02` で失敗する (spike H7)。
    - 置き換えるのは Identity Name が `TablyRocks.noriba` のパッケージだけ。`Add-AppxPackage` は同じ名前と Publisher のパッケージしか更新しないので、ほかのアプリを置き換えることはない。
    - 信頼されていなければ、入れずに手順 9 のコマンドを出して終わる。
    - それ以外は `Add-AppxPackage <msix>` を実行する。パッケージでない noriba (`~/.cargo/bin` や `target`) には触らない。

`--sign` の意味は OS で違う (macOS は codesign の identity、Windows は証明書の拇印)。そのことは `cargo xtask` の usage に書く。

### 5.2 manifest

`fn appx_manifest(input: &ManifestInput) -> String` (純粋な関数、`ManifestInput { version, publisher }`) が組み立てる。spike の最後の manifest から spike 用の部品 (`probe` / `probeps`) を除き、名前を本番にしたもの:

| 要素 | 値 |
|---|---|
| `Package` の名前空間 | 既定 (foundation/windows10)、`uap`、`uap3`、`desktop`、`desktop2`、`desktop6`、`rescap`。`IgnorableNamespaces="uap uap3 desktop desktop2 desktop6 rescap"` |
| `Identity` | `Name="TablyRocks.noriba"`、`Publisher="<証明書のサブジェクト>"`、`Version="A.B.C.0"`、`ProcessorArchitecture="x64"` |
| `Properties` | `DisplayName` = `noriba`、`PublisherDisplayName` = `tablyrocks`、`Logo` = `Assets\StoreLogo.png`、`desktop6:RegistryWriteVirtualization` = `disabled`、`desktop6:FileSystemWriteVirtualization` = `disabled` |
| `Dependencies` | `TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19045.0" MaxVersionTested="10.0.26100.0"` |
| `Resources` | `Resource Language="en-us"` |
| `Application Id="noriba"` | `Executable="noriba.exe"`、`EntryPoint="Windows.FullTrustApplication"`。`uap:VisualElements` は `DisplayName="noriba"`、`Description="noriba"`、`BackgroundColor="transparent"`、`Square150x150Logo="Assets\Square150x150Logo.png"`、`Square44x44Logo="Assets\Square44x44Logo.png"` で、スタートメニューに出る。`uap3:Extension Category="windows.appExecutionAlias"` (`Executable="noriba.exe"`、`EntryPoint="Windows.FullTrustApplication"`) の中に `desktop:ExecutionAlias Alias="noriba.exe"` |
| `Application Id="cli"` | `Executable="noriba-cli.exe"`。`uap:VisualElements` は上と同じで、`DisplayName="noriba-cli"`、`Description="noriba-cli"`、`AppListEntry="none"`。エイリアスは `desktop:ExecutionAlias Alias="noriba-cli.exe"` (1 つの `Application` に置けるエイリアスは 1 つだけ、spike) |
| `Package` 直下の `Extensions` | `desktop2:FirewallRules Executable="noriba.exe"` に `Rule Direction="in" IPProtocol="TCP" Profile="all"` と `IPProtocol="UDP"` の 2 つ (`Application` の中に置くと `makeappx` が拒否する、spike) |
| `Capabilities` | `internetClientServer`、`privateNetworkClientServer`、`rescap:runFullTrust`、`rescap:unvirtualizedResources` |

Publisher などの文字列は XML のエスケープを通す (`plist.rs` の `xml_escape` と同じ考え方で、`"` も含める)。証明書のサブジェクト (`CN=..., O=...`) には `,` や `"` が入りうるため。

`MaxVersionTested` は spike で使った SDK の版 (`10.0.26100.0`) に固定する。SDK を上げたときに見直す。

### 5.3 ロゴ

manifest が求める 3 つの PNG を、`crates/noriba-gui/assets/msix/` に置いてリポジトリに入れる。

| ファイル | 大きさ |
|---|---|
| `StoreLogo.png` | 50×50 |
| `Square44x44Logo.png` | 44×44 |
| `Square150x150Logo.png` | 150×150 |

`noriba-1024.png` から一度だけ縮小して作る。xtask に画像処理の依存は入れない。xtask はコピーするだけ。手で作ったことと元の画像は、`assets/msix/README.md` に 2 行で書く。

### 5.4 証明書

拇印は次の順で決める。

1. `--sign <thumbprint>`
2. 環境変数 `NORIBA_MSIX_CERT` (拇印)
3. `Cert:\CurrentUser\My` にある、FriendlyName が `noriba MSIX signing` の証明書 (有効期限内、拡張キー用途がコード署名)。複数あれば一番新しいもの。
4. どれもなければ作る。

```powershell
New-SelfSignedCertificate -Type Custom -Subject 'CN=noriba self-signed' -FriendlyName 'noriba MSIX signing' `
  -KeyUsage DigitalSignature -KeyExportPolicy NonExportable -NotAfter (Get-Date).AddYears(5) `
  -CertStoreLocation 'Cert:\CurrentUser\My' `
  -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
```

1 と 2 で指定された証明書が `Cert:\CurrentUser\My` にない場合や、コード署名の拡張キー用途がない場合は、作らずに終わる。

有効期限は 5 年 (`New-SelfSignedCertificate` の既定は 1 年)。期限が切れると 3 の検索に当たらなくなり、同じサブジェクトの新しい証明書が作られる。Publisher は変わらないので更新としては入るが、新しい証明書をもう一度信頼に入れる必要がある (手順 9 のコマンドがまた表示される)。README にこのことを書く。

Publisher には、決まった証明書のサブジェクトをそのまま使う (`signtool` は manifest の Publisher との一致を求める)。PowerShell とのやりとりは JSON (`ConvertTo-Json`) にし、xtask はそれを serde で読む。

PowerShell は Windows PowerShell 5.1 (`powershell.exe -NoProfile -NonInteractive`) を使う。spike の作業中に、Git Bash から起動した 5.1 が `Microsoft.PowerShell.Security` を読み込めないことがあった (`ConvertTo-SecureString` が見つからない、spike の findings の「そのほか」)。§5.4 の手順は `pfx` もパスワードも使わないので、この cmdlet は要らない。`New-SelfSignedCertificate` (PKI モジュール) と `Get-ChildItem Cert:\` が 5.1 で動くことは、実装で確かめる。動かない環境では `pwsh` を使う。

### 5.5 noriba 本体: パッケージの ID

新しいモジュール `crates/noriba-gui/src/platform/windows/package.rs`:

- `pub fn package_family_name() -> Option<String>`: `GetCurrentPackageFamilyName` を、`PACKAGE_FAMILY_NAME_MAX_LENGTH + 1` の固定のバッファで呼び、結果を `OnceLock` にしまう (プロセスの中で調べるのは 1 回だけ)。`APPMODEL_ERROR_NO_PACKAGE` (15700) なら `None`。`windows` クレート (`=0.62.2`) に `Win32_Storage_Packaging_Appx` の feature を足す。
- テストのプロセスはパッケージでないので、いつも `None` になる。
- `platform/windows/mod.rs` はすでに 1,646 行ある。足すのは `mod package;` の 1 行だけにし、中身は `package.rs` に置く。

OS によらない純粋な関数を `crates/noriba-gui/src/platform/identity.rs` に置く (テストできるように、パッケージ名は引数で受け取る):

```rust
/// What noriba keys its single-instance lock, tray icon and notification group on.
pub fn instance_key(package_family: Option<&str>, exe: &Path) -> String
/// The AUMID toasts are posted under, and whether noriba registers it in HKCU itself.
pub fn toast_identity(package_family: Option<&str>) -> ToastIdentity // { aumid: String, register_in_hkcu: bool }
```

- `instance_key(None, exe)` は今の `instance_key_for_exe(exe)` と同じ値を返す (パッケージでない noriba のキーは変えない)。
- `instance_key(Some(pfn), _)` は `"package:" + pfn` に `exe_hash_key` と同じ FNV-1a をかけ、同じ `format!("{:016x}")` の 16 桁の 16 進にした値 (tray の GUID は、キーを 16 桁の 16 進として読む、`status_item.rs` `tray_guid`)。Windows で `exe_hash_key` がパスを小文字にする処理も、そのまま通ってかまわない。版が変わっても同じ値で、パッケージでない noriba のキーとは一致しない。
- `toast_identity(None)` は `{ aumid: "rocks.tably.noriba", register_in_hkcu: true }` (今のまま)。
- `toast_identity(Some(pfn))` は `{ aumid: "<pfn>!noriba", register_in_hkcu: false }`。`noriba` は §5.2 の `Application Id`。

**通知のクリック (パッケージ)。** パッケージのアプリの通知のクリックは、トースト・オブジェクトの `Activated` ではなく、マニフェストの `ToastNotificationActivation` が指す COM のクラスに届く。CLSID は `5BE4FBAB-4319-4E28-81E6-EE20C3FA2429` で (マニフェストでは波括弧を付けない。スキーマがそう要求する)、`platform/identity.rs` の `TOAST_ACTIVATOR_CLSID` と xtask のマニフェストに 1 つずつ書き (xtask のテストが両方の一致を確かめる)、マニフェストは `windows.toastNotificationActivation` と `windows.comServer` (`noriba.exe`、`Arguments="-ToastActivated"`) を `noriba` の `Application` に宣言する。noriba は起動時 (`os_notify::init`、パッケージのときだけ) に専用のスレッドで MTA を初期化し、`CoRegisterClassObject(CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE)` でクラスを登録してスレッドを止めておく。`Activate` は COM のスレッドで呼ばれるので、識別子を検証して `CLICKED` に積み、メインウィンドウへ `WM_NORIBA_OS_NOTIFY` を投げるだけにする (メインウィンドウは、クリックのときに `noribaWindowClass` を探す。まだなければ捨てる)。登録に失敗したら warn を出して続ける。そのときクリックは `noriba.exe -ToastActivated` を起動し、起動中の noriba があれば、今までの単一起動の仕組みで前に出るだけ。`WM_COPYDATA` で 2 つ目のプロセスから渡す案は試したが、再起動したプロセス経由ではフォアグラウンド権が安定せず (通知センターからのクリックでタスクバーが点滅するだけ)、やめた。

さらに、このプロセスのキーを 1 か所で決める `pub fn this_instance_key() -> String` を `platform` に置く。中身は `instance_key(<Windows では package_family_name()、macOS では None>, current_exe())` を `OnceLock` にしまったもの。今 `instance_key_for_exe(current_exe)` を呼んでいる所は、すべてこれに置き換える。

| 所 | 変更 |
|---|---|
| `platform/single_instance.rs` `acquire_single_instance` (両 OS 共通) | `this_instance_key()` |
| `main_windows.rs` の `notify_key` | `this_instance_key()` |
| `main_macos.rs` の `notify_key` | `this_instance_key()` (macOS は `None` を渡すので値は今と同じ) |
| `platform/windows/status_item.rs` `this_tray_guid` | `this_instance_key()` |
| `viewer/ipc.rs` `endpoint_for_this_process` (パイプ名 `noriba-<key>-<pid>`) | `this_instance_key()`。pid が付くので動きは変わらないが、キーの作り方を 1 つにそろえる |

`instance_key_for_exe` は、テストと `this_instance_key` の中からだけ使う。

`platform/windows/os_notify.rs` の変更:

- `init(instance_key)` を `init(instance_key, identity: ToastIdentity)` にし、AUMID を `Host` にしまう。`pub const AUMID` を直接読む 5 か所は、すべて `Host` の AUMID に置き換える。
  - `set_reg` のレジストリのキー
  - `remove_group` (`RemoveGroupWithId`)
  - `refresh_availability` (`CreateToastNotifierWithId(...).Setting()`)
  - `apply_one` の `Remove` (`RemoveGroupedTagWithId`)
  - `show` (`CreateToastNotifierWithId(...).Show`)
- `register_in_hkcu` が false のときは、`write_icon` と `set_reg` を呼ばず、`Host.registered` を `true` にする。今は `registered` が false だと、`refresh_availability` が WinRT を呼ぶ前に `Unavailable(RegistrationFailed)` を返す。そのため、登録を飛ばすだけだと、パッケージでは通知が 1 つも出なくなる。
- `main_windows.rs` は `toast_identity(package_family_name())` を `init_os_notifications` に渡す。

spike で表示を確かめたのは `CreateToastNotifier()` (ID なし) だけ。`CreateToastNotifierWithId("<pfn>!noriba")` でも同じに出ることは、実装の最初の手動確認で確かめる。出なければ、パッケージのときは ID なしの `CreateToastNotifier()` と `History()` の ID なしの呼び方に切り替える (計画で手順を分けておく)。

### 5.6 exe のリソース

`crates/noriba-gui/build.rs` の winres (0.1.12) に次を足す。今は `set_icon` だけで、FileDescription と ProductName は winres の既定の `CARGO_PKG_NAME` (`noriba-gui`) になっている。winres のリソースは `noriba.exe` にだけリンクされる (main と同じ) ので、`noriba-cli.exe` には版情報のリソースがない。`noriba-cli` は待ち受けないので、ファイアウォールの確認に名前が出ることもない。spike の推奨 5 にあった「`noriba-cli` には別の FileDescription」は、この仕組みではできないので見送る。

| キー | 値 |
|---|---|
| `FileDescription` | `noriba` |
| `ProductName` | `noriba` |
| `FileVersion` / `ProductVersion` | winres が `CARGO_PKG_VERSION` から入れる今の値のまま |

### 5.7 ファイルの分け方 (~1,000 行)

| ファイル | 中身 | 見込み |
|---|---|---|
| `xtask/src/bundle/mod.rs` | OS で振り分ける。Windows の `bundle` を `msix::bundle` に渡す | 今の 199 行 + 少し |
| `xtask/src/bundle/msix/mod.rs` | 手順 1〜10 の流れ | 〜250 行 |
| `xtask/src/bundle/msix/manifest.rs` | `appx_manifest`、`msix_version`、テスト | 〜250 行 |
| `xtask/src/bundle/msix/sdk.rs` | SDK の版の選び方 (純粋な関数 + 探す処理)、テスト | 〜120 行 |
| `xtask/src/bundle/msix/cert.rs` | 証明書の決め方の順番 (純粋な関数)、PowerShell とのやりとり、テスト | 〜250 行 |
| `crates/noriba-gui/src/platform/identity.rs` | `instance_key`、`toast_identity`、`this_instance_key`、テスト | 〜150 行 |
| `crates/noriba-gui/src/platform/windows/package.rs` | `package_family_name` | 〜50 行 |

xtask の増分はテスト込みで 800〜900 行。触るほかのファイルは、`platform/windows/mod.rs` (1,646 行、`mod package;` の 1 行だけ) を除いて 1,000 行に余裕がある (`os_notify.rs` 543、`status_item.rs` 600、`single_instance.rs` 217、`main_windows.rs` 307)。

## 6. 検証戦略

### 6.1 自動テスト (TDD)

- **xtask (どの OS でも走る純粋な関数)**
  - `appx_manifest`: §5.2 の表の 1 行ごとに、その要素と値があること。仮想化を切る 2 行、`unvirtualizedResources`、`FirewallRules` が `Package` 直下にあること、`Application` が 2 つでそれぞれエイリアスが 1 つずつであること、Publisher の `,` `"` `&` `<` がエスケープされること。出力が XML として読めること (`roxmltree` などの依存は入れず、開き / 閉じタグの対応を確かめる小さな関数で済ませる。済ませられなければ計画で依存の追加を検討する)。
  - `msix_version`: `0.14.0` → `0.14.0.0`、`0.14.0-rc.1` → `0.14.0.0`、`1.2` / `a.b.c` / `65536.0.0` は拒否 (MSIX の各部は 0〜65535)。
  - SDK の選び方: `10.0.22621.0` と `10.0.26100.0` があれば後者、ツールが欠けた版は飛ばす、1 つもなければエラー。
  - 証明書の順番: `--sign` → `NORIBA_MSIX_CERT` → FriendlyName → 作る。空白だけの値は無いのと同じ。
  - オプション: macOS の既存のテストはそのまま。`bundle_is_macos_only_elsewhere` (今は `cfg(not(target_os = "macos"))`) は、Windows で `bundle()` が動くようになると release ビルドを走らせてしまうので、必ず変える。Windows と macOS 以外でしか走らないテストは QA のホストで走らないので、このテストは消し、`docs/qa/app-bundle.toml` の BUNDLE-007 の `tests` からも外す。
  - `--install` の拒否: 同じ PackageFamilyName の noriba が動いているとき、信頼されていないときに、入れずに終わる判定 (純粋な関数)。
  - `os_notify`: `register_in_hkcu = false` のとき `registered` が true になり、availability が `RegistrationFailed` にならないこと (純粋な部分に切り出してテストする)。
- **noriba-gui (どの OS でも走る)**
  - `instance_key(None, exe) == instance_key_for_exe(exe)`。
  - `instance_key(Some(pfn), a) == instance_key(Some(pfn), b)` (exe のパスが違っても同じ)、パッケージなしのキーとは違う。
  - `toast_identity` の 2 通り。
- **noriba-gui (Windows)**: テストのプロセスで `package_family_name()` が `None` を返すこと。

### 6.2 手動の確認 (Windows、spike と同じ手順)

手動の確認は Gate の完了条件ではない。spec の主張を裏付けるために、実装の最後に 1 回行う。

1. `cargo xtask bundle` → 表示されたコマンドで証明書を信頼 → `cargo xtask bundle --install` → スタートメニューから noriba を起動できる。
2. 外のシェルで `noriba-cli --help` が動く (エイリアス)。noriba の中のシェルで `noriba-cli view open README.md` が動く。WSL のシェルでも動く (`NORIBA_CLI` が `/mnt/c/Users/<user>/AppData/Local/Microsoft/WindowsApps/noriba-cli.exe` を指す。`Program Files\WindowsApps` の下は WSL から実行できないので、エイリアスのフォルダーにする)。
3. 通知が出て、クリックで noriba が前に出て、その端末が選ばれる (§5.5 の `WithId` の確認を含む)。パッケージでは、クリックは COM の通知アクティベーター (§5.5) が受け取る。バナーと通知センターの両方で見る。
4. 初めて入れた状態 (`%APPDATA%\noriba` がない) でも、設定が `%APPDATA%\noriba` に作られる。`%LOCALAPPDATA%\Packages\TablyRocks.noriba_*\LocalCache` に noriba のフォルダーができない。
5. 他の PC とメッセージングがつながり、ファイアウォールの確認画面が出ない。版を上げて入れ直しても出ない。
6. tray アイコンを「常に表示」にし、版を上げて入れ直しても表示されたまま。
7. 乗り換え: 本物の `%APPDATA%\noriba` と Credential Manager のパスコードを、MSIX 版がそのまま読む。この確認では、利用者のデータを書き換えない (読めることを見るだけ)。やる前に洋一郎さんに確かめる。

### 6.3 QA マニフェスト

- `docs/qa/app-bundle.toml` (今の bundle のテストの置き場所) に、xtask の自動テスト (manifest の中身、版、SDK、証明書の順番、`--install` の拒否) を足す。BUNDLE-007 から `bundle_is_macos_only_elsewhere` を外す。
- `docs/qa/startup-exit.toml` (単一インスタンス) に `instance_key` のテスト、`docs/qa/status-item.toml` に tray のキーのテスト、`docs/qa/os-notify.toml` に `toast_identity` と `registered` のテストを足す。
- §6.2 の手動の確認は、手動の項目として足す。

### 6.4 noriba-gallery

画面の変更はないので、gallery の先行検証はしない。

## 7. ADR の要否

- **ADR 0044 (新規)**: "Windows is distributed as a full-trust MSIX built by `cargo xtask bundle` (write virtualization disabled, package firewall rules for all profiles, package-identity keys, self-signed by default; Store submission deferred)"。配り方という全体の決まりで、OS の仕組み (MSIX、restricted capability) を採り入れ、セキュリティの形 (ファイアウォール、署名の鍵) を決める。退けた案: zip、MSI / Inno、テンプレートファイル、`cargo-packager`、ファイアウォール規則なし、プライベートだけの規則、`noriba-cli` の別名、手で作る証明書。
- **既存の決まりを狭める**: `.agents/rules/invariants.md` §11 の "The HKCU AUMID `rocks.tably.noriba` is written on every boot" と "One Icon per Exe Path"、§15 の "The key is a fixed FNV-1a of the canonical exe path" は、パッケージのときに変わる。ADR 0044 に書き、invariants の該当行を「パッケージでないとき」と「パッケージのとき (PackageFamilyName)」に書き分ける。§15 の "App Bundle Installation" は、Windows の `--install` にも広げる (§5.1 の手順 10)。
- [ADR 0015](../../adr/0015-macos-distribution-adhoc-signed-bundle.md) (macOS の配り方) とは矛盾しない。ADR 0044 から参照する。
- [ADR 0012](../../adr/0012-bundle-modern-conpty-host.md) (ConPTY の同梱): パッケージでも同じに動いた (spike H2)。変更なし。

## 8. レビューと承認ゲート

1. この spec を洋一郎さんがレビューし、承認したら commit する (`docs: add design spec for MSIX packaging (#399)`)。
2. 承認後に `noriba-plan` で計画を書く。§5.5 の通知の `WithId` の確認は、計画の早い手順に置く。
3. ADR 0044 は、spec の承認後、PR を Ready にする前に、同じブランチで英語で書く。
4. PR は Security Review: Required として、§4 の 7 項目をレビューで確かめる。
