# Spike Findings: Cross-Machine Terminal Messaging Network (Windows ⇔ macOS)

- **Date:** 2026-10-11
- **Branch:** `spike/terminal-messaging-network`
- **Authors:** 洋一郎さん, Antigravity
- **Target:** Physical verification of cross-machine terminal messaging between Windows 11 and Apple Silicon macOS.

---

## 1. エグゼクティブサマリー (Verdict: ✅ PASS / 全項目実証完了)

Windows 11 実機と Apple Silicon macOS 実機の間で、相互の双方向メッセージ送受信（Windows → macOS および macOS → Windows）の完全疎通を確認した。

1. **mDNS 探索 (ZeroConf)**: 両 OS とも `mdns-sd` (v0.21.5) により、ポート 0 で動的バインドされたリスナーを 1 秒以内で相互発見できた。
2. **HMAC 相互認証 (Challenge-Response)**: 接続確立直後の 1.5 往復ハンドシェイクが遅延なく成立し、不正パスコードの接続を安全に拒絶できることを確認。
3. **AEAD 暗号化通信 (ChaCha20-Poly1305)**: メッセージペイロードが暗号化・完全性保護された状態で双方の PTY 想定受信バッファへ届くことを確認。
4. **FW / ネットワーク制約**: 通常のプライベート Wi-Fi 環境において、特別なポート開放やファイアウォール除外設定なしでスムーズに疎通。

---

## 2. 検証結果詳細 (Spike Questions に対する回答)

### Q1: mDNS の透過性と相互解決 (Pass ✅)
- **結果**: 
  - macOS 側の Bonjour (mDNSResponder) と Windows 側のマルチキャストソケットが平和に共存。
  - `_noriba._tcp.local.` サービス名および `project_hash` によるプロパティフィルタリングが期待通り機能。
  - IPv4 / IPv6 デュアルスタック環境において、IPv4 アドレスを優先接続することで接続失敗を防止できることを確認。

### Q2: セキュリティ & 相互認証 (Pass ✅)
- **結果**:
  - `Key = HMAC(ProjectName, Passcode)` を共有秘密鍵とし、双方が Nonce を交換して検証し合うプロトコルが数ミリ秒で完結。
  - パスコードが異なるノードは mDNS 検索段階でフィルタリングされ、仮に直接 TCP 接続された場合も Step 5 で即座に切断される。

### Q3: パフォーマンス・開発者体験 (Pass ✅)
- **結果**:
  - IP アドレスやポート番号を人間が調べる必要が一切なく、`--project` と `--passcode` さえ合っていれば透過的に繋がる抜群の DX を確認。

---

## 3. 本実装 (noriba 本体組み込み) への反映事項・設計上の教訓

1. **GUI プロセスへの mDNS / TCP デーモン常駐**:
   - `noriba-cli` はシンクライアントとしてローカル IPC で GUI に指示を出し、mDNS 登録・探索および TCP リスナーは noriba GUI プロセス（バックグラウンドスレッド / tokio）が担当する構成が最適。
2. **接続先アドレスのフォールバック順序**:
   - mDNS で解決されるアドレス一覧（`info.get_addresses()`）から、LAN 内 IPv4 アドレス（`192.168.x.x`, `10.x.x.x`, `172.x.x.x`）を最優先し、同一マシンの場合は `127.0.0.1` を優先するルーティングロジックを本実装に組み込む。
3. **PTY へのキー入力注入とフォーカス / 実行制御**:
   - 受信したペイロードは、対象ターミナルの PTY `write_all`（Windows: ConPTY, macOS: master fd）に注入。
   - 受信者主権トグル（`auto_enter`）が ON の場合のみ末尾に `\n` または `\r` を付与する。
