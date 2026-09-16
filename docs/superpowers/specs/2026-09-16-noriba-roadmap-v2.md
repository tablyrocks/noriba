# noriba 開発ロードマップ v2 (2026-09-16 再構成)

**Status:** 承認済み (洋一郎さん LGTM 2026-09-16)
**作成日:** 2026-09-16
**Author:** 洋一郎さん (方針提示) + Claude Code (draft)

**本 doc が supersede する既存 doc の範囲:**
- [`docs/superpowers/specs/2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md) §11 開発ロードマップ (v0.3.1 以降)
- [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](2026-09-11-noriba-ui-reset-design.md) §9 v0.4.0 以降のロードマップ再構成
- [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](2026-09-11-noriba-ui-reset-design.md) §7.1 P5 行の Deliverable 記述 (Project CRUD / shortcuts を含むと明記されているが、実際は cwd tracking のみで着地した点)
- [`CLAUDE.md`](../../../CLAUDE.md) line 13 の "cwd tracking and Project CRUD UI are v0.3.2" 記述 (実際は cwd tracking のみ v0.3.2 完了)

v0.3.0〜v0.3.2 の完了記録および元 roadmap の履歴情報は **元の場所に残す**。本 doc は v0.3.3 以降の再優先化と、既存 doc の stale 箇所への supersede pointer を提供する。

---

## 1. 再構成の背景

1. **v0.3.0-v0.3.2 の実績と、v0.3.2 スコープの実態乖離**
   - v0.3.0 (P0-P3, 2026-09-15 tag): 複数セッション統合 UI
   - v0.3.1 (P4, 2026-09-15 tag): Persist (workspace.toml)
   - v0.3.2 (P5, 2026-09-16 tag): cwd tracking (OSC 7 injection)
   - v0.3.2-perf1 (2026-09-16 main HEAD, 未 tag): grid render performance
   - ui-reset spec §7.1 P5 行の Deliverable 欄には "Project 追加/rename/delete UI、キーボードショートカット" が含まれるが、実際の P5 plan (`2026-09-15-noriba-ui-reset-p5-cwd.md` §1308) で明示的 non-goal として除外された。
   - 結果、Project CRUD UI とキーボードショートカット inventory (Open Item #2) が未実装のまま残っている。

2. **Shell backend 系機能 (SSH / fish / nushell) の優先度見直し**
   - 元 v0.4.0 の主軸は SSH shell (接続プロファイル、ブックマーク、SSH key/agent 統合) だった。
   - 洋一郎さんが日常的にこれらを使わないため、優先度を下げる判断 (2026-09-16 洋一郎さん決裁)。
   - noriba は OSS 公開予定 ([`MEMORY.md` project_noriba_oss](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/project_noriba_oss.md))、公開後の user demand をトリガーに復活を判定する運用が可能。

3. **未実装機能の可視化と再優先化**
   - 洋一郎さんは日常操作に直結する機能 (Project CRUD、shortcuts、削除確認) を優先したい。
   - shell backend より内部 UI 機能の充実を優先する方針を明確化。

---

## 2. 完了済みバージョン (要約)

詳細は [design doc §11](2026-09-05-noriba-design.md#11-開発ロードマップ) を参照。

| Version | 内容 | Status | Tag |
|---|---|---|---|
| v0.0.1 - v0.2.1 | 単一セッション体験の完成 (Direct2D PoC 〜 IME inline 〜 TUI 対応) | ✅ 実装完了 | 各種 tag (詳細は design doc §11 参照) |
| v0.2.2 | UI Reset P0-P2.5 (gallery / render prep / text measurement) | ✅ 2026-09-14 tag | `v0.2.2` |
| v0.3.0 | 複数セッション統合 UI (Sidebar + PreviewCarousel + MainTerminal, N sessions, splitter, animations, 3-way sync) | ✅ 2026-09-15 tag | `v0.3.0` |
| v0.3.1 | Persist (workspace.toml, debounced save, restore) | ✅ 2026-09-15 tag | `v0.3.1` |
| v0.3.2 | cwd tracking (OSC 7 injection for PowerShell 5/7, cmd.exe, WSL bash, WSL zsh) | ✅ 2026-09-16 tag | `v0.3.2` |
| v0.3.2-perf1 | Grid render performance (背景 RLE span coalescing + UTF-16 stack encoding) | ✅ 2026-09-16 main HEAD、未 tag | — |

---

## 3. 直近着手予定 (優先順)

### 3.1 v0.3.3 — Modal 基盤 + Project CRUD UI + 削除確認 modal

**Scope**
- **モーダル基盤** (foundation): ui-arch spec §359 準拠、別 HWND なしの自前オーバーレイ層
  - 背景 dim / focus trap / Esc close / 中央配置 / タブフォーカス管理
  - 描画は既存 widget tree の overlay として乗る (taffy layout + hit test 統合)
- **Project CRUD**
  - Project 新規作成 modal (name 入力、初期 terminal 選択)
  - Project rename modal (in-place inline edit or modal — brainstorming 対象)
  - Project delete 確認 modal (子 terminal 数 warning 含む)
- **削除確認 modal** (Terminal close, App exit)
  - PreviewCard の ✕ クリック時の確認 (誤操作防止、shift+click で bypass)
  - Window 閉じ ✕ 時の "全 terminal を閉じる？" 確認

**依存関係と実装順序**
1. Modal 基盤 → 単独で implementable、gallery で単独 QA 可能
2. Project CRUD → modal 基盤の最初の適用先
3. 削除確認 modal → Project CRUD で確立した pattern を Terminal 側にも適用

**Branch**: `feature/v0.3.3-project-crud` 単一 (MEMORY [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) 準拠)

**成果物**
- spec: `docs/superpowers/specs/YYYY-MM-DD-noriba-v0.3.3-project-crud-design.md` (要 brainstorming 後執筆)
- plan: `docs/superpowers/plans/YYYY-MM-DD-noriba-v0.3.3-project-crud.md`
- QA: `docs/manual-qa-v0.3.3.md`

**Non-goals**
- コマンドパレット (v0.5.0 送り、モックアップ discovery 待ち)
- キーボードショートカット inventory (v0.3.4 送り、Project CRUD の flow を参照可能にしてから設計)
- Undo/redo (v0.4.0+ 送り、P4 §640 準拠)

**推定作業量**: 中〜大 (modal 基盤の greenfield + 3 種 modal + delete confirm 2 種)

---

### 3.2 v0.3.4 — キーボードショートカット inventory

**Scope**
- Open Item #2 (ui-reset spec §8) の完全消化
- 対象アクション
  - Project 切替 (Ctrl+1..9、Ctrl+Tab / Ctrl+Shift+Tab)
  - Terminal focus 移動 (Ctrl+←/→)
  - Terminal spawn (Ctrl+T、shell 種別選択は modal 経由)
  - Terminal close (Ctrl+W → 削除確認 modal 経由)
  - Project CRUD 起動 (Ctrl+Shift+N / F2 rename / Ctrl+Shift+Delete)
- mutation を伴うショートカットは `mark_dirty` 経由で workspace.toml に反映 (P4 spec §665 準拠)

**依存関係**: v0.3.3 の Project CRUD + 削除確認 modal が入っていること (shortcut のトリガー対象になる)

**Branch**: `feature/v0.3.4-shortcuts` 単一

**Non-goals (Backlog 送り)**
- Chord bindings (Ctrl+K Ctrl+X 等) — 需要が明確化してから
- User-configurable key map — v0.6.0+ polish
- Vim/Emacs mode — 出て来たら別 spike

**推定作業量**: 小〜中 (key event → action dispatch の table 追加、既存 dispatch loop の拡張)

---

### 3.3 v0.3.5 — Session crash recovery / notification UX

**Scope**
- Open Item #6 (ui-reset spec §8) の消化
- PTY 死亡時の通知 UI
  - 右下オーバーレイのトースト通知 (何秒後に fade out)
  - トースト内 CTA: "再接続" / "削除" / "無視" のいずれかを選択
- 再接続動作は元 `PtySpec` を保持している前提で `WindowsPty::spawn_with_wake` を再実行
- 通知が閉じられた terminal の PreviewCard には "dead" バッジを追加 (既存 alive フラグ活用)

**依存関係**: v0.3.3 modal 基盤 (トースト系 overlay も同一 rendering 層に載せる)

**Branch**: `feature/v0.3.5-crash-recovery` 単一

**Non-goals**
- ヘルスチェック / heartbeat による pre-crash 検知 — v0.6.0+ polish
- クラッシュログの永続化・エクスポート — v0.4.x 以降 (実運用要件次第)

**推定作業量**: 中 (通知 overlay の新規実装、再接続 pathway、既存 reap ロジックの拡張)

---

### 3.4 v0.3.6 — 残 P4 backlog 消化

**Scope**
- P4 spec §10.2 で「実運用ケース報告待ち」として繰延した項目群を一括見直し
  - Save fail backoff 戦略 (現状 unlimited retry、warn log 溢れ懸念)
  - Partial parse (破損 project/terminal 単位 skip、design doc §9.2 完全実装)
  - 自動 backup / snapshot rotation
- 実際に該当ケース報告があった項目のみ着手する。なければ **v0.3.6 スキップ** → v0.4.0 へ直進。

**依存関係**: なし

**Branch**: `feature/v0.3.6-persist-hardening` (発動時)

**推定作業量**: 小 (発動時のみ実装)

---

## 4. 中期版 (v0.4.0 以降)

| バージョン | スコープ | 判断根拠 |
|---|---|---|
| **v0.4.0** | Backlog 復活項目の消化 (§5 参照) + 定期メンテ (deps 更新、Rust toolchain bump 等) | user demand 待ち |
| **v0.5.0** | コマンドパレット / 履歴検索 / ブロック単位履歴 | **モックアップ discovery 待ち** (MEMORY [`feedback_mockup_first_ui_discovery`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_mockup_first_ui_discovery.md))。洋一郎さんが Stitch で mockup を切ってから brainstorming 再開 |
| **v0.6.0+** | Polish (accessibility / 高負荷 rendering profile / i18n / リガチャ表示 / dark theme / user-configurable key map) | 実運用フィードバックベースで優先度判定 |
| **v1.0.0** | 安定化 (docs 整備 / インストーラ / Windows Store / `noribasvc` 再評価) | v0.6.x が実運用で十分安定してから |

---

## 5. Backlog (件数ベースで復活判定)

### 5.1 Shell backends (元 v0.4.0 主軸 → 全 Backlog)

洋一郎さん自身が使わないため即着手対象外。OSS 公開後、他ユーザー (contributor / issue reporter) から要望件数 3 件以上、または具体的 pain point 提示があった場合に v0.4.x のいずれかへ復活。

| 項目 | 元位置 | 復活判定基準 |
|---|---|---|
| **SSH shell** (接続プロファイル、ブックマーク、SSH key/agent 統合、セキュリティ設計) | 元 v0.4.0 主軸 (design doc §11 / ui-reset spec §9) | GitHub issue 3 件以上 or Windows 上での特殊需要 |
| **fish shell** | ui-reset spec §8 Open Item #1 で v0.4.0 送り | 同上 |
| **nushell** | ui-reset spec §8 Open Item #1 で v0.4.0 送り | 同上 |
| **cmd.exe first-class** | cwd tracking (P5) では対応済みだが `ShellChoice` の first-class メンバーではない | 同上 |

### 5.2 UI 依存機能 (mockup / 実運用フィードバック待ち)

| 項目 | 元位置 | 復活条件 |
|---|---|---|
| **Read Only モード** | design doc §11.2 | v0.3.0 のマルチセッション + status line 設計が固まった (= 現状 v0.3.0 完了で条件クリア済み)、次に洋一郎さんの再 brainstorming 起動待ち |
| **コマンドパレット / 履歴検索 / ブロック単位履歴** | 元 v0.5.0 | モックアップ discovery 完了 |
| **dark theme** | 元 v0.6.0+ | 実運用需要 or 洋一郎さん判断 |

### 5.3 UX / 品質改善 (実運用トリガー待ち)

| 項目 | 元位置 | 復活条件 |
|---|---|---|
| **Preview 10+ terminals の performance profile** | ui-reset spec §8 Open Item #7 | 実運用で該当ケース報告 or Windows Terminal AtlasEngine 方式への昇格判断 |
| **Undo/redo** | P4 spec §640 | v0.4.0+ 目安、GUI 編集操作の複雑化次第 |
| **workspace.toml GUI 編集 UI** | P4 spec §641 | 現状 debug/support 用途で外部エディタ想定、常時 UI は不要 |
| **UUID v7 化** | P4 spec §643 | 差し迫った理由なし、schema バージョン変更時に検討 |
| **ヘルスチェック / heartbeat による pre-crash 検知** | 本 doc §3.3 | 実運用でクラッシュ頻度が問題化した場合 |

---

## 6. 元 doc への supersede notes

本 doc がリリース (main merge) された時点で以下の更新を対応 PR で入れる:

| 対象 file | 該当 section | 更新内容 |
|---|---|---|
| [`docs/superpowers/specs/2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md) §11 | v0.3.1 / v0.3.2 の "未着手" 記述 | "✅ 実装完了 (詳細は本 roadmap-v2 doc §2 参照)" に更新。v0.4.0 以降は本 doc §3-§5 へ pointer |
| [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](2026-09-11-noriba-ui-reset-design.md) §7.1 P5 行 Deliverable 欄 | "Project 追加/rename/delete UI、キーボードショートカット" が含まれるが実装されていない | "cwd tracking のみで着地、Project CRUD / shortcuts は v0.3.3 / v0.3.4 へ再スケジュール (roadmap-v2 §3 参照)" に更新 |
| [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](2026-09-11-noriba-ui-reset-design.md) §9 | v0.4.0 SSH 主軸記述 | "SSH は Backlog へ降格 (roadmap-v2 §5.1 参照)" に更新 |
| [`docs/superpowers/specs/2026-09-11-noriba-ui-reset-design.md`](2026-09-11-noriba-ui-reset-design.md) §8 Open Item #2 | "キーボードショートカット inventory — P5 決着" | "v0.3.4 へ再スケジュール (roadmap-v2 §3.2 参照)" に更新 |
| [`CLAUDE.md`](../../../CLAUDE.md) line 13 | "cwd tracking and Project CRUD UI are v0.3.2" | "cwd tracking is v0.3.2; Project CRUD UI is v0.3.3 (see roadmap-v2)" に訂正 |

---

## 7. 参考

### 7.1 継承する MEMORY 判断
- [`project_noriba_oss`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/project_noriba_oss.md) — OSS 公開予定 → shell backends は user demand ベースで判定
- [`feedback_ui_dependent_features_defer`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_ui_dependent_features_defer.md) — UI 依存 feature は Backlog に退避
- [`feedback_mockup_first_ui_discovery`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_mockup_first_ui_discovery.md) — v0.5.0 discovery は mockup 起点
- [`feedback_noriba_3gate_completion`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_noriba_3gate_completion.md) — 各 version 完了は 3-gate (automated + review + QA)
- [`feedback_feature_branch_workflow`](../../../.claude/projects/C--Users-yoichiro-projects-noriba/memory/feedback_feature_branch_workflow.md) — feature branch でローカル merge

### 7.2 上位 design docs
- [design doc](2026-09-05-noriba-design.md) — v0.0.1 以来の設計
- [UI Reset design (2026-09-11)](2026-09-11-noriba-ui-reset-design.md) — P0-P5 の UI reset spec

### 7.3 Phase docs (完了分)
- [P4 spec (2026-09-15)](2026-09-15-noriba-ui-reset-p4-persist-design.md) — Persist
- [P5 plan (2026-09-15)](../plans/2026-09-15-noriba-ui-reset-p5-cwd.md) — cwd tracking
- [Render perf spec (2026-09-16)](2026-09-16-noriba-render-perf-design.md) — grid painter / text engine perf
- [Render perf plan (2026-09-16)](../plans/2026-09-16-noriba-render-perf.md) — 実装計画

---

## 8. 次アクション (本 doc merge 後)

1. **v0.3.3 の brainstorming session** 起動 (superpowers:brainstorming skill、modal 基盤 + Project CRUD + 削除確認 の 3 スコープを一括で意図・要件・制約整理)
2. **§6 の supersede 更新 PR** を別途切って main へ merge
3. **CLAUDE.md** の更新は §6 PR と同 PR で処理可
