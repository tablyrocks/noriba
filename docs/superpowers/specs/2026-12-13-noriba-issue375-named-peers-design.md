# 設計仕様書: 名前で指定した PC と mDNS なしでつながる (Tailscale / VPN 越し)

- **Issue**: #375: Messaging: reach peers over Tailscale (or any VPN) by naming them, without mDNS
- **ステータス**: ドラフト（レビュー中、第 1 版）
- **日付**: 2026-12-13
- **作成者**: Claude Code & Yoichiro
- **対象エリア**: area:messaging, security

## 1. 背景と課題

メッセージ (`msg list` / `send` / ロール) とリモート端末ビューは、相手の PC を mDNS でしか見つけられない。家の PC と出張先のノート PC が Tailscale でお互いに届く状態でも、マルチキャストは tailnet を越えないので話せない。

調べて分かった今の作りの事実:

1. **待ち受けはプロジェクトごとで、ポートはランダム**。`bind_dynamic_listener()` (`crates/noriba-messaging/src/net.rs:230`) が `0.0.0.0:0` に bind する。ポートを相手に知らせる手段は mDNS の SRV だけ。
2. **接続先は自分のサブネットの中に限られる**。すべての接続は `route::resolve_dial` → `scope_of` (`crates/noriba-messaging/src/route.rs:139`) を通り、自分の NIC のサブネットに入っていない相手は `ScopeRefusal::OutsideOwnSubnets` で拒否される。さらに `check_route` は「宛先を含む最長プレフィックスの NIC が送信元であること」を求める。
3. **Tailscale のアドレスは /32**。Windows (この PC) で `Tailscale 100.68.250.16/32`、ほかのピアへは `/32` の経路。/32 のサブネットには自分しか入らないので、2 の制限で tailnet の相手は必ず拒否される。macOS の utun も /32 の point-to-point が普通。
4. **受ける側は今でも tailnet から受けられる**。待ち受けは `0.0.0.0`、受け入れ (`host_serve.rs`) はサブネットを見ない (IPv6 だけ拒否)。Windows では Tailscale のネットワークは「プライベート」扱い。
5. **設定の置き場**。`config.toml` は起動時に 1 回読むだけ。`settings.toml` (`SettingsState`) は Settings モーダルから保存され、セクションは `#[serde(default)]` で足せる。
6. **CPace (#357 の土台, ADR 0038)** は LAN の外でも安全に使える作りで、両端がプロジェクトのパスコードを知っていることを証明する。エンドポイント (IPv4 `addr:port`) は記録 (transcript) に入るが、Tailscale は tailnet の中で NAT をしないので、そのまま成り立つ。

足りないのは「相手のどこにつなぐか」(名前 → IP → 各プロジェクトのポート) と、「名前で指定した相手だけは自分のサブネットの外でもつないでよい」という例外の 2 つ。

## 2. ゴールと非ゴール

### ゴール

- **G1**: Settings に **Network** タブを足し、mDNS で見つからない PC を**ホスト名か IPv4 アドレス**で並べられるようにする (例: MagicDNS の `home-pc`、`100.120.19.84`)。保存先は `settings.toml`、保存した時点で反映する (再起動しない)。
- **G2**: 各 PC は、**PC ごとに 1 つの固定の案内ポート** (UDP、既定 `47100`、Network タブで変更可) で小さな案内役を動かす。名前で指定した相手に「プロジェクトのタグ」を聞くと、その PC の該当プロジェクトの待ち受けポートが返る。
- **G3**: 案内で分かった `IPv4:port` は、ミラーの watcher の**候補の 5 つ目の出どころ** (`Sources::NAMED`) になり、その先 (CPace、認証済み名簿、`msg list` / `send` / ロール、リモート端末ビュー、チケット) は mDNS で見つけた相手と同じ道を通る。
- **G4**: セキュリティのモデルは LAN と同じ。名前で指定しても相手を信用したことにはならず、CPace をプロジェクトのパスコードで通った相手だけが名簿に載る。
- **G5**: サブネットの例外は、**今 Network タブの名前を引いて得た IPv4 アドレスそのもの**だけに認める。
- **G6**: 案内役は、**自分の Network タブの名前を引いて得た IP から来た問い合わせにだけ**答える (両方向の許可リスト)。名前が 1 つもなければ案内のソケットを開かない。
- **G7**: Network タブに、名前ごとの**状態**と、案内ポートの状態を出し、開いている間は更新する。
- **G8**: スリープからの復帰、ネットワークの切り替え、どちらかの noriba の再起動のあとに、操作なしでつながり直す。
- **G9**: 利用者ガイドに「Tailscale 越しに使う」節を足し、QA マニフェストに名前指定の項目を足す。

### 非ゴール

- `tailscale status --json` や Tailscale のローカル API から相手を自動で見つけること (Issue の項目 6。別 Issue にする、洋一郎さんの判断 2026-12-13)。
- 自前のリレー、ホールパンチング (#357 で扱う)。
- IPv6 (待ち受けも watcher も IPv4 だけ。MagicDNS の名前は A レコードで引く)。
- 名前ごとのポート指定 (案内ポートは全 PC で同じ値を使う前提。違う値にした PC とはつながらない)。
- 他人の PC とつなぐ使い方への配慮 (想定は洋一郎さん自身の PC 同士だけ、2026-12-13)。ただしセキュリティのモデルは LAN と同じ強さを保つ。

## 3. アーキテクチャとアプローチ検討

相手の各プロジェクトの待ち受けポートを、mDNS なしでどう知るかで 3 案を比べた。

| 案 | 中身 | 良い点 | 弱い点 |
|---|---|---|---|
| A. プロジェクトごとに固定ポート | プロジェクトの設定で待ち受けポートを固定し、相手を `home-pc:47101` と書く | 変更が最小 | プロジェクト × PC ごとにポートを手で管理する。衝突する。プロジェクトを足すたびに全 PC で書き足す |
| **B. PC ごとに 1 つの案内ポート (採用)** | 固定の UDP ポートで「タグ → 待ち受けポート」を答える案内役を、プロセスに 1 つ置く | 名前は PC 全体で 1 回書くだけ。案内の先は mDNS と同じ道 (ADR 0039 の「発見は接続先を見つけるだけ」に収まる) | 小さなプロトコルが 1 つ増える |
| C. 全プロジェクトで 1 つの待ち受けを共有 | 固定ポート 1 つで受け、プロジェクトごとに振り分ける | ポートが 1 つ | ハンドシェイクと受け入れ制御の作り直し (ADR 0038 の変更)。最も重い |

**採用: 案 B** (洋一郎さんの判断、2026-12-13)。

名前の置き場も 2 案を比べた。`config.toml` に書く案は変更が小さいが、再起動しないと反映されず、状態も見えない。**Settings の Network タブ (採用、洋一郎さんの判断)** は、その場での反映と状態表示ができ、つながらないときの切り分け (名前が引けない / 案内に届かない / パスコードが違う) に役立つ。

案内の運び方は UDP にした。1 往復の問い合わせで済み、接続の状態を持たず、mDNS と同じ形になるから。TCP にすると、受け入れ制御 (`admission.rs`) と別に、もう 1 組の上限とタイムアウトが要る。

## 4. セキュリティ影響度判定

`Security Review: Required (Areas: noriba-messaging の dial scope / route check、新しい UDP の案内プロトコル、名前解決、受け入れ口の追加)`

確かめること:

1. **接続先の例外が名前を引いた IP だけに限られること**。mDNS の記録、`Hello.listen_port` のヒント、案内の答えに入った値で、名前を引いていない IP が例外の範囲に入らない。ヒント (`guard/hints.rs` の `in_dial_scope`) は今のまま自分のサブネットに限る。
2. **案内役が列挙に使えないこと**。答えるのは、問い合わせの送信元 IP が今の「名前を引いた IP の集合」に入っていて、問われたタグのプロジェクトをこのプロセスが持っているときだけ。それ以外は何も返さない (エラーも返さない)。
3. **増幅に使えないこと**。答えは問い合わせより大きくしない (問い合わせに詰め物を入れて、答え以上の長さにする)。送信元 IP ごとの回数制限を置く。送信元を偽った問い合わせへの答えは、名前を引いた相手 (自分の PC) に届くだけ。
4. **案内の答えを信用しないこと**。答えのポートは候補を作るだけで、CPace を通らない限り何にもならない。偽の答えで変わるのは「どのポートに接続を試すか」だけで、推測の枠 (`guard/budget.rs`) と止め (`guard/backoff.rs`) は LAN と同じに効く。答えの IP は使わず、UDP の送信元 IP (= 名前を引いた IP であることを確かめたもの) と組み合わせる。
5. **ルートの確認を弱めすぎないこと**。名前の相手への接続では、最長プレフィックスの規則の代わりに「OS が選ぶ送信元が自分の NIC の IP で、ループバックでないこと」を確かめ、接続後の `local_addr == 予測した送信元` の確認 (`SourceChanged`) は残す。
6. **名前解決を UI スレッドでしないこと**。`getaddrinfo` はブロックするので、専用のスレッドで引く。結果は IPv4 だけ、名前ごとに最大 4 個。
7. **入力の検証**。名前は LDH (英数字とハイフン) のラベルをドットでつないだもの (253 文字まで) か IPv4 の 10 進表記だけ。名前は最大 32 個、重複なし。ポートは 1024〜65535。
8. **使わない人には何も開かないこと**。名前が空なら UDP のソケットを bind しない。

## 5. 詳細設計

### 5.1 設定 (`noriba-config`)

`SettingsState` に `#[serde(default)] pub network: NetworkSettings` を足す (古い `settings.toml` はそのまま読める)。

```toml
[network]
peers = ["home-pc", "100.120.19.84"]
lookup_port = 47100
```

- `NetworkSettings { peers: Vec<String>, lookup_port: u16 }`。既定は `peers = []`、`lookup_port = 47100`。
- 検証は `noriba-config` の純粋な関数 `validate_peer_name` / `validate_lookup_port` (4 章 7)。読み込み時に検証を通らない名前は捨て、ログに名前の長さだけ残す。
- `NORIBA_DEV_PROFILE` の開発ビルドは `settings.toml` が別なので、別の案内ポートを使える。

### 5.2 案内プロトコル (`noriba-messaging::lookup`、純粋な Rust)

UDP のデータグラム 1 つずつ。数値はビッグエンディアン。

- **問い合わせ** (固定 96 バイト): `magic "NRBL"` (4) + `version 1` (1) + `kind 0x01` (1) + `nonce` (8, ランダム) + `project_tag` (32, `project_tag()` の 16 進を 32 バイトに戻したもの) + 詰め物 0 (50)。
- **答え** (固定 48 バイト): `magic "NRBL"` (4) + `version 1` (1) + `kind 0x02` (1) + `nonce` (8, 問い合わせと同じ) + `project_tag` (32) + `listen_port` (2)。
- 形が違う、長さが違う、`version` が違うデータグラムは黙って捨てる。将来の拡張は `version` を上げずに `kind` を足す (ADR 0025 の「足すだけ」に合わせる)。
- 問う側は、自分が送った `nonce` と `project_tag` の組に一致し、**送り先の IP:案内ポートから来た**答えだけを受け取る。

`project_tag` は今も LAN の mDNS TXT に平文で流れている値 (名前のハッシュだけ、パスコードからは作らない、invariants §13) なので、新しく漏れる情報はない。

### 5.3 案内役 (`noriba-gui::messaging::named` 、プロセスに 1 つ)

`App` がプロセス全体で 1 つの `NamedPeers` を持つ。中身はスレッド 2 本。

1. **名前解決のスレッド**: Network タブの名前を引き、`NamedScope` (名前 → IPv4 の集合) を作る。引くのは、保存したとき、起動時、5 分ごと、スリープからの復帰 (壁時計の 30 秒以上の飛び、`discovery.rs` の `CLOCK_JUMP` と同じ判定) のとき。引けなかった名前は前の結果を 10 分だけ残す (一時的な DNS の失敗で、つながっている相手を切らないため)。
2. **案内のスレッド**: `0.0.0.0:lookup_port` に UDP で bind し、次の 2 つを 1 つのソケットでこなす。
   - **答える**: 送信元 IP が `NamedScope` に入っていて、問われたタグに一致するプロジェクトがこのプロセスにある (`route::OWN_LISTENERS` にプロジェクト名から計算したタグがある) ときだけ、そのポートを返す。送信元 IP ごとに 1 秒に 8 回まで、それを超えたら捨てる。
   - **問う**: `NamedScope` の各 IP に、このプロセスの各プロジェクトのタグを問い合わせる。答えが来たら、そのプロジェクトのホストの watcher に `(SocketAddrV4(ip, port), 名前)` を渡す。

問い合わせの間隔:

- そのプロジェクトで、その IP に `Usable` の名簿の行がないとき: 2 秒、4 秒、8 秒…と倍にして 60 秒まで。
- 行があるとき: 5 分ごと (相手が再起動してポートが変わったことに気づくため)。
- すぐ問い直すとき: 保存したとき、名前を引き直して IP が変わったとき、スリープから復帰したとき、その IP のミラーの接続が切れたとき (`PeerLost`)。

bind に失敗したとき (ポートが使用中など) は、5 秒、10 秒、20 秒、60 秒の間隔で bind し直し、その間は状態に「案内ポートを使えない」を出す。名前を引くのと、mDNS の結果を使うのは止めない。

### 5.4 watcher と接続 (`noriba-gui::messaging::watch_targets` / `noriba-messaging::route`)

- `watch_targets.rs` の `Sources` に `NAMED` を足す。`refresh()` は案内の答えを、ほかの 4 つの出どころと同じく `SocketAddrV4` で合わせる。上限 (256 個、`next_dials` の同時接続数、IP ごと 2 本) は今のまま。案内で得た候補は、名簿の行やチケット付きの候補と同じく、古いものから捨てる対象から外す (守る)。
- `route.rs` に `DialTarget::Named(SocketAddrV4)` を足す。`resolve_dial` は、`scope_of` が `OutsideOwnSubnets` を返した IP が、呼び出し元から渡された `NamedScope` に入っているときだけ `Named` にする。自分のサブネットに入る IP は今まで通り `Lan` (名前で指定しても規則は変わらない)。
- `check_route` の `Named`: OS が選ぶ送信元 (`NetView::source_for`) が自分の NIC の IP の 1 つで、ループバックでないことだけを求める。最長プレフィックスの規則は使わない (Tailscale の /32 では成り立たないので)。接続後の `local_addr` の確認 (`SourceChanged`) は `Lan` と同じに残す。
- `NamedScope` は `Arc` で共有するスナップショット。接続ごとに 1 回読む。名前を消したら、次の接続から例外ではなくなる。**すでに認証済みのミラーの接続は切らない** (名簿の規則「認証済みの接続だけが自分の行を変える」に合わせる)。
- `msg send` は名簿の行のアドレスにだけ接続する (今まで通り)。その行が名前の相手なら、`resolve_dial` に同じ `NamedScope` を渡して `Named` で接続する。
- `Hello.listen_port` から作るヒント (`add_dial_hint`) は `in_dial_scope` (自分のサブネットだけ) のまま変えない。名前の相手の待ち受けは、案内で分かるので要らない。

### 5.5 状態 (`NamedStatus`)

名前ごとに 1 つの状態を、案内のスレッドが作り、`WakeFn` で UI に知らせる。Network タブは開いている間だけ再描画する (モーダルが閉じているときは何もしない)。

| 状態 | 表示 | 条件 |
|---|---|---|
| `Resolving` | ◌ Looking up… | 最初の名前解決が終わっていない |
| `NotFound` | ✕ Name not found | 名前が IPv4 に引けない |
| `NoAnswer` | ○ No answer | どのプロジェクトの問い合わせにも答えがない (案内ポートに届かない、相手の noriba が動いていない、相手が自分の名前を書いていない) |
| `Answered` | ◐ Found, not connected | 答えはあるが、`Usable` の名簿の行がない (パスコードが違う、ルートが拒否された、など。`msg status` の `Route-Refused:` と同じ情報を補足に出す) |
| `Connected` | ● Connected (n projects) | 少なくとも 1 つのプロジェクトで、その IP に `Usable` の行がある |

案内ポート自体の状態 (`Listening` / `InUse` / `Off` (名前が空)) は、ポートの欄の横に 1 行で出す。

### 5.6 Network タブ (`noriba-gallery` → `noriba-gui`)

```
┌ Settings ───────────────────────────────────────────────────┐
│ Terminal  Appearance  Notifications  Web Browser [ Network ] │
├──────────────────────────────────────────────────────────────┤
│ Other PCs (found without mDNS, e.g. over Tailscale)          │
│ ┌──────────────────────────────────────────────────────────┐ │
│ │ home-pc                         ● Connected          [✕] │ │
│ │ 100.120.19.84                   ○ No answer          [✕] │ │
│ └──────────────────────────────────────────────────────────┘ │
│ [ host name or IPv4 address           ] [ Add ]              │
│                                                              │
│ Lookup port  [ 47100 ]   Listening  (the same on every PC)   │
│                                                              │
│                                       [ Cancel ]  [ Save ]   │
└──────────────────────────────────────────────────────────────┘
```

- `SettingsTab::Network` を `ALL` の最後に足す。フォーカスの順は `Tabs → PeerList → PeerRemove(i) → PeerField → PeerAdd → LookupPort → Cancel → Save`。
- 名前の欄は既存の `TextField` プリミティブを使う。Enter で Add と同じ動き。検証で通らない名前は欄の下に赤字で理由を出し、追加しない。
- 状態の列は、**保存済みの**名前についてだけ出す。まだ保存していない名前は「Not saved」と灰色で出す。
- 先に `noriba-gallery` の Settings の展示 (`viewer/modal_sections/settings_tabs.rs`) に Network タブを足し、5 つの状態を並べて見た目を確かめてから GUI に入れる。
- ファイルの大きさ (#77): タブの描画、入力、状態の型はそれぞれ別のファイルにし、1,000 行を超えない。

### 5.7 スレッドと寿命

- `NamedPeers` は `App` が持ち、`Drop` でシャットダウンのフラグを立てる。UI スレッドはスレッドの終わりを待たない (invariants §13 の「UI スレッドをブロックしない」)。
- プロジェクトのホストが作り直されたとき (名前やパスコードの変更) は、新しいホストの watcher に、今わかっている案内の答えを渡し直す。
- 名前を全部消したら、案内のソケットを閉じ、`NamedScope` を空にする。

### 5.8 両 OS の違い

- **Windows**: Tailscale のネットワークは「プライベート」。noriba のアプリに対するファイアウォールの許可 (初回の確認ダイアログ) が UDP にも効く。ポートの規則は要らない。ガイドに、許可を「パブリック」だけにしてしまった場合の直し方を書く。
- **macOS**: アプリケーションファイアウォールはアプリ単位なので追加の作業はない。utun の /32 も 5.4 の `Named` で扱える。ESET などのセキュリティソフトが、署名のないビルドの受信を止める既知の事例 (メモ: ESET の mDNS / TCP の件) をガイドのトラブルシューティングに書く。ローカルネットワークの許可 (`NSLocalNetworkUsageDescription`) が utun に要るかは、Gate 1 の 2 台の確認で確かめる。

## 6. 検証戦略

テストは TDD で書き、実際のユーザーデータに触れない (一時ディレクトリの `settings.toml`、ループバック)。

- **単体テスト (`noriba-config`)**: `NetworkSettings` の往復、`[network]` のない古い `settings.toml` を読めること、名前とポートの検証 (境界値、IPv6 の拒否、重複、33 個目の拒否)。
- **単体テスト (`noriba-messaging::lookup`)**: 問い合わせと答えの符号化 / 復号、長さ・magic・version の違うデータグラムを捨てること、答えが問い合わせより大きくないこと。
- **単体テスト (案内役の判断を純粋な関数に切り出す)**: 送信元が `NamedScope` にないと答えないこと、知らないタグに答えないこと、回数制限、`nonce` と送信元の合わない答えを捨てること。
- **単体テスト (`route`)**: `NamedScope` に入る /32 の IP が `Named` になること、入らない IP は今まで通り `OutsideOwnSubnets`、自分のサブネットの IP は `Lan` のまま、`Named` の `check_route` がループバックの送信元と自分の NIC にない送信元を拒むこと (偽の `NetView` で)。
- **単体テスト (`watch_targets`)**: `NAMED` の候補が合わさること、守られること、名前を消したあとに新しい候補が作られないこと。
- **単体テスト (Network タブ)**: フォーカスの順、追加・削除・検証、保存で `settings.toml` に書かれること (`AppState` で。`App::new` はテストで作れないので)。
- **結合テスト (`noriba-gui/tests`)**: 2 つのホストを同じプロセスで動かし、`NetView` と名前解決を差し替えて、mDNS を切った (`DiscoveryService::disabled()`) まま、案内 → 候補 → CPace → 名簿の行、まで進むこと。パスコードの違う相手は `Answered` で止まること。
- **gallery**: Network タブと 5 つの状態の見た目を先に確かめる (ピクセルの基準に足す)。
- **QA マニフェスト**: `docs/qa/messaging.toml` に `MSG-150` 以降で、上のテストを証拠にした項目を足す。2 台の Tailscale 越しの確認 (`msg list` / `send`、リモート端末ビュー、スリープ復帰、片方の再起動) は手動の項目として足す。
- **Gate 1**: `cargo check-win` / `cargo check-mac`、両 OS の `cargo xtask qa run`。

## 7. ADR の要否

- **ADR 0040 (新規)**: 「mDNS で見つからない PC を、PC ごとの UDP の案内ポートと Settings の名前で見つける。名前を引いた IPv4 だけを接続先のサブネット制限の例外にする」。新しいワイヤプロトコル (案内) と、セキュリティのモデル (接続先の範囲) を決めるもので、案 A / C を退けたので要る。
- **ADR 0038 の「後の変更」**: route check の規則が、名前の相手については「最長プレフィックス」から「自分の NIC の送信元」に変わることを書き足す。
- **ADR 0039 の「後の変更」**: 「mDNS は接続先を見つけるだけ」に、案内も同じ役で並ぶことを書き足す (名簿の作り方は変わらない)。
- **ADR 0021 の「後の変更」**: 発見が mDNS だけではなくなったことを書き足す。
- `.agents/rules/invariants.md` §13 の「Endpoint Binding & Route Check」と「Discovery Registration & Browsing」を、ADR と同じ PR で直す。

ADR は英語で、この spec が承認されたあと、PR を Ready にする前に、同じブランチで書く。

## 8. レビューと承認ゲート

- [ ] 洋一郎さんによる spec のレビューと承認
- [ ] セキュリティレビュー (4 章の 8 項目。Claude のサブエージェントと、別のモデルのタブ (Codex / agy) で)
- [ ] 承認後に spec をコミットし、`noriba-plan` へ
- [ ] 項目 6 (`tailscale status --json` から見つける) の Issue を Backlog に起票 (洋一郎さんの確認のあと)
