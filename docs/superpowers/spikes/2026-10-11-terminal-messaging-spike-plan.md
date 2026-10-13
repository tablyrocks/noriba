# Spike Plan: Cross-Machine Terminal Messaging Network (Windows ⇔ macOS)

- **Date:** 2026-10-11
- **Branch:** `spike/terminal-messaging-network`
- **Target:** Verify mDNS discovery, mutual HMAC challenge-response handshake, and AEAD encrypted payload delivery between Windows and macOS physical hosts.

---

## 1. 目的とゴール

[討議メモ (2026-10-11-noriba-terminal-messaging-discussion.md)](../specs/2026-10-11-noriba-terminal-messaging-discussion.md) で策定したネットワーク間メッセージング仕様について、noriba 本体（GUI/PTY/taffy）に組み込む前に、**極小のスタンドアロン検証クレート（`crates/noriba-spike-messaging` または `examples`）** を作成し、Windows ⇔ macOS 実機間で以下の 4 つの命題を実証する。

### 検証項目 (Spike Questions)

1. **Q1 (mDNS 透過性・相互発見)**:
   - Rust クレート（`mdns-sd` 等）を用い、Windows 10/11 と Apple Silicon macOS の双方向で `_noriba._tcp.local.` サービスおよび動的バインドされた TCP ポートが 1〜2 秒以内に発見（Resolve）できるか？
   - DNS-SD Subtype (`_<project_hash>._sub._noriba._tcp.local.`) によるプロジェクト単位のフィルタリング取得が両 OS で動作するか？
   - 終了時（Good-bye パケット / TTL=0）の検知・アンレジスタが正しく動作するか？
2. **Q2 (ファイアウォール・ネットワーク制約)**:
   - Windows Defender ファイアウォールにおいて、どのタイミングで許可ダイアログが出るか（または事前設定が必要か）？
   - 一般的なホーム LAN / Wi-Fi ルーター環境でパケットが通過するか？
3. **Q3 (HMAC 相互チャレンジ・レスポンス認証)**:
   - パスコード共有時: 1.5 往復（Nonce交換 → Proof検証 → 相互検証）が数ミリ秒で完結し TCP 接続が確立するか？
   - パスコード不一致時: 不正クライアントからの接続が即座に検知され、安全に切断（RST / EOF）されるか？
4. **Q4 (AEAD 暗号化ペイロードの送受信)**:
   - 一時セッション鍵（HKDF）を用いた ChaCha20-Poly1305（または AES-GCM）暗号化通信により、改ざん耐性と平文機密性が担保された状態でメッセージが届くか？

---

## 2. 実装計画 (アーキテクチャ)

### 2.1 実証用バイナリ構成: `crates/noriba-spike-messaging`

単一クレートで `receiver`（受信・リスナー）と `sender`（探索・送信）の 2 モードを持つ CLI を作成する。

```bash
# 端末 A (受信ノード / 例: Windows)
cargo run -p noriba-spike-messaging -- receiver --project myproj --passcode secret123 --id term-1 --role winui-dev

# 端末 B (送信ノード / 例: macOS)
# 1. 探索・一覧表示
cargo run -p noriba-spike-messaging -- list --project myproj --passcode secret123

# 2. メッセージ送信 (ID または ロール指定)
cargo run -p noriba-spike-messaging -- send --project myproj --passcode secret123 --target term-1 "cargo test"
cargo run -p noriba-spike-messaging -- send --project myproj --passcode secret123 --role winui-dev "echo Hello from Mac"
```

### 2.2 依存クレート選定 (候補)

- **mDNS / DNS-SD**: `mdns-sd` (純粋 Rust 実装、非同期 tokio 依存なし、クロスプラットフォーム動作実績多数)
- **暗号 / 認証**:
  - `sha2` + `hmac`: HMAC-SHA256 計算用
  - `chacha20poly1305`: AEAD 通信用 (RustCrypto、純粋 Rust、C コンパイラ依存なし)
  - `rand`: 暗号用乱数生成 (Nonce 32バイト)
- **シリアライズ / CLI**:
  - `serde` + `serde_json`: メッセージフレーム用

---

## 3. 検証ステップと判定ゲート

| Step | 作業内容 | 判定基準 (Pass / Fail) |
|---|---|---|
| **Step 1** | クレート作成とローカル (1台のPC内) での `receiver` ⇔ `sender` 疎通 | 同一マシン内で mDNS 登録・探索・HMAC 認証・暗号化送受信が Pass |
| **Step 2** | Windows 実機で `receiver` 起動、macOS 実機から `list` および `send` 実行 | Mac から Windows の端末がリストされ、メッセージが Windows に届くこと |
| **Step 3** | macOS 実機で `receiver` 起動、Windows 実機から `list` および `send` 実行 | Windows から Mac の端末がリストされ、双方向の透過性を確認 |
| **Step 4** | 異常系テスト (パスコード違い、存在しない端末、途中切断) | 不正アクセスが 100% 遮断され、クラッシュせずエラー終了すること |
| **Step 5** | Findings ドキュメントの作成と spec 反映 | 得られた知見（FW、ライブラリ選定、非同期スレッド設計等）を記録 |

---

## 4. 次アクション

1. 本計画書をコミットし、洋一郎さんに承認を確認。
2. `crates/noriba-spike-messaging` を作成し、Step 1（ローカル疎通）を実装。
