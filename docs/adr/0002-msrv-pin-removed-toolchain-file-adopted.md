# ADR 0002: MSRV 宣言を廃止し、`rust-toolchain.toml` によるツールチェーン固定へ移行する

**Status:** Accepted (2026-12-06 に「その後の変更」を追記)
**Date:** 2026-09-11
**Deciders:** 洋一郎
**Consulted:** Claude Code (technical review + fork agent adversarial verification + baseline measurement)
**Supersedes:** —

## Context

noriba workspace は `rust-version = "1.80"` (workspace root) と `rust-toolchain.toml` (`channel = "1.80.0"`) を併用してツールチェーンを 1.80.0 に固定してきた。プロジェクト開始時点 (2024-07 頃) では妥当な判断だったが、以下の外部変化により見直しが必要になった:

1. **`windows` crate の MSRV 上昇** — crates.io 最新 `windows 0.62.2` (2025-10-06 公開) は `rust-version = "1.82"` を要求。noriba 現行 `windows = "=0.58.0"` の pin を外して最新化しようとすると、Rust 1.80 pin では**ビルド自体が block される**
2. **edition 2024 の到来** — Rust 1.85.0 (2025-02-20 公開) で edition 2024 が stabilize。特に `unsafe_op_in_unsafe_fn` の default warn 化は、`unsafe extern "system" fn wnd_proc` の巨大な body + IMM32 呼び出しが混在する noriba のコードベースで**危険な境界を可視化する価値が大きい変更**
3. **MSRV-aware resolver の stabilize** — Rust 1.84.0 (2025-01-09 公開) で MSRV-aware resolver が stable。`edition = "2024"` は `resolver = "3"` を implies し、`incompatible-rust-version = "fallback"` を自動有効化する。**edition 2024 移行後に `rust-version` が workspace に残っていると、Cargo が MSRV を守るため依存版数を自動的に下げ始める "silent freeze" が発生する**
4. **手動 dep pin cascade が既に発生** — workspace `Cargo.toml:24-27` に `toml = "0.7"` の pin + literal コメント「toml 0.8+ pulls hashbrown 0.17 which requires edition2024; stay on 0.7 until the workspace bumps rust-toolchain past 1.80」が存在。MSRV 起因の in-source 証拠

加えて、`rust-version` (MSRV) は本来 **crates.io で公開するライブラリが下流の利用者に対して行う互換性の契約**である。noriba は Windows 向けバイナリ配布アプリケーションで下流利用者が存在しないため、MSRV 宣言の受益者がいない。ビルドの再現性は `rust-toolchain.toml` の方が厳密に強力に達成できる (rustup が自動的に切り替える vs. `rust-version` の実質強制力なし)。

## Decision

**MSRV 宣言 (`rust-version`) を廃止し、`rust-toolchain.toml` (channel = 1.98.1) によるツールチェーン固定を主権化する。あわせて edition 2024 への移行 + `windows` crate の最新化 (0.58.0 → 0.62.2) を Phase 0 として先行実施する。**

本作業は UI 実装 ([ADR 0001](0001-ui-framework-not-adopted.md) で採用した「単一 D2D + 自作ウィジェット層」の実装、UI spec v2 §5) に着手する前の **Phase 0: 土台整備** として、UI コードが増える前に完了させる。

詳細な採用アーキテクチャと実施順序は spec v2 参照:
- [`../superpowers/specs/2026-09-11-noriba-msrv-migration-decision.md`](../superpowers/specs/2026-09-11-noriba-msrv-migration-decision.md)

### 具体的な変更内容

- `Cargo.toml` (workspace root):
  - `rust-version = "1.80"` **削除**
  - `resolver = "2"` → `"3"` に変更
  - `edition = "2021"` → `"2024"` に変更 (`[workspace.package]`)
  - `windows = "=0.58.0"` → `"0.62"` (or `"=0.62.2"`) に変更
  - `toml = "0.7"` → `"0.8"` に変更、cascade コメント削除
  - `unicode-segmentation = "=1.11.0"` の pin 見直し (edition 2024 移行後に不要になる可能性)
- 全 6 メンバー crate: `rust-version.workspace = true` 削除 (cleanup)
- `rust-toolchain.toml` (既存ファイル更新):
  - `channel = "1.80.0"` → `"1.98.1"`
  - `components` に `"rust-src"` 追加
  - `profile = "minimal"` 追加
  - `targets` は現状維持 (`["x86_64-pc-windows-msvc"]`、ARM64 は含めない)
- CI: pinned job (blocking) + stable job (continue-on-error + alert 通知) の 2 本立て
- ソースコード: `unsafe_op_in_unsafe_fn` 警告 72 件 (実測、window.rs 55 / clipboard.rs 16 / renderer.rs 7 / swapchain.rs 4) の解消

## Consequences

### 正の帰結

- **`windows` crate の継続的な更新が可能になる** — 0.58 → 0.62 (`Result` / `HSTRING` / `PCWSTR` の分離、ARM64EC 対応, IMM32 型改善等の恩恵)
- **edition 2024 の言語機能が使える** — `unsafe_op_in_unsafe_fn` (最大の価値)、`&raw const` / `&raw mut`、let chains、trait upcasting、`#[expect(...)]`、`std::io::pipe`
- **`unsafe` 境界が可視化される** — 72 件の警告を解消することで、safe / unsafe ロジックが混在する `wnd_proc` や IMM32 呼び出しの危険な境界がコード上に明示される
- **MSRV 起因の手動 dep pin cascade が解消** — `toml = "0.7"` / `unicode-segmentation = "=1.11.0"` のような MSRV 制約起因の pin が不要になる
- **将来の "silent freeze" リスクを予防** — edition 2024 移行後に `rust-version` を残していると `resolver = "3"` が MSRV を守るため依存版数を下げ始めるリスクを、`rust-version` 削除で回避
- **ビルド再現性が強化** — `rust-toolchain.toml` の exact 版 pin (`1.98.1`) により、開発者 / CI / エージェントが同一ツールチェーンで動作
- **開発ツールの品質向上** — `rust-src` component 追加により rust-analyzer / IDE の std ソース参照が完全化

### 負の帰結 (承知の上)

- **72 件の `unsafe_op_in_unsafe_fn` 警告解消の作業コスト** — 76% が window.rs 集中なので実質数時間規模、他プロジェクト事例 (rust-bindgen, winit, tokio) と同じ段階的移行 pattern で管理
- **`windows` 0.58 → 0.62 の破壊的変更対応** — `Result` / `HSTRING` / `PCWSTR` の分離、`IME_COMPOSITION_STRING` 型変更等。**IMM32 実装は ATOK / Microsoft IME / Google 日本語入力の実機確認を完了条件に含める**
- **ツールチェーン更新運用のオーバーヘッド** — 6 週間ごとに channel bump + `cargo clippy` + `cargo test` の軽量タスクが発生 (プロダクトリリース直前 2 週間は凍結)
- **CI stable ジョブの alert 通知セットアップコスト** — Slack / GitHub Issue / メール等の通知手段が必要 (放置を防ぐため)

### 中立的影響

- **`Cargo.lock`** は既に committed 済 → 追加作業なし
- **`taffy`** (UI 決定 spec v2 で採用): `rust-version = "1.71"` / `edition = "2021"` で制約なし
- **`portable-pty`** (noriba-pty transitive dep): `windows-sys` 0.5x に依存するが、`windows` crate 本体とは別クレートなので両立可能
- **公開予定 crate は存在しない** → `rust-version` の crates.io 契約役割は現時点で不要

## Alternatives Considered

### Alternative 1: 現状維持 (rust-version = "1.80" 継続)

- **判定:** ❌ 却下
- **理由:** `windows` crate 0.62.x の MSRV 1.82 に届かない → 土台の依存を塩漬け。`toml = "0.7"` cascade を継続。edition 2024 の `unsafe_op_in_unsafe_fn` の価値を放棄。[ADR 0001](0001-ui-framework-not-adopted.md) で採用した UI アーキテクチャ (単一 D2D + 自作ウィジェット層) の実装で unsafe 境界が可視化されないまま増加

### Alternative 2: MSRV を 1.82 (windows 0.62.2 の最小) に bump

- **判定:** ❌ 却下
- **理由:** windows crate の最新化は達成できるが:
  - edition 2024 (Rust 1.85+) の恩恵を取れない
  - `unsafe_op_in_unsafe_fn` の warn 化を活用できない
  - MSRV-aware resolver + `resolver = "3"` の "silent freeze" リスクは MSRV 宣言がある限り残る
  - 数ヶ月後に再び windows MSRV が上がった時、同じ議論を繰り返すことになる
- **本質的な問題は「MSRV 宣言そのもの」** (§1-3 の「受益者不在」argument) であり、bump では解決しない

### Alternative 3: MSRV を "soft target" として維持 (cargo-msrv 検証あり)

- **判定:** ❌ 却下
- **理由:** cargo-msrv による CI 検証を追加すれば「検証されない MSRV 宣言」問題は解消できるが:
  - noriba には MSRV 宣言の**受益者が存在しない** (§1-3、公開予定 crate なし)
  - CI 検証コスト (追加ジョブ + 実行時間) が生じるが、その検証で守っている契約に相手がいない
  - **検証のために検証している状態**になり、cargo-msrv セットアップコスト自体がリスク

### Alternative 4: nightly channel に移行

- **判定:** ❌ 却下
- **理由:**
  - ビルド再現性を求めるなら nightly は不適切 (毎日変わる)
  - unstable feature を使う計画は現時点で無し
  - Rust エコシステムの主流 (windows crate, taffy, tokio 等) は stable 前提
  - stable 追従は §3-7 の 6 週間サイクルで十分

### Alternative 5: `rust-toolchain.toml` のみ導入、`rust-version` も併存

- **判定:** ❌ 却下 (partial 解)
- **理由:**
  - `rust-toolchain.toml` によるビルド再現性は達成できるが、`rust-version` を残すと以下 2 つの問題が残る:
    1. **手動 cascade 継続** — 開発者が MSRV を守るために新しい依存を避ける (現在の `toml = "0.7"` 状態)
    2. **将来の自動 cascade** — edition 2024 移行時に `resolver = "3"` が自動有効化され、`rust-version` を根拠に依存版数が自動的に下がる (silent freeze)
  - §1-3 の「MSRV の受益者が存在しない」argument はそのまま適用される

### Alternative 6: workspace `rust-version` 削除、crate 単位で残す

- **判定:** ❌ 現時点却下 (将来採用の可能性あり)
- **理由:**
  - 現時点で公開予定 crate は存在しないため、crate 単位 `rust-version` の受益者もいない
  - `noriba-terminal` / `noriba-input` / `noriba-config` のような pure Rust crate は将来的に crates.io 公開の余地があるが、現時点では noriba バイナリの内部モジュールとしてのみ機能
- **例外規定:** 将来、crates.io 公開 crate をワークスペースから切り出す決定が出た場合、その crate に限り `rust-version` を復活させる (spec v2 §3-2 参照)

### Alternative 7: MSRV 廃止 + `rust-toolchain.toml` 主権化 + edition 2024 + windows 最新化 (採用)

- **判定:** ✅ 採用
- **理由:** 上記 Alternative 1-6 の弱点を全て解消し、以下を達成:
  - windows crate の継続的更新パス確保 (§1-1)
  - edition 2024 の言語機能 (特に `unsafe_op_in_unsafe_fn`) の活用 (§1-4)
  - 手動 cascade の解消 + 将来の自動 cascade 予防 (§1-2)
  - ビルド再現性の強化 (§2)
  - MSRV 受益者不在問題の根本解消 (§1-3)
- **実装コスト:** unsafe warnings 72 件の解消 (数時間規模、76% window.rs 集中) + windows 破壊的変更対応 (IME 実機確認必須) + CI 2 本立て化

## Corrections applied to draft v1

洋一郎さん初稿 (2026-09-11) に対し、Claude Code による技術レビューで以下 6 補正を適用した。補正は独立の fork agent による adversarial cross-check + `cargo clippy` による `unsafe_op_in_unsafe_fn` 警告先行測定 (72 警告実測) + baseline 調査 (rustc/cargo versions, Cargo.toml 内容, cargo tree, git ls-files 等) で裏付けを取っている。

### 1. §1-1 windows crate MSRV: 1.95 → 1.82

- **draft 表現:** `rust-version = "1.95"` / `edition = "2024"` を windows-rs master の値として引用、「MSRV 1.95 を追い越した」と主張
- **事実 (fork verify):** crates.io 最新 `windows 0.62.2` (2025-10-06 公開) の実 Cargo.toml は `rust-version = "1.82"` / `edition = "2021"`。draft の 1.95 は **master ブランチの未リリース 0.100.0 dev** の値
- **補正:** 1.82 に訂正、引用ブロック差替
- **効果:** 「土台の緊急性」は draft の表現より弱いが、**依然として 1.80 pin では 0.62.x はビルド不能** — 結論の向きは変わらない
- **根拠:** [docs.rs windows 0.62.2 Cargo.toml.orig](https://docs.rs/crate/windows/0.62.2/source/Cargo.toml.orig), [crates.io windows](https://crates.io/crates/windows)

### 2. §1-2「静かな塩漬け」argument rewrite: 手動 cascade + 自動 cascade の 2 段構造

- **draft 表現:** 「MSRV 1.80.0 のままだと `cargo update` を実行しても windows は 1.80 対応の古いバージョンに留まり続けます」
- **事実 (fork verify):** MSRV-aware resolver は Rust 1.84+ で stable、`.cargo/config.toml` で `resolver.incompatible-rust-version = "fallback"` opt-in が必要。`edition = "2024"` を書くと `resolver = "3"` が implies し、`incompatible-rust-version = "fallback"` が自動有効化される。**noriba 現状 (edition 2021 + `resolver = "2"` + exact pin `=0.58.0`) では MSRV-aware resolver は発動していない**
- **noriba の実際の状態 (baseline verify):** `Cargo.toml:24-27` に literal な in-source コメント「toml 0.8+ pulls hashbrown 0.17 which requires edition2024; stay on 0.7 until the workspace bumps rust-toolchain past 1.80」+ `toml = "0.7"` pin が存在 → **MSRV 起因で dep pin cascade が既に発生している証拠**
- **補正:** §1-2 を「手動 cascade (現在、`toml = "0.7"` コメントが literal 証拠) + 自動 cascade (edition 2024 移行後の resolver v3 自動有効化)」の 2 段構造に rewrite
- **根拠:** [Rust Edition Guide — Cargo Resolver](https://doc.rust-lang.org/edition-guide/rust-2024/cargo-resolver.html), [RFC 3537 MSRV Resolver](https://rust-lang.github.io/rfcs/3537-msrv-resolver.html)

### 3. §1-4 表: windows 必要バージョン 1.95 → 1.82

- **draft 表現:** 「windows crate の最新版 → 1.95」
- **補正:** 1.82 に訂正 (Corrections #1 と同じ根拠)

### 4. §3-1 rust-toolchain.toml: 「追加」→「更新」+ ARM64 target 初期除外

- **draft 表現:** 「rust-toolchain.toml をワークスペースルートに追加」+ `targets = ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"]`
- **事実 (baseline verify):** `rust-toolchain.toml` は **既存** (channel = "1.80.0", components 2 個, x86_64 のみ)
- **事実 (fork verify):** ARM64 Windows target は `rustup が std を download するだけ`、実バイナリビルドには MSVC ARM64 toolset (VS Installer install) + `link.exe` ARM64 版 PATH 設定が必要。GitHub Actions `windows-latest` runner はデフォルトなし → setup action ([`ilammy/msvc-dev-cmd@v1`](https://github.com/ilammy/msvc-dev-cmd)) 必要。テスト実行には `windows-11-arm` runner (2024 preview) or QEMU 必要
- **補正:** 「追加」→「更新」(既存ファイルの channel bump + components に `rust-src` 追加 + `profile = "minimal"` 追加)。ARM64 target は **初期は含めない** (実需要時に追加、CI setup + runner cost を織り込んで判断)

### 5. §3-6 CI: stable job に alert 通知要件を追加

- **draft 表現:** stable ジョブは `continue-on-error: true` で最新 stable でビルド、失敗は非ブロッキング
- **fork 指摘:** `continue-on-error: true` の job が失敗しても PR status check は緑になる → **放置を防ぐため alert 通知が別途必要**。放置すると stable ジョブが常に赤で誰も気にしない状態になるリスク
- **補正:** §3-6 に「stable ジョブ失敗時に Slack / GitHub Issue auto-create / メール等の alert 通知をセット。alert 手段が無いなら stable ジョブを設けない方が安全」を追加要件として明記

### 6. §4 実施順序: step 明示化 (5 項目追加)

draft §4 は 8 step だが、以下 5 項目が暗黙的または欠落していた:

1. **`resolver = "2"` → `"3"` への変更** — edition 2024 移行時に自動 implies されるが、明示 step 化 (Cargo 1.84+ 環境で意図が明確)
2. **既存 `rust-toolchain.toml` の更新** — 新規追加ではない (baseline 事実)
3. **`Cargo.toml:24-27` の `toml = "0.7"` コメント処理** — MSRV 制約が外れたら誤導的になる → 削除 + `toml = "0.8+"` に update
4. **`cargo info` は Cargo 1.80 に存在しない** — baseline 実測で `error: no such command: info` 確認。crates.io Web UI or WebFetch 代替を明記
5. **依存 unicode-segmentation の pin 見直し** — 過去に framework transitive 起因で `="1.11.0"` に pin されている (commit `59d0dc4`)。MSRV 制約解除後は pin 不要になる可能性

**補正後の §4 は 10 step 構成** — spec v2 §4 参照

### 追加の細かい指摘 (spec v2 に反映済)

- **§3-3 実測データ追加:** `cargo clippy -- -W unsafe_op_in_unsafe_fn` で 72 warnings 実測。window.rs 55 (76%) / clipboard.rs 16 (22%) / renderer.rs 7 / swapchain.rs 4 の内訳
- **§3-5 追加作業不要の明記:** Cargo.lock は既に git tracked、.gitignore にマッチなし → §3-5 は satisfied
- **§3-2 例外規定不要:** どの Cargo.toml にも `publish = false` なし、公開予定 crate なし → 現状 §3-2 の crates.io 例外規定は不要
- **§5 リスク追加:** `resolver = "2"` → `"3"` 化で dep resolution が変わりビルドが壊れるリスク、step 3 直後の確認手順を明記
- **§6 再検討条件追加:** windows crate MSRV が 1.98.1 を追い越した場合の対応 (§3-7 の 6 週間更新ポリシーに従い channel bump)

## その後の変更 (2026-12-06 追記、Issue #349)

決定の中心 (`rust-version` を書かない、`rust-toolchain.toml` で 1.98.1 に固定、edition 2024 / resolver 3、`windows = "=0.62.2"`) は今も成り立つ。書いた時点の想定とずれたのは次の 4 点で、どれも決定を覆すものではない。

- **ターゲット**: `x86_64-pc-windows-msvc` だけのはずが、macOS 対応 (mac.1a、69954b04、2026-09-26) で `aarch64-apple-darwin` が加わった。どちらのホストからも両 OS を clippy で型検査する (`cargo check-win` / `cargo check-mac`) のが必須のゲートになった ([mac.1a 設計書](../superpowers/specs/2026-09-26-noriba-v0.5.0-mac.1a-foundation-design.md) D2 / D3、[mac.3 設計書](../superpowers/specs/2026-09-28-noriba-v0.5.0-mac.3-gui-core-design.md) D18、`.agents/rules/cross-platform.md`)。crate 単位ではなくモジュール単位で `cfg` を切るのは、macOS のコードが Windows でもコンパイル対象になるようにするため。
- **CI**: §3-6 の「固定版のジョブ (止める) + stable のジョブ (知らせる)」は作っていない (`.github/` がない)。検証は両 OS のローカルで回す `cargo xtask qa` と Dual-Gate リリースで行う ([ADR 0030](0030-manifest-driven-local-qa-dual-gate.md))。
- **6 週ごとの更新**: §3-7 の方針に反して、2026-09-11 の 1.98.1 から一度も上げていない。上げるときは、この方針に従うか方針自体を変えるかをその時に決める。
- **`unicode-segmentation = "=1.11.0"`**: 見直す予定だった固定が `Cargo.toml` に残っている。

## References

- **本 ADR 対象の spec:** [`../superpowers/specs/2026-09-11-noriba-msrv-migration-decision.md`](../superpowers/specs/2026-09-11-noriba-msrv-migration-decision.md)
- **前提となる UI アーキテクチャ ADR:** [`0001-ui-framework-not-adopted.md`](0001-ui-framework-not-adopted.md) (本 Phase 0 完了後、UI 実装に着手)
- **上位 design doc:** [`../superpowers/specs/2026-09-05-noriba-design.md`](../superpowers/specs/2026-09-05-noriba-design.md)
- **現行 workspace Cargo.toml:** `Cargo.toml` (削除対象の `rust-version = "1.80"`, `toml = "0.7"` cascade コメント, `unicode-segmentation` pin を含む)
- **現行 rust-toolchain.toml:** `rust-toolchain.toml` (更新対象)
- **CLAUDE.md:** `CLAUDE.md` (「Rust toolchain is pinned to 1.80.0 via rust-toolchain.toml」および「windows crate is pinned to `=0.58.0`」の記述、本 ADR 完了後に更新要)

### 外部参考

- **windows crate:** [crates.io windows](https://crates.io/crates/windows), [microsoft/windows-rs Releases](https://github.com/microsoft/windows-rs/releases), [docs.rs windows 0.62.2 Cargo.toml.orig](https://docs.rs/crate/windows/0.62.2/source/Cargo.toml.orig), [microsoft/windows-rs #3334 (CHANGELOG request)](https://github.com/microsoft/windows-rs/issues/3334)
- **Rust editions & resolver:** [Rust Edition Guide — Cargo Resolver](https://doc.rust-lang.org/edition-guide/rust-2024/cargo-resolver.html), [Rust Edition Guide — unsafe-op-in-unsafe-fn](https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-op-in-unsafe-fn.html), [RFC 3537 MSRV Resolver](https://rust-lang.github.io/rfcs/3537-msrv-resolver.html), [RFC 2585 unsafe-block-in-unsafe-fn](https://rust-lang.github.io/rfcs/2585-unsafe-block-in-unsafe-fn.html)
- **Rust release notes:** [Rust 1.84.0 blog (MSRV-aware resolver stable)](https://blog.rust-lang.org/2025/01/09/Rust-1.84.0/), [Rust 1.85.0 blog (edition 2024 stable)](https://blog.rust-lang.org/2025/02/20/Rust-1.85.0/)
- **rustup / toolchain files:** [rustup — The toolchain file](https://rust-lang.github.io/rustup/overrides.html#the-toolchain-file)
- **CI setup for ARM64:** [ilammy/msvc-dev-cmd](https://github.com/ilammy/msvc-dev-cmd) (MSVC ARM64 toolset setup action)
- **他プロジェクト事例:** [rust-bindgen #3147](https://github.com/rust-lang/rust-bindgen/issues/3147) (unsafe_op_in_unsafe_fn 段階的移行), [Zed](https://github.com/zed-industries/zed), [Bevy](https://github.com/bevyengine/bevy) (MSRV pin なし、stable 追従の他プロジェクト事例)
