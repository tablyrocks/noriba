# AI エージェントプロファイル機能の撤回 (Issue #127) — 設計書 (Spec)

- 日付: 2026-10-27
- 対象リリース: v0.5.24
- 関連:
  - Issue [#127](https://github.com/tablyrocks/noriba/issues/127) (本件)、[#126](https://github.com/tablyrocks/noriba/issues/126) (発端: 起動ディレクトリがホームになる)
  - 撤回する機能: Issue #119 / PR #120 (v0.5.22)、設計書 [`2026-10-26-ai-agent-profiles-design.md`](2026-10-26-ai-agent-profiles-design.md)
  - 残す隣接機能: OSC 7501 ステータス [`2026-10-24-noriba-issue112-osc7501-program-status-design.md`](2026-10-24-noriba-issue112-osc7501-program-status-design.md)、同梱 ConPTY [`2026-10-26-noriba-issue124-bundled-conpty-design.md`](2026-10-26-noriba-issue124-bundled-conpty-design.md)
- 状態: 洋一郎さん承認済み (Approved、2026-10-27)

---

## 1. 目的と背景

v0.5.22 で入れた「AI エージェントプロファイル」(インストール済みエージェントを検出し、ピッカーから `claude` / `agy` / `codex` をシェル込みで即起動する機能) を取り除き、ターミナルピッカーと復元の挙動を v0.5.21 の形に戻す。

撤回の理由はドッグフーディングで分かった 2 点である。

1. **起動ディレクトリが noriba 自身の cwd (通常はホーム) になる** (#126)。`App::profile_launch_spec` が `cwd: None` で起動するため、Win+R やスタートメニューから起動した noriba ではエージェントがホームで立ち上がる。コーディングエージェントの権限モデルは「カレントディレクトリの中は自由、外は確認」なので、ホームで起動すると `.ssh` や `.aws`、他のチェックアウトまで信頼境界の内側に入る。
2. **ディレクトリは「起動 1 回ごと」の属性であって、プロジェクトやプロファイルの属性ではない**。実際の使い方では 1 つの noriba プロジェクト (例: Remap) がフロントエンド / バックエンド / ビルドサーバー / 管理サーバーといった複数のコンポーネントを別ディレクトリに持ち、コンポーネントごとに Claude Code を起動する。プロジェクトにルートを 1 つ持たせても合わず、プロファイルに cwd を焼き込むとコンポーネント × エージェントの数だけプロファイルが増える。#126 をまともに直すには起動のたびにディレクトリを選ぶ手順が要り、そうなると「素のシェルを開いて `cd` して `claude` と打つ」方が速い。

シェルより遅い起動 UI を抱え続けるより、機能ごと取り除く。

## 2. ゴール / 非ゴール / アンチゴール

### ゴール
- 新しい端末の起動は v0.5.21 と同じ形に戻る。Windows ではピッカーが素のシェル (PS7 / PS5 / WSL ディストロ) だけを出し、macOS ではピッカーを開かずにログインシェルを直接起動する (候補が 1 つなら `new_terminal_plan` が `SpawnNow` を返す v0.5.21 の挙動。毎 OS でピッカーを開くのは v0.5.22 の変更だった)。
- `Profile` 型、エージェント検出、`settings.toml` の `profiles`、`workspace.toml` と `TerminalSpec` の `profile_id` / `command`、`agent_pty_spec` 系の起動経路、復元時のコマンド再起動を、コードとテストと文書から取り除く。
- 再起動後のタブは **素のシェルが終了時の cwd で開く** (例: `frontend/` で `claude` を動かしていたタブは `frontend/` のシェルとして戻る)。これは v0.5.21 時点の挙動 (OSC 7 で cwd を追跡・永続化し、復元時に `cwd` / `wsl --cd` で渡す) であり、撤回でそのまま満たす。
- v0.5.22 / v0.5.23 が書いた設定ファイルがそのまま読める。

### 非ゴール
- #126 の 4 案 (アクティブ端末の cwd 継承など) のいずれも実装しない。「新しい端末がアクティブ端末の cwd を継承する」は素のシェルにも有用だが、別 Issue として起票してから判断する (本リリースでは扱わない)。
- OSC 7501 ステータスバッジ (v0.5.21、#112) と同梱 ConPTY (v0.5.23、#124) には触れない。
- 設定ファイルの移行や掃除 (古い `profiles` キーの削除) はしない。

### アンチゴール (こうなったら失敗)
- v0.5.21 → v0.5.23 の間に入った **プロファイル以外の修正が消える**。特に PR #120 のブランチ上で行われた `crates/noriba-viewer/src/link.rs` の UNC パス判定修正 (#103、commit `5c071c79` と `55639caf`) は残さなければならない。
- 復元で cwd が失われ、タブがホームで開く。
- `cargo check-win` / `cargo check-mac` / `cargo xtask qa lint` のいずれかが通らない。

## 3. 制約

- `.agents/rules/` の全ルールに従う (単一行英語コミット、1,000 行ガイドライン、両 OS で型検査、Dual-Gate リリース)。
- 作業ブランチは `feat/remove-agent-profiles` (main 直コミット禁止)。
- push、PR 作成、tag はいずれも洋一郎さんの明示指示を待つ。
- 洋一郎さんが使用中の `noriba.exe` プロセスには触れない。

## 4. 方式

### 4.1 git revert を土台にする
PR #120 のマージコミット `8b8d0f2f` を `git revert -m 1 --no-commit` で外すのを出発点とする。v0.5.23 と重なるファイルは 11 で、ドライランで衝突したのは次の 6 ファイルのみ (いずれも v0.5.23 側を採ればよい内容)。

| 衝突ファイル | 解決 |
|---|---|
| `CLAUDE.md` | v0.5.23 側を採り、v0.5.22 の記述 (「Currently at v0.5.22」、プロファイル関連の文) だけ手で外す |
| `Cargo.lock` | v0.5.23 側を採り、`cargo check` で再生成 |
| `crates/noriba-gui/Cargo.toml`、`crates/noriba-messaging/Cargo.toml`、`crates/noriba-viewer/Cargo.toml` | version は v0.5.23 側 (`0.5.23`) を採る。bump は §6 |
| `docs/history.md` | v0.5.23 側を採る (v0.5.22 の節は残す。§5) |

自動で revert されるが **元に戻す (v0.5.23 の内容を残す) ファイル**:

- `crates/noriba-viewer/src/link.rs` (#103 の UNC 修正。プロファイルと無関係)
- `docs/qa/results/v0.5.22-macos.json`、`docs/qa/results/v0.5.22-windows.json` (リリース記録)
- `docs/superpowers/specs/2026-10-26-ai-agent-profiles-design.md`、`docs/superpowers/plans/2026-10-26-ai-agent-profiles.md`、`docs/superpowers/reviews/2026-10-26-noriba-v0.5.22-agent-profiles-review.md` (履歴として残し、先頭に撤回の注記を足す。§5)

revert のとおり **消えてよいファイル**: `crates/noriba-config/src/profile.rs`、`crates/noriba-gui/src/detect/`、`crates/noriba-gui/src/app/profile_detection.rs`、`crates/noriba-gui/tests/profile_launch_tests.rs`、`new_terminal_profiles_tests.rs`、`picker_click_tests.rs`、`picker_profile_tests.rs`、`picker_refresh_tests.rs`、`detect_tests.rs`、`detect_worker_tests.rs`、`crates/noriba-config/tests/profile_tests.rs`、`docs/qa/agent-profiles.toml`。

`docs/qa/agent-profiles.toml` は **削除する** (私の判断)。xtask には `retired = "<release>"` で項目を残す仕組みがあるが、一度も使われておらず、retire すると約 20 項目の `tests` 参照が revert で消えるテストを指したまま残る。撤回の記録は `docs/history.md` と v0.5.22 の QA results (AGP-* の id を含む) で足りる。

revert 後に `rg -n "Profile|profile_id|profile_detection|agent_pty_spec|detect::" crates` が (ShellPicker 等の無関係な語を除き) 空であることを確認する。残っていれば手で外す。

### 4.2 復元の確認
`boot_spawn::pty_spec_for` は v0.5.21 の形 (`shell.to_pty_spec(.., spec.cwd, ..)`) に戻る。v0.5.23 がこのファイルに加えた変更 (同梱 ConPTY 関連) は自動マージで残る見込みだが、revert 後に `git diff v0.5.23 -- crates/noriba-gui/src/app/lifecycle/boot_spawn.rs` を読んで、消えた行がプロファイル由来だけであることを確かめる。

### 4.3 互換性
`noriba-config` のスキーマは `deny_unknown_fields` を使っていない (確認済み)。v0.5.22 / v0.5.23 が書いた `settings.toml` の `profiles` と `workspace.toml` の `profile_id` / `command` は未知キーとして無視され、次回保存時に消える。移行コードは書かない。テストで「`profile_id` と `command` を含む `workspace.toml` が読め、`cwd` が保たれる」ことを 1 本確認する。

v0.5.22 / v0.5.23 でプロファイルから起動した端末が `workspace.toml` に残っている場合、その端末は名前 (プロファイル名) を保ったまま素のシェルとして復元される。`agent_pty_spec` は OSC 7 のフックを入れなかったので cwd は記録されておらず、その端末だけは noriba の cwd で開く (1 回限り。洋一郎さんの実機の `workspace.toml` にはプロファイル端末が 0 件なので実害なし)。

## 5. 文書の扱い

- `docs/history.md`: v0.5.22 の節は残し、v0.5.24 の節を追加して撤回の理由 (§1) と残したもの (§2 ゴール 3 点目、`link.rs`) を記録する。
- v0.5.22 の spec / plan / review: 削除せず、先頭に `> 2026-10-27: この機能は v0.5.24 (#127) で撤回された。` の 1 行を足す。
- `CLAUDE.md`、`README.md`、`README.ja.md`、`.agents/rules/*.md`: プロファイル / エージェント検出に触れる文を v0.5.21 の記述に戻す。#118 (ルールのモジュール化) で入った構成は保つ。
- `docs/qa/session-lifecycle.toml`: PR #120 が変えた 2 行は revert で戻る。`cargo xtask qa lint` で確認する。

## 6. バージョンと Issue

- `crates/noriba-gui`、`noriba-messaging`、`noriba-viewer` の version を `0.5.24` に上げる (tag の前に bump する)。
- 画像ビューア (#47、`feat/image-viewer`) は v0.5.25 にずれる。
- #121 / #122 / #123 / #126 は 2026-10-27 に not planned でクローズ済み。
- #119 は Done のまま (出荷された事実は変わらない)。

## 7. 検証

- `cargo check-win`、`cargo check-mac`、`cargo fmt --all --check`、`cargo test --workspace`。
- `cargo xtask qa lint`、Gate 1 (Windows はこの端末、macOS は `mac` ロールの端末に msg で依頼)、Gate 2 (レビュー)。
- gallery から「Profile Picker」の showcase 2 行が消えるので、ピクセル基準 (`cargo xtask qa bless`、リポジトリ外に OS ごとに保存) を **両 OS で Gate 1 の記録前に bless し直す**。Mac への依頼文にこれを含める。
- README.md / README.ja.md の「Currently at ...」は revert で v0.5.21 の文に戻る (v0.5.23 はこの文を更新していなかった) ので、v0.5.24 の文を新たに書く。
- 手で見る項目 (任意、完了条件外): ピッカーに素のシェルだけが並ぶ、`frontend/` 相当のディレクトリで開いていたタブが再起動後にその cwd の素のシェルで戻る。

## 8. ビルダーに委ねること

- タスク分割の順序 (revert → 復旧 → 衝突解決 → grep 掃除 → 文書 → bump が自然だが、拘束しない)。
- `CLAUDE.md` / README の文をどこまで v0.5.21 と一字一句揃えるか。内容がプロファイルに触れていなければよい。
- 互換性テスト (§4.3) をどの既存テストファイルに置くか。
