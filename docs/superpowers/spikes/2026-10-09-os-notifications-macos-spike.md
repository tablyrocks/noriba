# OS 通知 Spike: UNUserNotificationCenter (macOS)

**実施日:** 2026-10-09
**環境:** macOS 26.3.1 (25D2128)、Apple M1 Pro、Rust 1.98.1、`objc2-user-notifications 0.3.2` (既定の feature)、`objc2 0.6.5` / `objc2-foundation 0.3.2` / `objc2-app-kit 0.3.2` / `block2 0.6.2` / `dispatch2 0.3.1`、デバッグビルド
**ベース:** `main` (`a7fefa2`) から切った使い捨てブランチ `spike/v0.5.2-os-notifications-macos`。コードはワークスペースに入れない独立したクレート `spikes/os-notify-mac/` (merge しない。ブランチとコードは 2026-10-09 に削除済み)
**関連:** 手順書 [`2026-10-09-os-notifications-macos-spike-plan.md`](2026-10-09-os-notifications-macos-spike-plan.md)、Windows の結果 [`2026-10-09-os-notifications-windows-spike.md`](2026-10-09-os-notifications-windows-spike.md)、討議メモ [`../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md) §5 の項目 2・3

## Executive Summary

- **案 A の macOS 側は成り立つ。** ad-hoc 署名 + Hardened Runtime、entitlements なし (本物の `noriba.app` と同じ条件) の `.app` で、許可を求められ、許可すると noriba のアイコンとアプリ名付きのバナーが出た (洋一郎さんの目視)。
- **クリックはメインスレッドの delegate に届く。** `didReceiveNotificationResponse:` で `userInfo` のターミナル ID を受け取れた。`NSApp.activate()` + `deminiaturize:` + `makeKeyAndOrderFront:` で、背面からも最小化からも前に出た。
- **前面でも出せる。** `willPresentNotification:` で `Banner | List | Sound` を返すと、spike がアクティブなアプリのときもバナーが出た (delegate がないと出ない)。「裏のターミナル」のケースが成り立つ。
- **同じ identifier で出し直すと置き換わり**、`removeDeliveredNotificationsWithIdentifiers:` で 1 件だけ消せる。
- **許可はバンドル ID に結び付く。** 作り直して CDHash が変わっても、許可も拒否もそのまま残った。`cargo xtask bundle --install` のたびに聞き直されることはない。
- **バンドルの外では落ちる。** `currentNotificationCenter()` は `NSInternalInconsistencyException` (`bundleProxyForCurrentProcess is nil`) で abort する。`NSBundle.mainBundle.bundleIdentifier` が nil かどうかで先に判定すれば避けられる。
- **注意点:**
  1. **macOS 26 の許可の問い合わせはダイアログではなくバナー** (「“noriba spike2”の通知 — テキスト、サウンド、アイコンバッジにより通知されます。」)。「許可」はバナーの「オプション」の中にあり、本体のクリックなどでは許可にならず `granted = false` になった (1 回目)。一度「許可しない」扱いになると、同じバンドル ID では二度と聞かれない (`requestAuthorization` は即 `granted = false`)。
  2. **許可がないときも `addNotificationRequest` はエラーを返さず、`willPresentNotification:` も呼ばれる。** バナーは出ず、黙って捨てられる (Windows の「登録がないと黙って捨てられる」と同じ形)。completion や `willPresent` は表示された証拠にならない。判定は `authorizationStatus` で行い、`alertSetting` では行わない (システム設定でオフにしても `Enabled` のまま)。
  3. **問い合わせの応答待ちの間、`authorizationStatus` は `Denied` に見える** (`requestAuthorization` の直前に読むと `NotDetermined`、1 ms 後の直後に読むと `Denied`)。起動直後の状態だけで「拒否された」と決めない。
  4. **終了したあとに通知をクリックすると、macOS が noriba を起動する** (Windows では何も起こらなかった)。起動の直後に、前回のターミナル ID 付きで `didReceive` が届く。

## 1. やったこと

- 小さな AppKit アプリ (ボタンを縦に並べたウィンドウ 1 枚) を作り、`bundle.sh` で `.app` にした。`Info.plist` は `CFBundleIdentifier` / `CFBundleName` / `CFBundleExecutable` / `CFBundleIconFile` (noriba の 1024 px PNG から `sips` + `iconutil` で作った `.icns`) / `LSMinimumSystemVersion` = 14.0 ほか。署名は `codesign --force --sign - --options runtime` (`flags=0x10002(adhoc,runtime)`、entitlements なし)。`.app` は `target/spike-os-notify-mac/bundle/` に置き、`/Applications` には入れていない。本物の `rocks.tably.noriba` とふだん使っている noriba には触れていない。
- バンドル ID は `rocks.tably.noriba.spike` と `rocks.tably.noriba.spike2` (表示名「noriba spike2」) の 2 つを使った。`spike` は 1 回目に許可にならず拒否が残ったため、問い合わせをやり直すのに `spike2` を作った。起動は `open <app>` (Finder と同じ LaunchServices 経由)。
- 起動時: `mainBundle.bundleIdentifier` を見て、nil なら UN に触らない (`--force-center` で強制)。`currentNotificationCenter()` の delegate を自分のオブジェクトにし、`requestAuthorizationWithOptions:` (Alert | Sound) を呼び、`getNotificationSettingsWithCompletionHandler:` を 2 秒ごとに呼んで `authorizationStatus` が変わったらログに出した。
- 通知: `UNMutableNotificationContent` (title = `noriba spike — demo / claude`、body = `Claude needs your permission to use Bash`、`threadIdentifier` = `demo`、`sound` = default、`userInfo` = `{"terminal": "T1"}`)、`UNNotificationRequest` の identifier = `T1` (または `T2`)、trigger = nil。
- delegate: `willPresentNotification:` で `Banner | List | Sound` (`0x1a`) を返す。`didReceiveNotificationResponse:` で `userInfo` をログに出し、メインキューに `NSApp.activate()` → (最小化なら) `deminiaturize:` → `makeKeyAndOrderFront:` を積み、直後と 800 ms 後の `isActive` / 最前面のアプリ / ウィンドウの状態をログに出した。completion handler はその場で呼んだ。
- ボタン: すぐ出す / 5 秒後に出す (背面) / 最小化して 5 秒後に出す / 同じ ID で +3 秒・+8 秒に 2 回 / T2 を出す / T1 を消す / 全部消す / 配信済みの一覧 / 設定の状態 / 許可の再要求 / delegate の切り替え / `willPresent` の答えの切り替え / `activate` と `activateIgnoringOtherApps:` の切り替え。
- ログはファイル (`/tmp/noriba-os-notify-spike.log`) に、メインスレッドかどうかと今のディスパッチキューの名前 (`dispatch_queue_get_label`) 付きで書いた。見た目とクリックは洋一郎さんに確かめてもらった。

## 2. 結果

| # | 項目 | 条件 | 結果 |
|---|---|---|---|
| M1 | 許可の問い合わせ | ad-hoc + runtime、`spike2` の初回 | ✅ バナーの形で出た (「“noriba spike2”の通知 テキスト、サウンド、アイコンバッジにより通知されます。」、**noriba のアイコン**、洋一郎さんの目視)。「オプション」から「許可」で `granted = true`、`authorizationStatus` = `Authorized (2)`。`spike` の 1 回目は「オプション」を使わなかったため、約 94 秒後に `granted = false` (`UNErrorDomain` code 1 「Notifications are not allowed for this application」) |
| M2 | 背面でのバナー | 別のアプリが前 | ✅ アプリ名・アイコン・タイトル・本文 (洋一郎さんの目視)。`willPresent` は呼ばれない |
| M3 | 前面でのバナー | spike がアクティブ | ✅ `willPresent` で `0x1a` を返すと出た。delegate を外すと `willPresent` が呼ばれず、出なかった (洋一郎さんの目視) |
| M4 | クリック → 前へ | 背面 | ✅ `didReceive` (`action = com.apple.UNNotificationDefaultActionIdentifier`、`terminal = T1`)。`activate()` の直後は `isActive = false`、800 ms 後に `true` でウィンドウが key (前面化は非同期) |
| M4 | クリック → 前へ | 最小化 (spike はアクティブのまま) | ✅ `deminiaturize:` で戻って key (洋一郎さんの目視とログ)。アプリがアクティブなら最小化中でも `willPresent` が呼ばれる |
| M5 | 置き換え・削除 | 同じ ID `T1` で 2 回 / T1 と T2 から T1 を削除 | ✅ 通知センターには「second message」だけ。`removeDeliveredNotificationsWithIdentifiers:` で T1 だけ消え T2 が残った (洋一郎さんの目視) |
| M6 | バンドルの外 | `target/.../debug/os-notify-mac` を直接実行 | `bundleIdentifier = None`、`bundlePath` = 実行ファイルのフォルダ。`currentNotificationCenter()` を呼ぶと `NSInternalInconsistencyException` (`bundleProxyForCurrentProcess is nil`) で SIGABRT (終了コード 134)。判定して呼ばなければ普通に動く。`.app` の中の実行ファイルを端末から直接起動したときは `bundleIdentifier` が取れ、UN も動いた |
| M7 | 拒否と設定の変更 | 応答待ち / 拒否 / システム設定でオフ → オン | 拒否のあとは `requestAuthorization` が問い合わせなしで即 `granted = false`。システム設定で「通知を許可」をオフにすると `Denied (1)`、オンで `Authorized (2)` に戻り、起動中のアプリが 2 秒ごとの `getNotificationSettings` で気付けた (変更の通知は来ない)。応答待ちの間も `Denied` に見える |
| M8 | 作り直し | `CFBundleVersion` を変えて作り直し、CDHash が変わった .app を起動 (`spike`: `b5ad306f…` → `3f8bcfe0…`、`spike2`: → `6db20e2b…`) | ✅ 許可は残った (`spike2`: `Authorized` のまま、`requestAuthorization` は即 `granted = true`、問い合わせなし)。拒否も残った (`spike`: `Denied` のまま) |
| M9 | コールバックのスレッド | — | `willPresent` / `didReceive` は**メインスレッド** (`com.apple.main-thread`)。`requestAuthorization` / `getNotificationSettings` / `addNotificationRequest` の completion handler はメインでないキュー `com.apple.usernotifications.UNUserNotificationServiceConnection.call-out` |
| 追加 | 終了後のクリック | 通知を出して ⌘Q、通知センターでクリック | macOS が spike を**起動した** (洋一郎さんの目視、新しい pid)。delegate を `NSApp.run()` の前に設定しておくと、ウィンドウを出した約 80 ms 後に `didReceive` (`terminal = T1`) が届いた |

`addNotificationRequest` の completion は数 ms で返る (メインスレッドから呼んで問題ない速さ)。`cargo tree -d` は空 (objc2 系が 2 つ入らない)。

`spike2` で 1 回、前面のつもりの投稿 (システム設定の切り替えの直後) に `willPresent` が来なかった。システム設定が前にあって spike がアクティブでなかったためと思われる (結論には影響しない)。

## 3. 設計への影響

- **バンドルかどうかを先に判定する。** `NSBundle.mainBundle.bundleIdentifier` が nil なら UN に一切触らず、今までどおり Dock のバウンスだけ (`cargo run`、`cargo test` のバイナリ、`macos_events` のハーネスが当たる)。判定と呼び出しは `platform/macos/os_state` / `side_effects` を通す。
- **許可は最初の通知の前ではなく起動時 (または設定でオンにしたとき) に求める**のが自然。問い合わせはバナーで、`requestAuthorization` の結果は利用者が答えるまで返らない (`spike2` では約 17 分)。結果を待つ間に入力待ちが来たら Dock のバウンスだけにする。
- **拒否されたら二度と聞けない。** noriba の Settings の「OS 通知」では、`authorizationStatus` が `Denied` のとき「システム設定 › 通知 › noriba で許可してください」と案内する (ボタンで設定を開くかは設計で決める)。状態は `getNotificationSettings` を、アプリがアクティブになったときと通知を出す前に読み直せば足りる (2 秒ごとのポーリングは要らない)。
- **出す前に状態を見る。** 許可がなくても `addNotificationRequest` はエラーにならないので、`Authorized` (または `Provisional`) 以外なら Dock のバウンスに切り替える。
- **delegate はメインスレッドで呼ばれる** が、`App` を借りている最中に AppKit から呼ばれる可能性を考え、ビューアと同じく `PendingInput` に積んで `MacHost::apply` で処理する (CLAUDE.md の「`RefCell<App>` の borrow を AppKit の呼び出しにまたがせない」)。completion handler 類はメインでないので、結果は `dispatch2` でメインに戻す。
- **前面化は `activate()` + `deminiaturize:` + `makeKeyAndOrderFront:`** で足りた (通知のクリックで OS が前面に出す権利をくれる)。前面化は非同期 (`activate()` の直後は `isActive = false`、800 ms 後には `true`)。シートが付いていればシートのある主ウィンドウを前に出す点は既存の処理に合わせる。
- **同じターミナルの通知は identifier = ターミナル ID で置き換え**、入力待ちが解除されたら (acknowledge) `removeDeliveredNotificationsWithIdentifiers:` で消せる。`threadIdentifier` はプロジェクトごとにまとめるのに使える (見た目は未確認)。
- **終了後のクリックで noriba が起動する。** Windows とふるまいが違う。届いたターミナル ID は前回の起動のものなので、今の `TerminalId` に見つからなければ無視する (起動するだけ)。終了時に `removeAllDeliveredNotifications` で消しておく案もある (設計で決める)。spike は delegate を `NSApp.run()` の前に設定して、起動の直後のクリックを受け取れた (noriba では `applicationDidFinishLaunching:` が終わる前に設定すればよいと推測するが、未確認)。単一起動との関係 (§4) は未確認。
- **`willPresent` は「アプリがアクティブなとき」に呼ばれる** (ウィンドウが最小化中でも)。前面のときに出すかどうか (アクティブなターミナルなら出さない、など) は、共通の判定モジュールが「出す」と決めたものだけを投稿する形にすれば、`willPresent` は常に Banner を返すだけでよい。

## 4. 未確認・残課題

- **macOS 14.0 / 15 での確認** (今回は macOS 26.3.1 だけ)。許可の問い合わせの見た目 (14 はダイアログのはず)、`activateIgnoringOtherApps:` との比較 (26 では `activate()` で足りたので比べていない)。
- 自己署名の証明書での署名 (許可がバンドル ID に結び付くと分かったため、洋一郎さんの判断で省いた)。
- 問い合わせのバナーで明示的に「許可しない」を選んだときの見た目 (結果は 1 回目の `granted = false` と同じはず)。
- 背面かつ最小化の組み合わせでのクリック (別々には確認済み)。
- 単一起動との関係: noriba が動いている間に、2 つめの起動が試みられた場合も含めて、クリックが動いている noriba に届くか (今回は動いている spike へのクリックと、終了後のクリックでの起動だけを確認)。
- 集中モード / おやすみモード中の振る舞い、`timeSensitive` などの割り込みレベル。
- システム設定の「プレビューを表示」(`showPreviewsSetting`) と noriba の「本文を隠す」の関係。
- `threadIdentifier` によるまとまりの見た目、`subtitle` を使うか。
- 本物の `rocks.tably.noriba` で、`/Applications/noriba.app` から初めて起動したときの問い合わせ。
- 後片付け: `rocks.tably.noriba.spike` (`Denied`) と `rocks.tably.noriba.spike2` (`Authorized`) の通知の許可は、システム設定 › 通知 に残している (洋一郎さんの判断)。
