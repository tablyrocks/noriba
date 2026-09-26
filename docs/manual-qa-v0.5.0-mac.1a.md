# 手動 QA — v0.5.0-mac.1a (macOS Foundation、Windows 非退行確認)

**ビルド:** ブランチ `feature/mac-1a-foundation` で `cargo build -p noriba-gui --release`
**事前条件:** v0.4.11 で作成済みの `%APPDATA%\noriba\settings.toml` と `workspace.toml` があること (プロジェクト 2 件以上 / ターミナル 3 件以上 [PS5・PS7・WSL])。また `%APPDATA%\noriba\crash-reports\` 配下にファイルが 1 件以上あること。

## A. dirs 移行 — v0.4.11 と同じパスが使われること
- [x] QA-1: `target\release\noriba.exe` を起動する。既存の workspace / settings にあるすべてのプロジェクト・ターミナル・サイドバー幅・ウィンドウ位置が復元される。
- [x] QA-2: Terminal Settings (`Ctrl+,`) を開くと、以前保存したフォント / カラースキームが表示される (デフォルト値ではない)。
- [x] QA-3: PowerShell で `noriba.exe --crash-reports` を実行すると、既存のクラッシュレポートが一覧表示される。
- [x] QA-4: WSL ターミナルを開いて `true` を実行する → プロンプトが戻り、OSC 133 のステータスラベルが更新される (hook ファイルが引き続き `%LOCALAPPDATA%\noriba\wsl-hook\` から見つかっている)。

## B. シェル起動の非退行
- [x] QA-5: `+` ボタン → ShellPicker に PS 5 / PS 7 / WSL が表示される。それぞれクリックすると正しいシェルが起動する。
- [x] QA-6: `Ctrl+Shift+T` → picker のフォーカスが最後に起動したシェルに当たっている。数字キー 1 / 2 / 3 で PS5 / PS7 / WSL が起動する。
- [x] QA-7: `workspace.toml` を削除した状態で、`noriba.exe --shell powershell7` と `--shell wsl` がそれぞれ指定したシェルで起動する。
- [x] QA-8: `noriba.exe` は GUI サブシステムの exe のため、対話的な PowerShell は終了を待たず `$LASTEXITCODE` が古い値のままになる。代わりに `Start-Process` を使う: `$p = Start-Process .\target\release\noriba.exe -ArgumentList '--shell','login' -Wait -PassThru -NoNewWindow; $p.ExitCode` → 期待値は `2`。stderr に `noriba: --shell login is not available on this platform` が表示され、ウィンドウは開かない。
- [x] QA-9: `noriba.exe --shell fish` を実行すると、config の既定シェルで普通に起動する (v0.4.11 と同様、未知の値は無視される)。
- [x] QA-10: `%APPDATA%\noriba\config.toml` に `[shell] kind = "login"` を書き、workspace.toml が無い状態で起動すると、失敗せずに PowerShell 5 で起動する (fallback)。

## C. デフォルト値
- [x] QA-11: settings.toml から `[terminal.font]` を削除した状態で起動すると、ターミナルのフォントが Cascadia Mono になる。

## D. ビルド gate (worktree で実行)
- [x] QA-12: `cargo check-mac` → `Finished` で終わり、warning 0 件。
- [x] QA-13: `cargo test --workspace` の集計 → failed=0、passed ≥ 1357 (最終 gate 時点の実測は 1386)。
- [x] QA-14: release 版の `noriba.exe` をエクスプローラーから起動しても、余計なコンソールウィンドウが開かない (v0.4.9 の GUI サブシステムが維持されている)。
