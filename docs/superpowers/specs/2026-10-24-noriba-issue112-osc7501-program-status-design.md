# Issue #112: OSC 7501 (Program Status Protocol) サポートによるエージェント状態・通知の確定化 — 設計書 (Spec)

- 日付: 2026-10-24
- Issue: tablyrocks/noriba#112「Terminal / Attention: support OSC 7501 (Program Status Protocol) for zero-config agent state and notification text」
- 関連仕様:
  - [`2026-09-16-noriba-roadmap-v2.md`](2026-09-16-noriba-roadmap-v2.md) §3.32（v0.4.23: Attention indicator / input wait visualization）
  - [`2026-10-05-agent-attention-signals-findings.md`](../spikes/2026-10-05-agent-attention-signals-findings.md)（v0.4.23 spike: 各エージェントの入力待ちシグナル調査結果）
  - [`2026-10-09-noriba-v0.5.2-os-notifications-design.md`](2026-10-09-noriba-v0.5.2-os-notifications-design.md)（v0.5.2: OS 通知システム）
- 状態: 洋一郎さん承認済み (Approved)

---

## 1. 目的と背景

### 1.1 背景
noriba は v0.4.23 でエージェント（Claude Code、Codex CLI、Gemini CLI 等）の入力待ちを検知してサイドバーに琥珀色の ✋ バッジを表示し、`Ctrl+Shift+J` で次の入力待ちターミナルへ移動できる機能を導入した。さらに v0.5.2 ではバックグラウンドターミナルの入力待ちを OS ネイティブ通知（Windows トースト / macOS UserNotifications）として通知する仕組みを構築した。

しかし、当時のスパイク調査（`2026-10-05-agent-attention-signals-findings.md`）で明らかになった通り、既存のエージェントはいずれも重大な制約を抱えていた:
1. **Antigravity CLI (`agy`)**:
   - デフォルトではウィンドウタイトル (`OSC 0/2`) を一切出力しない。
   - `settings.json` の `notifications` も初期値 `false` であり、初期設定のままでは入力待ちを一切検知できなかった（既知の制限）。
   - 通知が有効な場合でも、ターン完了時の通知しか出せず、**ツールの実行承認待ち（`permission_prompt`）を検知する手段が存在しなかった**。
2. **Claude Code (`claude`)**:
   - `preferredNotifChannel` の初期値 `auto` は noriba を認識せず通知を出さない。
   - 通知を強制設定しても、承認待ちは **約 6 秒遅延**、完了待ちは **約 60 秒遅延** して発火する。
   - ウィンドウタイトルの先頭文字 (`✳`) では「承認待ち」なのか「完了・プロンプト待機」なのかを区別できない。

### 1.2 状況の一変: OSC 7501 の策定と主要エージェントでの採用
2026 年 10 月、Mitchell Hashimoto 氏により **OSC 7501 (Program Status Protocol)** が策定され、以下の通り主要エージェントへの導入が急速に進んだ（実機バイナリで確認済み `[V]`）:
- **Antigravity CLI (`agy` v1.4.0+)**: Bubble Tea v2 / Ultraviolet 経由で OSC 7501 を完全サポート。
- **Claude Code (`claude` v2.1.295+)**: `PROGRAM_STATUS: 7501` を完全サポート。

両者とも、起動時にターミナルへ機能確認クエリ `ESC ] 7501 ; ? BEL` (`\x1b]7501;?\x07`) を送信し、ターミナルが応答を返せば、**ユーザー設定の変更ゼロ（完全デフォルト状態）で、遅延 0ms で、承認待ち・質問待ち・認証待ち・完了・作業中を詳細メッセージ（`msg=`）付きで通知してくる**。

---

## 2. ゴール

1. **ゼロコンフィグでの即時検知**:
   ユーザーがエージェント側の設定ファイルを編集することなく、起動直後から Antigravity CLI および Claude Code の稼働状態・待機状態を 0ms の遅延で検知する。
2. **状態・kind ごとの的確なアイコン表示（フルリッチ表示）**:
   単一の ✋ バッジにとどまらず、エージェントが何で止まっているか（承認待ち・質問待ち・認証待ち・完了・エラー）をサイドバーのバッジおよびヘッダラベルで直感的に識別できるようにする。
3. **3 つのシグナル（プロセス実行状態 `OSC 133`、タイトル `OSC 0/2`、ステータス `OSC 7501`）の完全な整合**:
   対話型エージェント実行中に出っぱなしになる `⏳ Running` や、エージェント終了時の不要な長時間完了トースト、Claude Code が自発的に出す `OSC 133` との競合を完全に解消する。
4. **リッチな通知メッセージの活用**:
   `msg=` に含まれる Base64 デコード済みテキスト（承認待ちのツール名、質問文、完了返答の要約など）を、OS 通知の本文およびリモートターミナル待機サマリにそのまま活用する。

---

## 3. 非ゴール

- Codex CLI や Gemini CLI など、現時点で OSC 7501 を実装していないエージェントの挙動変更（これらは従来の `OSC 0/2` タイトル分類および `OSC 9/99/777` / `BEL` で引き続き動作する）。
- サブエージェント個別の独立したターミナルタブ自動生成（サブエージェント `id=` の状態は親ターミナルの状態に集約して表示する）。

---

## 4. 決定事項 (洋一郎さんとの合意)

| # | 論点 | 決定内容 |
|---|---|---|
| **D1** | **3層モデルの優先順位** | ① 表示名（`TerminalSpec.name`）は `OSC 7` と `OSC 0/2` が担当（`OSC 7501` は名前を書き換えない）。<br>② プロセス実行状態（`SessionStatus` / `⏳`）は **`OSC 7501` を最優先**とする。<br>③ 入力待ち状態（`AttentionTracker`）は、一度でも `OSC 7501` を受信したセッションでは **`OSC 7501` を唯一の情報源（Single Source of Truth）** とし、タイトル分類ヒューリスティックや BEL をバイパスする。 |
| **D2** | **エージェント終了時のトースト抑止** | `OSC 7501` がアクティブだったコマンド実行では、終了時の `OSC 133 ; D` による**長時間コマンド完了トースト（`completion_toasts`）および異常終了バッジ（`🔺`）を抑止**する。 |
| **D3** | **状態・kind 別バッジ体系** | 状況を細かく把握できるよう、すべての状態・kind ごとに固有の絵文字バッジを割り当てる。<br>・承認待ち (`blocked:permission`): **`✋` (手)**<br>・質問待ち (`blocked:question`): **`❓` (ハテナ)**<br>・認証待ち (`blocked:auth`): **`🔑` (鍵)**<br>・ターン完了 (`done`): **`✅` (緑チェック)**<br>・エージェントエラー (`error`): **`❌` (赤バツ)** ※プロセスの異常終了 `🔺` と明確に分離<br>・作業中 (`working`): **`⏳` (砂時計)**<br>・待機中 (`idle`): バッジなし |
| **D4** | **`Ctrl+Shift+J`（次へジャンプ）の対象** | `✋`, `❓`, `🔑`, `✅`, `❌` の**すべてをジャンプ対象**（ユーザーの確認・アクションが必要な状態）とする。内部的には `Attention::Waiting { since, kind }` として管理する。 |
| **D5** | **解除契機 (Acknowledge)** | ・**待機系 (`✋`, `❓`, `🔑`)**: ユーザーがそのターミナルを開いて**キー入力を送信した瞬間**にバッジが消灯し `idle` に戻る。<br>・**完了系・エラー系 (`✅`, `❌`)**: ユーザーがそのターミナルを**アクティブにして画面を確認した瞬間**に消灯し `idle` に戻る。 |
| **D6** | **UI 各部でのフルカラー視覚フィードバック** | ① **サイドバー行 (`TerminalListItem`)**: 待機系は琥珀ソフト背景＋琥珀バー、ターン完了 (`✅`) は淡い緑背景＋緑バー、エラー (`❌`) は淡い赤背景＋赤バーを点灯。<br>② **プレビューカード (`PreviewCard`)**: 待機系は 2px 琥珀色リング、ターン完了は 2px 緑色リング、エラーは 2px 赤色リングで外枠をハイライト。<br>③ **プロジェクトレイル (`ProjectRail`)**: 待機系（琥珀カウントバッジ）＞ エラー（赤ドット）＞ 完了（緑ドット）＞ 作業中（ティールドット）の優先度で表示。 |
| **D7** | **ヘッダラベル文言と `msg` 方針（方針1）** | メインターミナルヘッダは常に固定の定型文＋経過時間（例: `✋ Action Required — <時間>`）を表示し、画面の視覚的安定性を保つ。<br>`msg=` テキスト（承認内容や質問文等）は、画面外のユーザーを呼び戻す **OS 通知本文およびリモートターミナル待機サマリ専用** として活用する。 |

---

## 5. 詳細設計

### 5.1 状態と UI 表示のマッピング仕様

| `state` | `kind` | 状態の意味 | バッジ | サイドバー行 (背景 / 左端バー) | プレビューカード外枠 | ヘッダラベル (`main_terminal_status_label`) | OS 通知本文 (`msg=`) |
| :--- | :--- | :--- | :---: | :--- | :--- | :--- | :--- |
| **`idle`** | - | 待機中（プロンプト入力待ち） | （なし） | 通常背景 / なし | 通常枠線 (1px) | （なし） | なし |
| **`working`** | - | 思考中・ツール実行中 | **`⏳`** | 通常背景 / なし | 通常枠線 (1px) | `⏳ Running — <経過秒>s`<br>*(progressがあれば進捗%も表示)* | なし |
| **`blocked`** | **`permission`** | ツール実行等の**承認待ち** | **`✋`** | 琥珀ソフト (`attention_soft`) / 琥珀バー (`attention`) | 2px 琥珀リング (`attention`) | `✋ Action Required — <時間>` | `"Approve <tool>: <cmd>"` 等 |
| **`blocked`** | **`question`** | ユーザーへの**質問・回答待ち** | **`❓`** | 琥珀ソフト (`attention_soft`) / 琥珀バー (`attention`) | 2px 琥珀リング (`attention`) | `❓ Question — <時間>` | 質問文テキスト |
| **`blocked`** | **`auth`** | ログイン・OAuth 等の**認証待ち** | **`🔑`** | 琥珀ソフト (`attention_soft`) / 琥珀バー (`attention`) | 2px 琥珀リング (`attention`) | `🔑 Sign-in required — <時間>` | `"Sign in required"` 等 |
| **`done`** | - | エージェントの**ターン完了** | **`✅`** | 淡い緑 (`status_success` 15%透過) / 緑バー (`status_success`) | 2px 緑リング (`status_success`) | `✅ Turn complete — <時間>` | 回答1行目 or `"Task complete"` |
| **`error`** | - | エージェントの**エラー停止** | **`❌`** | 淡い赤 (`status_failed` 15%透過) / 赤バー (`status_failed`) | 2px 赤リング (`status_failed`) | `❌ Error — <時間>` | エラー内容テキスト |
| *(シェル)* | - | *(シェルのコマンド異常終了)* | **`🔺`** | 通常背景 / なし | 通常枠線 (1px) | `🔺 exit <code> in <秒>s` | コマンド異常終了トースト |

### 5.2 ターミナル VT レイヤー (`noriba-terminal`)

#### ① 機能確認プローブへの自動応答
- **受信シーケンス**: `ESC ] 7501 ; ? BEL` (`\x1b]7501;?\x07`) または `ST` 終端。
- **応答**: `Terminal::push_out(b"\x1b]7501;?\x07")` を実行し、ホスト出力バッファへ積む。
- **配送**: 既存の `Session::drain_terminal_out`（XTVERSION や DSR と同一経路）を経由して、次のイベントループ tick で PTY に即座に書き戻す。

#### ② OSC 7501 ペイロードのパース
- **フォーマット**: `ESC ] 7501 ; key=value [: key=value]... BEL`
- **解析項目**:
  - `state`: `idle` | `working` | `blocked` | `done` | `error` | `clear`
  - `kind`: `permission` | `question` | `auth`
  - `title` / `msg`: 標準 Base64 デコードを実施。最大長制限（例: 2048 バイト）をかけ、不正な UTF-8 や制御文字（C0/C1）をサニタイズ。
  - `progress`: `0..=100` の整数値。
  - `id`: サブエージェント ID（空文字または欠落時はメインセッション）。
- **イベントキュー**: `ProgramStatusEvent` を `Terminal` 内のキューに保持し、フレームごとに `Session` / `App` へ引き渡す。

### 5.3 セッション・アテンション統合レイヤー (`noriba-gui`)

#### ① 2層目（プロセス実行状態）のオーバーライド
- `Session` に `osc7501_active: bool` および `osc7501_state: Option<ProgramStatusState>` を保持。
- `osc7501_active` が真の間:
  - `Session::status()` は、シェル統合の `SessionStatus::Running` ではなく、`osc7501_state` が `working` のときのみ `Running`（経過時間付き）として返し、それ以外の状態（`idle` や `done` 等）では `SessionStatus::Idle` として振る舞う。
  - コマンド終了時 (`OSC 133 ; D`) に `osc7501_active` が真であれば、`completion_toasts` への追加および `unread_failures` への登録をスキップする。
  - シェルのプロンプト復帰 (`OSC 133 ; A` / `D`) または `state=clear` で `osc7501_active` を解除する。

#### ② 3層目（`AttentionTracker`）の更新
- `AttentionTracker` の状態を拡張:
  ```rust
  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum WaitKind {
      Permission, // ✋
      Question,   // ❓
      Auth,       // 🔑
      Done,       // ✅
      Error,      // ❌
      LegacyTitle,// 従来のタイトル検知 (✋)
  }

  #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
  pub enum Attention {
      #[default]
      None,
      Waiting {
          since: Instant,
          source: AttentionSource,
          kind: WaitKind,
      },
  }
  ```
- `OSC 7501` 受信セッションでは、`classify_title`（タイトルによる推測）や BEL を無視し、`OSC 7501` の通知のみで `enter` / `exit` を駆動する。
- サブエージェント (`id` あり) の扱い:
  - `id` 付きの `state=blocked` が届いた場合、メインが `working` 中であっても `Attention::Waiting` を発火させる。

### 5.4 描画レイヤー (`noriba-gallery`)

- `BadgeKind` に以下を追加:
  - `BadgeKind::AttentionQuestion` (`❓`)
  - `BadgeKind::AttentionAuth` (`🔑`)
  - `BadgeKind::AttentionDone` (`✅`)
  - `BadgeKind::AttentionError` (`❌`)
- `TerminalBadges`:
  - `attention: bool` に加え、状態の種類を表すフィールド（または `attention: Option<WaitKind>`）を保持。
  - `TerminalBadges::stack()` で、上記のアテンションバッジが点灯している間は `⏳` や `🔊` を非表示にする。
- `TerminalListItem`:
  - 左端バーの色および行の背景色（`fill`）を `WaitKind` に応じて切り替え:
    - 待機系（Permission / Question / Auth）: `attention_soft` 背景 ＋ `attention` バー
    - Done: `status_success` 15% 透過背景 ＋ `status_success` バー
    - Error: `status_failed` 15% 透過背景 ＋ `status_failed` バー
  - ※アクティブ行（`InteractionState::Active`）は既存通り選択スタイル（`secondary`）が最優先。
- `PreviewCard`:
  - `resolve_border` で、非アクティブ時の枠線を `WaitKind` に応じて 2px 着色:
    - 待機系: `palette.attention` (2px)
    - Done: `palette.status_success` (2px)
    - Error: `palette.status_failed` (2px)
- `ProjectRail`:
  - レイルのドット表示優先度: 待機系（琥珀カウント丸バッジ）＞ エラー（赤ドット）＞ 完了（緑ドット）＞ 作業中（ティールドット）。

---

## 6. テスト計画

1. **VT パース単体テスト (`crates/noriba-terminal/tests/vt_osc.rs`)**:
   - `ESC ] 7501 ; ? BEL` に対して `\x1b]7501;?\x07` が正しく out buffer に積まれること。
   - `state=blocked:kind=permission:msg=<base64>` の各キー・値および Base64 デコードが正しくパースされること。
   - 不正な Base64 や長大なメッセージが安全に切り詰め・サニタイズされること。
2. **アテンション・トラッカー単体テスト (`crates/noriba-gui/src/attention/tracker.rs`)**:
   - `OSC 7501` の `working` → `blocked` → `done` → `idle` 遷移が正しく `WaitKind` と連動すること。
   - `OSC 7501` が有効な間、同時に届いた `OSC 0/2`（`✳ Claude Code` 等）が状態を狂わせないこと。
   - 画面閲覧（`acknowledge`）および `user_input` で正しく待機状態が解除されること。
3. **統合テスト (`crates/noriba-gui/tests/`)**:
   - `OSC 7501` を使用したセッション終了時に、`OSC 133` 由来の長時間完了トーストが抑止されること。
   - 各種バッジ（`✋`, `❓`, `🔑`, `✅`, `❌`）が正しく描画スタックに反映されること。
