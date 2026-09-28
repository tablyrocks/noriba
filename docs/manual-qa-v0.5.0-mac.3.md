# 手動QAチェックリスト: v0.5.0-mac.3 (macOS GUI コア統合)

本ドキュメントは `v0.5.0-mac.3` の Gate 3 (実機手動 QA) の記録です。項目の定義は spec §5.3 (`docs/superpowers/specs/2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md`) に従います。

- **検証日**: (記入)
- **macOS 検証環境**: Apple Silicon Mac (記入)
- **Windows 検証環境**: (記入)
- **検証対象コミット**: `611e774` (Windows W-1 / W-2 は `cee09b9` で実施。以降の差分は macOS Metal バックエンドのみ)
- **実行コマンド**: macOS `cargo run -p noriba-gui` / Windows `cargo run -p noriba-gui`

凡例: ⬜ 未実施 / ✅ PASS / ❌ FAIL / ➖ N/A

---

## 🍎 macOS (Apple Silicon 実機)

| ID | 検証項目 | 期待動作 | 結果 | メモ |
|---|---|---|---|---|
| QA-0 | Gallery 先行視覚確認 | ✅ 済 (Task 3) | ✅ (Task 3 で確認済み) | |
| QA-1 | 起動と Taffy フルレイアウト | Sidebar, PreviewCarousel, MainTerminalContainer, ProjectHeaderBar がウィンドウ全体に正しく配置・描画されること | ⬜ | |
| QA-2 | Retina 2.0x 鮮明表示 | テキスト、アイコン、ボーダーが滲みなく鮮明、UI が半分サイズにならないこと | ⬜ | |
| QA-3 | ターミナル切り替え | Sidebar 行 / PreviewCard クリックで切り替わり、グラデーションバーの受け渡しアニメが最後まで進むこと | ⬜ | |
| QA-4 | スプリッタードラッグ | 境界ホバーで左右リサイズカーソル、ドラッグで 200〜500 DIP の範囲で滑らかに伸縮 | ⬜ | |
| QA-5 | 新規ターミナル追加 | `+` ボタン / `Ctrl+Shift+T` で ShellPicker が開き、`1` / Enter / クリックで確定すると新セッションが起動 | ⬜ | |
| QA-6 | キー入力 & PTY 対話 | 英数字、Enter / Backspace / Tab / 矢印 (vim 等の DECCKM 含む)、Ctrl+C / Ctrl+D が正しく届く | ⬜ | |
| QA-7 | 日本語 IME (ターミナル) | 未確定文字列の下線 overlay、候補窓がキャレット直下 (サイドバー幅を考慮) に出る、確定文字列が PTY に届く | ⬜ | |
| QA-8 | ウィンドウリサイズ追従 | ライブリサイズ中もレイアウトが追従し、`tput cols` / `tput lines` が変化する | ⬜ | |
| QA-9 | フォーカス & カーソル | 非アクティブ時に Block カーソルが中空枠、アクティブで塗りに戻る。カーソルが点滅する | ⬜ | |
| QA-10 | Modal 基本操作 | Scrim が描画され、フェードイン / アウトが完了し、Esc / Cancel で閉じた後にキー入力がシェルへ戻る | ⬜ | |
| QA-11 | 終了と exit 挙動 (D8) | シェル `exit` でそのターミナルが消え、最後の 1 つなら Empty 状態でアプリ継続。ウィンドウ ✕ で ExitApp 確認 → OK で終了 | ⬜ | |
| QA-12 | Project CRUD モーダル入力 | New Project / Rename で英字と日本語 (IME 確定) を入力でき、シェルに文字が漏れない | ⬜ | |
| QA-13 | Confirm モーダル | CloseTerminal (`Ctrl+Shift+W`) / Delete Project 確認が開閉・確定できる | ⬜ | |
| QA-14 | ショートカット体系 | `Ctrl+Shift+←/→` (ターミナル移動)、`Ctrl+Shift+↑/↓` (プロジェクトサイクル, Ctrl 離しで確定)、`Ctrl+Shift+1..9`、`Ctrl+,` | ⬜ | |
| QA-15 | 非アクティブセッションの応答 (D19) | 2 つ目の zsh を開いて切り替えを繰り返しても、どのセッションもプロンプトが固まらない | ⬜ | |
| QA-16 | ホバー | Sidebar 行 / ボタンのホバーフェードが動作し、途中で止まらない | ⬜ | |
| QA-17 | 同期出力アプリ | `nvim` 等 DEC 2026 を使うアプリで画面が固まらない (sync watchdog) | ⬜ | |
| QA-18 | クリップボード (D16) | 選択 → `Ctrl+Shift+C` → 他アプリに貼り付け、他アプリでコピー → `Ctrl+Shift+V` | ⬜ | |
| QA-19 | マルチディスプレイ (D15) | 1x / 2x ディスプレイ間でウィンドウを移動しても鮮明さとレイアウトが保たれる (外部ディスプレイが無ければ N/A 記録) | ⬜ | |
| QA-20 | 遮蔽ウィンドウの応答性 (`nextDrawable` ブロッキング確認) | ターミナルで `yes` を実行し続けたまま、ウィンドウを完全に別ウィンドウで覆う (または別 Space に切り替える) 状態を 10 秒維持してから元に戻す — 戻した直後に入力が即座に反応すること | ⬜ | |
| QA-21 | 変換中のモーダル割り込み | 未確定文字列がある状態でクリックしてモーダルを開く — 新しい TextField にも元のシェルにも変換中だった文字列が漏れて入らないこと | ⬜ | |

### QA 補足 (実装中に判明した追加確認事項)

| # | 確認事項 | 結果 | メモ |
|---|---|---|---|
| S-1 | Shift + ノッチ付きマウスホイールでのスクロールバック操作 (横スクロール扱いになって効かない可能性) | ⬜ | |
| S-2 | トラックパッドの慣性スクロール (momentum) の感触 | ⬜ | |
| S-3 | キーフォーカスが外れた後にホバー表示が残らないか | ⬜ | |
| S-4 | `Ctrl+Space` の挙動 (mac.3 では何も入力しない / 多くの環境で OS が入力ソース切替に使用) | ⬜ | |
| S-5 | 変換中に入力ソースを切り替えた場合に確定されるか (ターミナル / New Project TextField 両方) | ⬜ | |
| S-6 | `Cmd+Q` は mac.3 に無い (終了はウィンドウ ✕ → ExitApp 確認のみ) ことの確認 | ⬜ | |
| S-7 | Gallery (`cargo run -p noriba-gallery`) の再確認: Task 11 でフォント weight (semibold が太く) と `VAlign::Top` 位置が変化 | ⬜ | |
| S-8 | PreviewCard / MainTerminal 下端の角丸 (Task 11c: `BottomRounded` の SDF クリップ) | ✅ | 洋一郎さん確認 (2026-09-28, `611e774`) |

---

## 🪟 Windows (実機, 最終コミットで実施)

| ID | 検証項目 | 期待動作 | 結果 | メモ |
|---|---|---|---|---|
| W-1 | Gate 1 Windows コマンド一式 | test / clippy / check-mac / fmt / pixel snapshot all pass | ✅ | 洋一郎さん確認 (2026-09-28, `cee09b9`) |
| W-2 | 入力スモーク | クリック切替、スプリッター、ダブル / トリプルクリック選択、`Ctrl+Shift+V/C`、`Shift+PgUp/PgDn`、プロジェクトサイクル、ShellPicker、日本語 IME (MS-IME) が v0.4.12 と同一挙動。日本語 IME (New Project / Rename モーダル内): 候補窓が TextField のキャレット位置に出る、確定でシェルに漏れない、Esc で変換取消 (MS-IME 確認、ATOK があれば併せて確認) | ✅ | 洋一郎さん確認 (2026-09-28, `cee09b9`) |

---

## 総合判定

- macOS: (記入)
- Windows: ✅ PASS — W-1 / W-2 すべて LGTM (洋一郎さん確認, 2026-09-28, `cee09b9`)。modal 内日本語 IME の候補窓位置も問題なし。
