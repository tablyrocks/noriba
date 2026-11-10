# 設計仕様書: SDD における厳格なターミナルライフサイクル管理、TID直接配信、およびアクティブウォッチドッグ

- **Issue**: [#204](https://github.com/tablyrocks/noriba/issues/204): Tooling: enforce strict terminal lifecycle teardown, targeted ID delivery, and active watchdogs in SDD
- **ステータス**: 承認済み (Approved)
- **日付**: 2026-11-10
- **作成者**: Antigravity & 洋一郎
- **対象エリア**: `area:tooling`, `area:messaging`

---

## 1. 背景と課題

### 1.1 背景
noriba は自律型 AI コーディングエージェント（Claude Code, Antigravity CLI, OpenAI Codex 等）を native terminal タブ上で自律協調動作させるスキル **`noriba-subagent-driven-development` (SDD)** を導入している。これは、エージェントをバックグラウンドに隠蔽せず可視タブで実行し、P2P 暗号化メッセージング（`noriba-cli msg send`）を用いて実装者（Worker）とレビュアー（Reviewer）を二段階レビューループで統制する革新的な開発手法である。

### 1.2 現状の課題 (Issue #79 実機稼働で判明した問題点)
実機での Issue #79 の実装運用において、以下の 3 つの重大な運用・アーキテクチャ上の欠陥が表面化した：

1. **不要なターミナルタブの累積と残存 (Terminal Accumulation)**:
   - 各レビューラウンド（Round 1, Round 2, Round 3）でレビュアータブを新規作成していたが、前ラウンドのタブを明示的にクローズ（`noriba-cli terminal close`）していなかった。
   - レビュアープロセスの終了（`--close-on-exit`）に依存していたが、CLI エージェントが終了せず待機プロンプトにとどまったり、タブが生き残るケースがあり、最終的に十数個の不要なタブが noriba ウィンドウ内に放置された。
2. **メッセージ未受信の幽霊タブ発生とロール配信の競合 (Ghost Tabs & Role Collisions)**:
   - 複数のタブが同じロール名（例: `reviewer-spec-1`, `reviewer-quality-1`）を共有して残存したため、`noriba-cli msg send --role <ROLE>` を実行した際に、意図しない古いタブにメッセージが届いたり、新しいタブがメッセージを受信できないまま放置される「空振り」が発生した。
3. **メインターミナルの沈黙待機とハング (Passive Controller Stall)**:
   - サブエージェント（Whole-Branch Reviewer Round 2）がディスク上の成果物（`final-review-findings.md`）に結果（PASS）を書き込んで作業を終えていたにもかかわらず、メインターミナルへの通知メッセージが何らかの理由（プロセス終了との競合や IPC レース）で届かなかった。
   - メインターミナルは受動的にメッセージを待つだけで、定期的なディスク成果物の確認やプロセスの生存確認を行わなかったため、6 分間以上作業が完全に止まり、人間の介入（「進捗を確認してください」というプロンプト）が必要となった。

---

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール
1. **親（コントローラー）主導の「即時クローズ原則」の確立**:
   - レビュアータブは、判定（`PASS` または `CHANGES_REQUESTED`）が得られた瞬間にコントローラーが直ちに `noriba-cli terminal close <REVIEWER_TID>` を発行して消去すること。
   - ワーカータブは、そのタスクの全レビューが合格した瞬間に直ちにクローズすること。
   - SDD 終了時（Phase 3）、メインターミナル以外の全補助タブが確実にクローズされていることを保証すること。
2. **Terminal ID (`<TID>`) 直接指定による 1:1 配信保証**:
   - `noriba-cli terminal open` の出力から Terminal UUID (`<TID>`) を取得し、初期プロンプトおよび指示の送信を `noriba-cli msg send "<TID>"` で直接行うこと。
   - 同一ロール名の重複による誤配信や幽霊タブの発生を 100% 根絶すること。
3. **ファイル駆動型アクティブウォッチドッグの導入**:
   - メインターミナルは受動的な待機に頼らず、60 秒周期でディスク成果物（`task-<id>-report.md`, `*-findings.md`）の更新とターミナルの生存を監視すること。
   - メッセージが不達でも、ディスク成果物が確定していればコントローラーがそれを検知して自動で次ステップへ前進すること。
   - 5 分間成果物の更新がなく応答もない場合、異常停止とみなして人間にエスカレーションすること。
4. **スキル定義とプロンプトの完全同期**:
   - リポジトリ内 `skills/noriba-subagent-driven-development/`、プロンプト契約書、およびユーザー環境（`~/.gemini/config/skills/`）を完全に一致させること。

### 非ゴール
- noriba 本体のバイナリ（`noriba-cli` や `crates/noriba-gui`）への新規 IPC コマンドの追加（現行の `noriba-cli terminal close <ID>` および `noriba-cli msg send <ID>` の機能で完全に実現可能）。

---

## 3. アーキテクチャとアプローチ検討

### アプローチ比較

| 項目 | 【案 A】総合自律管理 (推奨) | 【案 B】プロンプト側簡易対処 |
| :--- | :--- | :--- |
| **ターミナル終了** | **親（コントローラー）が責任を持って即時クローズ**。判定が出た瞬間、およびタスク完了時に `terminal close <TID>`。 | 子エージェントに `/exit` コマンド入力を促すプロンプトを追加。 |
| **メッセージ配信** | **Terminal ID (`<TID>`) による直接 1:1 指定**。ロール重複による誤配信を完全排除。 | ロール名にラウンド番号（`-r1`, `-r2`）を付与して回避。 |
| **待機・停滞防止** | **ファイル駆動型アクティブウォッチドッグ**（60秒周期のファイル更新検知＋5分タイムアウト保護）。 | 受動的な待機のまま（メッセージ不達時にハング）。 |
| **堅牢性・体験** | **極めて高い**。画面が常に整理され、メッセージ欠落時も自動自律復旧する。 | **低い**。エージェントが終了に失敗するとタブが残り、不達時に止まる。 |

### 決定理由
**【案 A】を採用する**。
サブエージェントのライフサイクル管理は「親プロセス（コントローラー）の責務」として一元化するのが分散システムの原則であり、ディスク成果物（Single Source of Truth）を監視するウォッチドッグを設けることで、いかなる通信トラブルでも無人進行が保証される。

---

## 4. セキュリティ影響度判定 (Security Impact Assessment)

- IPC (Named Pipes / Unix Domain Sockets) への影響: **なし**（既存の `noriba-cli` CLI インターフェースのみを利用）
- PTY / シェル起動 / 引数・環境変数への影響: **なし**
- 暗号化・認証・P2P への影響: **なし**
- WebView / 外部リソース読み込みへの影響: **なし**
- ターミナルリンク / パス解決への影響: **なし**

**判定: Security Review: Not Required**

---

## 5. 詳細設計

### 5.1 ターミナル即時クローズ原則とライフサイクル管理

コントローラーは起動したすべてのターミナル ID を変数として保持し、以下のタイミングで即座に破棄する：

```bash
# 1. レビュアータブの即時クローズ (PASS / CHANGES_REQUESTED いずれの判定でも直ちに実行)
noriba-cli terminal close "$REVIEWER_TID"

# 2. ワーカータブのクローズ (Stage 2 コード品質レビュー通過直後)
noriba-cli terminal close "$WORKER_TID"

# 3. Whole-Branch レビュアータブのクローズ (判定受領直後)
noriba-cli terminal close "$FINAL_REVIEWER_TID"
```

#### Phase 3 終了時の全クリーンアップ安全弁:
Phase 3（人間による統合ゲート）の直前において、コントローラーは残存している補助タブが存在しないか検証し、万一存在した場合は一括クローズする。これにより、メインターミナル以外のタブが画面に残ることを 100% 防止する。

### 5.2 Terminal ID (`<TID>`) による直接メッセージ配信

`noriba-cli terminal open` は標準出力に作成されたターミナルの UUID を出力する。この出力を変数にキャプチャし、以後のメッセージ配信はすべてその `<TID>` に対して直接行う：

```bash
# ワーカーの起動とアトミックなプロンプト送信
WORKER_TID=$(noriba-cli terminal open --role "worker-$TASK_ID" --desc "Worker Task $TASK_ID" -- $ENGINE_CMD)
noriba-cli msg send "$WORKER_TID" "$BOOTSTRAP_PROMPT"

# レビュアーの起動とアトミックなプロンプト送信
REVIEWER_TID=$(noriba-cli terminal open --role "reviewer-spec-$TASK_ID" --desc "Spec Reviewer Task $TASK_ID" -- $REVIEWER_CMD)
noriba-cli msg send "$REVIEWER_TID" "$REVIEWER_PROMPT"
```

これにより、同一ロール名の競合や、起動後にメッセージが届かない幽霊タブの発生を完全に排除する。

### 5.3 ファイル駆動型アクティブウォッチドッグ仕様

コントローラーはサブエージェント（ワーカーまたはレビュアー）の実行中、完全な受動待機を行わず、**アクティブウォッチドッグループ** を実行する：

1. **監視間隔**: 60 秒周期。
2. **監視対象**:
   - ディスク上の対象成果物（ワーカーの場合: `task-<id>-report.md`, レビュアーの場合: `task-<id>-review-findings.md` または `final-review-findings.md`）。
   - プロセスの生存状態（`noriba-cli msg list` または `workspace.toml` による確認）。
3. **自動判定検知（フォールバック）**:
   - 成果物ファイルに終了状態（`Status: READY_FOR_REVIEW`, `Status: PASS`, `Status: CHANGES_REQUESTED` 等）が明記されている場合、メッセージがコントローラーに届いていなくても、**ファイルの更新をもって完了とみなし、直ちに次のフェーズへ移行** する。
4. **タイムアウト保護**:
   - 成果物の更新が 5 分間以上途絶え、かつプロセスが応答しない場合、コントローラーは停止して洋一郎さんに状況（ハングの可能性）を報告し、指示を仰ぐ。

### 5.4 プロンプト契約書の更新
- `implementer-prompt.md`: 完了通知時に `noriba-cli msg send <CONTROLLER_ROLE>` を呼ぶだけでなく、レポートファイル末尾に明示的なステータス行を記録することを義務化。
- `spec-reviewer-prompt.md` / `quality-reviewer-prompt.md` / `whole-branch-reviewer-prompt.md`: 判定確定時に findings ファイルに明示的なステータス行を記録することを義務化。

---

## 6. 検証戦略

### 6.1 規約とドキュメントの整合性検証
1. `skills/noriba-subagent-driven-development/SKILL.md` のライフサイクル図、コードスニペット、チェックリストを更新。
2. `references/messaging-protocol.md` に TID 直接送信規約と即時クローズ原則を明記。
3. プロンプト契約書（`prompts/*.md`）の記述を更新。
4. `.agents/rules/process.md` の SDD 説明文を同期。
5. ユーザーローカルディレクトリ（`~/.gemini/config/skills/noriba-subagent-driven-development/`）との bit-for-bit な一致を確認。

### 6.2 QA リントおよび静的整合性
- `cargo xtask qa lint`: 604 件のマニフェストとの整合性を検証（回帰がないこと）。

---

## 7. レビューと承認ゲート

### 7.1 レビュー情報
- **レビュー担当者**: 洋一郎 (Yoichiro Tanaka)
- **現在のステータス**: 承認済み (Approved)
- **承認確認日**: 2026-11-10 (洋一郎さん LGTM)

### 7.2 承認基準 (Acceptance Criteria)
1. **ターミナル即時クローズ**: レビュアー判定時、ワーカー完了時、Phase 3 終了時のクローズ手順が明確に定義されていること。
2. **TID 直接配信**: `noriba-cli msg send <TID>` による 1:1 配信への移行が明記されていること。
3. **アクティブウォッチドッグ**: 60 秒周期のファイル監視と 5 分タイムアウト保護が具体化されていること。
4. **ミラー同期方針**: リポジトリとローカル環境の一致が保証されていること。

### 7.3 承認後の次ステップ
洋一郎さんより明示的な承認（LGTM）を取得後、以下のステップへ移行する：
1. 本設計仕様書を Git コミット（`docs: add design spec for SDD lifecycle teardown and watchdog (#204)`）。
2. Phase 4: 実装計画策定（`noriba-plan`）を開始し、`docs/superpowers/plans/` 配下に bite-sized な実装計画を策定。
