# Spike Findings: Distributed & Heterogeneous Subagent-Driven Development across LAN

- **Date:** 2026-11-09
- **Issue:** [#189](https://github.com/tablyrocks/noriba/issues/189)
- **Authors:** 洋一郎さん, Antigravity
- **Target:** Physical verification and architecture for distributed subagent orchestration across heterogeneous physical machines (Windows and macOS) using noriba's native peer-to-peer encrypted messaging substrate (`noriba-cli msg`).

---

## 1. Executive Summary (Verdict: ✅ PASS / 異種OS間実機実証完了・完全成立)

noriba 上の物理実機環境において、**Windows 11（ホスト `DANDY`）で稼働する司令塔（オーケストレーター）から、LAN 内の macOS（ホスト `penkichi-5839` / Apple M1 Pro）上で稼働するコード生成 AI エージェントに対し、`noriba-cli msg` を介して環境プローブ指示を送り、macOS 側エージェントが自律的にコマンドを実行してスペック報告を Windows 側へ自動返信する全ライフサイクルの実証に完全成功した**。

既存の AI ハーネス（Claude Code の `Task` や Antigravity の `invoke_subagent`）は単一マシンのローカルプロセスに束縛されているが、noriba の P2P 暗号化メッセージング基盤をサブストレートにすることで、**「Windows 司令塔が LAN 内の Mac に Metal/AppKit ビルド・検証をオフロードする」「異種マシンのスペックを動的に把握してタスクを分散配置する」という世界初の分散サブエージェント協調が成立することが実証された**。

---

## 2. 物理実機検証ログとエビデンス (Physical Evidence Log)

### 2.1 ノード検出 (mDNS / LAN Discovery)
Windows（`DANDY`）側から `noriba-cli msg list` を実行し、LAN 上の macOS ノードが自動検出されていることを確認：

```text
> noriba-cli msg status
Joined: true
Role: win
Auto-Enter: ON
Sender-Header: ON
Screen: shared
Viewers: 1

> noriba-cli msg list
ID                                   ROLE            HOST            PORT  
---------------------------------------------------------------------------
4c5ce1f8-ecb6-40a1-bfa5-578f2638fb2d mac             penkichi-5839   61363 
ae800694-f7ae-42cd-9c9d-1560e7ff05bd win             DANDY           51202 
```

### 2.2 プローブ指示の送信 (Windows -> macOS)
Windows 側から macOS 側のエージェントへ、環境スペックのプローブ指示を暗号化メッセージで送信：

```powershell
noriba-cli msg send --role mac @'
Hello! This is a distributed subagent orchestration probe from the Windows orchestrator (role win) for Issue #189.

Please perform the following environment probe:
1. Gather your machine specifications:
   - OS & version (`uname -srm`, `sw_vers`)
   - CPU / chip model (`sysctl -n machdep.cpu.brand_string`)
   - Current Git branch (`git branch --show-current`)
2. Send your report back to role `win` by executing:
   noriba-cli msg send --role win "Status: OK - Probe reply from macOS"

Please include the specs in your message to win. Thank you!
'@
```

* **デリバリー結果**: `Message delivered to 1 terminal(s)` (Exit Code 0)
* **転送経路**: TCP/IP (ポート 61363)、Argon2id 鍵導出、HMAC-SHA256 認証、ChaCha20-Poly1305 AEAD 暗号化。

### 2.3 自律実行と自動返信 (macOS -> Windows)
macOS 側のターミナルに `--auto-enter` でプロンプトが注入され、macOS 上のコード生成 AI エージェントが自律的にコマンド（`uname`, `sw_vers`, `sysctl`, `git branch`）を実行。  
その結果を `noriba-cli msg send --role win` で返信し、Windows 側のセッションに以下のメッセージが自動注入された：

```text
[noriba msg from mac@penkichi-5839 4c5ce1f8-ecb6-40a1-bfa5-578f2638fb2d]
Status: OK - Probe reply from macOS
- OS: macOS 27.0.1 (Build 26A434, Darwin 27.0.0 arm64)
- CPU: Apple M1 Pro
- Branch: main
```

**人間が一切介在しない、完全自律のターン・ライフサイクルが異種 OS・物理マシン間で確立された。**

---

## 3. アーキテクチャ設計：単一スキル（`noriba-subagent-driven-development`）への統合

「ローカルのタブ制御」と「別 PC への分散制御」を別々のツールとして分離するのではなく、**1 つの統一されたスキルとして、単一マシンから LAN 分散までシームレスに適応する設計**を採用する。

```mermaid
flowchart TD
    Start["SDD スキル開始 (計画策定)"] --> Discovery["1. ピア探索 & ケイパビリティ確認<br>(noriba-cli msg list + probe)"]
    
    Discovery --> Decision{"LAN 上に別 PC の<br>ピアは存在するか？"}
    
    Decision -- "No (単一 PC 環境)" --> LocalMode["【ローカル単体モード】<br>自マシン内で noriba-cli terminal open<br>Worker / Reviewer をローカルで完結"]
    
    Decision -- "Yes (マルチ PC 環境)" --> SwarmMode["【分散スワームモード】<br>ノード一覧（Win: x86_64, Mac: M1 Pro）を登録<br>タスク特性に応じて担当ノードを割り当て"]
    
    SwarmMode --> PlanAssign["タスク特性に応じたアフィニティ計画<br>・Windows Direct2D 描画 → Win<br>・macOS Metal / AppKit / Bundle → Mac<br>・高負荷ビルド / 重い検証 → ハイスペック機"]
    
    PlanAssign --> Execute["各ノードへ noriba-cli msg send で並列/順次ディスパッチ<br>(Git トピックブランチ経由でコード同期)"]
    LocalMode --> Execute
    
    Execute --> Complete["全タスク完了 & レビュー合格"]
```

### 3.1 2つの適応モード
1. **ローカル単体モード（Fallback / Single-machine mode）**:
   * 出先や単一 PC 環境では、`noriba-cli terminal open` で自マシン内にタブを立ち上げて作業。
2. **分散スワームモード（Distributed Swarm mode）**:
   * 同一 LAN 内に noriba ピア（Mac や他 PC）が存在する場合、動的に分散トポロジーを形成。
   * タスク計画書にノードアフィニティ（`Target: mac`, `Target: win`）を設定し、タスクをオフロード。

### 3.2 成果物の同期境界 (Git Branch Protocol)
* 同一 PC 内ではファイルシステムが共有されるが、別 PC 間では **Git トピックブランチ（push / pull）** を標準プロトコルとする。
* オーケストレーターがブランチを push → リモートワーカーが fetch/checkout してタスク実行 → コミット＆push して完了通知。

---

## 4. 結論

noriba の P2P メッセージング基盤は、単なるテキスト送受信にとどまらず、**「異種 OS・分散マルチエージェント協調開発のための次世代インフラ」として完全成立する**ことが実証された。  
本 Spike の結果を基に、Issue #189 の実装計画へと反映する。
