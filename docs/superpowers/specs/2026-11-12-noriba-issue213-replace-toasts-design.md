# 設計仕様書: アプリ内トーストの廃止と OS 通知・インライン表示への統合

- **Issue**: [#213: UI: replace in-app toasts with OS notifications and inline terminal state](https://github.com/tablyrocks/noriba/issues/213)
- **ステータス**: ドラフト（レビュー中）
- **日付**: 2026-11-12
- **作成者**: Antigravity & 洋一郎さん
- **対象エリア**: `area:ui`, `area:notifications`
- **ブランチ**: `feature/issue-213-replace-in-app-toasts-with-os-notifications`

---

## 1. 背景と課題

noriba は初期バージョン（v0.4.2 / v0.4.6 / v0.4.8 / v0.5.19）より、画面右下にスタック表示されるアプリ内フロート型トースト通知（`WidgetNode::ToastOverlay`、`AppState.toasts`、`AppState.completion_toasts`、`noriba-gallery::widgets::toast`）を運用してきた。

現在、このトースト機構は以下の 4 つの用途で使用されている：
1. **セッション異常終了 (`SessionCrash`)**: シェルプロセスが非ゼロ終了やシグナルで死んだ際、`[ Reconnect ]` / `[ Delete ]` ボタン付きのカードをポップアップ。
2. **長時間コマンド完了 (`CompletionToast`)**: 非アクティブ時に 10 秒以上のコマンドが完了した際、所要時間と終了コードを表示。
3. **前回クラッシュレポート検出 (`StartupCrash`)**: アプリ起動時に前回のクラッシュログ（`crash-*.json`）を発見した際、`[ Open reports folder ]` ボタン付きのカードを表示。
4. **リンク拒否エラー等の通知 (`Notice`)**: ターミナル内のファイルリンクをクリックしたがファイルが存在しない（`NotFound`）か非対応形式（`Unsupported`）だった際、1 行のエラーカードを表示。

### 課題
1. **画面の視認性阻害**: 右下に積み上がるフロートカードは、ターミナル出力テキスト、スクロールバー、スプリッターを覆い隠し、ユーザーの作業・閲覧を妨げる。
2. **完了通知の本質的な見落とし**: `CompletionToast` は「noriba が非アクティブ（裏にある）または別タブ」の時に発火するが、noriba 自体が他ウィンドウの背面に隠れている場合、ウィンドウ内右下のトーストはそもそもユーザーの視界に入らず通知の役目を果たさない。
3. **保守コストと描画レイヤーの肥大化**: `noriba-gallery/src/widgets/toast.rs` だけで約 850 行に及ぶレイアウト、ボタン、ヒットテストコードを抱え、さらに `widget_tree` での独立したオーバーレイ走査、ディスパッチ処理（`ToastDismiss`, `ToastCardClick`, `ToastReconnect` 等）、および多数の単体テストの保守が必要となっている。

noriba は v0.5.2（#47）にて OS ネイティブ通知パイプライン（`os_notify::OsNotifyPlanner`）を確立しており、Windows（WinRT）および macOS（`UNUserNotificationCenter`）への通知発行・クリック連携がすでに安定稼働している。

そこで、独自のアプリ内フロートトーストを全廃し、**「外部通知は OS 通知に一本化」「アプリ内インタラクションはヘッダー等のインライン表示に再配置」** することで、UI レイヤーを劇的にスリム化し、よりクリーンでネイティブらしいターミナル体験へと進化させる。

---

## 2. ゴールと非ゴール (Goals & Non-Goals)

### ゴール (Goals)
1. **長時間コマンド完了の OS 通知化**:
   `CompletionToast` を `os_notify::OsNotifyPlanner` に統合し、バックグラウンドでの長時間コマンド完了時に OS ネイティブのバナー通知を発行する（クリックで当該ターミナルにフォーカス復帰）。
2. **セッション異常終了のヘッダーインライン化**:
   `SessionCrash` トーストを廃止し、異常終了したターミナル（`TerminalStatus::Dead`）のアクティブ時、メインターミナルヘッダー右側に `[ Reconnect ]` および `[ Close ]` ボタンをインライン表示する。
3. **リンク拒否エラー（Notice）のヘッダーラベル一時表示**:
   `Notice` トーストを廃止し、クリックしたリンクが開けなかった場合は、メインターミナルヘッダーのステータスラベル領域に赤系の文字で 3〜5 秒間一時表示して自動フェードアウトさせる。
4. **前回クラッシュ検出の整理**:
   `StartupCrash` トーストを廃止し、OS 通知経由（または既存のモーダル基盤）でレポートフォルダの存在を通知する。
5. **アプリ内トースト基盤の完全撤去**:
   `crates/noriba-gallery/src/widgets/toast.rs`、`crates/noriba-gui/src/widget_tree/draw/toast.rs`、`WidgetNode::ToastOverlay`、`AppState.toasts`、`AppState.completion_toasts` を完全削除し、コードベースを大幅に軽量化する。
6. **テスト・マニフェスト・ドキュメントの整合性確保**:
   トーストに依存していたテストを新設計（インラインヘッダーおよび `os_notify`）へ書き換え、QA マニフェスト（`docs/qa/*.toml`）を更新して `cargo xtask qa lint` をパスさせる。

### 非ゴール (Non-Goals)
- プロセスの死活監視アルゴリズム（`exit_reap.rs`、`EXIT_STATUS_GRACE: 2秒` 等）の変更（既存の終了判定ロジックはそのまま維持）。
- エージェント実行時（`OSC 7501`）の完了通知ポリシーの変更（エージェント実行終了時はこれまで通り完了通知は抑制される）。
- 新規の常設ステータスバーや別枠オーバーレイの導入（ヘッダー等の既存 UI 枠組みを最大限活用する）。

---

## 3. アーキテクチャとアプローチ検討

### 比較検討テーブル

| 評価項目 | Approach 1: 現行トースト維持＋OS通知も並行発行 | Approach 2: トースト全廃＋OS通知＆ヘッダーインライン化（採用案 🌟） | Approach 3: 画面下部ミニスナックバーの新設 |
| :--- | :--- | :--- | :--- |
| **概要** | 現行のトーストを残しつつ、OS通知にも同じ内容を流す | アプリ内フロートトーストを完全削除し、通知は OS 通知、操作はヘッダーに配置 | トーストカードをやめ、画面下端に1行のスナックバー描画層を新設する |
| **コード削減効果** | なし（むしろ処理が二重化して増加） | **絶大（~1,000行以上のコード・レイヤー削除）** | 小（トーストの形状が変わるだけでオーバーレイ層は残る） |
| **ターミナル視認性** | 悪い（テキストやスクロールバーが隠れる） | **最良（浮遊する障害物が完全にゼロになる）** | 普通（下端が常に1行分狭まるか覆われる） |
| **バックグラウンド気づき** | 良好 | **良好（OS通知で確実に手元に届く）** | 不可（ウィンドウが隠れていたら見えない） |
| **保守性** | 低い（2つの通知パイプラインの二重管理） | **極めて高い（`os_notify` とヘッダーに責務を集約）** | 中程度 |
| **判定** | 見送り | **採用** | 見送り |

### 採用理由
Approach 2 は、noriba が目指す「高速・軽量・ネイティブなターミナル」という哲学に最も適致している。独自の浮遊トーストを完全に廃止することで、描画パイプラインから `ToastOverlay` の走査・合成処理が丸ごと消え、800 行を超える `toast.rs` も一掃できる。また、バックグラウンドでの作業完了は OS ネイティブ通知に任せ、画面内のクラッシュ復帰はヘッダーのインライン操作に集約することで、直感的で邪魔にならない最高の UX を実現できる。

---

## 4. セキュリティ影響度判定 (Security Impact Assessment)

noriba のセキュリティ不変条件（Invariants §11, §14 等）に対する影響を監査した：

| 監査観点 | 影響有無 | 詳細と評価 |
| :--- | :---: | :--- |
| **IPC / トランスポート** | なし | ローカル Named Pipe や Unix Domain Socket 境界には一切触れない。 |
| **シェル起動・権限** | なし | PTY の起動、シグナル送信、環境変数、シェル実行権限には影響しない。 |
| **暗号 / 認証** | なし | メッセージングや暗号鍵には関与しない。 |
| **WebView / 外部読込** | なし | ビューアのローカルファイル制限やナビゲーションには影響しない。 |
| **リンク解決・ファイルパス** | なし | リンククリック拒否時（`RefuseReason::NotFound` / `Unsupported`）のフィードバック先をトーストからヘッダーラベルに変更するのみであり、パス正規化・サニタイズには一切影響しない。 |

**判定:** **`Security Review: Not Required`**（UI レイアウト変更および内部通知ルーティングの整理のみであり、セキュリティ境界・権限・暗号には一切影響を与えない）。

---

## 5. 詳細設計

### 5.1 長時間コマンド完了の OS 通知パイプライン (`os_notify`)

現在、`os_notify::OsNotifyPlanner` は `AppState::attention`（入力待ち `Waiting`）を監視して通知を発行している。
これに加え、長時間コマンド完了（`CommandFinish`）の通知を扱えるよう拡張する。

#### 1. データフローの整理
```text
Terminal (OSC 133 ; D)
   │
   ▼
App::sync_shell_integration_events()
   │  duration >= threshold_secs かつ (!window_active || active_tid != tid)
   ▼
OsNotifyCommand::Post {
   tid,
   title: "Project / Terminal",
   body: "cargo build finished (0) in 25s",
   group: "project_id",
}
   │
   ▼
Window::apply_os_notifications() ──> OS Native Notification (WinRT / UNUserNotificationCenter)
```

#### 2. 発行と消去のライフサイクル
- **発火タイミング**: `OSC 133 ; D` 受信時。ただし `OSC 7501` がアクティブだったエージェント実行（`suppress_toast_and_failures`）の場合は従来通り抑制する。
- **通知クリック時**: 既存の `App::on_os_notification_clicked(tid)` により、noriba ウィンドウが最前面に復帰し、対象のターミナルタブがアクティブ化される。
- **消去**: 対象ターミナルがアクティブ化された際、または新しいコマンドが開始された際に OS 通知センターから消去する（`OsNotifyCommand::Remove { tid }`）。
- **入力待ち通知との関係**: OS 側の通知はターミナルごとに 1 件なので、入力待ち通知が出ているターミナルで完了通知が出ると、完了通知が入力待ち通知を置き換える。置き換えられた入力待ち通知は、そのターミナルに新しい通知の文言が届かないかぎり出し直さない（whole-branch review M3 の判断。まれなケースで、出し直すと planner の状態管理が複雑になる割に得られるものが小さいため）。

---

### 5.2 メインターミナルヘッダーでのセッションクラッシュ・インライン表示

ターミナルが `TerminalStatus::Dead { exit_code, signal }` の状態にあるとき、メインターミナルのヘッダー領域（`crates/noriba-gui/src/widget_tree/build.rs` および `crates/noriba-gallery/src/widgets/main_terminal.rs`）にインラインアクションを表示する。

#### 1. ヘッダーのレイアウト構成
```text
┌────────────────────────────────────────────────────────────────────────────────────────┐
│ 🔴 Terminal 1   exit 1 (Terminated by signal: 9)                 [ Reconnect ]  [ Close ]│
└────────────────────────────────────────────────────────────────────────────────────────┘
```
- **ステータス表示**:
  - タイトルの横に赤系のステータスドット `StatusDot::Error` またはシグナル表示。
  - サブタイトルとして `crash_toast_subtitle(exit_code, signal)` に相当するテキスト（例: `Process exited with code 1`、`Terminated by signal: SIGSEGV`）を表示。
- **アクションボタン**:
  - `[ Reconnect ]`: セッションを再起動・再接続する。クリックで `WidgetAction::TerminalReconnect(tid)` を発行。
  - `[ Close ]`: 当該ターミナルを閉じる。クリックで `WidgetAction::TerminalClose(tid)` を発行。
  - ※ `[ Close ]` ピルボタンと閉じるアイコン `[✕]` が並ぶのは冗長であるため、ターミナルが Dead の間は既存の `HeaderAction::Close` (`[✕]`) のスロットを `HeaderAction::Recover`（Reconnect + Close ピル）が置き換える。
- **ラベルの優先順位と状態の後始末**（whole-branch review I1 / N1 / N3 の判断）:
  - ヘッダーのラベルは「リンク拒否の Notice（有効期限内）→ Dead の理由 → 通常のラベル」の順に決める。バッジ処理（`apply_session_badges`）もこの順に従う。
  - Dead の間はメッセージングのロール名（`· role`）を付けない。死んだシェルにはメッセージが届かず、終了理由を優先して見せるため。
  - シェルがコマンドの途中で死ぬと OSC 133 D が来ないため、Dead にした時点でセッションの状態を Idle に戻し、OSC 7501 の状態も消す（`Session::settle_dead`）。そのあとに読まれた OSC 133 / 7501 のイベントは捨てる。これにより、死んだターミナルがサイドバーで「実行中」に見えたり、ヘッダーのラベル更新タイマーが動き続けたりしない。

#### 2. ボタンの描画とヒットテスト
- `noriba-gallery` の `MainTerminalContainer` に `HeaderAction::Recover` を追加。
- 各ボタンのサイズは高さ 28px（`IconButtonSize::Sm`、Reply ピルと共通）、パディング左右 8px のコンパクトなインラインボタンとし、ヘッダー右端のスロットに整列させる。

---

### 5.3 リンク拒否エラー（Notice）のヘッダーラベル一時表示

リンククリック拒否（`LinkAction::Refuse`）が発生した際、メインターミナルヘッダーのステータスラベル（`StatusLabel`）を一時的に上書き表示する。

#### 1. 状態管理
`AppState` に Notice 用のフィールドを追加：
```rust
pub struct ActiveNotice {
    pub text: String,
    pub expires_at: Instant,
}
```
- `AppState::push_notice(text: String)` は、`expires_at = Instant::now() + Duration::from_secs(4)` として `self.active_notice = Some(...)` を更新する。
- `DeadlineKind::StatusLabel` に `expires_at` を登録し、4 秒後に確実にフレームを更新して自動消去させる（Issue #160 のワンショット期限機構と完全に整合）。

#### 2. 表示ロジック
- ヘッダー描画時、`active_notice` が有効期限内であれば、通常のコマンドステータスラベルの代わりに Notice テキストを赤系（`StatusTone::Failed`）で表示する。
- 期限が切れたら、通常のステータスラベル表示（または空）にシームレスに戻る。

---

### 5.4 前回クラッシュレポート検出（StartupCrash）の整理

アプリ起動時に検出された過去のクラッシュログ（`previous_crashes`）について：
- 起動時に検出された場合、`os_notify` 経由で OS 通知を 1 件発行する：
  - Title: `noriba: Crash report detected`
  - Body: `A crash report from a previous session was saved.`
- 通知をクリックすると、クラッシュレポートフォルダ（`reports_dir`）を OS のファイルマネージャー（エクスプローラー / Finder）で開く。
- これにより、起動時に画面右下を占有するトーストカードが完全に不要となる。

---

### 5.5 トースト関連コードの完全撤去

以下のファイルおよびコードを完全に削除・整理する：

1. **削除するファイル**:
   - `crates/noriba-gallery/src/widgets/toast.rs`（約 850 行）
   - `crates/noriba-gui/src/widget_tree/draw/toast.rs`
2. **削除するデータ構造・enum バリアント**:
   - `crates/noriba-gui/src/state/app_state.rs`: `ToastItem`, `AppState.toasts`, `AppState.completion_toasts`, `push_toast`, `dismiss_toast`
   - `crates/noriba-gui/src/state/session_status.rs`: `CompletionToast`
   - `crates/noriba-gui/src/widget_id.rs`: `WidgetId::ToastCard`, `ToastAction`, `ToastDismissButton`, `ToastReconnectButton`, `ToastDeleteButton`, `ToastKind`
   - `crates/noriba-gui/src/dispatch.rs`: `WidgetAction::Toast*`, `StartupCrashToast*`, `NoticeToastDismiss`
   - `crates/noriba-gui/src/widget_tree/node.rs`: `WidgetNode::ToastOverlay`, `ToastNodeView`
3. **ギャラリー（`noriba-gallery`）の整理**:
   - `widget_sections.rs` から `ToastNotification` セクションを削除し、ヘッダーの `Dead` 状態インラインボタンのサンプルを追加。

---

## 6. 検証戦略

### 1. 単体テストおよび統合テストの更新
- **セッションクラッシュ・インラインテスト**:
  異常終了したターミナルでヘッダーに `[ Reconnect ]` と `[ Close ]` が現れ、クリックで正常に再接続・クローズできることを検証。
- **長時間コマンド完了テスト**:
  バックグラウンドで完了したコマンドが `os_notify` の `OsNotifyCommand::Post` を生成し、クリックでターミナルがアクティブ化されることを検証（`tests/notification_pipeline.rs` の更新）。
- **リンク拒否一時表示テスト**:
  無効リンクをクリックした際、`AppState.active_notice` が設定され、ヘッダーに表示された後、期限経過で自動消去されることを検証。
- **トースト廃止の確認**:
  `AppState.toasts` や `completion_toasts` を前提としていた既存テスト（`session_exit_race.rs`, `pixel_snapshots.rs`, `mouse_clipboard_router.rs` 等）を、新インターフェースに合わせてクリーンに改修。

### 2. クロスプラットフォーム検証
- Windows 環境: `cargo check-win`, `cargo test --workspace`
- macOS 環境: `cargo check-mac`
- QA マニフェスト: `cargo xtask qa lint` によるマニフェスト整合性チェック

---

## 7. レビューと承認ゲート

<HARD-GATE>
本仕様書の内容を `noriba-cli view open` でプレビュー可能とし、洋一郎さんからの明示的なレビュー承認を得た後に、設計書のコミットおよび TDD 実装計画（`noriba-plan`）の作成へと進む。
</HARD-GATE>
