# spike-07 .app bundle notes

## 実装メモ

- Info.plist 必須キー実測: CFBundleIdentifier / CFBundleExecutable / CFBundlePackageType (APPL) /
  LSMinimumSystemVersion / NSHighResolutionCapable / NSPrincipalClass (NSApplication)
  — `codesign --display --verbose=4` の `Info.plist entries=12` で 12 キー全てが
  bundle 内に正しく埋め込まれていることを確認。
- iconset は `sips` で macOS 標準の `GenericApplicationIcon.icns` から 10 サイズの
  PNG を生成 (`generate_icons.sh`)。PIL 不要、追加依存なしで再現可能。
  - iconutil コマンド: `iconutil -c icns icon.iconset -o output.icns`
  - 10 サイズの PNG が必要 (16, 32, 128, 256, 512 各 @1x @2x)
  - `iconutil` 実行は警告・エラーなしで一発成功 (`noriba.icns` 生成, 46KB)。
- entitlements 最小構成:
  - com.apple.security.cs.allow-jit=false
  - com.apple.security.cs.allow-unsigned-executable-memory=false
  - com.apple.security.cs.allow-dyld-environment-variables=false
  - com.apple.security.cs.disable-library-validation=false
  - com.apple.security.get-task-allow=true (dev/debug のみ、release では false にする)
  - com.apple.security.inherit=true
- ad-hoc 署名: `codesign --sign - --options runtime --entitlements ... --deep --force noriba.app`
  - 出力に `replacing existing signature` と出た — Rust の Apple Silicon ビルドは
    リンカ段階で実行バイナリ自体に暗黙の ad-hoc 署名が付くため、bundle 全体への
    署名時にそれを上書きする形になる。これは正常な挙動でエラーではない。
  - `codesign --display --verbose=4` で `flags=0x10002(adhoc,runtime)` を確認—
    ad-hoc 署名 + hardened runtime (`--options runtime`) が両方とも反映されている。
  - entitlements も同 `--display --entitlements -` で埋め込み内容を実測確認済み
    (6 キー全て一致)。
- Gatekeeper 挙動:
  - xattr -cr で quarantine 解除必要 (ダウンロードした .app 想定)
  - 自ビルド (ローカル生成) は quarantine 付かないので不要
  - (spike-07 では自ビルドのみ確認。ダウンロード経由の quarantine 付与は未検証)

## 必達 pass 条件 verify

- [x] .app bundle 構造生成 — `find noriba.app -type f` で 4 ファイル確認
      (`Contents/MacOS/noriba`, `Contents/Info.plist`, `Contents/Resources/noriba.icns`,
      `Contents/_CodeSignature/CodeResources` — 最後の1つは codesign が自動生成する
      副産物で、必達3ファイルは全て含まれる)
- [x] Finder ダブルクリック起動 (window 表示) — 洋一郎さん実機 verify 完了 2026-09-25、spike-01 の NSWindow (800×600, "spike-01 NSWindow") 表示成功、Gatekeeper block なし (自ビルド quarantine 無し)
- [x] codesign --sign 成功 — exit 0, `noriba.app: valid on disk` /
      `satisfies its Designated Requirement`
- [x] codesign --verify --deep --strict 成功 — exit 0,
      `noriba.app: valid on disk` / `satisfies its Designated Requirement`

## PIVOT trigger 発動状況

なし — bundle 生成手順はシンプルな bash script (mkdir + cp + iconutil + codesign) で
完結し、想定外の複雑さは発生しなかった。cargo-bundle 等の外部ツールは不要だった。

## Findings への転記対象

- .app 生成手順 (build_app.sh を v0.5.0-mac.6 に流用):
  mkdir Contents/{MacOS,Resources} → cp binary → cp Info.plist → iconutil -c icns →
  codesign --sign - --entitlements ... --options runtime --deep --force。
  Developer ID 版への拡張は `--sign -` を実 Team ID の Signing Identity に置換し、
  `--options runtime` はそのまま維持、Notarization (`xcrun notarytool`) を追加する形で可能。
- entitlements 最小構成 (Developer ID 版に extend 可能):
  6 キーの sandbox-off + hardened-runtime 構成をベースに、release では
  `get-task-allow` を false に反転するだけで良い。ConPTY 相当のプロセス生成
  (子シェル spawn) には `com.apple.security.inherit=true` が必要になる見込み
  (noriba は子プロセスとして shell を spawn するため)。
- Gatekeeper 挙動観察:
  自ビルドは quarantine 属性が付与されないため `xattr -cr` は不要だった。
  配布物 (DMG/ZIP 経由でダウンロードされたもの) には `com.apple.quarantine`
  拡張属性が付くため、Notarization なしでは Gatekeeper にブロックされる —
  v0.5.0-mac.6 での配布フローには notarization が必須になる。
