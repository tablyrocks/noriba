# noriba 設計: リモート端末の表示 (別マシンの noriba の端末を、手元の noriba に読み取り専用で映す)

**作成日:** 2026-10-20
**状態:** 2026-10-20 の brainstorming (洋一郎さん) の決定を反映。fact check (subagent、20 項目: 誤り 3 件 + 設計の穴 3 件を修正) と builder check (subagent、4 問: 2 問は私が決定 D17 / D21、2 問は洋一郎さんが決定 D22 / D23) を反映済み。洋一郎さんのレビュー済み (lgtm、2026-10-20)。リリースは v0.5.15 (§1 D20、2026-10-20 決定)。実装完了 (Task 1〜17、ブランチ feature/remote-terminal-view)、Gate 1 (両 OS、Windows 30e25d79 / macOS 7f4cfa7f、qa merge 0 問題) + Gate 2 (ブランチ全体レビュー) 通過、2026-10-20 完了。
**Issue:** [#87 Remote terminal view: show another machine's joined terminals (screen, attention, notifications) read-only in the sidebar / carousel / main area](https://github.com/tablyrocks/noriba/issues/87) (Feature, `area:messaging`, `area:ui`。2026-10-20 に全 Issue / `docs/vision.md` / ロードマップ v2 を調べ、先行する記述がないことを確認してから起票)。
**前提となる文書:**
- 端末間メッセージングの設計 (v0.5.4): [`2026-10-11-noriba-v0.5.4-terminal-messaging-design.md`](2026-10-11-noriba-v0.5.4-terminal-messaging-design.md)、その議論メモ [`2026-10-11-noriba-terminal-messaging-discussion.md`](2026-10-11-noriba-terminal-messaging-discussion.md)。本書は messaging の**上に足す**もので、`msg send` の経路・passcode・mDNS の登録形式は変えない。
- 送信者ヘッダ (v0.5.7): [`2026-10-14-noriba-v0.5.7-msg-sender-header-design.md`](2026-10-14-noriba-v0.5.7-msg-sender-header-design.md)。join の状態 (`TerminalMessagingInfo`) の持ち方。
- 入力待ちの可視化 (v0.4.19) と OS 通知 (v0.5.2): `docs/history.md` の該当節。`AppState::attention` と `OsNotifyPlanner` の契約はそのまま使う。
- 描画: `noriba-render` の `GridPainter::paint(rows: &[&Row], …)` (端末そのものではなく行データを受け取る) と、PreviewCard の縮小描画 (`ScaledTerminalRenderer`)。

## 0. 目的と前提

**目的**: Windows 機と mac 機を行ったり来たりせずに、noriba での開発を**片方のマシンだけで完結**させる。
今は Windows から mac の端末へ `noriba-cli msg send` で仕事を頼めるが、mac の Claude Code が「止まっていないか、何かを聞かれて入力待ちになっていないか」を知るには mac の前まで歩いて行き、**画面を読んでから** Windows に戻って指示を送り直している (2026-10-20)。状態 1 ビットでは足りず、画面に何が出ているかを自分の目で読む必要がある。要約は要らない。

**この版の範囲**:
1. 同じプロジェクト (同じ passcode) で `msg join` した**別マシンの端末**が、手元の noriba の**サイドバーの端末一覧と PreviewCarousel に、ローカルの端末と同じ列**で現れる。相手の OS を示すアイコン (mac は 🍎、Windows は 🪟) と「リモート」と分かる見た目、✋ (入力待ち) / ⏳ (実行中) / 👻 (シェル終了) のバッジはローカルと同じ場所に付く。
2. それを選ぶと、メイン領域に**その端末の今の画面** (行 × 桁のセル、文字と色) が**読み取り専用**で映る。カーソルは中抜き。上の帯に「どのホストの何という端末か・読み取り専用・最終更新」が出る。
3. mac 側で決まった**入力待ちの状態がそのまま手元に届き**、バッジと OS 通知 (トースト) がローカルの端末と同じように出る。通知をクリックすると、その端末が選ばれて画面が映る。
4. 両 OS で対称 (mac の noriba からも Windows の端末が同じように見える)。
5. 画面の公開は `msg join` した時点で始まる (D7)。`skills/noriba-messaging/SKILL.md` にそのことを書く。

**対象外 (次の段へ)**: リモート端末への**直接のキー入力** (指示は今までどおり messaging で送る)、**スクロールバック** (今映っている画面だけ)、要約、join していない端末の公開、join の永続化 (#65)、IPv6 (#64)、`msg list` の列追加 (#59)、ハンドシェイクのチャネルバインディング (#62)。

**成功の基準**:
1. mac で `noriba-cli msg join --role mac --auto-enter` した端末が、Windows の noriba の同じプロジェクトのサイドバーに `🍎 claude (mac)` のような行として 5 秒以内に現れ、Carousel にもカードが出る (Windows 側では何も操作しない)。
2. その行を選ぶと、mac の端末の画面が文字も色もそのまま映り、mac 側で出力が進むと 1 秒以内に追従する。帯に `🍎 penkichi-2860 · claude (mac) · 読み取り専用 · 最終更新 0 秒前` と出る。キーを打っても何も起きない (どこにも送られない)。
3. mac の Claude Code が許可を求めて止まると、Windows 側のサイドバーと Carousel に ✋ が付き、Windows の OS 通知が出る。通知をクリックすると Windows の noriba が前面に来て、その端末の画面 (質問文) が映る。
4. Windows の端末で私 (エージェント) に「mac に y と送って」と言い、`msg send --role mac y` が届くと、mac の画面が進むのが Windows の画面で見える。
5. mac の noriba を終了する / Wi-Fi を切ると、Windows 側の行は消えずに最後の画面のまま残り、帯が `最終更新 N 秒前` を数え、バッジに 🔌 (接続なし) が付く。mDNS の Goodbye が届く (正常終了) か記録の TTL が切れると行が消える。`msg leave` した端末もすぐ消える。
6. 逆向き (mac から Windows の端末を見る) も 1〜5 がそのまま成り立ち、アイコンが 🪟 になる。
7. 自分自身の join 済み端末は、自分のサイドバーに**リモートとしては出ない** (同じプロセスは除外)。同じホストの別の noriba プロセスの端末は出る。
8. `cargo test --workspace` に、ストリームの暗号 (方向別の鍵、カウンタ nonce、古い相手の拒否)、画面差分の往復、AppState へのリモート端末の合流 (表示・選択・キー入力の破棄・attention の注入 → 通知) と、1 プロセス内の 2 つの `MessagingHost` + `FakePty` での end-to-end のテストが入る。

## 1. 決定事項 (2026-10-20、洋一郎さんとの brainstorming + コード調査)

| # | 論点 | 決定 | 誰の決定 |
|---|---|---|---|
| D1 | 使う瞬間 | mac の Claude Code が止まっていないか、入力待ちかを見に行く。読んでから Windows で指示を送り直すので、**画面の中身**が要る (状態だけでは足りない) | 洋一郎さん |
| D2 | 読む人 | 洋一郎さんの目。エージェントの要約ではなく、画面そのもの | 洋一郎さん |
| D3 | 入力 | **読み取り専用**。指示は今までどおり messaging (`msg send`) で送る。直接のキー入力は次の段 | 洋一郎さん |
| D4 | 置き場所 | **A 案**: 同じプロジェクトの端末として、サイドバーと PreviewCarousel にローカルと同じ列で並ぶ (ホストごとの区画や分割表示ではない)。モックアップ 3 案から選択 | 洋一郎さん |
| D5 | アイコン | 相手の **OS** を示す: mac は 🍎、Windows は 🪟 (Linux は 🐧、将来)。見ている側の OS ではなく、端末が動いているマシンの OS | 洋一郎さん (対称性) / 私 (絵文字の選択) |
| D6 | 見える端末 | **`msg join` した端末だけ**。プロジェクトの全端末ではない (passcode を持ち、見せる側が明示的に join する、という今の信頼モデルをそのまま使う) | 洋一郎さん |
| D7 | 公開の開始 | **join = 画面の公開**。別の指定 (`--share-screen`) は作らない。opt-out として `msg join --no-screen` (状態だけ送り、画面は送らない) を足す | 洋一郎さん (join = 公開) / 私 (`--no-screen`) |
| D8 | 画面の範囲 | **今映っている画面だけ**。スクロールバックは運ばない | 洋一郎さん |
| D9 | 通知 | リモート端末の入力待ちも**手元の OS 通知**に出す。両方のマシンの前にいるときは両方で鳴る (最初の版はそれでよい) | 洋一郎さん |
| D10 | 向こうの ✋ の扱い | 手元で画面を眺めても**相手側の入力待ちは消さない**。状態の持ち主は端末のあるマシン。手元の `acknowledge_newly_seen_wait` はリモートの id を飛ばす | 私の判断 |
| D11 | 相手が落ちたとき | 行は消さず、最後の画面と `最終更新 N 秒前` を残し 🔌 を付ける。15 秒フレームが来なければ「古い」。mDNS の Goodbye か TTL 切れ、`msg leave` で消える | 私の判断 |
| D12 | 誰が繋ぐか | **見る側が繋ぐ** (join 済み端末は mDNS に広告されるので、見る側だけが相手を見つけられる)。1 本の接続で相手の noriba プロセスの join 済み端末を全部受ける (端末ごとに繋がない) | 私の判断 (コード調査) |
| D13 | 接続の寿命 | 今の 1 接続 = 1 フレームの経路 (`serve_peer`, `PEER_DEADLINE` 3 秒, `MAX_INFLIGHT_PEERS` 32) は**変えない**。ミラーは同じ TCP ポートに来る**別種の接続**で、ハンドシェイクのラベルで見分け、専用の上限 (`MAX_MIRROR_PEERS` 8) と心拍で生かす | 私の判断 |
| D14 | ストリームの暗号 | ハンドシェイクのノンス交換はそのまま、ラベルを `MIRROR-CLIENT` / `MIRROR-SERVER` にする (古い noriba は証明の照合で弾く)。セッション鍵から **方向別の鍵** (HKDF) を作り、nonce は**カウンタ** (再生・並べ替え・反射を防ぐ)。1 フレーム 4 MB 上限 | 私の判断 (調査のリスク 2) |
| D15 | 画面の形式 | 行単位の差分 + バイナリ (postcard)。最初に全行、以後は変わった行だけ。送信は端末ごとに **100 ms に 1 回まで**、最新優先 (間に合わなかった中間フレームは捨てる)。JSON は使わない (200×50 で約 0.5 MB になる) | 私の判断 (調査のリスク 5) |
| D16 | 何を流すか | **状態** (名前・cwd 名・cols/lines・実行中/待機/終了・入力待ち・カーソル) は join 済み全端末について常に。**画面** (行) は見る側が `wants` で頼んだ端末だけ (手元で Carousel かメイン領域に出ている端末) | 私の判断 |
| D17 | 発見 | passcode のあるプロジェクトは noriba 起動時から `MessagingHost` を立て、**止めない browse** を 1 本持ち、その結果を host の **peer 表** (`PeerTable`) に溜める。**`msg list` / `msg send` もこの表から答える** (今の 0.5〜3 秒の使い捨て browse はやめる): mdns-sd はサービス種類ごとに listener を 1 本しか持たず、`stop_browse` がそれとキャッシュを消すので、常時 browse と短い browse は同じ daemon で両立しない (builder check 1)。`msg list` は即答、`msg send` は表に相手がいなければ `--wait` (1〜3 秒) の間だけ表が埋まるのを待つ。`send_can_stop` / `stop_browse` の v0.5.6 の細工は不要になる。TXT レコードは静的のまま (議論メモ §5.2 の「TXT に動的な状態を載せない」は守る)。`MasterKey::derive` (Argon2、約 100 ms) と `ServiceDaemon::new` は UI スレッドから外す (#74 をこの版で解決) | 私の判断 |
| D18 | 状態モデル | `TerminalSpec` には Session がある、という前提 (約 25 か所) は崩さない。リモート端末は **`AppState.remote` (`RemoteHub`) という別の入れ物**に置き、widget tree を組むときに同じ `TerminalListItem` / `PreviewCard` / `MainTerminalContainer` に合流させる。`workspace.toml` には何も書かない (リモートが `active_terminal` のときも保存しない) | 私の判断 (調査のリスク 4) |
| D19 | 方向転換の明記 | 議論メモ §6 の「GUI は読み取り専用ステータス表示のみ、CLI first」を、この版で**「GUI がリモート端末を表示する」まで広げる**。操作系 (join / leave / role) は引き続き CLI だけ | 洋一郎さん (構想) / 私 (明記) |
| D20 | リリース | **v0.5.15** (2026-10-20 決定)。リフロー (#79 / #81) はその後 | 洋一郎さん |
| D21 | リモート端末の id | 相手の UUID を手元の `TerminalId` にそのまま使わず、**手元で新しい `TerminalId` を振る** (`(peer instance, 相手の UUID) → TerminalId` の表)。`workspace.toml` を 2 台でコピーすると両方の noriba が同じプロジェクト / 端末 UUID を持ち、`attention` / `WidgetId` / hit test / 通知 planner でローカルと衝突する (builder check 3)。`msg send <id>` に使う相手の UUID は `RemoteTerminal.remote_id` に別途持つ | 私の判断 |
| D22 | 通知の本文 | リモートの入力待ちの OS 通知にも、**相手の Claude Code の通知テキスト** (ローカルと同じ OSC 9 / 777 の本文) を載せる。`Wait.text` で wire に乗せ、待ちに入ったときの値を epoch の間は変えない。`--no-screen` の端末は本文を送らず、通知は「Waiting for input」だけ | 洋一郎さん |
| D23 | 見られている側の表示 | `msg status` に `Viewers: N` (今この noriba に繋いでいる購読者の数。端末ごとではなくプロセス単位) を 1 行足す。GUI のバッジは足さない | 洋一郎さん (出す) / 私 (形) |

## 2. 全体の構成

```
A (公開側: mac)                                   B (見る側: Windows)
┌──────────────────────────────┐                   ┌──────────────────────────────┐
│ App (UI thread)              │                   │ App (UI thread)              │
│  Phase A: sync_mirror_publish│                   │  Phase A: sync_remote_terminals │
│   join 済み端末ごとに        │                   │   inbox を drain → AppState.remote │
│   generation が進んだら      │                   │   attention 注入 → 通知 planner │
│   ScreenSnapshot を clone    │                   │   FramePolicy に「変わった」を通知 │
│        │ channel             │                   │        ▲ channel + WakeFn    │
│ MessagingHost                │                   │ MessagingHost                │
│  listener (同じ TCP port)    │  mirror 接続 (TCP) │  continuous browse (mDNS)    │
│   ├ msg: serve_peer (従来)   │ ◀───────────────  │   新しい peer → MirrorClient │
│   └ mirror: MirrorPublisher ─┼──── frames ─────▶ │     thread (1 本 / 相手プロセス) │
│      (1 thread / 購読者)     │                   │                              │
└──────────────────────────────┘                   └──────────────────────────────┘
```

### 2.1 `noriba-messaging`: ミラーのストリーム (`mirror.rs`、新規、純粋な Rust)

**ハンドシェイク (`net.rs` を拡張)**: サーバは今までどおり 32 バイトのノンスを送り、クライアントのノンス + 証明を読む。証明の照合を `CLIENT` → 失敗なら `MIRROR-CLIENT` の順に試し、どちらが合ったかで接続の種類を決める (`HandshakeKind::Message | Mirror`)。ミラーならサーバの証明は `MIRROR-SERVER` ラベルで返す。古い noriba (v0.5.x) は `CLIENT` しか知らないので、ミラーの接続は証明の不一致で閉じる。見る側はこれを「相手が古い」と記録し、その peer には 60 秒バックオフ (再試行の嵐にしない)。
**鍵**: `derive_session_key` の結果から HKDF で `k_c2s = HKDF(session, "noriba-mirror-c2s")`、`k_s2c = HKDF(session, "noriba-mirror-s2c")`。
**フレーム**: `[4B len BE][ciphertext]`。nonce は送らず、方向ごとの **u64 カウンタ** (12 バイトの nonce = 4 バイトのゼロ + カウンタ BE) を両端で数える。復号に失敗したら接続を閉じる (再生・並べ替え・反射はここで止まる)。`len` の上限は 4 MB (`MAX_MIRROR_FRAME`)。
**ペイロード** (postcard で直列化、`#[non_exhaustive]` ではなく `Unknown` を許す version 付き enum):

```rust
pub const MIRROR_VERSION: u16 = 1;

pub enum MirrorFrame {
    /// 両方向、接続の最初の 1 フレーム。
    Hello { v: u16, instance: [u8; 16], host: String, os: HostOs, app_version: String },
    /// 見る側 → 公開側: 画面が欲しい端末 (全置換)。
    Wants { terminals: Vec<[u8; 16]> },
    /// 公開側 → 見る側: join 済み端末の状態 (join / leave / 変化のたびに。最初は全部)。
    Terminals { all: Vec<TerminalState> },
    /// 公開側 → 見る側: 端末が leave / 閉じた。
    Gone { terminal: [u8; 16] },
    /// 公開側 → 見る側: 画面。`full` なら全行、そうでなければ変わった行だけ。
    Screen { terminal: [u8; 16], generation: u64, cols: u16, lines: u16, full: bool,
             rows: Vec<(u16, WireRow)>, cursor: WireCursor },
    /// 両方向、5 秒ごと。
    Heartbeat,
}

pub struct TerminalState {
    pub id: [u8; 16], pub name: String, pub role: String, pub cols: u16, pub lines: u16,
    pub status: WireStatus,            // Unknown | Idle | Running | Finished | Dead
    /// 入力待ちなら Some。`epoch` は公開側が待ちの**開始ごとに 1 増やす**番号 (安定)、
    /// `age_ms` はその時点の経過時間。見る側は epoch が変わったときだけ `since` を作り直す
    /// (fact check B / C: 経過ミリ秒だけだと毎フレーム「変わった」ことになり、`since` が揺れて
    /// `OsNotifyPlanner` が通知を連発する)。変化の比較は `age_ms` を除いて行う。
    pub waiting: Option<Wait>,
    pub shares_screen: bool,           // `--no-screen` なら false
}
/// `text` は待ちに入ったときの通知本文 (OSC 9 / 777 の文章、ローカルの通知と同じ出どころ)。
/// `--no-screen` の端末では常に None (D22)。epoch の間は変わらない。
pub struct Wait { pub epoch: u64, pub age_ms: u64, pub text: Option<String> }
pub struct WireRow { pub cells: Vec<WireCell>, pub wrapped: bool }
pub struct WireCell { pub text: String /* ch または cluster */, pub fg: WireColor, pub bg: WireColor, pub attrs: u8 }
pub struct WireCursor { pub col: u16, pub row: u16, pub visible: bool, pub style: u8 }
```

`noriba-terminal` には serde を足さない: `Row` ↔ `WireRow` の変換は `noriba-messaging` 側の関数 (`from_rows` / `to_rows`) で行い、`noriba-messaging` が `noriba-terminal` に依存する (今は依存していないので、依存の向きは下向きのまま)。差分は公開側が「前回その購読者に送った行」と `Row` 単位で比べて作る (`Row` に `PartialEq` を足す。`Cell` は既に比べられる)。cols / lines が変わったら `full`。差分が空 (viewport の移動など、`content_generation` は進むが live の行は同じ) なら `Screen` を送らない。
`Hello.instance` は host 作成時に作る 16 バイトの乱数 (新しい状態。今ある `mdns_instance` は端末ごとの文字列で別物)。`postcard` と、`hkdf` (既に依存) を使う。

**心拍と寿命**: 両端が 5 秒ごとに `Heartbeat`。15 秒 (`MIRROR_STALE`) 何も来なければ見る側は「古い」(§2.4)、公開側は接続を閉じる。ハンドシェイクだけ `DeadlineStream` (3 秒) で囲み、その後は読み取りタイムアウトを `MIRROR_STALE` にする。

### 2.2 公開側 (`noriba-gui/src/messaging/host.rs` を拡張、`messaging/mirror_publish.rs` 新規)

- listener の accept 後、`serve_peer` の中でハンドシェイクの種類を見て分岐する。ミラーなら `MAX_MIRROR_PEERS` (8) の別枠で数え、`MirrorPublisher` スレッドに渡す。同じ `instance` (Hello) からの 2 本目は古い方を閉じる。
- `MirrorPublisher` は 1 購読者 1 スレッド: 読み (Wants / Heartbeat) と書き (UI スレッドからの channel) を 1 本のループで回す (読みは `MIRROR_STALE` のタイムアウト付き、書きは `recv_timeout` 5 秒で心拍)。`MessagingHost::drop` は join しない (今と同じ): shutdown フラグで次のタイムアウトに抜ける。
- **UI スレッド (Phase A `sync_mirror_publish`)**: 購読者が 1 人以上いる host について、join 済み端末ごとに
  1. 状態 (`TerminalState`) を前回送った値と `age_ms` を除いて比べ、変わっていれば `Terminals`。名前は `TerminalSpec::display_name` (全 UI 共通の規則)。`waiting` は `AppState::attention` の `since` から (`epoch` は host が端末ごとに持つカウンタで、`Attention::Waiting` に入った瞬間に 1 増やす)。
  2. 誰かが `wants` している端末で `Session::content_generation()` が進み、前回の送信から 100 ms (`MIRROR_MIN_INTERVAL`) 以上経っていれば、`Terminal` の**今映っている行** (スクロール位置ではなく live の行。新しい accessor `Terminal::live_rows() -> impl Iterator<Item = &Row>`、`live_top` は private のまま) とカーソル (`cursor_screen_position` は `(row, col)` の順で返すことに注意 / `cursor_visible` / `cursor_style`) を clone して publisher の channel に送る。clone は行数 × 桁数の `Cell` のコピー (`text` は `Arc`) で、200×50 で数十 µs。差分計算とエンコードは publisher スレッド。
  3. 100 ms 未満で来た変化は次のフレームに持ち越す: `Window::request_frame_at(Instant::now() + MIRROR_MIN_INTERVAL)` (`App::arm_frame_deadline` に新しい `DeadlineKind::Mirror` を足して通す。`request_frame_after_render()` は引数を取らず「次のフレーム」なので使わない: 毎フレーム起きてしまう)。
- `join` / `leave` で `Terminals` / `Gone` を即送る。`--no-screen` の端末は `shares_screen: false` で、`Wants` に入っていても行を送らない。
- `TerminalMessagingInfo` に `share_screen: bool` を足し、`msg status` に `Screen: shared | off` を出す。IPC (`noriba-viewer` の protocol) は追加だけで version は上げない (v0.5.7 と同じやり方)。

### 2.3 見る側: 発見と接続 (`messaging/mirror_watch.rs` 新規)

- **常時の host**: `sync_messaging_hosts` を「passcode のあるプロジェクトすべてに host がある」状態を保つように変える (今は `msg` 要求で初めて作る)。`ensure_messaging_host` は今までどおり理由を返す。鍵の導出と `ServiceDaemon::new` は**専用スレッドで**行い、出来上がった host を channel で UI に渡す (`App.messaging` には出来てから入る。`msg` の IPC 要求が来たら今までどおり待つ: 出来るまで `ensure_messaging_host` は「starting」を返し、CLI は 5 秒の範囲で再試行する)。#74 はこれで閉じる。join がない host は mDNS に**何も登録しない** (今と同じ。#60 の「stealth」の方向は変えない: browse の問い合わせは出る)。
- **止めない browse と peer 表**: host ごとに `DiscoveryService::browse_peers_continuous(project_hash, sink)` (新規) を 1 本。`ServiceResolved` で `DiscoveredPeer` を host の `PeerTable` (`Arc<Mutex<…>>`、端末 id → 記録。同じ端末の複数の `ServiceResolved` はアドレスを**合併**する: mdns-sd はインターフェースと IP 族ごとに別々に答える、v0.5.6) に入れ、`ServiceRemoved` で外す。`stop_browse` は呼ばない (mdns-sd 0.21.5 は `service_queriers: HashMap<ty_domain, Sender>` で種類ごとに listener 1 本、`StopBrowse` がそれと再送とキャッシュを消す)。**`browse_peers_until` は削除**し、`msg list` は表のスナップショットを返し、`msg send` の `select_targets` / `plan_deliveries` は表を読む (相手がいなければ `discovery_wait` の間、表の変化を待つ。`send_can_stop` と `stop_browse` 周りの v0.5.6 の細工は消える)。MSG-019 (後から作られた daemon が古い join を見つける) は「新しい host の常時 browse が、既に join 済みの相手を表に入れる」として残す。mdns-sd の既定 TTL は SRV / A が 120 秒、PTR / TXT が 4500 秒で、SRV が切れた時点で `ServiceRemoved` が来る: 「TTL 切れで消える」は約 2 分。
- **peer = 相手の noriba プロセス** (addr + port)。同じ port の複数の記録 (端末ごと) は 1 つの peer にまとめる。接続は `candidate_addrs` の順 (v0.5.6 と同じ: loopback → 私設 IPv4 → その他)。失敗したら 5 → 10 → 20 → 60 秒のバックオフ。相手が古い (ハンドシェイク拒否) なら 60 秒固定。
- **自分の除外**: Hello の `instance` が自分の host の `instance` (host 作成時の乱数 16 バイト) と同じなら閉じる (loopback で自分の記録を見つけるため)。同じホストの別プロセスは別の `instance` なので映る (成功の基準 7)。
- **受信**: `MirrorClient` スレッドが frames を読み、`Arc<Mutex<RemoteInbox>>` に書いて `wake()`。inbox は端末ごとに「最新の状態」「最新の画面 (差分は inbox で前の行に当てて**全行**に戻す。UI には常に全行を渡す)」を持ち、UI が drain するまで新しい方で上書き (最新優先)。
- **Wants**: UI が `sync_remote_terminals` の最後で「今 Carousel かメイン領域に出ているリモート端末」を計算し、前回と違えば `Wants` を送る (channel → `MirrorClient` スレッド)。

### 2.4 見る側: 状態モデル (`state/remote.rs` 新規)

```rust
pub struct RemoteHub { pub terminals: HashMap<TerminalId, RemoteTerminal> }

pub struct RemoteTerminal {
    pub id: TerminalId,          // 手元で振った id (WidgetId / hit test / attention の鍵。D21)
    pub remote_id: [u8; 16],     // 相手側の UUID (`msg send <id>` の宛先、表示用の短縮 id)
    pub project: ProjectId,      // どの手元のプロジェクトの host で見つけたか
    pub peer: PeerKey,           // addr + port + instance
    pub host: String, pub os: HostOs, pub role: String, pub name: String,
    pub cols: u16, pub lines: u16,
    pub status: WireStatus, pub waiting_since: Option<Instant>,
    pub shares_screen: bool,
    pub rows: Vec<Row>, pub cursor: WireCursor, pub generation: u64,
    pub last_frame: Instant,     // 心拍を含む最後の受信
    pub link: LinkState,         // Live | Stale (15 s) 
}
```

- **Phase A `sync_remote_terminals`** (`run_notification_syncs` より**前**: attention の注入が通知 planner に間に合うように): inbox を drain → `RemoteHub` を更新 → `AppState::attention` のリモート id の項目を揃える: `waiting` の **`epoch` が前回と違うときだけ** `since = now - age_ms` を計算して `Attention::Waiting { since, source: Notification }` を入れ、同じ epoch なら触らない (`OsNotifyPlanner` は `(tid, since)` を鍵に「新しい待ち」を判定するので、`since` が揺れると通知が連発する)。同時に `Wait.text` を planner の `FrameInput.texts` に **epoch が変わった 1 回だけ** `(tid, NotificationText)` として流す (ローカルの `take_notification_text` と同じ入口。D22)、`None` なら削除 → 変化があれば `FramePolicy::note_external_change()` (新規 API。今は `note_changes(fed, reaped)` しかなく、PTY 以外の理由で画面が変わったことを伝える口がない) で macOS の部分フレームを止める → `Wants` を計算。
- **消える条件**: `Gone`、mDNS の `ServiceRemoved` (Goodbye か TTL 切れ)、接続が閉じたあと peer が再び見つからない。接続が切れただけなら `Stale` で残す (D11)。消えるときは `forget_terminal_notifications` と同じ片付け (通知・attention)。`active_terminal` がそれなら、同じプロジェクトのローカルの端末に戻す。
- **自分のプロジェクトの判定**: `project_hash` の一致 (TXT) だけで決める。passcode が違えばハンドシェイクで落ちるので、表示には**認証済みの接続から来た端末だけ**が入る (TXT の `id` / `role` / `host` は表示に使わず、Hello / `Terminals` の値を使う。TXT は接続先を知るためだけ)。

### 2.5 見る側: 表示 (`widget_tree/build.rs`、`app/render.rs`、`app/draw/*`、`noriba-gallery`)

- **サイドバー**: プロジェクトの端末行の**後ろ**に、そのプロジェクトのリモート端末を `host`、`name` の順で並べる。`TerminalListItem` に `remote: Option<RemoteMark>` (OS アイコン + stale) を足し、名前の前に OS アイコン、行の左端に点線 (または薄い枠) で「リモート」を示す。折りたたんだレール (v0.5.1) も同じ `WidgetId` の規則 (`TerminalListItem(tid)`) に乗る: レール専用の id は足さない。行の列挙は `build_widget_tree` / `build_rail_rows` (`widget_tree/build.rs`) と `draw/sidebar.rs` の**両方**が `project.terminals` を直接回しているので、「ローカル + リモート」を返す 1 つの helper (`AppState::terminal_rows(pid)`) を作って両方から使う。
- **PreviewCarousel**: 同じ順でカードを足す。`PreviewCard` にも `remote`。カードの中身は `paint_card_grid` (`widget_tree/draw/preview.rs`) が `GridDrawContext.remote` (`widget_tree/draw/mod.rs` の struct に足す) から行を取って描く (Session が無い → 今は `false` を返して fake backdrop。リモートなら行がある)。✕ (close) は**出さない** (閉じる操作は相手側の `leave`)。
- **メイン領域**: `active_terminal` がリモートなら `paint_active_grid` (`widget_tree/draw/main_terminal.rs`) が `RemoteHub` の行を描く。相手の cols × lines が手元のコンテナより大きければ **縮小して全体を収める** (`ScaledTerminalRenderer` を流用。今は `cursor: None` 固定なので、カーソルを渡せるように広げる。拡大はしない)、小さければ 1:1 で左上から (余白は背景)。カーソルは**常に中抜きのブロック** (`focused = false` が中抜きにするのは `Block` だけなので、相手の `Underscore` / `Bar` も `Block` に置き換える。読み取り専用の印として一貫する)。選択・IME・スクロールバーは無し。ヘッダの status label を `🍎 penkichi-2860 · claude (mac) · 読み取り専用 · 最終更新 N 秒前` にする (`header_status_label`、`messaging/header.rs`。`apply_session_badges` は Session からしかラベルを作らないので、リモートの分岐を足す。`最終更新` は時間で変わるので、表示中は `request_frame_at(now + 1 s)`)。
- **選択**: `AppState::set_active_terminal` は `find_project_of(tid)` が `None` だと何もしない (リモートの id は `project.terminals` にいない)。`find_project_of` / `find_terminal` の約 26 か所のうち、クリック・通知クリック・`ensure_preview_visible`・`set_active_project`・Carousel のスクロールの経路は **リモートも引ける helper** (`AppState::project_of_any(tid)`、`display_name_of_any(tid)`) に替える。それ以外 (spawn / close / Reconnect / 永続化 / ビューア) はローカル専用のままでよい。
- **バッジ**: `TerminalBadges` は `running` / `attention` / `dead` をリモートの状態から埋める (`apply_session_badges` に `remote` を渡す)。`BadgeKind` に `RemoteMac` 🍎 / `RemoteWindows` 🪟 / `RemoteLinux` 🐧 / `RemoteStale` 🔌 を足す。messaging のバッジ (⚡ / ⏸️) はリモートには付けない (向こうの join の性質であって、手元から送れるかどうかは `msg list` で分かる)。
- **色**: `Color::Indexed` / `Default` は**手元のテーマ**で解決する (相手の見た目を完全に再現しない。R3)。
- **入力**: `active_terminal` がリモートのときキー / 文字 / ペースト / マウスの PTY 向け経路を**捨てる** (フレーム要求もしない)。門は `App::send_key_repeated` (`app/input/keyboard.rs`) の入口と `send_as_paste` / `paste_into`、マウスの PTY 書き込み (`app/input/mouse.rs`) に置く: `handle_key` は今でも `find_terminal` に失敗して何も送らないが、その後の `schedule_frame_after_key` が `invalidate()` してしまうので、手前で返す。ショートカット (端末の切り替え、設定、サイドバーの開閉) は今までどおり。右クリックのペーストも無し。Ctrl+Shift+W (閉じる) は何もしない。
- **選択と focus**: クリックで `active_terminal` にできる。ビューアはリモートには開かない (`view open` の IPC は手元の端末からしか来ない)。
- **通知**: `OsNotifyPlanner` はそのまま。ラベルの closure (`app/os_notify.rs`、今は `find_project_of` + `find_terminal` だけで、`None` だと planner が黙って捨てる) と `on_os_notification_clicked` (`find_terminal` が `None` なら早期 return) を、上の `*_of_any` helper でリモートの id も引けるようにする。文言は `🍎 penkichi-2860 · claude (mac)` + 相手から届いた本文 (`Wait.text`、無ければ「Waiting for input」。D22)。クリックでプロジェクトを開き `active_terminal` にする。
- **テーマ / 設定**: 設定項目は足さない。将来 `[messaging] show_remote_terminals = false` を足す余地は残す (今回は作らない)。

### 2.6 CLI とスキル

- `noriba-cli msg join [--no-screen]`: 新フラグ。`msg status` に `Screen: shared | off` と `Viewers: N` (D23。この noriba に繋いでいるミラーの購読者数。`MessagingHost` が `AtomicUsize` で数え、`status` の IPC 応答に載せる)。`msg list` の表は peer 表から出す (列は変えない。#59 は別)。
- `skills/noriba-messaging/SKILL.md`: Joining の節に「join すると、同じプロジェクトの他のマシンの noriba に**この端末の画面と入力待ちの通知文が映る** (読み取り専用)。見せたくなければ `--no-screen`」を足し、`msg status` の出力例 (`Screen:` / `Viewers:`) を更新する。`~/.dotfiles/claude/skills/` にもコピーする。

## 3. 動きの流れ (代表例)

1. **Windows 起動**: プロジェクト `noriba` に passcode がある → 専用スレッドで鍵導出 + mDNS daemon → host が `App.messaging` に入る → browse 開始。まだ誰も join していないので mDNS には何も登録しない。
2. **mac で `msg join --role mac --auto-enter`**: mac の host が記録を登録 (今までどおり)。Windows の browse が `ServiceResolved` → peer 表に (addr, port) → `MirrorClient` が接続 → `MIRROR-CLIENT` でハンドシェイク → `Hello` 交換 → mac が `Terminals { all: [claude (mac)] }` を送る → Windows の inbox → Phase A で `RemoteHub` に入り、サイドバーに `🍎 claude (mac)`、Carousel にカード → Carousel に出ているので `Wants { [id] }` → mac が `Screen { full: true }` を送る → カードに画面が出る。
3. **mac の Claude Code が許可を求めて止まる**: mac の attention が `Waiting` → 次の `sync_mirror_publish` で `Terminals` (waiting_for_ms) → Windows の `sync_remote_terminals` が `AppState::attention[id] = Waiting` → バッジ ✋、`OsNotifyPlanner` がトースト → クリックで Windows の noriba が前面、`active_terminal = id`、メイン領域に質問文。
4. **Windows の端末で `msg send --role mac y`**: 今までどおり (別の 1 往復接続)。mac の画面が進む → generation が進む → 100 ms 以内に `Screen { full: false, rows: [変わった行] }` → Windows の画面が追従。
5. **mac の noriba を ✕ で閉じる**: `unregister` の Goodbye → Windows の `ServiceRemoved` → 行が消える。Wi-Fi を切っただけなら 15 秒後に `Stale` (🔌) で残り、記録の TTL (mdns-sd の既定 ~120 s) で消える。

## 4. テスト

- **`noriba-messaging` (純粋な Rust)**: ハンドシェイクの 2 種のラベル (旧ラベルのみのサーバはミラーを拒否する / 旧クライアントは今までどおり通る)、方向別の鍵が異なる、カウンタ nonce (順序違い・再送・反射したフレームは復号に失敗して接続が閉じる)、4 MB 超のフレームは拒否、`MirrorFrame` の postcard 往復と未知の variant、`Row` ↔ `WireRow` の往復 (cluster / 全角 / 色 / attrs)、差分の作成と適用 (全行 = 元の行)。
- **`noriba-gui` (AppState レベル、`App::new_test_app`)**: リモート端末がサイドバー (展開 / レール両方) / Carousel / メインに出る (widget tree)、クリックで `active_terminal` になる (`set_active_terminal` の経路)、キー / ペースト / 右クリックが PTY 経路に流れず**フレーム要求も出ない** (invalidation counter)、attention の注入で `OsNotifyPlanner` が通知を 1 回出し (同じ epoch の状態が 10 回来ても 1 回)、クリックで選ばれる、`Gone` / `ServiceRemoved` で消えて `active_terminal` が戻る、Stale の判定、自分の instance の除外、`Wants` が表示中の端末だけになる、cols/lines の違いで縮小される (geometry のテスト)、`FramePolicy` がリモートの更新で部分フレームを選ばない。
- **end-to-end (1 プロセス)**: 2 つの `MessagingHost` (`DiscoveryService::disabled()`、peer を手で登録) と `FakePty` で、join → 接続 → 画面 → 変化 → 差分 → leave までを通す。mDNS の実往復は v0.5.5 と同じく「別の daemon から」(MSG-019 の形) で 1 本。
- **pixel**: サイドバー + Carousel + メイン領域にリモート端末が出ている場面を 1 つ (両 OS で bless)。
- **QA manifest**: `docs/qa/messaging.toml` に `auto` 行 (上のテストに紐づけ)、`manual` に「実機 2 台での通知クリック」「Wi-Fi を切って Stale → TTL で消える」。
- **性能**: 200×50 の画面で Ink の全画面書き換えが毎フレーム来ても、送信は 10 Hz に抑えられ、1 フレームの差分が 100 KB 未満であることを計測で確認 (ベンチではなく `tracing` の計測で一度記録)。

## 5. 実装に残す判断 (builder に任せる)

- `mirror.rs` の中のモジュール分割、`MirrorPublisher` / `MirrorClient` のスレッド名と channel の深さ (`JOB_QUEUE_DEPTH` に倣う)。
- `WireCell.attrs` のビット割り当てと `WireColor` の表現。`WireStatus` / `HostOs` の variant 名。
- 縮小描画の実装 (`ScaledTerminalRenderer` の流用か、`GridPainter` に scale を渡すか)。
- サイドバーの「リモート」の見た目の細部 (点線か薄い枠か、OS アイコンの位置)。モックアップ A の意図は「同じ列、でも一目で向こうだと分かる」。
- 心拍・Stale・バックオフの定数名と置き場所 (`host.rs` の `PEER_DEADLINE` の隣)。
- 非 Windows / 非 macOS の `HostOs` (Linux は将来の値として variant だけ用意)。

## 6. リスクと対策

| # | リスク | 対策 |
|---|---|---|
| R1 | **見られる範囲が広がる**: passcode を持つ人は今まで join 済み端末に「書く」だけだったが、これからは「読む」こともできる。秘密情報が画面に出る | D7 (洋一郎さんの決定)。`--no-screen` を用意し、SKILL.md と `msg status` で見えることを明示。TXT ではなく認証済みストリームでしか流さない |
| R2 | ストリームの暗号: 既存の 1 フレーム経路は乱数 nonce・同じ鍵の双方向で、長生きする接続では再生 / 反射ができる | D14: 方向別の鍵 + カウンタ nonce + 別ラベル。既存の `msg send` 経路は触らない (#62 のチャネルバインディングは別 Issue のまま。ミラーも同じ弱さを継ぐことを明記) |
| R3 | 色・フォント・サイズは手元のテーマで解決するので、相手の見た目と一致しない。相手のグリッドが大きいと縮小されて読みにくい | 読む目的には足りる。縮小は「全体を収める」優先。拡大はしない。将来「1:1 でスクロール」を足す余地 |
| R4 | 帯域: Ink 系は毎秒何十回も全画面を書き直す | D15: 100 ms に 1 回、行差分、最新優先、`Wants` した端末だけ。計測を 1 回記録 (§4) |
| R5 | 起動コスト: passcode のあるプロジェクトごとに Argon2 (約 100 ms) + mDNS daemon を起動時に | D17: 専用スレッド (#74 を解決)。browse は 1 host 1 本。省電力の影響は実機で確認 (manual) |
| R6 | 常時 browse は #60 (stealth) と逆方向に見える | 登録は join のときだけ (変えない)。browse の問い合わせだけが出る。設計書に明記、#60 に「見る側の browse は対象外」と書く |
| R7 | 相手が黙ったとき (スリープ、Wi-Fi 断) の判定 | 心拍 5 秒 / Stale 15 秒 / TTL で消える (D11)。Stale でも最後の画面を残す |
| R8 | 両マシンで通知が鳴る | D9 (最初の版は許容)。将来「相手で既読なら消す」を足せるように、`Terminals` の `waiting_for_ms` が `None` になれば planner が消す (今の契約のまま) |
| R9 | 相手の UUID と手元の端末 / 別の相手の端末の衝突 (`workspace.toml` のコピーで現実に起きる) | D21: 手元で新しい id を振り、`(peer instance, 相手 UUID)` で引く。同じ peer から同じ UUID が 2 回来たら同じ手元 id に当たる (再接続で行が増えない) |
| R17 | `msg list` / `msg send` の答え方が変わる (使い捨て browse → 常時の peer 表) ので、v0.5.5 / v0.5.6 の発見まわりのテスト (MSG-019 ほか) と `docs/qa/messaging.toml` の該当行を書き直す | 行の題名が主張する性質 (「後から来た daemon が見つける」「使えないアドレスで止まらない」) は変えずに、証明の仕方を peer 表に置き換える。`qa lint` を通す |
| R10 | `TerminalSpec` と Session の前提を崩す箇所 (`sessions.get(tid)` 約 25 か所) | D18: 別の入れ物。`sessions.get` の miss は今も描画が許容している。入力経路だけ明示的に捨てる (§2.5) |
| R11 | join の永続化がない (#65) ので、相手の noriba 再起動で行が消える | 想定どおり。#65 が入れば自然に戻る |
| R12 | IPv4 のみ (#64) | 今の messaging と同じ |
| R13 | mDNS の偽レコードで接続の試行を誘われる | ハンドシェイクで落ち、バックオフ (5〜60 秒) で上限。`MAX_MIRROR_PEERS` は認証後の数 |
| R14 | 公開側が 100 ms ごとにフレームを予約すると、出力の多い端末で noriba 全体のフレームが増える | 既に PreviewCard が 100 ms で描き直している。購読者がいない host は何もしない。`request_frame_at` (期限は最も早いものに合流) を使い、`request_frame_after_render` (次のフレーム) は使わない。実測で問題なら `wants` のある端末だけに限る (既にそう) |
| R15 | 「端末 = `project.terminals` の `TerminalSpec`」を前提にした経路 (`set_active_terminal`、通知のラベル、Carousel の表示位置、レールの行数) がリモートを黙って無視する | §2.5 の `*_of_any` helper と `terminal_rows(pid)` に寄せ、AppState レベルのテストで「クリックで選べる」「通知が出てクリックで選ばれる」を証明する (§4)。`app/render.rs` (992 行) と `messaging/host.rs` (797 行) は guideline 近くなので、新しい経路は新しいファイルに置く |
| R16 | `OsNotifyPlanner` は `(tid, since)` で新しい待ちを判定するので、リモートの `since` が揺れると通知が連発する | `Wait.epoch` (§2.1) と「epoch が変わったときだけ `since` を作る」(§2.4)。テスト: 同じ epoch の `Terminals` が 10 回来ても通知は 1 回 |

## 7. 文書と後片付け

- 完了時: `docs/history.md` にリリースの節、`CLAUDE.md` の「Terminal messaging」に不変条件 (ミラー接続は別ラベル・別上限・カウンタ nonce / `RemoteHub` は Session を持たない / リモートの attention は注入で、手元の tracker は触らない / `stop_browse` を常時 browse に呼ばない) を足す。
- 議論メモ §6 の「GUI は読み取り専用ステータス表示のみ」の方向転換を `docs/adr/` に 1 本 (D19)。
- Issue: 本設計書の承認後に Feature を起票し、#74 / #60 / #62 / #65 に関連を書く。
