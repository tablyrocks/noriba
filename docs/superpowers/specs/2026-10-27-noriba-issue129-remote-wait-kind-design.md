# リモート端末の待ち種別 (WaitKind) と `msg=` の通知 (Issue #129) — 設計書 (Spec)

- 日付: 2026-10-27
- 対象リリース: v0.5.25 (画像ビューア #47 は v0.5.26 へ。§6)
- 関連:
  - Issue [#129](https://github.com/tablyrocks/noriba/issues/129) (本件)
  - 土台: リモート端末表示 #87 (v0.5.15) [`2026-10-20-noriba-remote-terminal-view-design.md`](2026-10-20-noriba-remote-terminal-view-design.md)、リモート返信 v0.5.17 [`2026-10-22-noriba-v0.5.17-remote-input-design.md`](2026-10-22-noriba-v0.5.17-remote-input-design.md) (版の門 D16)
  - OSC 7501 ステータス #112 (v0.5.21) [`2026-10-24-noriba-issue112-osc7501-program-status-design.md`](2026-10-24-noriba-issue112-osc7501-program-status-design.md) (D7: `msg=` は OS 通知本文とリモートの待機サマリに使う)
  - OS 通知 v0.5.2 [`2026-10-09-noriba-v0.5.2-os-notifications-design.md`](2026-10-09-noriba-v0.5.2-os-notifications-design.md)
  - ルール: `.agents/rules/invariants.md` §11 (通知)、§13 (メッセージング / リモート表示)
- 状態: 洋一郎さん承認済み (Approved、2026-10-27、builder check 済み)

---

## 1. 目的と背景

同梱 ConPTY (#124、v0.5.23) で Windows でも OSC 7501 が届くようになり、エージェントを動かしているマシンでは ✋ / ❓ / 🔑 / ✅ / ❌ のバッジが出る。ところが、そのターミナルをメッセージングに join させて**別のマシンから見ている** (#87) と、どの種別も ✋ 「Waiting for input」になる。洋一郎さんがこれに気づいたのは「向こうのマシンのエージェントが**何を**待っているのか知りたくて画面を見ていた」場面で、✋ 一律では「許可待ちなのか、質問なのか、もう終わったのか」が分からない。

原因はリモート表示 (v0.5.15) が OSC 7501 (v0.5.21) より前に作られ、「待ちは 1 種類」という前提のまま残っていることである。

| 層 | 場所 | 状態 |
|---|---|---|
| 発行側の attention | `attention/tracker.rs` | OSC 7501 で `Attention::Waiting { kind }` を Permission / Question / Auth / Done / Error に設定する |
| 発行側の wire 化 | `App::terminal_state_of` (`app/mirror_publish.rs`) | `waiting_since` と epoch と text だけを詰め、kind を捨てる |
| wire 型 | `Wait` (`noriba-messaging/src/mirror/wire.rs`) | `epoch / age_ms / text` のみ |
| 見る側の attention | `App::apply_terminals` (`app/remote.rs`) | 全リモートの待ちを `WaitKind::Permission` で入れる |
| 見る側のヘッダ | `remote_status_label` (`messaging/header.rs`) | `wait_kind = None` で「✋ Waiting for input」固定 |
| 見る側のサイドバー / カード | `app/badges.rs` | `Attention::wait_kind` を読むので attention が直れば追従する |

調査でもう 2 つ分かった。

1. **OS 通知の本文が種別を言わない**。通知 planner (`os_notify/planner.rs`) は「新しい待ち」を `(端末, since)` で判定し、本文はエージェントの文章か、無ければ `FALLBACK_BODY` = "Waiting for input" である。手元でもリモートでも、✅ の通知が "Waiting for input" と出る。同じ待ちの中で種別だけ変わる (✋ → ❓、✋ → ❌: tracker は `since` を保ったまま kind を差し替える) と、どちら側でも 2 回目の通知は出ない。
2. **OSC 7501 の `msg=` が通知に流れていない**。v0.5.21 の spec D7 は「`msg=` は OS 通知本文とリモート端末の待機サマリ専用」と決めたが、`ProgramStatusEvent.message` を読む場所が `noriba-gui` にない (`vt/osc.rs` はパースして `program_status_events` に積むだけ、`Session::observe_attention` は OSC 9 / 777 / 99 の `take_notifications` しか本文にしない)。history の「msg= 付きで通知」は実装と食い違っている。ATTN-012 (手動) は「msg= テキストが出る」を期待している。

洋一郎さんの要望 (2026-10-27 の会話):
- リモート側でも種別のバッジと文言が出ること
- 種別が変わったとき (✅ / ❌ になったときを含む) に OS 通知を受け取りたい
- 手元側の通知文言と「種別の変化で再通知」も同じ修正に含める
- `msg=` を通知本文に流す修正 (v0.5.21 D7 の実装) も含める

## 2. ゴール / 非ゴール / アンチゴール

### ゴール
- G1. リモート端末の待ち種別が発行側と同じになる: サイドバー行、プレビューカード、プロジェクトレールの集計 (waiting / done / errors)、メインヘッダの文言とトーン。発行側で種別が変わるたびに見る側も追従する (最初の種別で固まらない)。(`Ctrl+Shift+J` の巡回は `since` 順で種別を見ないので変更なし。)
- G2. OS 通知が「何を待っているか」を言う: 本文はエージェントの文章 (OSC 7501 `msg=`、無ければ OSC 9 / 777 / 99 の文章)、それも無ければ種別ごとの定型文。手元の端末もリモートの端末も同じ規則。
- G3. 同じ待ちの中で種別が変わったら通知をもう一度出す (手元もリモートも)。
- G4. 旧版 (<= 0.5.24) の noriba と混在しても接続が切れない。旧い見る側は今までどおり ✋ を見る。旧い発行側を見る新しい側は ✋ のまま (情報がないので)。

### 非ゴール
- OSC 7501 の `progress=` / `id=` / `title=` の表示 (メインヘッダは D7 どおり定型文のまま)。
- 見る側でリモート端末の ✅ / ❌ を「見たら消す」(手元の `acknowledge` 相当)。リモートの attention は発行側の待ちが終わったときだけ消える (今のまま。§4.3 D8)。
- `Hello` の変更、`MIRROR_VERSION` の変更。
- 通知のクリック動作、グループ化、音の変更。

### アンチゴール (こうなったら失敗)
- 新しい見る側が旧い発行側に繋いで、あるいは旧い見る側が新しい発行側に繋いで、`Terminals` をデコードできずに接続 (= 画面の共有) が切れる。
- 同じ epoch の `Terminals` が繰り返し届くだけで通知が連発する (#87 R16 の再発)。
- `os_notifications_hide_body` (Hide Message) でエージェントの文章が漏れる。
- 旧い `MirrorFrame` variant のバイト列が変わる。

## 3. 制約

- `.agents/rules/` に従う (単一行英語コミット、1,000 行ガイドライン、両 OS で型検査、Dual-Gate リリース)。`invariants.md` §13 の「`MIRROR_VERSION` は 1 のまま、`Hello` は不変、新しい `MirrorFrame` variant は末尾に追加」を守る。
- 作業ブランチは `feat/remote-wait-kind` (main 直コミット禁止)。push、PR、tag は洋一郎さんの明示指示を待つ。
- 洋一郎さんが使用中の `noriba.exe` には触れない。テストは実データに触れない (`cross-platform.md` の hermetic 規約)。
- postcard は自己記述でない: 既存の型にフィールドを足すと旧版が誤デコードする。

## 4. 方式

### 4.1 wire: 種別を運ぶ新しいフレーム

`crates/noriba-messaging/src/mirror/wire.rs`:

```rust
/// The kind of a wait, as the viewer shows it (mirrors `noriba_gallery::WaitKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WireWaitKind { Permission, Question, Auth, Done, Error }

pub enum MirrorFrame {
    // ... 既存の variant はそのまま (Hello, Wants, Terminals, Gone, Screen, Heartbeat, Input, InputResult)
    /// v0.5.25: `Terminals` plus the kind of each listed wait; sent instead of
    /// `Terminals` to a viewer whose `app_version` passes `supports_wait_kind`.
    TerminalsV2 {
        all: Vec<TerminalState>,
        kinds: Vec<(TerminalUuid, WireWaitKind)>,
    },
}

/// First app version whose viewer decodes `TerminalsV2`.
pub const WAIT_KIND_MIN_VERSION: (u64, u64, u64) = (0, 5, 25);
pub fn supports_wait_kind(app_version: &str) -> bool  // `supports_input` と同じ比較 (数字だけ、pre-release は無視)
```

- `TerminalState` と `Wait` は変えない (旧 `Terminals` のバイト列が不変であることをテストで固定する。MSG-033 の `existing_variants_keep_their_v0_5_16_bytes` と同じ形)。
- `kinds` は **OSC 7501 が種別を決めた待ち** (`Attention::Waiting { source: Osc7501, .. }`) だけを持つ。タイトル / OSC 9 / ベル由来の待ち (source が `Title` / `Notification` / `Bell`) は載せない。「`all` にあるのに `kinds` に無い」= 種別不明 = 見る側は今までどおり ✋ 「Waiting for input」。理由 (D10): 手元のヘッダも `source == Osc7501` のときだけ kind の文言 (`✋ Action Required`) を出し、それ以外は `✋ Waiting for input` にしている (`app/badges.rs`)。これで G1「発行側と同じ」が文字どおり成り立ち、旧い発行側の経路 (`kinds` 空) と区別が要らない。`all` に無い id の kind は見る側が無視する。
- `supports_input` と `supports_wait_kind` の比較ロジックは 1 つの関数 (`version_at_least(app_version, min)`) にまとめてよい (ビルダーに委ねる)。

### 4.2 発行側 (publisher)

**購読者の版を覚える** (`crates/noriba-gui/src/messaging/mirror_publish.rs`):
- `read_loop` は購読者の `Hello` から `app_version` を取り出し (今は `..` で捨てている)、`supports_wait_kind` の結果を `register` に渡す。`Shared` は `Hello` を読む前 (writer スレッドの起動時) に作られるので、フラグは `Shared` の `AtomicBool` (`wait_kinds`) にして reader が `register` の前に立てる (`Terminals` が queue に入るのは `register` 以降なので順序は足りる)。`Subscriber` にも同じ値を持たせてよい。
- `Registry.terminals` のキャッシュと `PublishCmd::Terminals` は `(Vec<TerminalState>, Vec<(TerminalUuid, WireWaitKind)>)` を運ぶ。`publish_gone` の retain は `kinds` にも掛ける。
- writer は `shared.wait_kinds` なら `MirrorFrame::TerminalsV2 { all, kinds }`、そうでなければ今までどおり `MirrorFrame::Terminals { all }` を書く。**旧い購読者には `TerminalsV2` を 1 フレームも書かない** (テストで証明。v0.5.17 R1 と同じ)。新しい購読者の初回 replay (`register`) も同じ分岐を通る。
- ログの `"T"` 表記は `TerminalsV2` も `"T"` でよい。

**UI スレッド側** (`crates/noriba-gui/src/app/mirror_publish.rs`):
- `App::publish`: `terminal_state_of` に加えて、待っている joined 端末のうち `Attention::Waiting { source: Osc7501, kind, .. }` のものだけ `kind` を `WireWaitKind` に写して `kinds` を作る (D10)。`msg join --no-screen` の端末も含める (D13): `--no-screen` が隠すのは画面と `Wait.text` の文章で、種別は内容を漏らさない。
- **種別が変わったら古い文章を捨てる** (D11): `sync_attention_events` で、端末の attention の kind が前の frame と違い、かつこの frame に新しい文章 (`texts`) が無ければ `last_wait_text` のその端末の項目を消す。文章は種別に属する (✋「Allow Bash?」のあと `msg=` 無しで ✅ になったとき、途中から繋いだ見る側が ✅ の通知に「Allow Bash?」を見ないように)。
- **変化の検出に kind を含める**: `mirror_last_state` を `(TerminalState, Option<WireWaitKind>)` にするか、`mirror_last_kinds` を別に持ち、`same_except_age` が真でも kind が変われば `changed = true` にする。
- **同じ epoch の中の文章の更新**: 今は epoch を作った瞬間の `last_wait_text` を `mirror_wait_epochs` に凍結している。これを「`Wait.text` は常に最新の `last_wait_text` (share_screen の端末のみ)」に変え、`mirror_wait_epochs` は epoch 番号だけ持つ。`same_except_age` は text を比べるので、文章が変われば republish される。「途中から繋いだ見る側は同じ epoch と同じ文章を見る」は最新の文章に対して成り立つ。
- epoch の規則 (waiting に入るたびに 1 つ、kind の変化では進まない) は変えない。

### 4.3 見る側 (viewer)

`crates/noriba-gui/src/messaging/mirror_watch.rs`:
- `MirrorFrame::TerminalsV2 { all, kinds }` を `MirrorFrame::Terminals` と同じ経路 (truncate、`known`、`current`) で処理し、`InboxEvent::Terminals { peer, all, kinds }` にする。旧い発行側からの `Terminals` は `kinds: Vec::new()`。「peer ごとに最新の未 drain の端末一覧だけ残す」(MSG-026) は kinds ごと置き換える。

`crates/noriba-gui/src/state/remote.rs`: `RemoteTerminal` に `wait_kind: Option<WaitKind>` を足す。

`crates/noriba-gui/src/app/remote.rs` `apply_terminals` の待ちの規則 (#87 §2.4 の置き換え):

| 受信した `waiting` | 既知の epoch との関係 | 動作 |
|---|---|---|
| `Some(w)` | epoch が違う (新しい待ち) | `since = now - age_ms`、`wait_epoch`、`wait_kind = kinds の値 (無ければ None)` を設定し、`Attention::Waiting { since, source: Notification, kind: wait_kind.unwrap_or(Permission) }` を入れる。`w.text` があれば `remote_texts` に 1 回流す |
| `Some(w)` | epoch が同じ、kind か text が前回と違う | `since` と `wait_epoch` は触らない。`wait_kind` を更新し、attention の `kind` だけ差し替える。text が変わっていれば `remote_texts` に流す (kind だけ変わった場合は流さない) |
| `Some(w)` | epoch も kind も text も同じ | 何もしない (R16: 10 回届いても通知 1 回) |
| `None` | — | 今までどおり `waiting_since` / `wait_epoch` / `wait_kind` を消し、attention を外す |

- 前回の text を比べるため `RemoteTerminal` に `wait_text: Option<String>` を持つ (私の判断。`remote_texts` に流したものと同じ文字列)。
- `remote_status_label` (`messaging/header.rs`) は `remote.wait_kind` (`Option<WaitKind>`) をそのまま `main_terminal_status_label` に渡す。文言は手元と同じ (`✋ Action Required` / `❓ Question` / `🔑 Sign-in required` / `✅ Turn complete` / `❌ Error`、`None` = 種別不明 / 旧い発行側なら `✋ Waiting for input`)。既存テスト (`header.rs` の `✋ Waiting for input — 2m`) は `wait_kind: None` のまま通る。
- D8 (私の判断): 見る側で ✅ / ❌ のリモート端末を見ても attention は消さない。消すのは発行側の待ちが終わった (`waiting: None`) ときだけ。理由: 見る側だけで消すと、同じ epoch の中の次の kind 変化で復活するかどうかが曖昧になり、「ヘッダは発行側の主張」(§13) の原則とも揃わない。洋一郎さんが「見たら消したい」なら別 Issue。

### 4.4 OS 通知: 種別を言う、種別の変化で再通知

`crates/noriba-gui/src/os_notify/planner.rs`:
- `seen: HashMap<TerminalId, Instant>` を `HashMap<TerminalId, (Instant, Option<WaitKind>)>` にする。**新しい待ち** = `(since, kind)` が前回と違う端末。`since` が同じで kind だけ違う端末も新しい待ちとして投稿する (G3)。
- 本文: `body_for(text, kind, hide_body)`。優先順は「この frame の `texts` の最後の本文 → その title → 種別の定型文」。`hide_body` のときは**常に種別の定型文** (エージェントの文章は出さない)。定型文:

| kind | 定型文 (`FALLBACK_BODY` の置き換え) |
|---|---|
| Permission / `None` | `Waiting for input` (今のまま) |
| Question | `Question` |
| Auth | `Sign-in required` |
| Done | `Turn complete` |
| Error | `Error` |

- 同じ待ちで文章だけ更新された端末 (今の `updated` 経路) は今までどおり本文が変われば再投稿する。
- 投稿済み本文の比較 (`posted`) は変えない (同じ本文の再投稿はしない)。
- `FrameInput` に新しいフィールドは要らない (`waiting: &HashMap<TerminalId, Attention>` から kind が読める)。
- 手元の端末: `sync_attention_events` は kind が違う `Attention` を既に `state.attention` に入れ直しているので、planner の変更だけで G3 が成り立つ。tracker は変えない。
- タスクバーの点滅 (D12): `sync_attention_events` の `entered` (ウィンドウが非アクティブのときの `flash_taskbar_for_notify`) は、同じ待ちの中で kind が変わったときも真にする。通知と同じ合図を揃えるため。
- リモートの端末: §4.3 の規則で attention の kind が差し替わるので同じ planner で G3 が成り立つ。

通知のタイトル (`<project> / <terminal>`、リモートは `🍎 host · name`) は変えない。

### 4.5 OSC 7501 `msg=` を通知本文に流す (v0.5.21 D7 の実装)

`crates/noriba-gui/src/session.rs` `observe_attention`:
- `sync_program_status` のあと、この frame の `pending_program_status_events` のうち **`Blocked` / `Done` / `Error` で `message` が `Some` の最後の 1 つ**を `NotificationText { title: event.title, body: event.message }` として `notification_text` に入れる。`Working` / `Idle` / `Clear` の `message` は使わない (待ちではない)。
- 同じ frame に OSC 9 / 777 / 99 の通知もあったら OSC 7501 が勝つ (私の判断: 7501 の方がエージェント自身の状態に紐づく文章で、Claude Code は両方を送ることがある)。
- これで `take_notification_text` → `sync_attention_events` の `texts` → planner の本文 / `last_wait_text` → `Wait.text` → リモートの通知本文、と既存の経路をそのまま通る。`clean_text` / `sanitize` / 200 grapheme の上限はそのまま効く。
- `Session` は `message` を保持しない (header は D7 どおり定型文)。

### 4.6 版の門と番号

- v0.5.17 D16 と同じく、**ブランチの最初のコミットで `noriba-gui` / `noriba-messaging` / `noriba-viewer` の版を 0.5.25 に上げる** (`WAIT_KIND_MIN_VERSION = 0.5.25`。開発中の 2 台が互いを対応版と見られるように)。0.5.25 以降はすべてこの機能を含む。
- `mirror_test_client.rs` の既定の `app_version: "test"` は非対応版として扱われる。`TerminalsV2` を試すテストは既にある `MirrorTestClient::connect_with_version(.., "0.5.25")` を使う (新しいテスト seam は要らない)。

## 5. 互換性

| 発行側 \ 見る側 | <= 0.5.24 | >= 0.5.25 |
|---|---|---|
| <= 0.5.24 | 今まで (✋ 一律) | `Terminals` を受け取り `kinds` 空 → ✋ 一律、通知本文は定型文 "Waiting for input" |
| >= 0.5.25 | `Terminals` だけ受け取り ✋ 一律 (`TerminalsV2` は 1 フレームも届かない) | `TerminalsV2` で種別が追従 |

- `Input` / `InputResult` (v0.5.17) と `supports_input` は変えない。
- `settings.toml` / `workspace.toml` に変更なし。

## 6. 文書と QA

- `docs/qa/messaging.toml`: MSG-025 (発行側: kind の変化で republish、同じ epoch の文章更新、旧購読者に `TerminalsV2` を書かない)、MSG-027 (見る側: 同じ epoch の kind 差し替え、since 不変、通知 1 回)、MSG-030 (end to end: ✅ の通知本文) の title と tests を更新し、新しい行 MSG-038 (`TerminalsV2` の往復、旧 variant のバイト不変、`supports_wait_kind`) を足す。
- `docs/qa/os-notify.toml`: 本文の規則の行 (種別の定型文、hide_body は種別の定型文) を更新、「種別の変化で再投稿」の行を足す。
- `docs/qa/attention.toml`: ATTN-012 (手動) の expect に「リモートから見ても同じバッジ、通知に msg= の文章」を足すか、リモート用の手動行を 1 つ足す (ビルダーに委ねる)。
- `.agents/rules/invariants.md` §11 (通知: 新しい待ちの鍵は `(since, kind)`、hide_body は種別の定型文) と §13 (`TerminalsV2` は末尾、旧購読者に書かない、見る側の同 epoch 規則、`Wait.text` は最新)。
- `README.md` / `README.ja.md`: Hide Message の説明 (「`Waiting for input` だけ」→「種別の定型文だけ」)、OSC 7501 の `msg=` が通知に出ることを一言。
- `docs/history.md`: v0.5.25 の節。v0.5.21 の節の「msg= 付きで通知」は本リリースで実装された旨を v0.5.25 の節に書く (v0.5.21 の節は書き換えない)。
- Issue #47 (画像ビューア) の対象リリースを v0.5.26 に (memory と Issue のコメント)。

## 7. 検証

自動 (Gate 1 の `cargo xtask qa run` に乗せる):
- `noriba-messaging`: `TerminalsV2` の往復、既存 variant のバイト不変、`supports_wait_kind` の比較。
- `mirror_publish.rs` (messaging): 対応版の購読者には `TerminalsV2`、非対応版 (`"test"`、`"0.5.24"`) には `Terminals` だけで `TerminalsV2` は 0 フレーム、初回 replay も同じ、`publish_gone` が kinds も落とす。
- `app/mirror_publish.rs` (UI): kind が変わると republish、同じ epoch で文章が変わると republish、age だけなら republish しない、kinds は待っている端末だけ。
- `app/remote.rs`: 新しい epoch で kind 付きの attention、同じ epoch で kind 差し替え (since 不変、`remote_texts` に流れない)、同じ epoch で text 更新 (`remote_texts` に 1 回)、同じ `Terminals` 10 回で通知 1 回 (R16)、`kinds` 無し → Permission、`all` に無い id の kind は無視。
- `messaging/header.rs`: kind ごとのヘッダ文言とトーン。
- `os_notify/planner.rs`: 同じ since で kind が変わると再投稿、本文は種別の定型文、hide_body は種別の定型文のみ、同じ (since, kind, body) では再投稿しない。
- `session.rs`: Blocked / Done / Error の `msg=` が `take_notification_text` に出る、Working の `msg=` は出ない、同 frame の OSC 9 より 7501 が勝つ。
- MSG-030 の 1 プロセス end to end: 発行側で ✅ にすると見る側の行とヘッダが ✅ になり、通知本文が `msg=` の文章になる。
- `cargo check-win` / `cargo check-mac` / `cargo fmt --all --check` / `cargo xtask qa lint`。

実機 (任意、ドッグフーディング): 2 台で Claude Code を動かし、許可待ち → 承認 → 完了の流れでリモート側のバッジ・ヘッダ・通知を目視 (ATTN-012 のリモート版)。

## 8. ビルダーに委ねること

- `version_at_least` への共通化、`WireWaitKind` ↔ `WaitKind` の変換関数の置き場所 (`noriba-gui/src/state/remote.rs` か `messaging/`)。
- `mirror_last_state` の持ち方 (タプルか別 map か)。
- QA 行の分け方 (MSG-038 を 1 行にするか、publisher / viewer で分けるか)、ATTN-012 の扱い。
- テストの命名と置き場所 (既存の `app/tests/remote_sync.rs`、`os_notify/planner.rs` の tests、`mirror_publish.rs` の tests に揃える)。

## 9. 決定の一覧

| # | 決定 | 根拠 | 誰の判断 |
|---|---|---|---|
| D1 | 種別は新 variant `TerminalsV2` で運び、旧 `Terminals` と `Wait` は不変 | postcard は自己記述でない、§13 の不変条件 | 私 (洋一郎さんに提示済み、異論なし) |
| D2 | 発行側が購読者の `app_version` で出し分ける (`supports_wait_kind` >= 0.5.25) | 旧い見る側は未知の variant で接続が切れる | 私 |
| D3 | 版は最初のコミットで 0.5.25 に上げる | v0.5.17 D16 と同じ理由 | 私 |
| D4 | epoch は変えず、同じ epoch の kind / text の変化を「更新」として扱う | tracker が since を保って kind を差し替えるため、epoch を進めると since が揺れて通知が連発する (R16) | 私 |
| D5 | OS 通知は `(since, kind)` が変われば再投稿、本文は種別の定型文へフォールバック | 洋一郎さん「✅ / ❌ でも通知が欲しい」「手元も揃える」 | 洋一郎さん (規則の形は私) |
| D6 | `hide_body` でも種別の定型文は出す | 種別は内容を漏らさない、"Waiting for input" 固定では ✅ が分からない | 私 |
| D7' | OSC 7501 `msg=` を通知本文に流す (Blocked / Done / Error のみ、同 frame の OSC 9 より優先) | v0.5.21 D7 の未実装、洋一郎さんが含めると決定 | 洋一郎さん (優先順は私) |
| D8 | 見る側はリモートの ✅ / ❌ を「見たら消す」をしない | 発行側の主張に揃える、同 epoch の規則を単純に保つ | 私 |
| D9 | `Wait.text` は epoch 開始時の凍結値でなく最新の `last_wait_text` | ✅ の `msg=` (完了の要約) を見る側の通知に出すため | 私 |
| D10 | `kinds` は `source == Osc7501` の待ちだけ、無ければ見る側は ✋「Waiting for input」 | 手元のヘッダも source で出し分けている (`badges.rs`)、G1 を文字どおり満たす、旧い発行側と同じ経路 | 私 (builder check 1) |
| D11 | kind が変わって新しい文章が無ければ `last_wait_text` を捨てる | 途中から繋いだ見る側が ✅ の通知に前の ✋ の文章を見ないように | 私 (builder check 3) |
| D12 | 同じ待ちの kind 変化でもタスクバーを点滅させる | 通知と同じ合図を揃える | 私 (builder check 4) |
| D13 | `--no-screen` の端末の種別も送る | `--no-screen` が隠すのは画面と文章、種別は内容を漏らさない | 洋一郎さん (builder check 2) |
| D14 | 対象リリースは v0.5.25、#47 (画像ビューア) は v0.5.26 へ | 版の門が 0.5.25 | 洋一郎さん |
