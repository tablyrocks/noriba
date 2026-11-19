# 設計仕様書: mDNS 名の維持と定期的な再問い合わせ

- **Issue**: #237: Messaging: keep a peer's mDNS name across network changes and re-query periodically so a joined peer is not lost
- **ステータス**: 承認済み（2026-11-19）。§5.2 は実装中のレビューを受けて改訂
- **日付**: 2026-11-19
- **作成者**: Claude & Yoichiro
- **対象エリア**: area:messaging

## 1. 背景と課題

### 1.1 症状

別の PC で join している端末が、`msg list` にもリモート端末の表示にも出てこないことがある。向きは Windows → Mac、Mac → Windows の両方。見られる側の noriba を長く起動していて、Mac が Wi-Fi のときに起きる。見られる側で join し直すと直る。

### 1.2 再現と根本原因（2026-11-19 調査）

DANDY（Windows、有線、192.168.0.12）と Mac（Wi-Fi）で、Mac の Wi-Fi を切って戻す操作で毎回再現した。

| 観測 | 内容 |
|---|---|
| 改名 | Wi-Fi が戻るたびに、Mac の noriba のサービスが mdns-sd 自身によって改名される。インスタンス名は `<id>_49504` → `<id>_49504 (2)` → `(3)`、SRV のホスト名は `penkichi-6930.local.` → `-6931` → `-6932`。IPv4 が変わらなくても起きる |
| 見る側 | 古い名前の行が `msg list` に残り、同じ ID が 2 行になる。古い行は再接続からちょうど 2 分（SRV の TTL 120 秒）で消える |

原因は mdns-sd 0.21.5 の動きにある（ソースの解析結果）。

1. インターフェースが戻ると、そのインターフェースで新しいレコード（毎回作り直される IPv6 の一時アドレスが有力）について probe をやり直す（`service_info.rs:1241-1291`、`service_daemon.rs:2173-2278`）。
2. mdns-sd は自分が送ったパケットを無視しない（`handle_read`、`service_daemon.rs:2727-2828`。マルチキャストのループバックは既定で有効で、このネットワークのアクセスポイントはマルチキャストを送り返す）。同じ処理の中で直前に送った自分のアナウンスには新しいアドレスが入っていないため、`conflict_handler`（`:3295-3411`）がそれを衝突とみなし、ホスト名を改名する。続いてその SRV のインスタンス名も改名する。
3. 改名した名前はインターフェースごとの登録情報（`name_changes`）に残り続けるので、再接続のたびに 1 段ずつ進む。
4. 見る側では、古い名前への更新問い合わせに誰も答えないので、SRV が 120 秒で期限切れになり `ServiceRemoved` で消える（`dns_cache.rs:386-442`）。
5. 新しい名前を知らせるのは改名直後のアナウンスだけ。Wi-Fi が戻った直後でそれを取りこぼすと、次の機会は browse の再問い合わせだけで、その間隔は 1, 2, 4 … 秒と倍になり最大 3600 秒まで伸びる（`service_daemon.rs:4021-4023`）。noriba は browse をデーモンごとに 1 回しか出さない（`DiscoveryService::browse_peers_continuous`）。
6. 見られる側で join し直すと新しいアナウンスが出るので、見えるようになる。

改名が起きなければ、見る側は既知の名前の更新問い合わせ（TTL の 80 % 時点から）を続けられるので、相手を見失わない。つまり改名が「消える」の引き金で、再問い合わせの間隔が「戻らない」時間の長さを決めている。

## 2. ゴールと非ゴール

### ゴール

- G1. 登録した端末の mDNS のインスタンス名と SRV のホスト名が、Wi-Fi の再接続、スリープ復帰、アドレスの変化で変わらない（自分のパケットによる改名が起きない）。
- G2. SRV のホスト名が、OS のホスト名（OS 自身の Bonjour / mDNS が持つ名前）や同じ名前の他の PC とぶつからない。
- G3. 取りこぼした相手も、最長 5 分で見つかる（browse の問い合わせ間隔に 5 分の上限を作る）。
- G4. スリープから戻ったら、すぐに問い合わせ直す。
- G5. §13 の不変条件を守る: browse はデーモンごとに 1 つ、`stop_browse` は呼ばない（キャッシュを残す）、UI スレッドを止めない。

### 非ゴール

- `noriba-cli msg list --refresh` などの CLI の手動更新、リモート端末の表示の更新ボタンと表示時の問い合わせ（#237 の Items 2 の一部と 3。保険としての効果は G3 / G4 で十分なので外す。Issue の Items は spec 承認後にこれに合わせて直す）。
- mdns-sd 自体の修正（フォーク）。上流への報告は別に判断する。
- `msg list` の同じ ID の行をまとめる処理（G1 で重複の原因がなくなる）。
- プロトコルのバージョン表示（#235）、mDNS ループバックテストの不安定さ（#132）。

## 3. アーキテクチャとアプローチ検討

### 3.1 改名を止める方法

| 案 | 内容 | 評価 |
|---|---|---|
| A1. probe をやめる | `ServiceInfo::set_requires_probe(false)` を付ける。probe がなければ衝突処理（`conflict_handler`）は動かない | 改名は止まる。ただし SRV のホスト名は OS のホスト名のままなので、同じ名前の PC や OS 自身の Bonjour とぶつかっても誰も気づかない |
| **A2. probe をやめる + noriba 専用のホスト名（採用）** | A1 に加えて、SRV のホスト名を `noriba-<16 進 8 文字>.local.`（デーモンごとに乱数で作る）にする。表示用の TXT `host` は今のまま | 改名が止まり、ホスト名の衝突も実質起きない。表示やリモート端末の接続先の判定（TXT `host` + ポート）は変わらない |
| A3. ループバックや IPv6 を止める | `set_multicast_loop_v4/v6(false)` や `disable_interface(IPv6)` | アクセスポイントのエコーで自分のパケットは戻ってくるので止まらない。IPv6 を止めると IPv6 の発見ができなくなる。不採用 |

インスタンス名には端末の UUID が入っているので、probe をやめてもインスタンス名がぶつかる心配はない。ホスト名は A2 で乱数にするので、ぶつかる確率は 1 プロジェクトの端末数に対して無視できる（32 ビット）。

### 3.2 再問い合わせの作り方

| 案 | 内容 | 評価 |
|---|---|---|
| **B1. browse スレッドで出し直す（採用）** | `browse_peers_continuous` のスレッドが、5 分ごとと、スリープ復帰を見つけたときに `daemon.browse(SERVICE_TYPE)` を出し直して受信口を差し替える | 変更が `noriba-messaging/src/discovery.rs` に閉じる。`SearchStopped` のときに今もしている出し直しと同じ方法なので、キャッシュは消えない |
| B2. mdns-sd をフォークする | 上限 3600 秒を短くし、自分のパケットを無視する処理を足す | 問い合わせの回数は最小だが、フォークを持ち続けて上流に追いつく作業が続く。不採用 |
| B3. デーモンを定期的に作り直す | 一定時間ごとに `ServiceDaemon` を作り直す | キャッシュが消えて全員が一瞬見えなくなり、登録のやり直しも要る。不採用 |

B1 の出し直しのたびに mdns-sd の間隔は 1 秒からやり直しになるため、問い合わせは 5 分あたり約 9 回（1, 2, 4, … 128, 256 秒の手前まで）になる。noriba の想定する数台の LAN では問題にならない量である。

### 3.3 スリープ復帰の見つけ方

| 案 | 内容 | 評価 |
|---|---|---|
| **C1. 壁時計の飛びを見る（採用）** | browse スレッドは 150 ms ごとに回っている。1 周の間に壁時計（`SystemTime`）が 30 秒以上進んだら、プロセスが止まっていた（スリープしていた）とみなして出し直す | Windows と macOS で同じコードになり、OS のフックが要らない。時計の手動変更でも出し直すが、問い合わせが 1 回増えるだけで害はない |
| C2. OS の通知を使う | Windows は `WM_POWERBROADCAST` の `PBT_APMRESUMEAUTOMATIC`、macOS は `NSWorkspaceDidWakeNotification` を拾い、UI スレッドから各 messaging host に伝える | 正確だが、OS ごとのコードが 2 つと、UI → host → browse スレッドへの伝達経路が増える。Windows のモダンスタンバイでは通知が来ない場合もある。不採用 |

## 4. セキュリティ影響度判定

- 名前付きパイプ / Unix ドメインソケット / DACL: 触らない。
- シェルの実行、引数、環境変数: 触らない。
- 暗号、nonce、鍵: 触らない（`noriba-messaging` のうち `discovery.rs` だけを変える）。
- WebView、外部リソース: 触らない。
- リンクのパス解決、OSC 8 / OSC 7501: 触らない。

probe をやめても、LAN 上の誰かが偽のレコードを流せることは今と変わらない（#41 / #67 で扱う）。probe はもともと悪意のある相手を防ぐ仕組みではない。SRV のホスト名を乱数にすることで、mDNS に OS のホスト名を載せる場所が 1 つ減る（TXT `host` には今まで通り載る）。

**Security Review: Not Required**

## 5. 詳細設計

変更は `crates/noriba-messaging/src/discovery.rs` に閉じる。`noriba-gui` 側の呼び出し（`MessagingHost::new_with_discovery`）は変えない。

### 5.1 登録（G1, G2）

- `DiscoveryService` に、デーモンを作るときに決める SRV 用のホスト名 `host_label: String` を持たせる。形は `noriba-<16 進 8 文字>.local.`（`rand` で作る）。`disabled()` でも同じ形で作る（登録しないので使われない）。
- `terminal_service_info` は、SRV のホスト名に引数の `host_name` ではなく `host_label` を使う。TXT の `host` には今まで通り `host_name` を入れる。
- `terminal_service_info` は `ServiceInfo` に `set_requires_probe(false)` を付ける。
- 同じデーモンで登録する端末は、すべて同じ `host_label` を使う（1 デーモン = 1 ホスト名。デーモンはパスコードのあるプロジェクトごとに 1 つ。A / AAAA レコードは mdns-sd が `enable_addr_auto` で付ける）。

既存の相手（このリリースより前の noriba）との互換: 相手は SRV のホスト名を A / AAAA で引くだけで、名前の形には依存しない。表示とリモート端末の接続先のまとめ方は TXT の `host` を使っている（`mirror_watch.rs` の `endpoints`）ので変わらない。

### 5.2 再問い合わせ（G3, G4, G5）

- 定数を 2 つ足す。
  - `REQUERY_EVERY: Duration = 5 分` … 前回の browse（最初の browse を含む）からこれだけ経ったら出し直す。
  - `CLOCK_JUMP: Duration = 30 秒` … 1 周の間に壁時計がこれ以上進んだらスリープ復帰とみなす。
- テストから短い値を渡せるように、`browse_peers_continuous` の中身を `browse_with(project_hash, table, BrowseTiming)` に分ける。`BrowseTiming { requery_every, clock_jump, now_wall: fn() -> SystemTime }` の既定値は上の定数と `SystemTime::now`。公開 API の `browse_peers_continuous` は既定値で呼ぶだけにする。
- browse スレッドのループの各周で:
  1. 前回の出し直しから `requery_every` 経った（`Instant` で測る）、または前の周から壁時計が `clock_jump` 以上進んだ（壁時計が戻った場合は何もしない）なら、`daemon.browse(SERVICE_TYPE)` を出し直し、受信口を新しいものに差し替える。理由（`interval` / `wake`）を `tracing::debug!` に出す。
  2. 出し直しに失敗したとき、ループを抜けるのは `mdns_sd::Error::DaemonShutdown`（デーモンが終わっている）のときだけ。それ以外（`Again` = コマンドのキューが一時的に満杯など）は `warn!` を出し、今の受信口を使い続け、`last_browse` を今にして 1 間隔後にやり直す。一時的なエラー 1 回で発見が止まらないようにするため（実装中のレビューで変更）。
- 差し替えた古い受信口はすぐには捨てない（実装中のレビューで変更）。デーモンが新しい受信口に切り替える前に古い受信口宛てに送ったイベント、特に `ServiceRemoved`（キャッシュの再送では戻ってこない）を落とすと、消えた相手が表に残り続けるため。古い受信口は毎周 `try_recv` で空にする（mdns-sd は受信口へ容量 10 の待ちありの送信をするので、読まずに置くとデーモン全体が止まる、`call_service_listener`）。新しい受信口に `SearchStarted` が届いたら、デーモンは同じ処理の中で受信口を切り替え済みなので、古い受信口を最後にもう一度空にして捨てる。捨てたあと、mdns-sd は古い受信口への `SearchStarted` の送信に失敗した時点で、その問い合わせの繰り返しを止める（`exec_command_browse`、`service_daemon.rs:3970-3981`）。
- 出し直すと mdns-sd はキャッシュにある相手を `ServiceResolved` でもう一度送ってくる。`PeerTable::apply` は同じ fullname ならアドレスをまとめるだけなので、表は変わらない（世代は進み、待っている側が起きるが害はない）。
- `stop_browse` は呼ばない。browse はデーモンごとに 1 つのまま（同じスレッドが受信口を差し替えるだけ）。UI スレッドは関わらない。
- テスト用に、出し直した回数を `BrowseHandle::requery_count() -> u64`（`Arc<AtomicU64>`）で読めるようにする。

### 5.3 ファイルの大きさ

`discovery.rs` は今 487 行。足すのは 100 行前後（テスト込み）なので、1,000 行の目安に収まる。

### 5.4 不変条件の更新

`.agents/rules/invariants.md` §13 Discovery Registration & Browsing に次を足す: 登録は `set_requires_probe(false)` で、SRV のホスト名はデーモンごとの `noriba-<hex8>.local.`（TXT `host` が表示名）。browse スレッドは `REQUERY_EVERY`（5 分）ごとと壁時計の `CLOCK_JUMP`（30 秒）以上の飛びで `browse` を出し直し、受信口を差し替える（`stop_browse` はしない）。

### 5.5 Win / Mac 固有

なし。両 OS で同じコードを使う。macOS の `Instant`（`mach_absolute_time`）はスリープ中に進まないが、判定には壁時計を使うので影響しない。

## 6. 検証戦略

### 6.1 自動テスト（`discovery.rs` の `#[cfg(test)]`、実際の mdns-sd デーモンを使う）

| テスト | 確かめること | 修正前 |
|---|---|---|
| `the_registered_service_skips_probing_and_uses_a_noriba_host_label` | `terminal_service_info` の `requires_probe()` が false、SRV のホスト名が `noriba-` + 16 進 8 文字 + `.local.`、TXT `host` は渡した名前 | 失敗 |
| `a_second_daemon_registering_the_same_instance_is_not_renamed` | 2 つのデーモンで同じインスタンスを登録し、2 つ目のデーモンの `monitor()` に `DaemonEvent::NameChange` が来ないこと（probe があると 2 つ目が `(2)` に改名される） | 失敗 |
| `a_continuous_browse_requeries_after_the_interval_and_keeps_receiving` | `requery_every` を短くして browse し、`requery_count()` が増えること、その間も相手を受け取り続けること | 失敗（API がない） |
| `a_wall_clock_jump_requeries_at_once_and_a_step_back_does_not` | `now_wall` を差し替えて壁時計を 1 時間進め、すぐに `requery_count()` が増えること。壁時計が戻ったときは増えないこと | 失敗 |
| `draining_a_retired_receiver_applies_its_queued_removal` | 古い受信口に残っていた `ServiceRemoved` を空にする処理で、表から相手が消えること | 失敗（処理がない） |
| 既存の `a_continuous_browse_survives_a_stop_browse_on_the_same_daemon` | 変更後も通ること | 通る |

`a_second_daemon...` は、実装前に失敗することを確認してから実装する（TDD）。

### 6.2 QA マニフェスト

`docs/qa/messaging.toml` に項目を足す（番号は MSG-051 から）。

- 改名しない（上の 2 つのテストを証拠にする自動項目）。
- 5 分ごと / スリープ復帰で出し直す（上の 2 つのテストを証拠にする自動項目）。
- 手動項目（任意。完了条件ではない）: Mac の Wi-Fi を切って戻しても、`mdns_probe.py` で見るインスタンス名とホスト名が変わらず、Windows 側の `msg list` に同じ ID が 2 行出ないこと。

### 6.3 実機での確認

Mac で Wi-Fi の切り替えを 2 回行い、インスタンス名に `(2)` が付かず、ホスト名が `noriba-<hex8>.local.` のまま変わらないことを、調査で使った問い合わせスクリプトで確かめる。

## 7. レビューと承認ゲート

- [ ] 洋一郎さんによる spec のレビューと承認
- 承認後: spec をコミットし、#237 の Items を本 spec に合わせて直し、noriba-plan で実装計画を作る。
