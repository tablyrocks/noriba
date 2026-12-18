# Spike: noriba を MSIX にしたときのふるまい

- **Date**: 2026-12-18
- **Related Issue**: #399 (Windows: package noriba as an MSIX that can go to the Microsoft Store, verified by sideloading with a self-signed certificate)
- **Status**: Completed (Feasible: manifest で書き込みの仮想化を切り、ファイアウォール規則をパッケージで入れ、通知をパッケージの ID に切り替えれば、今の noriba のままターミナルとして困らずに動く)

## 1. Hypothesis & Objective

noriba は今、ソースからのビルドでしか入れられない。#399 は Store に出せる形の MSIX を作り、自己署名でサイドロードして確かめる。パッケージにしたデスクトップアプリはアプリのコンテナの中で動くので、今の noriba が「パッケージでない exe」を前提にしている所が壊れないかを先に確かめたかった。

| # | 仮説 |
|---|---|
| H1 | パッケージ内のシェルから `%APPDATA%` / `%LOCALAPPDATA%` / `HKCU` に書いたものが、パッケージの外からも見える |
| H2 | 同梱の ConPTY (`conpty.dll` + `OpenConsole.exe`) がパッケージ内でも使われる |
| H3 | `noriba-cli` が実行エイリアスから、また noriba 内のシェルから呼べる |
| H4 | 実行エイリアスで起動すると呼び出し元の環境変数が引き継がれる (`NORIBA_DEV_PROFILE` が効く) |
| H5 | トースト通知が出る |
| H6 | WebView2 のビューアが動く |
| H7 | 単一インスタンスが、パッケージの版を上げても正しく動く |
| H8 | メッセージング (mDNS + TCP) が他の PC とつながる。版を上げてもつながる |

## 2. Experiment & Methodology

Windows 11 Pro 10.0.26300 (開発者モード オン、管理者でないシェル)、Windows SDK 10.0.26100 (`makeappx.exe` / `signtool.exe`)。本番のコードには手を入れていない。使い捨てのスクリプトは scratchpad に置き、このコミットには含めない。

- `cargo build -p noriba-gui` (debug) の `noriba.exe` と `noriba-cli.exe` をレイアウト用のフォルダーにコピーし、`crates/noriba-gui/assets/noriba-256.png` から縮小したロゴと、手書きの `AppxManifest.xml` を置いた。
- 調べるための部品として、`cmd.exe` と `powershell.exe` のコピー (`probe-cmd.exe` / `probe-ps.exe`) もパッケージに入れ、実行エイリアスからパッケージの ID 付きで動かせるようにした。
- 普段の noriba (`~/.cargo/bin/noriba.exe`) とぶつからないように、エイリアスは `noriba-spike.exe` / `noriba-cli-spike.exe` にした。データは `NORIBA_DEV_PROFILE` (debug ビルドでのみ有効) で scratchpad に分けた。
- 前半は署名なしで `Add-AppxPackage -Register` (開発者モード)、後半は `New-SelfSignedCertificate` (`CN=NoribaSpike`、コード署名用) で署名した `.msix` を、証明書を `LocalMachine\TrustedPeople` に入れて (管理者で 1 回) `Add-AppxPackage` した。インストール先は `C:\Program Files\WindowsApps\TablyRocks.NoribaSpike_<ver>_x64__pf6y0s4e0g57m`。
- 版は 0.14.0.0 → 0.14.0.1 → 0.14.0.2 → 0.14.0.3 と上げた。
- 書き込みの仮想化は manifest を 3 通りにして比べた: `none` (何も指定しない)、`wt` (Windows Terminal と同じ `desktop6:RegistryWriteVirtualization disabled` + `unvirtualizedResources`)、`all` (`wt` に `desktop6:FileSystemWriteVirtualization disabled` を足す)。
- プロセスのパッケージ ID は `GetPackageFullName` (`OpenProcess` + P/Invoke)、親子関係は `Win32_Process`、ログは `NORIBA_TRACE_LOG` で見た。
- H5 / H6 / H8 は洋一郎さんに画面を見てもらった。H8 の相手は別の PC の普段の noriba v0.14.0 で、同じ名前 (`msix-spike`) と同じパスコードのプロジェクトを作り、`msg join` / `msg list` / `msg send --role spike` を使った。

## 3. Findings & Raw Evidence

### 結果の一覧

| # | 結果 |
|---|---|
| H1 | ✅ シェルと `OpenConsole.exe` はパッケージの外で動く (ID なし) ので、manifest によらず書き込みは本物に届く。ただし noriba 本体 (ID あり) の書き込みは、`all` にしないと一部が隠れたコピーに入る (下記) |
| H2 | ✅ `ConPTY: bundled console host path=...\conpty\1.25.260930003\conpty.dll`、`OpenConsole.exe` は noriba の子 |
| H3 | ✅ `WindowsApps` の下の `noriba-cli.exe` は、パッケージの外のシェルからフルパスで実行できる。エイリアスからも実行できる |
| H4 | ✅ エイリアスで起動した noriba が `NORIBA_DEV_PROFILE` を読み、そのフォルダーに設定・ConPTY・WebView2 のデータを作った |
| H5 | ❌ 今のコードでは通知が出ない (タスクバーの点滅だけ)。パッケージの ID に切り替えれば出る (下記) |
| H6 | ✅ `noriba-cli view open README.md` で README が表示された。`msedgewebview2.exe` は noriba と同じパッケージ ID を持つ |
| H7 | ✅ 同じ版の 2 回目の起動はすぐ終わり、1 つのまま。動いている間の更新はインストール自体が拒否される。閉じて更新すると新しいパスで起動し、単一インスタンスも効く |
| H8 | ✅ つながった。ただし版を上げるたびにファイアウォールの確認画面が出直す。manifest の `desktop2:FirewallRules` で解消した (下記) |

### H1: 書き込みの仮想化

`probe-cmd.exe` (パッケージの ID あり) から書いて、外の PowerShell で読んだ結果 (開発者モードでの登録):

| manifest | `%APPDATA%` | `%LOCALAPPDATA%` | `%USERPROFILE%` | `HKCU\Software` |
|---|---|---|---|---|
| `none` | ❌ `...\Packages\<pfn>\LocalCache\Roaming\` に入る | ❌ `...\LocalCache\Local\` に入る | ✅ | ✅ |
| `wt` | ❌ 同上 | ❌ 同上 | ✅ | ✅ |
| `all` | ✅ | ✅ | ✅ | ✅ |

署名した `.msix` (`all`) でも 4 つとも ✅ だった。Windows Terminal は `RegistryWriteVirtualization` だけを切っていて、ファイルの仮想化は切っていない。なので Windows Terminal と同じにしても AppData の書き込みは防げない。

`none` での隠れたコピーへの振り分けは、次のルールだった (`probe-cmd.exe` で確かめた):

| 場合 | 結果 |
|---|---|
| 外で先に作ったフォルダーに新しいファイルを書く | 本物に書かれる |
| 外で先に作ったファイルを書き換える | 本物に書かれる |
| `%APPDATA%` 直下に新しいフォルダーやファイルを作る | 隠れたコピーに入る |

つまり `none` のままだと、今の noriba から乗り換えた人 (`%APPDATA%\noriba` がもうある) では本物に書かれる。一方、初めて入れた人では noriba の設定・`conpty`・`browser` が隠れたコピーに入り、外の `noriba-cli` やシェル、パッケージでない noriba からは見えない。人によってふるまいが変わる。

パッケージの noriba のシェルで (`none`、開発者モード) `%APPDATA%` へのファイルと `HKCU\Software\NoribaSpikeShell` への値を書くと、どちらも外から見えた。`GetPackageFullName` の結果は次のとおり (署名版の `all` でも同じ):

```
20488 : TablyRocks.NoribaSpike_0.14.0.0_x64__pf6y0s4e0g57m   (noriba.exe)
36336 : (no package)                                          (OpenConsole.exe)
24596 : (no package)                                          (powershell.exe)
38608 : TablyRocks.NoribaSpike_0.14.0.0_x64__pf6y0s4e0g57m   (msedgewebview2.exe)
```

portable-pty 0.8.1 は `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` だけを付けて `CreateProcessW` を呼んでいて、パッケージから抜ける指定はしていない。それでもシェルはパッケージの ID を持たなかった。`all` の manifest でも `none` の manifest でも同じだった。

パスコードは、パッケージの noriba が Credential Manager に `noriba-dev/passcode/<uuid>` として書き、外の `cmdkey /list` から見えた。

### H5: 通知

今のコードは、起動時に `HKCU\Software\Classes\AppUserModelId\rocks.tably.noriba` を登録し、`ToastNotificationManager::CreateToastNotifierWithId("rocks.tably.noriba")` で通知を出す (`crates/noriba-gui/src/platform/windows/os_notify.rs`)。パッケージの noriba で OSC 9 を出すと、通知は出ずタスクバーが点滅しただけで、ログに警告もなかった。

`probe-ps.exe` (パッケージの ID あり) から WinRT を直接呼んだ結果:

```
custom-aumid setting:                  <- 空
custom-aumid show: ok                  <- 例外なし、しかし表示されない
package-identity setting: Enabled      <- CreateToastNotifier() (ID なし)
package-identity show: ok              <- 表示された
```

パッケージの中からは、独自の AUMID の通知はエラーなしで捨てられる。パッケージ自身の ID (`CreateToastNotifier()`、AUMID は `<PackageFamilyName>!<Application Id>`) なら出る。

### H7: 版の更新

```
=== update while 0.14.0.0 runs ===
add error: Deployment failed with HRESULT: 0x80073D02, 変更されるリソースが現在使用中であるため、パッケージをインストールできませんでした。
```

閉じてから 0.14.0.1 を入れると、`..._0.14.0.0_...` のフォルダーは消え、`..._0.14.0.1_...\noriba.exe` で起動した。もう一度起動すると、2 つ目のプロセスはすぐ終わった。単一インスタンスと通知のキーは `current_exe()` から作るので版ごとに変わるが、古い版と新しい版が同時に動くことは、普通の更新では起きない。

### H8: メッセージングとファイアウォール

0.14.0.1 で `msg join --role spike` すると、Windows セキュリティの確認画面が出た。許可すると、他の PC の `msg list` に spike が出て、`msg send --role spike "hello from peer"` が届いた。待ち受けは `tcp 0.0.0.0:49761`、`udp :::5353`。できた規則は次のとおり。

```
noriba-gui | Inbound | Allow | Private, Public | program = C:\Program Files\WindowsApps\TablyRocks.NoribaSpike_0.14.0.1_x64__pf6y0s4e0g57m\noriba.exe
```

0.14.0.2 に上げると、起動直後にもう一度確認画面が出た。画面の文言は「パブリック ネットワークとプライベート ネットワークにこのアプリへのアクセスを許可しますか？ … Windows ファイアウォールにより noriba-gui の機能のいくつかがブロックされています。noriba-gui 発行元 不明」。許可したあとはつながった (`hello after update`)。

- 規則は版番号入りの exe のパスに結びつく。そのため版を上げるたびに確認画面が出直し、古い版の規則 (`TCP Query User{...}` / `UDP Query User{...}`) はフォルダーが消えても残る。
- 「noriba-gui」は exe の FileDescription から来ている。`crates/noriba-gui/build.rs` は winres でアイコンだけを設定していて、FileDescription はクレート名のままになっている。
- 「発行元 不明」は、`.msix` には署名したが、中の `noriba.exe` 自体には Authenticode 署名がないため。

0.14.0.3 では、manifest に次を足した。

```xml
<Extensions>
  <desktop2:Extension Category="windows.firewallRules">
    <desktop2:FirewallRules Executable="noriba.exe">
      <desktop2:Rule Direction="in" IPProtocol="TCP" Profile="all" />
      <desktop2:Rule Direction="in" IPProtocol="UDP" Profile="all" />
    </desktop2:FirewallRules>
  </desktop2:Extension>
</Extensions>
```

- `Application` の `Extensions` に置くと `makeappx` が拒否する (`The "windows.firewallRules" extension should be declared under <Package> extensions.`)。`Package` 直下に置く。
- 管理者でない `Add-AppxPackage` だけで、起動前に規則が 2 つ入った (`noriba spike | Inbound | Allow | Any | TCP` / `UDP`、名前はパッケージの DisplayName)。
- 起動して `msg join` しても確認画面は出ず、`msg send --role spike "hello with package rules"` が届いた。
- パッケージを外すと、この 2 つの規則も消えた。

### そのほかに分かったこと

- 1 つの `Application` に置ける `windows.appExecutionAlias` の `Extension` は 1 つだけ (`Category 属性の値が "windows.appExecutionAlias" の Extension 要素は、1 度のみ宣言する必要があります`)。`noriba.exe` と `noriba-cli.exe` の両方にエイリアスを付けるには、`noriba-cli` 用に `AppListEntry="none"` の `Application` を別に置く。
- 実行エイリアスは `%LOCALAPPDATA%\Microsoft\WindowsApps\` に置かれ、ここは PATH に入っている。`cargo install` した noriba の `noriba-cli` (`~/.cargo/bin`) と同じ名前のエイリアスを置くと、PATH の順番でどちらかが隠れる。
- `WindowsApps` の下のパッケージのフォルダーは、管理者でなくても中身を一覧できた。
- 署名のスクリプトを Git Bash から `powershell.exe` (5.1) で動かすと、`ConvertTo-SecureString` が「モジュール 'Microsoft.PowerShell.Security' を読み込むことができませんでした」で失敗した。同じスクリプトを PowerShell 7 から動かすと通った。
- `makeappx` は MinVersion `10.0.19045.0`、MaxVersionTested `10.0.26100.0` で通った。Windows 10 の実機と ARM64 は試していない。
- 試したのは debug ビルドと dev profile だけ。乗り換えた人の本物の `%APPDATA%\noriba` と Credential Manager の `noriba/passcode/<uuid>` を、パッケージの release ビルドが読むことは試していない (`all` では AppData が仮想化されないので、そのまま読めるはず)。
- `UDP 41100` (名前で指定した PC) は試していない。ただし `desktop2:Rule` の UDP は全ポートを許すので、規則としては含まれる。

### 最後に使った manifest (spike 用の部品を含む)

```xml
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
         xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
         xmlns:uap3="http://schemas.microsoft.com/appx/manifest/uap/windows10/3"
         xmlns:desktop="http://schemas.microsoft.com/appx/manifest/desktop/windows10"
         xmlns:desktop2="http://schemas.microsoft.com/appx/manifest/desktop/windows10/2"
         xmlns:desktop6="http://schemas.microsoft.com/appx/manifest/desktop/windows10/6"
         xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
         IgnorableNamespaces="uap uap3 desktop desktop2 desktop6 rescap">
  <Identity Name="TablyRocks.NoribaSpike" Publisher="CN=NoribaSpike" Version="0.14.0.3" ProcessorArchitecture="x64" />
  <Properties>
    <DisplayName>noriba spike</DisplayName>
    <PublisherDisplayName>noriba spike</PublisherDisplayName>
    <Logo>Assets\StoreLogo.png</Logo>
    <desktop6:RegistryWriteVirtualization>disabled</desktop6:RegistryWriteVirtualization>
    <desktop6:FileSystemWriteVirtualization>disabled</desktop6:FileSystemWriteVirtualization>
  </Properties>
  <Dependencies>
    <TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19045.0" MaxVersionTested="10.0.26100.0" />
  </Dependencies>
  <Resources>
    <Resource Language="en-us" />
  </Resources>
  <Applications>
    <Application Id="noriba" Executable="noriba.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="noriba spike" Description="noriba spike" BackgroundColor="transparent"
                          Square150x150Logo="Assets\Square150x150Logo.png" Square44x44Logo="Assets\Square44x44Logo.png" />
      <Extensions>
        <uap3:Extension Category="windows.appExecutionAlias" Executable="noriba.exe" EntryPoint="Windows.FullTrustApplication">
          <uap3:AppExecutionAlias><desktop:ExecutionAlias Alias="noriba-spike.exe" /></uap3:AppExecutionAlias>
        </uap3:Extension>
      </Extensions>
    </Application>
    <Application Id="cli" Executable="noriba-cli.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="noriba-cli spike" Description="noriba-cli spike" BackgroundColor="transparent" AppListEntry="none"
                          Square150x150Logo="Assets\Square150x150Logo.png" Square44x44Logo="Assets\Square44x44Logo.png" />
      <Extensions>
        <uap3:Extension Category="windows.appExecutionAlias" Executable="noriba-cli.exe" EntryPoint="Windows.FullTrustApplication">
          <uap3:AppExecutionAlias><desktop:ExecutionAlias Alias="noriba-cli-spike.exe" /></uap3:AppExecutionAlias>
        </uap3:Extension>
      </Extensions>
    </Application>
    <!-- probe / probeps: spike-only Applications for probe-cmd.exe / probe-ps.exe (aliases noriba-probe-cmd.exe / noriba-probe-ps.exe) -->
  </Applications>
  <Extensions>
    <desktop2:Extension Category="windows.firewallRules">
      <desktop2:FirewallRules Executable="noriba.exe">
        <desktop2:Rule Direction="in" IPProtocol="TCP" Profile="all" />
        <desktop2:Rule Direction="in" IPProtocol="UDP" Profile="all" />
      </desktop2:FirewallRules>
    </desktop2:Extension>
  </Extensions>
  <Capabilities>
    <Capability Name="internetClientServer" />
    <Capability Name="privateNetworkClientServer" />
    <rescap:Capability Name="runFullTrust" />
    <rescap:Capability Name="unvirtualizedResources" />
  </Capabilities>
</Package>
```

## 4. Architecture Recommendation

spec に持ち込むこと:

1. **manifest**: `runFullTrust` + `unvirtualizedResources`、`desktop6:RegistryWriteVirtualization` と `desktop6:FileSystemWriteVirtualization` の両方を `disabled` にする。ファイルの仮想化を切る理由は、シェルのためではなく (シェルはもともとパッケージの外で動く)、noriba 本体の設定・ConPTY・WebView2・クラッシュレポートを、パッケージでない noriba や `noriba-cli` と同じ本物の場所に置き、初めて入れた人と乗り換えた人のふるまいを揃えるため。Store の審査で `unvirtualizedResources` の理由を聞かれたら、これを答える。
2. **ファイアウォール**: `Package` 直下の `desktop2:FirewallRules` で `noriba.exe` の受信規則を入れる。版を上げても確認画面が出ず、アンインストールで消える。TCP / UDP をすべてのプロファイルにするか、ポートやプロファイルを絞るかは spec で決める (今のメッセージングの TCP ポートは動的、mDNS 5353、名前で指定した PC は UDP 41100)。
3. **通知**: パッケージで動いているか (`GetCurrentPackageFullName` が `APPMODEL_ERROR_NO_PACKAGE` 以外を返すか) を起動時に調べる。パッケージなら HKCU の AUMID 登録をやめ、`CreateToastNotifier()` / 履歴の操作もパッケージの AUMID を使う。パッケージでないときは今のまま。ここは `os_notify.rs` の変更になり、テストできる形 (パッケージかどうかを注入する) にする。
4. **`noriba-cli`**: `AppListEntry="none"` の 2 つ目の `Application` に `noriba-cli.exe` のエイリアスを付ける。noriba が子の PATH に exe のフォルダー (`WindowsApps` の下) を足す今の仕組みは、そのまま動く。`cargo install` した noriba と同じ PC に入れたときに PATH で名前がぶつかることは、README に書くか、エイリアスの名前で避ける。
5. **exe のリソース**: winres で FileDescription / ProductName を `noriba` (と `noriba-cli`) にし、FileVersion / ProductVersion をワークスペースの版に合わせる。確認画面やタスクマネージャーに「noriba-gui」と出なくなる。
6. **`cargo xtask` のコマンド**: release ビルド → レイアウト (exe 2 つ、ロゴ、manifest) → `makeappx pack` → `signtool sign` (証明書は引数で渡す)。版は vA.B.C を A.B.C.0 にする。Windows SDK の場所は探す。自己署名の証明書の作り方、`TrustedPeople` への入れ方、サイドロードとアンインストールは README に書く。
7. **QA**: manifest の中身 (仮想化、ファイアウォール、エイリアス、版の対応) とレイアウトは、`cargo xtask` のテストで機械的に確かめられる。通知・ファイアウォールの確認画面・他の PC とのメッセージングは手動の確認になる。

まだ分からないこと:

- Store の審査が `unvirtualizedResources` と `windows.firewallRules` を通すか (Windows Terminal は前者を使って Store にある)。Store への登録は #399 の範囲外で、別の Issue にする。
- Store の署名で配ったとき、確認画面などに出る発行元が何になるか。`desktop2:FirewallRules` があれば確認画面自体は出ない。
- Windows 10 (MinVersion) と ARM64 でのふるまい。
