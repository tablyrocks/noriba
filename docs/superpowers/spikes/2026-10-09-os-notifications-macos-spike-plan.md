# OS 通知 Spike 手順書 (macOS)

**作成日:** 2026-10-09 (Windows 側のエージェントが作成。macOS での実施は別のセッション)
**目的:** v0.5.2 (OS 通知) の設計に入る前に、macOS で `UNUserNotificationCenter` を使う案 A が成り立つかを確かめる。2026-10-09 に洋一郎さんが「案 A」「spec の前に spike」を決めた。
**関連:**
- 討議メモ (決まったことと案の比較): [`../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md)
- Windows の結果 (記録の形はこれにそろえる): [`2026-10-09-os-notifications-windows-spike.md`](2026-10-09-os-notifications-windows-spike.md)
- `.app` の作り方: `xtask/src/bundle/` (v0.5.0-mac.6)、`README.md` の「macOS app bundle」

## 0. 前提 (2026-10-08 / 09 に決まったこと)

- 目的: 入力待ち (v0.4.23) に気付く、エージェントの通知の本文 (OSC 9 / 777 / 99) を読む、通知のクリックでそのターミナルへ。
- 出す条件: noriba が背面のとき + noriba が前にあってもアクティブでないターミナルが入力待ちになったとき。**つまり noriba がアクティブなアプリのときにも通知を出す。**
- 設定: オン / オフ + 本文を隠す。
- 案 A の macOS 側: `UNUserNotificationCenter` を使い、.app から起動したときだけ通知を出す。.app の外 (`cargo run`) では今までどおり Dock のバウンスだけ。

## 1. 進め方のルール

- **ブランチ:** `main` から使い捨ての `spike/v0.5.2-os-notifications-macos` を切る (Windows の `spike/v0.5.2-os-notifications` とは別。コードは merge しない)。終わったら結果の文書だけを残す。結果の文書のコミットは洋一郎さんの指示を待つ。
- **コードの置き場所:** ワークスペースに入れない独立したクレート `spikes/os-notify-mac/` (`Cargo.toml` に空の `[workspace]` を置く。Windows の `spikes/os-notify-win/` と同じ形)。noriba 本体には組み込まない。
- **本物の noriba に触らない:** バンドル ID は spike 専用の `rocks.tably.noriba.spike` にする (本物の `rocks.tably.noriba` の通知の許可を汚さないため)。`/Applications/noriba.app` と、ふだん使っている noriba は止めない・触らない。spike の .app は `target/` の下に置き、`/Applications` には入れない。
- **依存:** `objc2-user-notifications` を既存の objc2 系 (`objc2 0.6.4` / `objc2-foundation 0.3.2` / `objc2-app-kit 0.3.2`、`block2`) と同じ世代 (0.3.x) で入れる。2026-10-09 時点でこのリポジトリの `Cargo.lock` にもローカルのレジストリにもなく、版と feature 名は未確認。`cargo tree -d` で `objc2` が 2 つ入らないことを確かめる。
- 画面の確認とクリックは洋一郎さんにお願いする。それ以外はログで確かめる。未確認の項目は「未確認」と書き、推測で ✅ を付けない。

## 2. 作るもの

最小の AppKit アプリ (ウィンドウ 1 枚) を `.app` にして動かす。

- `Info.plist`: `CFBundleIdentifier` = `rocks.tably.noriba.spike`、`CFBundleName` = `noriba spike`、`CFBundleExecutable`、`CFBundleIconFile` (noriba の `.icns` を流用してよい。`cargo xtask bundle` の icon 作成を参考に)、`LSMinimumSystemVersion` = 14.0。
- 署名: `codesign --force --sign - --options runtime` (ad-hoc + Hardened Runtime、**entitlements なし**。本物の `.app` と同じ条件)。比べるために自己署名の証明書 (`README.md` の手順) でも 1 回。
- 起動時: `UNUserNotificationCenter.currentNotificationCenter()` の delegate を自分のオブジェクトにし、`requestAuthorizationWithOptions:` (alert + sound + badge は不要なら alert だけ) を呼んで結果をログに出す。
- 引数やメニューで次を切り替える: 背面で出す / 前面で出す / 同じ ID で出し直す / 通知を消す。
- 通知: `UNMutableNotificationContent` (title = `noriba spike — demo / claude`、body = `Claude needs your permission to use Bash`、`userInfo` = `{"terminal": "T1"}`、`threadIdentifier` = プロジェクト名など)、`UNNotificationRequest` の identifier = ターミナル ID、trigger = nil (すぐ出す)。
- delegate:
  - `userNotificationCenter:willPresentNotification:withCompletionHandler:` で `Banner | List` を返す (前面のとき)。
  - `userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:` で `userInfo` をログに出し、`NSApp.activate` (14.0 では `activateIgnoringOtherApps:` も比べる) とウィンドウの `makeKeyAndOrderFront:` (最小化されていれば `deminiaturize:`) を呼ぶ。completion handler は必ず呼ぶ。
- ログは標準出力ではなくファイル (`~/Library` 以外の一時ディレクトリ) に書く (Finder から起動すると標準出力が見えないため)。

## 3. 確かめること

| # | 項目 | 確かめ方 | 設計への影響 |
|---|---|---|---|
| M1 | ad-hoc 署名の .app で許可ダイアログが出て、許可すると `granted = true` になるか | Finder から .app を開く。ダイアログの見た目 (アプリ名・アイコン) を洋一郎さんに見てもらう | だめなら自己署名を必須にするか、案を見直す |
| M2 | 許可したあとバナーが出るか (アプリ名・アイコン・タイトル・本文) | 背面 (別のアプリを前に出す) で出して見てもらう | — |
| M3 | 前面 (spike がアクティブなアプリ) のときに `willPresentNotification:` で Banner を返すとバナーが出るか | 前面で出す。delegate を設定しないときに出ないことも比べる | 「裏のターミナル」のケースが成り立つか |
| M4 | クリックで `didReceiveNotificationResponse:` が呼ばれ、`userInfo` の terminal を受け取れるか。アプリが前に出て、最小化したウィンドウも戻るか | 背面・最小化の両方でクリックしてもらう | クリック後の動きの設計 |
| M5 | 同じ identifier で出し直すと通知センターで置き換わるか。`removeDeliveredNotificationsWithIdentifiers:` で消せるか | 2 回出して通知センターを見てもらう。消す操作も | 同じターミナルの通知の置き換え、acknowledge 時に消すか |
| M6 | .app の外 (バンドルなしのバイナリを直接実行) で `currentNotificationCenter()` を呼ぶと落ちるか。落ちるなら、`NSBundle.mainBundle` の `bundleIdentifier` / `bundlePath` で先に判定できるか | `target/debug/os-notify-mac` を直接実行してログと終了の仕方を見る | `cargo run` での振る舞い、判定の方法 |
| M7 | 許可しなかった (「許可しない」を押した) ときの `granted` と、`getNotificationSettingsWithCompletionHandler:` の `authorizationStatus`。後から「システム設定 > 通知」で変えたときに起動中のアプリが分かるか | 許可しないを選んでもらう / 設定で切り替えてもらう | 拒否時の Dock のバウンスへの切り替え、Settings での案内 |
| M8 | ad-hoc 署名で作り直した (ハッシュが変わった) .app で、許可が残るか | 作り直して起動し、ダイアログが再び出るかを見る | `cargo xtask bundle --install` のたびに許可を聞き直すか (README に書くか) |
| M9 | delegate のコールバックが来るスレッド (メインかどうか) | ログにスレッドを出す | `RedrawScheduler` / `PendingInput` への渡し方 |

## 4. 終わったら

- 結果を `docs/superpowers/spikes/2026-10-09-os-notifications-macos-spike.md` (日付は実施日) に、Windows の結果と同じ形 (Executive Summary → やったこと → 結果の表 → 設計への影響 → 未確認) でまとめる。
- spike のバンドル ID の通知の許可は、システム設定 > 通知 から消すか、残すなら残ったことを書く。
- ブランチと `spikes/os-notify-mac/` は消してよいか洋一郎さんに聞く。
