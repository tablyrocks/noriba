# OS 通知 Spike: トースト通知 (Windows)

**実施日:** 2026-10-09
**環境:** Windows 11 Pro (10.0.26300)、Rust 1.98.1、`windows 0.62.2` (feature `UI_Notifications` / `Data_Xml_Dom` / `Foundation` ほか)、デバッグビルド
**ベース:** `main` (`f35a2f9`) から切った使い捨てブランチ `spike/v0.5.2-os-notifications`。コードはワークスペースに入れない独立したクレート `spikes/os-notify-win/` (merge しない。ブランチとコードは 2026-10-09 に削除済み)
**関連:** 討議メモ [`../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md`](../specs/2026-10-08-noriba-v0.5.2-os-notifications-discussion.md) §5 の項目 1。macOS (項目 2・3) は手順書 [`2026-10-09-os-notifications-macos-spike-plan.md`](2026-10-09-os-notifications-macos-spike-plan.md)、結果は [`2026-10-09-os-notifications-macos-spike.md`](2026-10-09-os-notifications-macos-spike.md)

## Executive Summary

- **案 A の Windows 側は成り立つ。** インストーラもスタートメニューのショートカットもなしで、HKCU のレジストリに AUMID (`DisplayName` / `IconUri`) を書くだけで、アプリ名とアイコン付きのトーストが出た (洋一郎さんの目視)。
- **クリックはプロセスに届く。** `ToastNotification::Activated` が WinRT のワーカースレッドで呼ばれ、`launch` に入れた文字列 (`terminal=T1`) をそのまま受け取れた。バナーからのクリックも、通知センターに移ったあとのクリックも届いた。
- **クリックで自分のウィンドウを前に出せる。** UI スレッドに post してから `ShowWindow(SW_RESTORE)` + `SetForegroundWindow` で、背面のときも最小化のときも前に出た (`SetForegroundWindow` が TRUE、直後の `GetForegroundWindow` が自分)。トーストのクリックで OS が前面に出す権利をくれるので、`AllowSetForegroundWindow` などの工夫は要らない。
- **同じ Tag + Group で出し直すと置き換わる** (通知センターには新しいほうだけ)。
- **注意点:**
  1. **登録がないと黙って捨てられる。** `Show` は成功を返し、`Failed` も `Dismissed` も来ず、何も表示されない。
  2. **`ToastNotifier::Setting()` では登録の有無を判定できない。** 一度も登録していないときは `0x80070490` (要素が見つかりません) だったが、登録して消したあとは `Enabled` を返した (通知の仕組みがアプリを覚えている)。だから、noriba は通知を出す前に毎回 (起動時など) レジストリを書く必要がある。
  3. COM の初期化もプロセスへの AUMID の設定 (`SetCurrentProcessExplicitAppUserModelID`) も**要らなかった**。

## 1. やったこと

- 小さな Win32 アプリ (ウィンドウ 1 枚) を作った。spike 専用の AUMID `rocks.tably.noriba.spike` を使い、本物の `rocks.tably.noriba` には触れていない。
- `register`: `HKCU\Software\Classes\AppUserModelId\rocks.tably.noriba.spike` に `DisplayName` = `noriba spike`、`IconUri` = `crates/noriba-gui/assets/noriba-1024.png` の絶対パス、`IconBackgroundColor` = `0` を `RegSetKeyValueW` で書いた。`unregister` は `RegDeleteTreeW`。
- `run`: `ToastNotificationManager::CreateToastNotifierWithId(aumid)` → `XmlDocument::LoadXml` → `ToastNotification::CreateToastNotification` → `SetTag("T1")` / `SetGroup("attention")` → `Activated` / `Dismissed` / `Failed` を登録 → `ToastNotifier::Show`。トーストの XML は `<toast launch="terminal=T1" activationType="foreground">` + `ToastGeneric` のテキスト 2 行 (タイトルと本文)。見た目の確認では `duration="long"` を足した。
- `Activated` の中では `HWND` を `isize` にして持ち、`PostMessageW(WM_APP + 1)` で UI スレッドに知らせ、ウィンドウプロシージャで `IsIconic` なら `SW_RESTORE`、`SetForegroundWindow` を呼んで、前後の `GetForegroundWindow` をログに出した。
- 切り替え: `--no-com` (`CoInitializeEx` を呼ばない)、`--no-process-aumid` (`SetCurrentProcessExplicitAppUserModelID` を呼ばない)、シナリオ `fg` (自分のウィンドウが前) / `bg` (起動直後に最小化し、洋一郎さんが別のアプリを前に出す) / `replace` (3 秒後と 8 秒後に同じ Tag で 2 回出す)。
- 見た目とクリックは洋一郎さんに確かめてもらった。

## 2. 結果

| # | 試験 | 条件 | 結果 |
|---|---|---|---|
| 0 | 登録なし (初回) | `fg`、STA | `Setting()` = `Err(0x80070490)`、`Show` = Ok (画面は未確認) |
| 1 | 登録あり | `fg`、STA / COM なし / プロセスの AUMID なし | どれも `Setting()` = `Enabled (0)`、`Show` = Ok |
| 2 | 見た目 + クリック | `fg`、COM なし | ✅ バナーの左上に **noriba のアイコンと「noriba spike」** (洋一郎さんの目視、`duration="long"` で確認)。バナーのクリックで `Activated` (`arguments="terminal=T1"`、WinRT のワーカースレッド)。バナーが時間切れで消えると `Dismissed` (理由 `TimedOut`)、そのあと通知センターからのクリックでも `Activated` が届いた |
| 3 | 背面から前へ | 上の 2 のクリック時、前にあったのは別のウィンドウ | ✅ `foreground before=false`、`SetForegroundWindow` = TRUE、`foreground after=true` |
| 4 | 最小化から前へ | `bg`、STA、洋一郎さんが別のアプリを前に出してからクリック | ✅ 元のサイズに戻って前に出た (洋一郎さんの目視)。ログも `SetForegroundWindow` = TRUE、`after=true` |
| 5 | 置き換え | `replace` | ✅ 通知センターには「second message」だけ (洋一郎さんの目視)。置き換えられた 1 件目には `Dismissed` が来なかった |
| 6 | 登録を消してから | `fg`、STA | ❌ **トーストは出なかった** (洋一郎さんの目視)。`Setting()` = `Enabled`、`Show` = Ok、`Failed` / `Dismissed` なし |

`Show` から戻るまでは数 ms (UI スレッドで呼んでも問題ない速さ)。

## 3. 設計への影響

- **AUMID の登録は noriba が自分で、毎回行う。** 本物の AUMID は `.app` のバンドル ID と同じ `rocks.tably.noriba` が自然。起動時 (または最初の通知の前) に `HKCU\Software\Classes\AppUserModelId\rocks.tably.noriba` を書く (同じ値なら書き直しても害はない)。登録の失敗は `warn!` してタスクバーの点滅だけにする。`Setting()` は「ユーザーが Windows の設定で noriba の通知を切ったか」を見るのには使えるかもしれない (未確認、§4)。
- **アイコンのファイルが要る。** `IconUri` はファイルのパス。`cargo install` で入れた noriba の横には PNG がないので、埋め込んだ PNG (`include_bytes!`) を `%LOCALAPPDATA%\noriba\` などに書き出してから登録する案が要る。`IconUri` なしのときの見た目は未確認。
- **プロセスに AUMID を付けない。** `SetCurrentProcessExplicitAppUserModelID` は通知に要らなかった。付けるとタスクバーのグループ化やピン留めの ID も変わるので、付けないほうが安全。
- **COM の初期化は要らない。** noriba の「COM はビューアのホストだけが初期化する」(CLAUDE.md の File viewer の不変条件) を崩さずに済む。STA を初期化した状態でも同じように動いたので、ビューアが COM を初期化した後でも問題ない。
- **クリックは WinRT のワーカースレッドで届く。** WebView2 のコールバックと同じく、コールバックでは `App` に触らず、`WM_NORIBA_*` を post して UI スレッドで処理する。`launch` の文字列にターミナル ID を入れれば、どのターミナルかが分かる。
- **前に出すのは `SW_RESTORE` + `SetForegroundWindow` で足りる** (単一起動の「前に出す」処理を流用できそう。ネイティブのモーダルが開いていれば `GetLastActivePopup` を前に出す点も同じ)。
- **同じターミナルの通知は Tag = ターミナル ID で置き換える。** Group は 1 つ (例: `attention`) でよい。入力待ちが解除されたら通知センターから消すかは未確認 (`ToastNotificationHistory::Remove(tag, group, aumid)`、§4)。
- バナーは既定で数秒で消え、通知センターに残る。noriba が動いている間は通知センターからのクリックも届く。noriba の終了後のクリックは何も起こさない (COM の起動役を作らないので、討議メモの案 A のとおり)。

## 4. 未確認・残課題

- Windows の「設定 > システム > 通知」で noriba の通知を切ったときの `Setting()` の値 (`DisabledForApplication` になるか) と、`Show` の結果。
- 応答不可 / 集中モード中の振る舞い (通知センターには残るはず)。
- `ToastNotificationHistory::Remove` / `RemoveGroup` で通知センターから消せるか (入力待ちが解除されたとき用)。
- `IconUri` なし、または PNG 以外 (`.ico`) のときの見た目。
- 本文の XML エスケープ (エージェントの通知の本文に `<` や `&` が入る) — 実装では `XmlDocument` に文字列として入れるか、エスケープする。
- Windows 10 22H2 での確認 (今回は Windows 11 だけ)。
- 「設定 > 通知」の一覧に「noriba spike」が残っているか (レジストリのキーは消したことを確認済み。通知の仕組みが覚えている情報は消していない)。
