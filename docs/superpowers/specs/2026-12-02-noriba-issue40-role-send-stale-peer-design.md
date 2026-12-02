# 設計仕様書: ロール宛て送信が古いピアのレコードで止まり、生きているピアに届かない

- **Issue**: [#40: msg: a role-addressed send stops at a stale peer and never reaches a live one](https://github.com/tablyrocks/noriba/issues/40)
- **ステータス**: 無人承認 (noriba-bugfix-autopilot、2026-12-02)
- **日付**: 2026-12-02
- **対象エリア**: area:messaging
- **ブランチ**: `fix/40-role-send-stale-peer`

## 1. 不具合と原因

再現 (テスト内のみ): 送信側ホストのピア表に、誰も listen していないポートを指す `worker` ロールのレコード (stale) を先に入れ、300 ms 後に生きている別の `worker` のレコードを入れる。`--all` なしで `--role worker` に送ると、`failed to send message: failed to deliver message to target terminals` で失敗する。生きているピアには何も届かない。

根本原因: `crates/noriba-gui/src/messaging/host.rs` の `NetContext::send` は、`wait_for_destinations` でピア表のスナップショットを 1 回だけ取る。`wait_for_destinations` は、選ばれたロールのピアのどれかが配送できるアドレスを持った時点 (`send_can_stop`) で返る。そのレコードが stale だと `deliver_plan` は失敗し (Windows では閉じたポートへの接続 1 回で約 1.5 s の `CONNECT_TIMEOUT`)、`send` はピア表を見直さずにそのまま失敗を返す。後から解決した同じロールの生きているピアは一度も試されない。

ピア表は継続的な browse で埋まり続けるので (v0.5.x の `PeerTable`)、見直せば生きているピアはそこにある。

## 2. ゴールと非ゴール

ゴール:
- `--all` なしのロール宛て送信で、試したレコードがすべて届かなかったとき、まだ試していない同じロールのレコードをピア表から取り直して送る。発見の待ち時間 (`discovery_wait`) の期限までは新しいレコードを待つ。配送の合計はこれまでどおり `JOB_BUDGET` の内側に収める。

非ゴール:
- ID 宛て送信と `--all` 送信の挙動は変えない。
- 連続送信の IPC タイムアウト (#39)、IPv4 がないピアのエラー文 (#43)、偽の mDNS レコードによる予算の消費 (#41) は扱わない。
- エラー文、CLI の出力、`select_targets` / `deliver_plan` / `send_can_stop` の挙動は変えない。

## 3. 直し方

採用: `send` をループにする。試したレコードの fullname (`instance_name`) を `tried` に貯め、`wait_for_destinations` は `tried` に入ったレコードを除いたピア表で待つ (期限は `send` の開始時刻 + `discovery_wait(wait_secs)` を 1 つだけ持つ)。配送できたら成功を返す。ロール宛てで `--all` なしのときだけ、失敗したら `tried` に今回の対象を足して次の周回に進む。新しい対象がない (期限まで待っても現れない) か `JOB_BUDGET` を使い切ったら、従来と同じ `failed to deliver message to target terminals` を返す。1 周目に対象がないときだけ従来どおり `no matching destination terminals found`。

キーを terminal ID ではなく fullname にしたのは、同じ端末がポートを変えて広告し直した新しいレコード (#249 と同じ状況) を除外しないため。fullname にはポートが含まれる。

捨てた案:
- 最初の候補で止めず、ロール宛ては常に発見の期限まで待つ: 正常なロール宛て送信が毎回 2 s 遅くなる。
- 失敗したときに 1 回だけスナップショットを取り直す: macOS では閉じたポートへの接続は即座に拒否されるので、取り直した時点で生きているピアがまだ表にないことがある。期限まで待つ方が両 OS で同じ挙動になる。
- ID 宛てにも再試行を入れる: 対象は 1 台しかないので、失敗する送信が期限まで遅くなるだけ。

## 4. セキュリティ影響度判定

`Security Review: Required (Areas: terminal messaging and remote terminal view)`

根拠: 修正は `invariants.md` §13 (ターミナル間メッセージング) の送信経路に触れる。暗号・ハンドシェイク・受信側の検証には触れない。偽のレコードが配送予算を使う問題 (#41) は、再試行の合計が `JOB_BUDGET` と発見の期限に縛られるので悪化しない。再試行で届く先はこれまでと同じ `select_targets` の結果 (ロール一致) で、受信側はペイロードの要求ロールを自分の参加ロールと照合するので、宛先を誘導する余地は増えない。

## 5. 検証

失敗するテスト: `crates/noriba-gui/tests/messaging_host.rs` の `a_role_send_passes_a_stale_peer_and_reaches_a_live_one_found_later`。

直す前の失敗 (Windows、main `551b296`):

```
test a_role_send_passes_a_stale_peer_and_reaches_a_live_one_found_later ... FAILED
panicked at crates\noriba-gui\tests\messaging_host.rs:1006:5:
Some("failed to send message: failed to deliver message to target terminals")
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 27 filtered out; finished in 1.74s
```

試作した修正で `messaging_host` の 28 テストすべてが Windows で通ることを確認済み。

QA マニフェスト: `docs/qa/messaging.toml` に新しい行を足す (Rule of Proof に従い、このテストが証明することだけを書く)。

この機械で検証できない OS: macOS。Phase 5 で mac の peer に `verify` を頼む。

## 6. 無人で下した判断

| 判断 | 理由 | 間違っていた場合の影響 |
|---|---|---|
| 再試行はロール宛て・`--all` なしの送信だけ | Issue はロール宛ての問題。ID 宛ては対象が 1 台で、再試行は失敗を遅らせるだけ | ポートを変えて広告し直した端末への ID 宛て送信は従来どおり失敗する |
| 試したレコードは fullname で除外する | 同じ端末の新しいレコード (別ポート) を試せる | 同じ fullname のままアドレスだけ変わったレコードは再試行されない |
| 新しいレコードを発見の期限 (`discovery_wait`) まで待つ | 両 OS で同じ挙動になる (macOS は拒否が即座) | 生きているピアがいないロール宛ての失敗が最大で期限まで遅くなる (従来は stale への接続時間だけ) |
| すべて失敗したときのエラー文は従来の `failed to deliver message to target terminals` のまま | ユーザーに見える文言を変えない | なし |
