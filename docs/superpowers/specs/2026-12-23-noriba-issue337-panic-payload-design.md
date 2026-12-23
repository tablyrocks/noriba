# 設計仕様書: panic のメッセージをクラッシュレポートとログに残さない

- **Issue**: #337: App: keep panic payloads out of crash reports and logs
- **ステータス**: 承認済み (2026-12-23)
- **日付**: 2026-12-23
- **作成者**: Claude Code & Yoichiro
- **対象エリア**: area:crash, security

## 1. 背景と課題

panic フック (`crates/noriba-gui/src/crash/panic_hook.rs`) は、panic のメッセージ (ペイロード) を次の 4 か所に出している。

| 出る先 | コード | 残るか |
| :--- | :--- | :--- |
| ログ | `tracing::error!(panic = %info, ...)` | `NORIBA_TRACE_LOG` を設定したときはファイルに残る。既定は標準出力 (実装後の追記、レビューの指摘) |
| クラッシュレポートの JSON | `TriggerKind::RustPanic { message }` | 残る。利用者が Issue に貼る想定 (ADR 0014) |
| 致命的エラーのダイアログ | `fatal_error_message` の `Details:` | 画面だけ。スクリーンショットで貼られうる |
| stderr | 標準のフック (`default_hook`) | 残らない。端末から起動した人だけが見る |

panic のメッセージには実行時の値が入りうる。たとえば `unwrap()` が失敗したときのエラーの中身、`assert_eq!` の左右の値、`panic!("{}", x)` の `x` である。そこにパスコード、鍵、メッセージ本文が入っていれば、ログとレポートに残り、公開の Issue に貼られる。

今のコードに、秘密を panic のメッセージに入れる経路は見つかっていない (#332 のセキュリティレビュー)。つまり潜在的なリスクだが、守りがない。リポジトリを公開すると、外の利用者がクラッシュレポートを公開の Issue に貼るようになるので、公開前に塞ぐ。

## 2. ゴールと非ゴール

### ゴール

1. 実行時に組み立てられた panic のメッセージが、ログ、クラッシュレポート、ダイアログのどれにも出ない。
2. コンパイル時に決まっている固定文のメッセージは、今まで通り出る。
3. panic の場所 (`file:line:column`) とバックトレースは、今まで通り出る。
4. 「目印の文字列を入れた panic のメッセージがレポートとダイアログに出ない」ことをテストで示す。

### 非ゴール

- **stderr は変えない**。標準のフックは今まで通り全文を出す。stderr はファイルに残らず、`cargo run` などで端末から起動した開発者だけが見る。
- **Issue の項目 3 はやらない**。自分で panic を受け止めるスレッド (パスコード保管のワーカー) がレポート、ダイアログ、終了を免除される仕組みは、クラッシュ診断の不変条件 (1 回のクラッシュで 1 件のレポート、必ず終了) を変える話なので、別の Issue に分ける (2026-12-23 にメンテナーが選んだ)。
- **全文を残す設定は足さない**。必要になったら別に検討する。
- **Windows の minidump (`.dmp`) の中身は変えない**。ダンプはスレッドのスタックを含むので、メモリ上の値が入りうる。これは今回の対象外で、既知の制限として ADR に書く。
- **panic の場所に含まれるビルド時のパスは変えない**。自分でビルドした利用者のレポートには、その人のソースの置き場所 (ホームフォルダーの名前を含みうる) が出る。対象外。
- SEH 例外 (Windows) とシグナル (macOS) のレポートは、もともとメッセージを持たないので変えない。

## 3. アーキテクチャとアプローチ検討

| 案 | 内容 | 良い点 | 弱い点 |
| :--- | :--- | :--- | :--- |
| 1 | メッセージを一切記録しない | 一番単純 | `"capacity overflow"` のような固定文も消える |
| **2 (採用)** | ペイロードの型が `&'static str` ならそのまま記録し、`String` なら伏せる | 判定が型だけで、推測がない。固定文は残る | 範囲外アクセスの数字や `unwrap` のエラー内容は消える |
| 3 | 案 2 に加えて、設定 `include_panic_message` (既定は off) で全文を残す | 再現調査で全文が取れる | 設定が 1 つ増える。設定を読む前の panic は常に off |

2026-12-23 にメンテナーが案 2 を選んだ。場所とバックトレースがあれば、たいていの panic は原因の行まで追える。案 3 の設定は、必要になってから足せる。

### 案 2 の根拠: ペイロードの型で実行時の値の有無が分かる

Rust の標準ライブラリは、panic のメッセージが書式引数を持たないとき (`fmt::Arguments::as_str()` が `Some` のとき) だけ `&'static str` のペイロードを作り、それ以外は `String` を作る。`&'static str` はコンパイル時に決まった文字列なので、実行時の値を含まない。

Rust 1.98.1、edition 2024 で実測した結果 (2026-12-23):

| panic の種類 | ペイロードの型 | 記録 |
| :--- | :--- | :--- |
| `panic!("boom")` | `&'static str` | する |
| `Option::unwrap()` が `None` | `&'static str` | する |
| `assert!(cond)`、`assert!(cond, "literal")` | `&'static str` | する |
| `unreachable!()`、`unreachable!("literal")`、`todo!()` | `&'static str` | する |
| 整数のオーバーフロー、0 での除算 | `&'static str` | する |
| `panic!("boom {n}")`、`panic!("{}", s)` | `String` | 伏せる |
| `Result::unwrap()` が `Err` | `String` | 伏せる |
| `Option::expect("literal")` | `String` | 伏せる |
| 添字の範囲外 | `String` | 伏せる |
| `assert_eq!` | `String` | 伏せる |
| `RefCell` の二重借用 | `String` | 伏せる |
| `panic_any(7u32)` など文字列でないもの | その他 | 今まで通り `<non-string panic payload>` |

`Option::expect("literal")` は文が固定でも `String` になるので伏せられる。これは判定を型だけにすることの代償として受け入れる。

例外が 1 つある。`std::panic::panic_any(Box::leak(...))` のように、実行時に作った文字列をわざと `&'static str` にして渡せば、この判定をすり抜ける。製品コードに `panic_any` の呼び出しはない (`resume_unwind` が `noriba-render` の Metal のオフスクリーン描画に 1 か所あるが、これは受け止めた panic をそのまま投げ直すだけで、型は変わらない)。

## 4. セキュリティ影響度判定

**Security Review: Required (Areas: クラッシュ診断)**

IPC、PTY、暗号、WebView、パス解決には触れない。ただし、この変更そのものが「秘密がファイルと画面に出ない」ことを目的にしているので、レビューを必須にする。

確認する点:

1. ログ、レポート、ダイアログの 3 か所が、同じ 1 つの値から作られている。`PanicHookInfo` を直接受け取るのは、その値を作る関数と標準のフックだけである。
2. `String` のペイロードの中身が、伏せたあとのどの文字列にも含まれない (長さや先頭の何文字かも出さない)。
3. ログの行が `%info` (メッセージを含む表示) を使っていない。
4. テストの目印の文字列が、レポートの JSON 全体とダイアログの本文に含まれない。

## 5. 詳細設計

変更は `crates/noriba-gui/src/crash/panic_hook.rs` に閉じる。レポートのスキーマ (`noriba-config` の `TriggerKind::RustPanic`) は変えない。

### 5.1 記録してよいメッセージを決める関数

```rust
/// Text recorded in place of a panic message that was built at run time.
pub(crate) const WITHHELD_MESSAGE: &str = "<panic message withheld: it was built at run time>";

/// The part of a panic payload that may be recorded: a `&'static str` as it is,
/// a `String` withheld, anything else named as a non-string payload.
fn recordable_message(payload: &(dyn std::any::Any + Send)) -> &'static str
```

- `&'static str` → その文字列
- `String` → `WITHHELD_MESSAGE`
- その他 → `"<non-string panic payload>"` (今と同じ文)

戻り値が `&'static str` なので、実行時の文字列を返せないことを型が保証する。今の `extract_payload` はこの関数に置き換える。

### 5.2 フックが使う値を 1 つにまとめる

```rust
/// What the hook records about a panic: where it happened and the recordable message.
struct PanicSummary {
    location: Option<PanicLocation>,
    message: &'static str,
}

fn summarize(info: &std::panic::PanicHookInfo) -> PanicSummary
```

フックの先頭で `summarize(info)` を 1 回呼び、ログ、レポート、ダイアログはこの値だけを使う。`info` を受け取るのは `summarize` と `default_hook` だけになる。`show_message_box_with_report_path` と `panic_location` は、`info` の代わりに `PanicSummary` を受け取る形に変える。

### 5.3 3 か所の出力

| 出る先 | 変更後 |
| :--- | :--- |
| ログ | `tracing::error!(location = %..., message = summary.message, "noriba panicked")`。場所が分からないときは `<unknown location>` |
| レポート | `TriggerKind::RustPanic { message: summary.message.to_string(), location, backtrace }` |
| ダイアログ | `fatal_error_message(&location, summary.message, report_path)`。文面の形 (v0.4.8 の文言) は変えない |
| stderr | `default_hook(info)` のまま |

伏せたときのダイアログは `Details: <panic message withheld: it was built at run time>` になる。

### 5.4 プラットフォーム

Windows と macOS で同じコードを通る。違うのはダイアログの出し方 (`MessageBoxW` と `CFUserNotification`) だけで、本文は同じ `fatal_error_message` が作る。

## 6. 検証戦略

### 単体テスト (`panic_hook.rs`)

- `recordable_message` が、`&'static str` をそのまま返し、`String` に対しては `WITHHELD_MESSAGE` を返し、その戻り値に元の文字列が含まれないこと。文字列でないペイロードには `<non-string panic payload>` を返すこと。
- 実際の panic で確かめる: `catch_unwind` で受けたペイロードについて、`panic!("literal")` は記録され、`panic!("{}", marker)`、`Result::unwrap()` の `Err(marker)`、`assert_eq!` は伏せられること。標準ライブラリの作るペイロードの型が将来変わったときに、このテストが落ちて知らせる。

### 結合テスト

- Windows (`tests/crash_panic_dialog_windows.rs`): 子プロセスが目印の文字列を書式引数で入れた panic を起こす。レポートの JSON 全体とダイアログの本文に目印が含まれず、`WITHHELD_MESSAGE` が含まれること。
- macOS (`tests/crash_panic_dialog_macos.rs`): 同じ確認。Windows の開発機では実行できないので、`cargo check-mac` で型を確かめ、実行は次のリリースの Gate 1 (Mac) で行う。
- 既存のテストのうち、panic のメッセージをレポートやダイアログで照合しているものは、固定文の panic に変えるか、照合先を `WITHHELD_MESSAGE` に変える。

### ログの行

ログの行は `summary.message` (`&'static str`) しか受け取らないことを、関数の引数の型で保証する。ログの出力を捕まえるテストは、既存の仕組みがあれば足し、なければ計画の段階で要否を決める。

### QA マニフェスト

`docs/qa/crash-diagnostics.toml` に項目を足す (CRASH-019 以降)。固定文は記録されること、実行時に組み立てた文はレポートとダイアログに出ないこと。既存の CRASH-002 などの題に、メッセージの扱いと食い違う表現があれば直す。

### ドキュメント

- `.agents/rules/invariants.md` §15 に、panic のメッセージの規則を 1 文足す。
- `docs/security/threat-model.md` にクラッシュレポートの記述があれば、そこに合わせる。

## 7. ADR の要否

要る。**ADR 0050** を書く。

- 決めること: panic フックが記録してよいのは、場所、バックトレース、`&'static str` のメッセージだけである。`String` のメッセージは、ログ、レポート、ダイアログに出さない。stderr は対象外。
- 選ばなかった案: メッセージを一切記録しない (案 1)、全文を残す設定を足す (案 3)、文字数で切る、秘密らしい並びを探して消す (どちらも秘密が残りうる)。
- 既知の制限: `Box::leak` を使った `panic_any`、minidump のメモリ、ビルド時のパス、stderr。
- ADR 0014 (クラッシュ診断はローカルで in-process) を狭める決定なので、ADR 0014 に「later changes」の注記を足す。

## 8. レビューと承認ゲート

- [x] メンテナーがこの仕様を承認する (2026-12-23)。
- 承認後、仕様をコミットして実装計画 (`noriba-plan`) に進む。
- 項目 3 を別の Issue にする件は、Issue の下書きをメンテナーに見せて、承認を得てから作る。
