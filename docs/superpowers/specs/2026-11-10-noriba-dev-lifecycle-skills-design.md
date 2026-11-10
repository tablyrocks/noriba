# 設計仕様書: noriba 開発およびリリース・ライフサイクルスキルの体系化

- **Issue**: [#201: Tooling: codify noriba standard development and release lifecycle into skills](https://github.com/tablyrocks/noriba/issues/201)
- **ステータス**: ドラフト（承認済み・コミット準備完了）
- **日付**: 2026-11-10
- **作成者**: Antigravity Pair-Programmer & Yoichiro
- **対象エリア**: `area:tooling`, `area:docs`

---

## 1. 背景と課題

noriba は、Windows および macOS（Apple Silicon）を対象とする高速・高機能なネイティブ・ターミナルエミュレータです。そのアーキテクチャの整合性とゼロ・デフェクト（欠陥ゼロ）の品質を維持するため、プロジェクトでは以下のような規律ある開発パイプラインが確立されてきました：

1. アイデアの言語化と Backlog Issue 登録
2. 未知の API やリスク検証のための Spike（PoC / 技術検証）の実施
3. 開発者との合意（ハードゲート）を挟む対話型設計仕様書（Design Spec）の策定（セキュリティ影響判定を含む）
4. 厳格な TDD に基づく一口サイズ（Bite-sized）の実装計画（Implementation Plan）の策定
5. 自律サブエージェントによる実装（`noriba-subagent-driven-development` による可視タブ＆P2Pメッセージングでの2段階レビュー＋条件付きセキュリティレビュー）と早期 Pull Request の作成・レビュー投稿ループ
6. 厳格な証明責任（Rule of Proof）に基づくマニフェスト駆動 QA 登録（`docs/qa/*.toml`）
7. リポジトリ全体の関連ドキュメント監査と同期
8. Pull Request の完成・マージ、および Dual-Gate リリース検証（Gate 1 機械的 QA ＋ Gate 2 全量レビュー）

すでに実装フェーズにおいては、noriba 固有のターミナルライフサイクル管理（`noriba-cli terminal open/close`）と P2P 暗号化メッセージング（`noriba-cli msg send`）を活用した自律サブエージェント開発スキル **`noriba-subagent-driven-development`** が整備されています。「可視タブによる透明な監督」「コンテキスト保持型修正ループ」「2段階レビュー」「Whole-Branch レビュー」をそのまま引き継ぎつつ、新たに**「条件付きセキュリティレビュー」**と**「早期 PR ＆ レビュー投稿ループ」**を統合します。

さらに、メイン開発者である洋一郎さんは、以下の 3 つの AI エージェント環境を日常的に使い分けています：
- **Claude Code**（プロジェクトローカルパス: `.claude/skills/`）
- **Antigravity CLI**（プロジェクトローカルパス: `.agents/skills/`）
- **Codex CLI**（プロジェクトローカルパス: `.codex/skills/` または `.agents/skills/`）

どのエージェント CLI を使用している場合でも、漏れなく同じ高品質・高精度の手順で開発を進められるようにするため、一連のワークフローを `superpowers` スイートの最高水準を取り入れつつモジュール化スキル群として定義・体系化します。

---

## 2. ゴールと非ゴール（Non-Goals）

### ゴール
1. **ライフサイクル全体のモジュール化スキル定義**:
   Backlog アイデア出しから早期 PR 作成、レビューコメント投稿、条件付きセキュリティレビュー、QA 登録、Doc 同期、Dual-Gate リリースに至る全ステージをカバーする親オーケストレータスキルおよび各専門サブスキル群を策定する。
2. **`noriba-subagent-driven-development` の完全継承とセキュリティレビュー統合**:
   既存の SDD エンジンをそのまま活用しつつ、Spec/Plan でセキュリティ影響があると判定された場合に、Phase 2（Whole-Branch レビュー時）で専用の「Security Reviewer タブ」を立ち上げて脆弱性・権限境界・暗号不変条件を監査するプロトコルを追加する。
3. **早期 PR & レビュー透明化ループの標準化**:
   最初の実装コードができた時点で Pull Request（Draft PR）を作成し、コミット＆プッシュのたび、および各レビューが行われるたびに PR へレビューコメントを自動投稿する透明な開発ループをスキルに組み込む。
4. **3 つの AI ツール（Claude / Antigravity / Codex）での完全互換**:
   スキルの正準実体を `.agents/skills/` に配置（エンドユーザー向けの `/skills` とは完全分離）し、`.claude/skills/` や `.codex/skills/` からディレクトリ連携（リンク）することで、どのツールからでも設定不要でネイティブに呼び出せる環境を構築する。
5. **superpowers の品質基準の徹底組み込み**:
   - **Hard Approval Gates（厳格な承認ゲート）**: Issue ドラフト、設計書、実装計画、PR マージなどの各関門で人間の明示的な承認（Yes）を必須とし、推測や沈黙による自動進行を禁止する。
   - **One-at-a-Time Inquiry（1問ずつの対話規律）**: ブレインストーミング時に質問を一気に投げず、1〜2問ずつ掘り下げてユーザーの思考を支援する。
   - **2〜3 Approaches & Trade-Offs（複数案の比較提案）**: 設計時には必ず複数のアプローチとそのメリット・デメリット、推奨案を提示する。
   - **Bite-Sized TDD Tasks（一口サイズの TDD 計画）**: 失敗テスト ➔ 最小実装 ➔ パス確認 ➔ 単一コミットの極小サイクルで計画を構成する。
   - **Evidence-Before-Assertion（完了前の証拠主義）**: 「動くはず」ではなく、実際のコマンド（`cargo check-win`, `cargo check-mac`, `cargo test`, `cargo xtask qa lint`）の実行結果証拠を提示してから完了を宣言する。
6. **包括的なリリースゲートとドキュメント衛生管理**:
   `noriba-release-gate` スキルにおいて、全クレートのバージョンバンプ、`docs/history.md` へのリリースノート追記、Dual-Gate QA、およびルールファイル（`.agents/rules/`）からの一時的なリリースノートのクリーンアップ（衛生管理）を自動化する。
7. **リポジトリルール・ガイドの更新**:
   `.agents/rules/process.md` などの開発ガイドを更新し、今回定義するスキル群を公式の開発標準手順として位置づける。

### 非ゴール（Non-Goals）
- Rust プロダクトコード（`crates/noriba-*`）やターミナル実行ロジック自体の変更。
- エンドユーザー配布用スキルディレクトリ（`/skills`）への混入（内部開発ツールとして明確に分離する）。
- Git ブランチ保護ルール（`main` ブランチへの直接プッシュ禁止）のバイパス。

---

## 3. アーキテクチャとディレクトリ構造

### 3.1 ディレクトリ構成

```text
C:/Users/yoichiro/projects/noriba/
├── .agents/
│   ├── rules/                       # 開発ルール・不変条件（authoritative）
│   └── skills/                      # ★ 内部開発用スキルの正準配置ルート（Single Source of Truth）
│       ├── noriba-dev-lifecycle/    # 【親スキル】状態判定 & ライフサイクル・ナビゲーター
│       ├── noriba-backlog/          # 【フェーズ1】アイデア言語化ブレスト ➔ Backlog Issue 登録
│       ├── noriba-spike/            # 【フェーズ2】技術検証（PoC）の要否判定 ➔ 隔離検証 ➔ 記録
│       ├── noriba-spec/             # 【フェーズ3】対話型設計ブレスト（セキュリティ判定含） ➔ 仕様書
│       ├── noriba-plan/             # 【フェーズ4】一口サイズ TDD 実装計画の策定
│       ├── noriba-qa-manifest/      # 【フェーズ6】docs/qa/*.toml への登録 & lint 検証
│       ├── noriba-doc-sync/         # 【フェーズ7】影響を受ける全ドキュメントの監査と同期
│       └── noriba-release-gate/     # 【フェーズ8】Dual-Gate QA、バージョン更新、ドキュメント掃除、リリースPR
│
├── .claude/
│   └── skills/                      # .agents/skills/* へのリンク（Claude Code 用）
│       ├── noriba-issue-tracking/   # （既存の Issue 操作ヘルパー）
│       └── ...                      # 各開発スキルへのリンク
│
├── .codex/
│   └── skills/                      # .agents/skills/* へのリンク（Codex CLI 用）
│
└── skills/                          # エンドユーザー向け noriba 端末スキル群 & SDD 実装エンジン
    ├── noriba-messaging/
    ├── noriba-subagent-driven-development/ # ★ フェーズ 5 の自律実装エンジンとして継承・拡張
    ├── noriba-terminal/
    └── noriba-viewer/
```

### 3.2 3大ツール連携戦略
- **一次情報源（SSOT）**: 全スキルの実体を `.agents/skills/<name>/SKILL.md` に格納。
- **Antigravity CLI**: `.agents/skills/` をプロジェクトスキルとしてネイティブに自動認識。
- **Claude Code & Codex CLI**: プロジェクト内の `.claude/skills/<name>` および `.codex/skills/<name>` からジャンクション（Windows）またはシンボリックリンク（macOS）で透過的に参照。
- **環境差異の吸収**: Windows / macOS どちらでクローンしてもリンク構成を再現・検証できる補助スクリプトまたは xtask 統合を用意。

---

## 4. ライフサイクルフロー & Pull Request・セキュリティ連携

```mermaid
flowchart TD
    subgraph Ideation["フェーズ 1 & 2: アイデア言語化と実現性検証"]
        B1["noriba-backlog<br/>(1問ずつのアイデア深掘りブレスト)"] --> B2["ハードゲート: 人間の承認"]
        B2 --> B3["Issue 作成 & ボード Backlog に登録"]
        B3 --> S1{"Spike/PoC が必要か？"}
        S1 -- "Yes" --> S2["noriba-spike<br/>(最小限のプロトタイプ検証)"]
        S2 --> S3["docs/superpowers/spikes/ に結果記録"]
        S1 -- "No" --> Spec
        S3 --> Spec
    end

    subgraph Design["フェーズ 3 & 4: 仕様策定と実装計画"]
        Spec["noriba-spec<br/>(対話型設計 + 2〜3案比較 + セキュリティ影響度判定)"] --> SpecReview["ハードゲート: 人間による設計書レビュー"]
        SpecReview --> SpecCommit["docs/superpowers/specs/ にコミット<br/>トピックブランチ作成 & Issue を In Progress に変更"]
        SpecCommit --> Plan["noriba-plan<br/>(一口サイズ TDD タスク分解 + セキュリティ要否明記)"]
        Plan --> PlanReview["ハードゲート: 人間による計画レビュー"]
        PlanReview --> PlanCommit["docs/superpowers/plans/ にコミット"]
    end

    subgraph Implementation["フェーズ 5: noriba-subagent-driven-development (SDD)"]
        PlanCommit --> FirstCode["最初のコード実装 (Task 1)"]
        FirstCode --> CreatePR["★ 早期 Pull Request 作成 (Draft PR)<br/>(gh pr create --head branch --title ... --body 'Closes #N')"]
        CreatePR --> SDDLoop["noriba-subagent-driven-development 実行<br/>(可視タブ noriba-cli terminal open/close<br/>P2P暗号化通信 noriba-cli msg send<br/>メモリ保持型 Fix Loop Rounds 1-3)"]
        SDDLoop --> TaskReview["独立2段階レビュー<br/>1. Spec Compliance Review<br/>2. Code Quality Review"]
        TaskReview --> PostComment["★ PR にレビュー判定・指摘をコメント投稿<br/>(gh pr comment <PR> --body ...)"]
        PostComment --> SDDNext{"全タスク完了？"}
        SDDNext -- "いいえ" --> SDDLoop
        SDDNext -- "はい" --> SecCheck{"セキュリティレビュー必要？<br/>(Spec/Plan の判定結果)"}
        SecCheck -- "Yes" --> SecRev["★ Security Reviewer タブ起動<br/>(IPC/DACL/Shell/Crypto/WebView 監査) ➔ PR コメント投稿"]
        SecCheck -- "No" --> WholeReview
        SecRev --> WholeReview["Whole-Branch 全量レビュー (Opus / Argon High)<br/>➔ PR コメント投稿 & progress.md 台帳記録"]
    end

    subgraph QAAndDocs["フェーズ 6 & 7: 品質保証マニフェストとドキュメント同期"]
        WholeReview --> QA["noriba-qa-manifest<br/>(docs/qa/*.toml 登録 & cargo xtask qa lint)"]
        QA --> PushQA["git commit & push (QA manifest)"]
        PushQA --> DocSync["noriba-doc-sync<br/>(関連ガイド・仕様・ルールの網羅的更新)"]
        DocSync --> PushDocs["git commit & push (Docs sync)"]
        PushDocs --> ReadyPR["★ PR を Ready for Review に設定<br/>(gh pr ready) ➔ 人間のマージ待機"]
    end

    subgraph Release["フェーズ 8: Dual-Gate リリース (機能群のマージ後)"]
        ReadyPR --> Merge["人間による PR マージ ➔ Issue 自動クローズ"]
        Merge --> RelGate["noriba-release-gate<br/>(Gate 1: Win/Mac 機械的自動テストマトリクス)"]
        RelGate --> Gate2["Gate 2: docs/superpowers/reviews/ に全量レビュー記録"]
        Gate2 --> RelDocs["バージョンバンプ & docs/history.md リリースノート記録<br/>ルールファイルの衛生管理（過去メモの掃除）"]
        RelDocs --> RelPR["リリース PR 作成 & 人間のマージ指示待機"]
    end
```

---

## 5. 各スキルの詳細仕様

### 5.1 `noriba-dev-lifecycle`（親オーケストレータ）
- **役割**: 開発者およびエージェントをライフサイクル全体を通してナビゲートする。
- **主な振る舞い**:
  - 現在のワークスペース状態（ブランチ名、未コミット差分、オープンな PR の有無、直近の spec/plan、ボード上の Issue ステータス）を自動分析。
  - 現在どのフェーズにいるかを判定し、次に行うべきアクションや呼び出すべきスキルを具体的に案内。
  - 各フェーズの目的、早期 PR の状態、セキュリティ要否、必須ハードゲートを説明し、ステップの飛び越しを防止。

### 5.2 `noriba-backlog`（アイデア言語化 & Issue 起票）
- **トリガー**: 新しい機能アイデア、バグの兆候、改善要望が出たとき。
- **対話プロトコル**:
  - 一度に大量の質問をせず、1〜2問ずつ焦点を絞ってアイデアの背景、解決したい課題、期待するゴールを言語化。
  - 英語タイトル（`<Area>: <what>` 形式）と構造化された本文（Motivation, Items）のドラフトを作成。
  - **ハードゲート**: 開発者にドラフトを提示し、明示的な承認が得られるまで無期限に待機（勝手に作成しない）。
  - 承認後、`gh issue create` を実行し、Project Board #3 の `Backlog` に追加。

### 5.3 `noriba-spike`（技術検証 & PoC）
- **トリガー**: 未知の OS ネイティブ API（Windows COM/WinRT, macOS AppKit/Metal, WebView2）、新しい並行処理モデル、外部クレートの採用など、技術的不確実性があるとき。
- **主な振る舞い**:
  - 明確な検証仮説と最小限の検証計画（2〜3文）を策定。
  - 人間の承認を得てから、使い捨て（throwaway）の実験コードを作成・実行。
  - 結果、トレードオフ、設計への推奨事項を `docs/superpowers/spikes/<date>-<topic>-spike.md` に正式記録。

### 5.4 `noriba-spec`（対話型設計仕様書）
- **トリガー**: Backlog の Issue に着手することが決定したとき。
- **対話プロトコル**:
  - ボード上の Issue ステータスを `In Progress` に変更。
  - 専用トピックブランチ（`feature/<issue-slug>`）を作成。
  - 1問ずつの対話形式でゴール、非ゴール、アーキテクチャ、Win/Mac 固有要件を整理。
  - 必ず **2〜3 の代替アプローチ** を比較検討し、メリット・デメリットと推奨案を提示。
  - **セキュリティ影響度判定（Security Impact Assessment）**:
    - 変更が IPC（Named Pipe/Socket/DACL）、シェル起動・コマンド引数、P2P メッセージング・暗号鍵、WebView2/WKWebView、パス解決・URL、クリップボードに触れるかを判定。
    - 該当する場合、`Security Review: Required` と必須監査観点を明記。
  - `docs/superpowers/specs/<date>-noriba-<feature>-design.md` を執筆。
  - **ハードゲート**: 開発者による仕様書レビューを受け、承認されるまでコミットせずに待機。承認後にコミット。

### 5.5 `noriba-plan`（一口サイズ TDD 実装計画）
- **トリガー**: 設計仕様書（Design Spec）が承認された後。
- **計画作成プロトコル**:
  - 仕様書を細分化し、順番に検証可能な極小タスクへ分解。
  - `superpowers:writing-plans` の厳格な形式に準拠：
    - タスクヘッダー（対象ファイル `Files`、接続インターフェース `Interfaces: Consumes/Produces`）。
    - 明示的な TDD ステップ（1. 失敗するテスト記述 ➔ 2. 失敗確認 ➔ 3. 最小限の実装 ➔ 4. テスト成功確認 ➔ 5. 1行英語コミット）。
    - noriba 固有ルールの反映: `noriba-gallery` での UI 先行検証、~1,000行制限、Win/Mac 両ターゲットチェック（`cargo check-win` / `cargo check-mac`）。
  - **セキュリティ要否の継承**: Spec に基づき `Security Review: Required` のフラグと対象エリアを Header に明記。
  - **早期 PR 方針の組み込み**: Task 1 完了時の PR 作成手順と、各タスクレビュー結果の PR コメント投稿手順を計画に明記。
  - `docs/superpowers/plans/<date>-noriba-<feature>.md` を執筆。
  - **ハードゲート**: 開発者による計画レビューを受け、承認後にコミット。

### 5.6 `noriba-subagent-driven-development`（早期 PR & 実装・レビュー・セキュリティ統合）
- **トリガー**: 実装計画が承認された後、実装を開始するとき。
- **継承されるコア機能**:
  - **可視端末タブ（Visible Tabs）**: サブエージェントを `noriba-cli terminal open/close` で実際の端末タブとして起動し、開発者がANSIログを直接監視可能。
  - **P2P 暗号化メッセージング**: コントローラーとワーカー/レビュアー間で `noriba-cli msg send` を用いて指示・レポートを送受信。
  - **コンテキスト保持型 Fix Loop**: ワーカーのセッションを破棄せず維持し、レビュー指摘を `msg send` で注入することでメモリを温存したまま修正（Rounds 1–3）。
  - **独立2段階レビュー**: Spec Compliance Review ➔ Code Quality Review を新鮮な推論モデルタブで実行。
  - **Whole-Branch Review**: `MERGE_BASE..HEAD` の全差分を対象とする網羅的レビュー。
  - **進捗台帳**: `.superpowers/sdd/<plan>/progress.md` に全タスクのコミット範囲と判定を記録。
- **新ライフサイクルとの連携プロトコル**:
  1. **早期 Pull Request 作成**: Task 1 実装完了時（または最初のコードコミット時）に origin へ push し、`gh pr create --draft` を作成（本文先頭に `Closes #N.`）。
  2. **PR コメント投稿**: 2段階レビューが完了するたびに、その判定と指摘を `gh pr comment` で Pull Request に記録。
  3. **条件付きセキュリティレビュー**:
     - Plan に `Security Review: Required` が指定されている場合、全タスク完了後・Whole-Branch レビューの直前に専用の「Security Reviewer タブ」を起動。
     - セキュリティ不変条件（権限チェック、エスケープ、暗号強度、パストラバーサル防止）を徹底監査し、判定結果を PR にコメント投稿。
  4. **Whole-Branch Review & ハンドオフ**: ブランチ全量レビューを完了し、PR コメント投稿後、直ちに `noriba-qa-manifest` へハンドオフ。

### 5.7 `noriba-qa-manifest`（マニフェスト駆動 QA 登録）
- **トリガー**: SDD による実装ループが完了した後。
- **監査プロトコル**:
  - 新規に追加・変更された振る舞いを `docs/qa/<area>.toml` に登録。
  - **厳格な証明責任（Rule of Proof）**: `auto` 行は、タイトルが主張するプロパティを Windows と macOS の両方で自動テストが 100% 証明していること。一部しか証明できない場合は手動（`manual`）に分離。
  - `cargo xtask qa lint` を実行し、構文エラーやテストパスのリンク切れをゼロにする。
  - 変更をコミットし、origin へプッシュ（PR に自動反映）。

### 5.8 `noriba-doc-sync`（関連ドキュメント網羅的同期 & PR の完成）
- **トリガー**: QA 登録完了後。
- **監査プロトコル**:
  - 今回の変更によって影響を受けるリポジトリ内の全ドキュメントを走査・更新：
    - ユーザーガイド・マニュアル（`docs/guide/`, `README.md`）。
    - アーキテクチャ解説・サブシステム不変条件（`docs/architecture.md`, `.agents/rules/invariants.md`）。
    - CLI コマンドやオプションが変更された場合の端末スキル定義（`skills/*/SKILL.md`）。
  - ドキュメント更新をコミットし、origin へプッシュ。
  - **PR の完成（Ready for Review）**:
    - Draft PR であった場合は `gh pr ready` を実行し、Ready for Review に変更。
    - 全体の変更完了サマリ（実装、QAマニフェスト、ドキュメント同期結果）を PR コメントに投稿。
    - **ハードゲート**: 開発者に PR の完成を報告し、人間のマージ判断を待つ。

### 5.9 `noriba-release-gate`（Dual-Gate リリース & 衛生管理）
- **トリガー**: 一連の機能 PR がマージされ、新規バージョンとしてリリースするとき。
- **リリースプロトコル**:
  - **フェーズ 1: ワークスペースのバージョンバンプ**:
    - 各クレートの `Cargo.toml` のバージョンを一貫して更新。
  - **フェーズ 2: Gate 1 機械的 QA マトリクス**:
    - Windows および macOS で `cargo xtask qa run --record <ver>` を実行（全約 4,000 件パス、失敗 0）。
    - `cargo xtask qa merge <ver>` で結果統合し、`cargo xtask qa status <ver>` が 0 で終了することを確認。
    - 必要に応じてピクセルベースラインを承認（`cargo xtask qa bless`）。
  - **フェーズ 3: Gate 2 ブランチ全量コードレビュー**:
    - リリースブランチの全差分を対象に、不変条件違反、メモリ安全性、デッドロック、UI 応答性を徹底監査。
    - `docs/superpowers/reviews/<date>-v<ver>-review.md` に結果を記録。
  - **フェーズ 4: リリースノート記録 & ルールファイルの衛生管理**:
    - `docs/history.md` にバージョン番号、コミット範囲、Gate 1/2 サマリ、技術判断を記録。
    - **ルールファイルのハイジーン**: `.agents/rules/*.md` から、過去のリリースに特化した一時的メモや古い移行手順を削除し、アクティブなルールのみに整理。
  - **フェーズ 5: リリース PR 作成**:
    - リリースブランチをプッシュし、GitHub PR を作成。
    - 変更サマリを開発者に提示し、**人間の明示的なマージ指示を待つ（自律マージの絶対禁止）**。

---

## 6. 検証とセットアップ戦略

1. **スキル認識テスト**:
   - Claude Code、Antigravity CLI、Codex CLI の各環境から、本プロジェクトルートで新規スキル群がエラーなく正常にリストされることを確認する。
2. **構文・リンク整合性テスト**:
   - YAML frontmatter が有効であること、およびファイルパス参照が正しいことを確認する。
3. **ドライランウォークスルー**:
   - サンプル課題を通じて、Backlog ➔ Spec ➔ Plan ➔ SDD自律実装（可視タブ＋P2P＋条件付きセキュリティ）➔ 早期PR作成 ➔ 反復レビュー投稿 ➔ QA ➔ Doc Sync ➔ PR完成への連携遷移がスムーズに機能することを検証する。

---

## 7. レビューと承認ゲート

本設計仕様書は開発者（洋一郎さん）のレビューを受け、承認（LGTM）を取得しました。これに基づき設計書をコミットし、次の「実装計画（Implementation Plan）」の策定へ進みます。
