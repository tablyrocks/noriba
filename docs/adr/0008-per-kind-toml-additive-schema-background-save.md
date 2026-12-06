# ADR 0008: 保存は種類ごとに TOML 1 つ + 各自の schema_version、足すだけで育て、裏のスレッドで原子的に書く

**Status:** Accepted
**Date:** 2026-09-15
**Recorded:** 2026-12-06 (Issue #349 で後から記録)
**Deciders:** 洋一郎
**Consulted:** Claude Code
**Supersedes:** 最初の設計書 [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) §6.4 / §8.1 の「ワークスペースごとの `workspaces/<name>.toml` + 明示保存 + 30 秒ごとの自動保存」(作られる前に置き換えた)

## Context

最初の設計書は、プロジェクトのワークスペースごとに `%APPDATA%\noriba\workspaces\<name>.toml` を置き、`Ctrl+S` 相当の明示保存と 30 秒ごとの自動保存で書く形だった (§6.4 / §8.1)。`schema_version` は最初から入れ (§7.3)、壊れた設定ファイルは `.broken.<timestamp>` に残す方針だった (§9.2)。

v0.3.0 の UI リセットで、タブとワークスペースをやめて「Project → Terminals」の 1 画面にした ([ui-reset](../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) §1.2)。v0.3.0 は保存なしで出し、v0.3.1 (P4) で永続化を足した ([P4 persist](../superpowers/specs/2026-09-15-noriba-ui-reset-p4-persist-design.md) §1、8 つの問いはどれも洋一郎さんが推奨案を選んだ)。v0.3.4 でウィンドウの位置と大きさを保存するとき、ユーザー全体の設定を別のファイルに分けた ([v0.3.4](../superpowers/specs/2026-09-17-noriba-v0.3.4-window-geometry-design.md) §1.2)。

## Decision

**保存するものは種類ごとに TOML ファイルを 1 つにし、それぞれが自分の `schema_version` を持つ。新しい項目は省略可能なフィールドとして足すだけにし、書き込みは裏のスレッドが原子的に行う。**

- **ファイル** (`paths::config_dir()` の下: Windows は `%APPDATA%\noriba\`、macOS は `~/Library/Application Support/noriba/`):
  - `config.toml`: ユーザーが手で書く設定。noriba は読むだけで書かない。
  - `workspace.toml`: プロジェクト、端末 (`TerminalSpec`)、選択中の UI の状態 (P4 §2.2)。
  - `settings.toml`: ユーザー全体の設定。最初はウィンドウの位置と大きさで、後から端末の設定や外観が載った (v0.3.4 §1.2 / §3.3)。
- **版は別々** (P4 §4.3): `CURRENT_SCHEMA_VERSION` / `CURRENT_WORKSPACE_SCHEMA_VERSION` / `CURRENT_SETTINGS_SCHEMA_VERSION` を別の定数として持つ。
- **足すだけで育てる** (P4 §2.5 / §4.3): 新しいフィールドは `#[serde(default)]` 付きで足し、古いファイルもそのまま読めるようにする。このとき版は上げない。
- **壊れたファイルは上書きしない** (P4 §2.6 / §7.1、v0.3.4 §6.1): `workspace.toml` / `settings.toml` が読めない、または `schema_version` が違うときは `<file>.broken.<UTC-ISO>` に退避し、既定値で起動して WARN を出す。`config.toml` は書かないので、読めなければ警告を出して既定値を使うだけである。
- **書き込みは裏のスレッド** (P4 §2.3 / §2.8 / §5): UI スレッドは状態のスナップショットを作って mpsc で渡すだけ (`mark_dirty`)。保存スレッドは最後の変更から 500 ms 待って書き、終了時は flush する。保存スレッドは型を問わない `SaveHandle<T: Persistable>` で、`workspace.toml` と `settings.toml` が共有する (v0.3.4 Q1)。書き方は一時ファイルに書いてから rename する (P4 §5.3)。今のコードはその前に `sync_all` も呼ぶ (`workspace_io.rs` / `settings_io.rs`、P4 より後に足した)。失敗したら最新のスナップショットを持ったまま、500 ms 後にもう一度試す。

## Alternatives considered

- **ワークスペースごとのファイル + 明示保存 + 30 秒ごとの自動保存** (設計書 §6.4 / §8.1): 作る前に、`workspace.toml` 1 つ + 500 ms debounce + 終了時の flush に置き換えた。UI リセットでワークスペースという単位がなくなり、プロジェクトは名前だけのグループになった (ui-reset §1.2)。debounce の理由として P4 に書かれているのは、Splitter のドラッグなどの連続した変更を 1 回の書き込みにまとめることと、強制終了で失うのが最大 500 ms で済むことである (§2.3)。30 秒の案と直接比べた記録はない。
- **永続化用に新しいクレートを作る** (P4 §2.7): `noriba-config` の読み込み処理・保存場所・`schema_version` のやり方をそのまま使え、OS 非依存も保てて、ビルドの依存グラフもすっきりするので、`noriba-config` に入れた。
- **UI スレッドで保存する / `SetTimer` で時間を計る** (P4 §2.8): 描画の hot path に影響させないため、また `SetTimer` を使わずに OS 非依存にするため、裏のスレッドにした。
- **壊れたファイルを黙って上書きする / 読める部分だけ使う** (P4 §2.6 / §7.5): データを失わないよう、黙った上書きはしない。設計書 §9.2 の「壊れた tab だけ skip」は P4 では入れず、ファイル全体を既定値に落とす (部分的な読み込みは将来の改善)。
- **保存ハンドルを型ごとに作る、または 1 つにまとめる** (v0.3.4 Q1): 約 150 行の重複を避け、2 つのファイルの振る舞いを揃えるため、型を問わない `SaveHandle<T>` にした。ハンドル自体は 2 つ別々に持つので、`workspace.toml` の書き込みの失敗が `settings.toml` を止めない (§5.2)。

## Consequences

- **良い点**: 3 つのファイルの版は今も 1 のままで、v0.5.1 のサイドバーの折りたたみ、v0.5.0 のビューア、#65 の join、#139 のプレビューを隠す設定などは、どれも省略可能なフィールドとして足した。古いファイルはそのまま読める。保存が描画を止めない。
- **手で戻せる**: 壊れたファイルは `.broken.*` として残り、ユーザーが手で戻せる。古い `.broken.*` を noriba は消さない。
- **失うものの上限**: OS がプロセスを強制終了したときは、最大 500 ms 分の変更を失う (P4 §2.3)。
- **複数のプロセス**: P4 は後勝ちを受け入れた (§7.3)。v0.4.21 の単一インスタンスで同じ exe の 2 重起動はなくなったが、鍵は exe のパスなので、インストール版と開発版は並んで動き、同じファイルを後勝ちで書く。
- **秘密はファイルに置かない方向に変わった**: #332 で、プロジェクトの passcode は `workspace.toml` から OS の資格情報ストアに移った ([ADR 0026](0026-passcode-in-os-credential-store.md))。今のファイルには `passcode_in_store = true` だけが残り、平文は移行が済んでいない (または失敗した) 間だけ残る (`invariants.md` §13 "Passcode Store")。内蔵ブラウザも origin とパスだけを保存し、query / fragment は保存しない (`invariants.md` §18 "Secrets")。
- **保存しないもの**: リモート端末 ([ADR 0003](0003-gui-shows-remote-terminals.md))、サイドバーのリスト (`invariants.md` §19) は実行時だけの状態で、`workspace.toml` に書かない。

## References

- [`2026-09-15-noriba-ui-reset-p4-persist-design.md`](../superpowers/specs/2026-09-15-noriba-ui-reset-p4-persist-design.md) §2.3 / §2.5-§2.8 / §4.3 / §5.3 / §7
- [`2026-09-17-noriba-v0.3.4-window-geometry-design.md`](../superpowers/specs/2026-09-17-noriba-v0.3.4-window-geometry-design.md) §1.2 / §2 (Q1 / Q4) / §3.3 / §5.2 / §6
- [`2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md) §6.4 / §7.3 / §8 / §9.2
- [`2026-09-11-noriba-ui-reset-design.md`](../superpowers/specs/2026-09-11-noriba-ui-reset-design.md) §1.2
- [`2026-10-05-noriba-v0.4.21-single-instance-design.md`](../superpowers/specs/2026-10-05-noriba-v0.4.21-single-instance-design.md)
- 後の変更: Issue #332 (passcode を OS の資格情報ストアへ、[ADR 0026](0026-passcode-in-os-credential-store.md))
