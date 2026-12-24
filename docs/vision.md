# noriba の長期の構想

まだやると決めていない構想の置き場。やることが決まったら GitHub Issue
(<https://github.com/tablyrocks/noriba/issues>) にする。既知の不具合・機能追加・性能改善は Issues、
完了の記録は [`history.md`](history.md)。各項目の経緯と詳細は、2026-10-18 に凍結した
[ロードマップ v2](superpowers/specs/2026-09-16-noriba-roadmap-v2.md) の該当節にある。

## v0.6.0+ — Polish (ロードマップ §4)

実運用のフィードバックで優先度を決める。

- アクセシビリティ
- 高負荷時の描画プロファイル
- i18n
- リガチャの表示
- キーマップのカスタマイズ
- 色の細かい編集 (ANSI 16 色の個別編集、カスタムテーマを作る UI)

## v1.0.0 より後 — 配布の整備ほか (ロードマップ §4)

ロードマップ §4 はこの節の項目を v1.0.0 の中身としていた。v1.0.0 は OSS として公開する最初の版になり、2026-12-24 にこの節の項目を v1.0.0 から外した。どの版で取り組むかは決めていない。Developer ID 署名と公証は Issue #338 にある。

- インストーラ (Windows Store、macOS の `.dmg`)
- macOS の Developer ID 署名と公証 (`notarytool` + `stapler`)、CI での署名・公証、証明書などの GitHub Secrets 管理 (Apple Developer Program への登録を含む)
- 常駐サービス (`noribasvc` / LaunchAgent) の再評価
- VoiceOver・NSAccessibility 対応と Intel Mac 対応の判断

## シェル (ロードマップ §5.1)

洋一郎さんは使わないので着手しない。OSS 公開後に要望が 3 件以上、または具体的な困りごとが示されたら復活を判断する。

- SSH (接続プロファイル、鍵 / agent、セキュリティ設計)
- fish
- nushell
- cmd.exe を first-class のシェルにする

## UI 依存の機能 (ロードマップ §5.2)

- Read Only モード — 洋一郎さんが brainstorming を始めたら
- コマンドパレット / 履歴検索 / ブロック単位の履歴 — モックアップからの検討が終わり、洋一郎さんの GO が出たら
- ワークスペースごとのウィンドウ位置 — プロジェクトごとに配置を変えたい需要が実際に出たら
- 色の細かい編集 — プリセットで足りない需要が出たら (v0.6.0+ と同じ)

## プラットフォーム (ロードマップ §5.4)

- CI (GitHub Actions) と GitHub Releases — 公開の準備に取りかかるとき (両 OS のビルドとテスト、`.app` の作成、タグからの draft release)
- Intel Mac (`x86_64-apple-darwin`) — 要望が 3 件以上で Universal binary の spike
- Linux (Wayland / X11) — OSS 公開後の需要次第 (PTY は流用できるが、描画・IME・ウィンドウは新規)
