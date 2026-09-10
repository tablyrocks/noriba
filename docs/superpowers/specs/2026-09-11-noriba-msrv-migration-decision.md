# noriba MSRV 廃止 + `rust-toolchain.toml` 主権化 + edition 2024 + `windows` crate 最新化

**作成日:** 2026-09-11
**対象バージョン:** v0.3.0 前段 (Phase 0: 土台整備)
**Status:** Accepted

**関連ドキュメント:**
- ADR: [`../../adr/0002-msrv-pin-removed-toolchain-file-adopted.md`](../../adr/0002-msrv-pin-removed-toolchain-file-adopted.md) (本決定の formal ADR)
- 前提となる UI アーキテクチャ決定: [`2026-09-11-noriba-ui-architecture-decision.md`](2026-09-11-noriba-ui-architecture-decision.md) (本 Phase 0 完了後、§5 実装に着手)
- 上位 design doc: [`2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md)
- 現行 `Cargo.toml` (workspace root): `Cargo.toml`
- 現行 `rust-toolchain.toml`: `rust-toolchain.toml`

**この spec の由来:**
洋一郎さんの意思決定文書 (2026-09-11 draft) をベースに、Claude Code による技術レビュー (fork agent adversarial cross-check + baseline 実測) で以下 6 補正を適用した v2 版:

1. **§1-1 windows crate MSRV 修正:** draft の `rust-version = "1.95"` / `edition = "2024"` は **master ブランチ (未リリース 0.100.0)** の値。crates.io 最新 `windows 0.62.2` (2025-10-06 公開) の実 MSRV は `rust-version = "1.82"` / `edition = "2021"` に修正
2. **§1-2「静かな塩漬け」argument rewrite:** noriba 現状 (edition 2021 + `resolver = "2"` + exact pin `=0.58.0`) では MSRV-aware resolver は発動していない。「手動 cascade (現在、`Cargo.toml:24-27` の `toml = "0.7"` コメントが literal 証拠) + 自動 cascade (edition 2024 移行後の `resolver = "3"` 自動有効化)」の 2 段構造に rewrite
3. **§1-4 表:** windows crate 必要バージョン 1.95 → 1.82 に訂正
4. **§3-1 rust-toolchain.toml:** 「追加」ではなく「更新」(既存ファイル: `channel = "1.80.0"`, components 2 個, x86_64 target のみ) → channel `1.98.1` + `rust-src` 追加 + `profile = "minimal"` 追加。ARM64 Windows target (`aarch64-pc-windows-msvc`) は **初期は除外**、実需要時に追加 (MSVC ARM64 toolset setup + `windows-11-arm` runner cost 判断を保留)
5. **§3-6 CI:** stable job (`continue-on-error: true`) の失敗が PR check の緑を止めないため、**alert 通知 (Slack / GitHub Issue auto-create / メール等) を要件として明記**
6. **§4 実施順序 step 明示化:** `resolver = "2"` → `"3"` 変更, 既存 rust-toolchain.toml **更新** (追加ではない), `Cargo.toml:24-27` の `toml = "0.7"` コメント削除, `cargo info` は Cargo 1.80 に存在しない ([WebFetch / crates.io Web UI 代替]), `toml` を `0.8+` に update

補正の詳細技術根拠は独立の fork agent による adversarial cross-check + `cargo clippy` による `unsafe_op_in_unsafe_fn` 警告先行測定 (72 警告実測) + baseline 調査で裏付け済 (ADR §Corrections applied to draft v1 参照)。

**Baseline 実測サマリ (2026-09-11):**
- rustc / cargo: 1.80.0
- workspace `rust-version`: `"1.80"` (root)、6 メンバー全部 `.workspace = true` 継承
- workspace `resolver`: `"2"` (MSRV-aware resolver 未有効化)
- windows crate: `=0.58.0` exact pin、resolved `v0.58.0`
- Cargo.lock: **既に committed**、`.gitignore` に無し → §3-5 は追加作業不要
- rust-toolchain.toml: **既存**、channel 1.80.0 + rustfmt/clippy + x86_64-pc-windows-msvc のみ
- `publish = false`: どの Cargo.toml にも無し (デフォルト publish=true だが公開実績なし) → §3-2 例外規定不要
- `unsafe_op_in_unsafe_fn` 警告実測: **72 件** (window.rs 55 + clipboard.rs 16 + renderer.rs 7 + swapchain.rs 4 - 一部重複あり)
- 他 lint warnings: **ゼロ**

---

# 決定：MSRV 宣言を廃止し、`rust-toolchain.toml` によるツールチェーン固定へ移行する

現在のワークスペースには `rust-version = "1.80"` (workspace root) が設定されている。これを**廃止**し、`rust-toolchain.toml` によるツールチェーン固定に置き換える。あわせて **edition 2024 への移行** と **`windows` crate の最新化 (0.58.0 → 0.62.2)** を行う。

まず前提として、**`1.80` という設定自体はプロジェクト開始時点では妥当な判断だった。** 本決定はその判断の否定ではなく、外部の状況 (`windows` crate の MSRV 上昇、edition 2024 の到来、MSRV-aware resolver の stabilize) が変化したことによる方針更新である。

---

## 1. 根拠

### 1-1. 【決定的】`windows` crate が MSRV 1.80.0 を追い越した

`windows` crate crates.io 最新版 `0.62.2` (2025-10-06 公開) の `Cargo.toml`:

```toml
version = "0.62.2"
edition = "2021"
rust-version = "1.82"
```

Rust 1.82 は 2024-10-17 リリースで、noriba 現行 pin (1.80.0, 2024-07-25 リリース) から **2 リリース分の差**。

参考までに、`windows` crate master ブランチ (未リリース 0.100.0 dev) は既に `rust-version = "1.95"` / `edition = "2024"` に上がっている。**crates.io 公開の次バージョン以降で 1.82 を追い越し、1.95 に到達する可能性が高い**。

つまり現状は次の状態:

> **MSRV 1.80.0 を維持することは、「`windows` crate を 0.58 系のまま塩漬けにする」と宣言することと同義。**

`windows` は本プロジェクトの土台そのものである。Win32 / COM バインディングには新規 API の追加、シグネチャの修正、`unsafe` 周りの改善が継続的に入る (例: ARM64EC 対応が 0.59 で追加)。ここを固定する制約は本プロジェクトでは受け入れられない。

**0.58.0 → 0.62.x の主要な破壊的変更 (fork 調査より):**
- `Result` が `windows-result` crate に分離 (0.61 前後)
- `HSTRING` / `PCWSTR` が `windows-strings` crate に分離 (0.60 前後) — re-export で back-compat 保持の場合が多いが、`use` パスの更新が必要な可能性
- `IME_COMPOSITION_STRING` (`GCS_COMPSTR` / `GCS_RESULTSTR` / `GCS_COMPATTR` / `GCS_CURSORPOS`) の型が u32 flag → newtype struct 化された可能性 (0.60 前後の pattern)。noriba 側 `flags & GCS_RESULTSTR.0 != 0` の書き方は `.0` アクセスなので newtype 化されていても動作するが、実測必要
- 公式 CHANGELOG は不在 ([microsoft/windows-rs #3334](https://github.com/microsoft/windows-rs/issues/3334) で起票中)、[Releases page](https://github.com/microsoft/windows-rs/releases) 個別確認要

### 1-2. 現在は手動 dep pin cascade、edition 2024 移行後は「静かな塩漬け」が自動発動する

`Cargo` の MSRV-aware resolver (Rust 1.84.0 で stabilize) は `rust-version` を参照して「その MSRV で動作する依存バージョン」を選択する。

**現在の noriba の状態 (発動条件を満たしていない):**

- `edition = "2021"` (edition 2024 だと `resolver = "3"` が implies される)
- `resolver = "2"` を workspace で明示 (MSRV-aware resolver は無効)
- `windows = { version = "=0.58.0" }` の exact pin (resolver の選択が発動しない)

つまり **noriba 現状では MSRV-aware resolver は発動していない**。しかし、**同等の効果が手動運用で既に発生している**。

**現在起きていること (手動 cascade — literal な in-source 証拠):**

workspace `Cargo.toml:24-27`:

```toml
# toml 0.8+ pulls hashbrown 0.17 which requires edition2024; stay on 0.7
# until the workspace bumps rust-toolchain past 1.80. The 0.7 API is enough
# for the serde-based Deserialize we use.
toml = "0.7"
```

workspace `Cargo.toml:28`:

```toml
unicode-segmentation = "=1.11.0"
```

これら **2 箇所の pin は MSRV 起因**。開発者が MSRV を守るために、最新版 (`toml 0.8`, `unicode-segmentation` の framework-transitive 版) を手動で避けている。resolver 起因ではないが、**dep pin cascade が実質的に発生している**という事実は変わらない。

**将来起きること (自動 cascade — RFC 3537 でいう "silent freeze"):**

edition 2024 に移行した瞬間、以下が **自動有効化**される:
- `resolver = "3"` が implied
- `incompatible-rust-version = "fallback"` が implied
- Cargo が MSRV を守るために依存版数を **自動的に下げ始める**

もし `rust-version` を workspace に残したまま edition 2024 に移行すると、`cargo update` を実行しても新しい依存が入ってこなくなる。**ビルドは通り、エラーも警告も出ない。** 「動いているから問題ない」という状態のまま依存が古くなっていくため、能動的に検知しない限り気づけない。

**今 `rust-version` を削除しておくことは、この自動 cascade の予防**であると同時に、既に発生している手動 cascade (`toml = "0.7"`, `unicode-segmentation = "=1.11.0"`) の根本原因解消でもある。

### 1-3. アプリケーションに MSRV の受益者が存在しない

`rust-version` (MSRV) は本来、**crates.io で公開するライブラリが下流の利用者に対して行う互換性の契約**である。「古いツールチェーンに固定された利用者でもビルドできる」ことを保証するための仕組み。

`noriba` は Windows 向けのバイナリ配布アプリケーションであり、下流の利用者は存在しない。ビルドするのは開発者と CI のみ。この構成において MSRV 宣言は:

- **誰も守らない** (検証する下流がいない)
- **誰も得しない** (互換性を必要とする利用者がいない)
- **コストだけ残る** (1-1, 1-2 の依存固定)

**baseline 確認:** noriba 内のどの `Cargo.toml` にも `publish = false` は無い (デフォルト `publish = true` だが、公開実績なし & CLAUDE.md にも公開意図の記述なし)。**§3-2 の「crates.io 公開 crate の MSRV 例外規定」は現状不要**。

本プロジェクトに必要なのは「互換性の契約 (下限の宣言)」ではなく「**ビルドの再現性 (バージョンの固定)**」である。両者は別の仕組みで実現する (§2)。

### 1-4. 1.80.0 のままで利用できない言語機能

特に本プロジェクトの性質 (COM / Win32 の unsafe FFI が中心) に影響が大きい順に列挙する。

| 機能 | 必要バージョン | 本プロジェクトへの影響 |
|---|---|---|
| **`windows` crate 0.62.x** | **1.82** | **土台の依存が固定される (§1-1)** — v1 draft の "1.95" は master、crates.io 最新は 1.82 |
| **edition 2024 の `unsafe_op_in_unsafe_fn` デフォルト警告** | 1.85 | **`unsafe fn` 内でも unsafe 操作に明示的な `unsafe {}` が必要になる。safe なロジックと unsafe な FFI が混在する `wnd_proc` や IMM32 呼び出しで、危険な境界がコード上に可視化される。本コードベースで最も価値が大きい変更** (**実測 72 警告**、§3-3 参照) |
| `&raw const` / `&raw mut` | 1.82 | `COMPOSITIONFORM` / `CANDIDATEFORM` 等の Win32 構造体を `MaybeUninit` から組む際、中間参照を経由せず生ポインタを取得できる。未初期化・アラインメント不正に起因する UB を構造的に回避できる |
| let chains (edition 2024) | 1.88 | `wnd_proc` の分岐と IM レイヤーのヒットテストでネストが大幅に減る |
| trait upcasting | 1.86 | `dyn TextInputTarget` → `dyn Widget` のアップキャスト (関連: UI 決定 spec v2 §3-5 の `DispatchOp` widget_id 拡張 pattern と補完) |
| `#[expect(...)]` | 1.81 | `#[allow]` と異なり「抑制が不要になった」ことを警告してくれる。lint 抑制の棚卸しが可能になる |
| `std::io::pipe` | 1.87 | 匿名パイプが標準ライブラリで利用可能。プロセス管理まわりの依存削減の可能性 |

上位 2 件は「あると便利」ではなく、**本プロジェクトの安全性と保守性に直接効く**項目。

### 1-5. 参考: 他の依存は制約にならない

- **`taffy`** (UI 決定 spec v2 で採用): 現行 `Cargo.toml` は `rust-version = "1.71"` / `edition = "2021"` → 制約なし
- **`portable-pty`** (noriba-pty transitive dep): `windows-sys` 0.5x 系に依存。**`windows` crate 本体 (`noriba-gui`/`noriba-render` で使う `windows = 0.62.x`) と `windows-sys` は別クレートなので、両立可能** (実 resolved: workspace 内に `windows-sys v0.59.0` と `v0.61.2` が共存済み、問題なし)

本件のボトルネックは `windows` 一点。

---

## 2. 前提の整理: `rust-version` と `rust-toolchain.toml` は目的が異なる

本決定は「ツールチェーンを安定させたい」という当初の意図を**否定するものではなく、より確実に達成するもの**である。両者の役割は次の通り。

| | `rust-version`（MSRV） | `rust-toolchain.toml` |
|---|---|---|
| 意味 | 「**これより古くなければ動く**」= **下限**の宣言 | 「**全員がこれを使う**」= **固定** |
| 主な用途 | 公開ライブラリの下流互換性 | アプリケーションのビルド再現性 |
| 強制力 | 実質なし (下流が守るかどうか) | rustup が自動的に切り替える |
| 副作用 | MSRV-aware resolver が古い依存を選ぶ (edition 2024 + resolver v3 で自動) | なし |
| 本件での有効性 | ❌ 受益者なし・依存固定の害あり | ✅ 開発者・CI・エージェントが同一環境になる |

ビルドの安定性を求めるなら、`rust-toolchain.toml` の方が**厳密に強力**。かつ「上げるときは意図的に上げる」というコントロールも得られる。

---

## 3. 決定内容

### 3-1. 既存 `rust-toolchain.toml` を更新（新規追加ではない）

**現状 (baseline):**

```toml
[toolchain]
channel = "1.80.0"
components = ["rustfmt", "clippy"]
targets = ["x86_64-pc-windows-msvc"]
```

**更新後:**

```toml
[toolchain]
channel = "1.98.1"
components = ["rustfmt", "clippy", "rust-src"]
targets = ["x86_64-pc-windows-msvc"]
profile = "minimal"
```

**変更点と根拠:**

- **`channel = "1.98.1"`** — 洋一郎さん初稿の提案通り、最新 stable の exact pin。`"stable"` では時期によってビルド結果が変わり、再現性の目的を満たさない。1.98.1 で得られる主な恩恵:
  - `windows` 0.62.x (MSRV 1.82) が使える
  - edition 2024 (Rust 1.85+) の `unsafe_op_in_unsafe_fn` warn がフル活用可能
  - `&raw const` / `&raw mut` (1.82), `#[expect(...)]` (1.81), trait upcasting (1.86), let chains (1.88), `std::io::pipe` (1.87) がすべて利用可能
- **`rust-src`** を components に追加 — `rust-analyzer` / IDE の完全な std ソース参照、`cargo build -Z build-std` (将来必要になった場合の binary size 最適化) のため
- **`profile = "minimal"`** を追加 — `docs`, `rust-analysis` 等の rustup default 追加コンポーネントを install しない。個別に必要なものは `components` で明示 (`rustfmt`, `clippy`, `rust-src`)
- **`targets = ["x86_64-pc-windows-msvc"]`** — 現状維持。ARM64 Windows target (`aarch64-pc-windows-msvc`) は **初期は含めない** (fork 検証より):
  - `targets` 追加 = rustup が std を download するだけ、実バイナリのビルドには MSVC ARM64 toolset (VS Installer で追加 install)、`link.exe` ARM64 版 PATH 設定が必要
  - GitHub Actions `windows-latest` runner に ARM64 cross toolchain がデフォルトなし → [`ilammy/msvc-dev-cmd@v1`](https://github.com/ilammy/msvc-dev-cmd) 等の setup action 必要
  - ARM64 バイナリ **テスト実行** には `windows-11-arm` runner (2024 preview) または QEMU 必要 → runner cost + setup 手間
  - **推奨:** ARM64 需要が実際に出た時点で `targets` 追加 + CI setup action 追加を同時に行う。「後から追加より最初から通しておく方が安い」は理論上正しいが、noriba の現時点では ROI が悪い

### 3-2. `rust-version` の削除

ワークスペースおよび全メンバー crate から `rust-version` を削除する。

**baseline 確認:**
- workspace root `Cargo.toml:14`: `rust-version = "1.80"` (削除対象、1 箇所)
- 全 6 メンバー crate: `rust-version.workspace = true` (workspace root 削除で自動的に無効化される、明示削除は不要だが cleanup として削除推奨)

**例外規定:** crates.io へ公開する予定の crate をワークスペースから切り出す場合、その crate にのみ `rust-version` を残す。値は「現行 stable - 2〜3 リリース」程度 (1.98.1 時点なら 1.95〜1.96) とし、`cargo-msrv` による CI 検証を必須とする。**検証されない MSRV 宣言は書かない**。

**現状:** 公開予定 crate なし (§1-3 の baseline 確認)。例外規定は不要。

### 3-3. edition 2024 への移行

**baseline 確認:** 現状 `edition = "2021"` (workspace root)、全メンバー `.workspace = true` 継承。

移行手順:

```powershell
cargo fix --edition                 # 自動修正
# workspace Cargo.toml と全メンバー Cargo.toml の edition を "2024" に変更
cargo fix --edition-idioms
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

**`unsafe_op_in_unsafe_fn` 警告実測値: 72 件** (`cargo clippy --workspace -- -W unsafe_op_in_unsafe_fn` で先行測定、2026-09-11):

| ファイル | 警告数 | シェア |
|---|---:|---:|
| `crates/noriba-gui/src/window.rs` (wnd_proc + IMM32 helpers + set_ime_composition_pos) | **55** | 76% |
| `crates/noriba-gui/src/clipboard.rs` | **16** | 22% |
| `crates/noriba-render/src/renderer.rs` (D2D 描画) | **7** | 10% |
| `crates/noriba-render/src/swapchain.rs` (DXGI) | **4** | 6% |
| **合計** | **72** | 100% |

- 76% が `window.rs` に集中 → **一括で `unsafe {}` block wrap するだけの mechanical work**、実質数時間規模で解消可能
- 他 lint warnings は **ゼロ** (noriba コードは全体的にクリーン ✨)

**移行を段階的に行いたい場合:** crate ルートに一時的に `#![allow(unsafe_op_in_unsafe_fn)]` を置いて edition 移行を先に完了させ、その後モジュール単位で解除していく方法を取って構わない。他プロジェクト実績: [rust-bindgen #3147](https://github.com/rust-lang/rust-bindgen/issues/3147), winit, tokio が同 pattern を採用。ただし **一時措置であることを TODO コメントで明示し、解除完了までを 1 つのタスクとして管理する**こと。allow を置いたまま放置しない。

`unsafe_op_in_unsafe_fn` により**相当数の警告が発生する見込み** (実測 72 件)。**これは想定通りであり、価値そのもの**。unsafe の境界が全て可視化されるため、この機会に整理する。

### 3-4. `windows` crate の最新化 (0.58.0 → 0.62.2)

edition 2024 移行の完了後に実施する。

**現状:** `windows = { version = "=0.58.0" }` (workspace root)、`noriba-gui` と `noriba-render` で直接依存 + `noriba-pty` の dev-dep。

**変更:** `windows = "0.62"` (range 指定に変更、または exact `"=0.62.2"` pin)。

**破壊的変更の予想範囲 (§1-1 より):**
- `use windows::core::Result` → `use windows::core::Result` (re-export で back-compat 保持の可能性、実測必要)
- `HSTRING` / `PCWSTR` の import path 更新の可能性
- `IME_COMPOSITION_STRING` (`GCS_COMPSTR` 等) の型変更の可能性
- Direct2D (`ID2D1DeviceContext`, `ID2D1Factory1`), DirectWrite (`IDWriteTextLayout`) のシグネチャ変更の可能性

**IMM32 / Direct2D / DirectWrite の呼び出し箇所を重点的に確認する:**
- `crates/noriba-gui/src/composition.rs`
- `crates/noriba-gui/src/window.rs:811-919` (WM_IME_* handlers, `IMR_QUERYCHARPOSITION`, `IMR_DOCUMENTFEED`)
- `crates/noriba-gui/src/window.rs:563-654` (`read_ime_composition_string`, `read_ime_composition_attrs`, `read_ime_cursor_wchar`, `set_ime_composition_pos`)
- `crates/noriba-render/src/renderer.rs`
- `crates/noriba-render/src/swapchain.rs`
- `crates/noriba-render/src/text.rs`
- `crates/noriba-render/src/device.rs`

**IME 実機確認を完了条件に含める** (§5 リスク対策も参照): ATOK / Microsoft IME / Google 日本語入力の 3 IME で以下を確認:
1. 「よういちろう」→「洋一郎」の変換・確定
2. ATOK の 《...》 hint 表示 (`ATTR_TARGET_NOTCONVERTED` = attr 3)
3. 候補ウィンドウの位置 (`IMR_QUERYCHARPOSITION` 経路、cursor cell 追従)
4. 推測変換 (`IMR_DOCUMENTFEED`、ATOK)

### 3-5. `Cargo.lock` — 既にコミット済み ✅

**baseline 確認:** `git ls-files --error-unmatch Cargo.lock` が成功 → **Cargo.lock は既に git tracked**。`.gitignore` にも Cargo.lock マッチなし。

**追加作業:** **不要** (§3-5 は既に満たされている)。

### 3-6. CI を 2 本立てにする + alert 通知

- **pinned ジョブ**: `rust-toolchain.toml` のバージョン (1.98.1) でビルド・テスト。これが正式なビルド。**失敗はブロッキング**
- **stable ジョブ**: 最新 stable でビルド。`continue-on-error: true` とし、新しい lint や将来の破壊を先行検知

**GitHub Actions matrix 例:**

```yaml
jobs:
  test:
    strategy:
      matrix:
        rust: [pinned, stable]
        include:
          - rust: pinned
            continue-on-error: false
          - rust: stable
            continue-on-error: true
    runs-on: windows-latest
    steps:
      - uses: actions/checkout@v4
      - name: Install toolchain (pinned)
        if: matrix.rust == 'pinned'
        run: rustup show    # rust-toolchain.toml が pin する
      - name: Install toolchain (stable)
        if: matrix.rust == 'stable'
        run: rustup override set stable
      - run: cargo test --workspace
      - run: cargo clippy --workspace -- -D warnings
```

**⚠️ alert 通知の要件 (fork 指摘):**

`continue-on-error: true` の job が失敗しても PR status check は緑になる。**放置を防ぐため、失敗時に alert 通知を別途セット**する:

- Slack notification ([slackapi/slack-github-action](https://github.com/slackapi/slack-github-action))
- GitHub Issue auto-create ([JasonEtco/create-an-issue](https://github.com/JasonEtco/create-an-issue))
- メール通知
- 他

**alert 手段が無いなら stable ジョブを設けない方が安全** — 常に赤で誰も気にしない状態になるリスク。

### 3-7. ツールチェーン更新ポリシー

- Rust は 6 週間ごとにリリースされる。**リリースごとに `channel` を上げ、`cargo clippy` と `cargo test` を通すだけの軽量タスクとして扱う**
- ただし **プロダクトのリリース直前 2 週間は凍結**する
- まとめて一気に上げる運用は取らない (差分が大きくなるほど移行コストが非線形に増えるため)
- 他プロジェクト実績 (fork 調査): Zed (MSRV pin なし、stable 追従), Bevy (MSRV なし、stable 追従) が本プロジェクトの性質に近い

---

## 4. 実施順序

本作業は **UI 実装 (UI 決定 spec v2 §5 以降) に着手する前の「Phase 0: 土台整備」** として先行実施する。UI コードが増えてから edition 移行を行うと、修正対象が無用に増えるため。

1. **現状調査 (完了)** — §7 の検証コマンド実行結果は本 spec v2 の冒頭 baseline セクション参照
2. **`Cargo.lock` 状態確認** — 既に committed ✅ (追加作業なし)
3. **workspace `resolver = "2"` → `"3"` への変更**
   - `Cargo.toml:2` の `resolver = "2"` を `"3"` に変更
   - edition 2024 移行時に自動 implies されるが、明示しておくと Cargo 1.84+ 環境で意図が明確
4. **`rust-toolchain.toml` の更新** (既存ファイル):
   - `channel = "1.80.0"` → `"1.98.1"`
   - `components` に `"rust-src"` 追加
   - `profile = "minimal"` 追加
   - `targets` は現状維持 (`["x86_64-pc-windows-msvc"]`)
5. **`rust-version` の削除**:
   - workspace `Cargo.toml:14` の `rust-version = "1.80"` を削除
   - 全 6 メンバー crate の `rust-version.workspace = true` 削除 (cleanup)
6. **`Cargo.toml:24-27` の `toml = "0.7"` コメント処理**:
   - MSRV 制約は外れるため、コメント内容は誤導的になる → コメント削除
   - `toml` を `"0.8+"` に update (edition 2024 移行が完了する step 7 の後で実施することも可能、順序は柔軟)
7. **edition 2024 への移行** (§3-3 参照、実測 72 warnings 解消):
   - workspace + 全メンバー `edition = "2024"` に変更
   - `cargo fix --edition` → 手動確認
   - crate root に一時的に `#![allow(unsafe_op_in_unsafe_fn)]` (TODO コメント付き) を置く選択肢あり
   - モジュール単位で `unsafe {}` block wrap → allow 解除
8. **`windows` crate の最新化** (§3-4 参照):
   - `windows = "=0.58.0"` → `"0.62"` (or `"=0.62.2"`)
   - 破壊的変更対応 (IMM32 / Direct2D / DirectWrite の import path・型シグネチャ)
   - **IME 実機確認** (ATOK / MS-IME / Google 日本語入力の 3 IME で §3-4 記載の 4 項目)
9. **CI の 2 本立て化** (§3-6 参照):
   - pinned job (blocking) + stable job (continue-on-error + alert 通知)
   - GitHub Actions ワークフロー追加 or 既存更新
10. **完了確認 & UI 決定 spec v2 §5 (WM_PAINT 一本化) へ引き継ぎ**

**注意:**
- Cargo 1.80 には `cargo info` コマンドが存在しない (2026-09-11 baseline で確認: `error: no such command: info`)。crates.io の情報取得は Cargo 1.98 (step 4 完了後) から `cargo info` が利用可能。それまでは [`crates.io Web UI`](https://crates.io/crates/windows) or `WebFetch` 経由で確認
- Step 4 で toolchain を bump した瞬間、`cargo build` が再走行する可能性あり (dep re-resolution)。step 4 の直後に `cargo build --workspace` で通ることを確認してから step 5 に進む

---

## 5. 想定されるリスクと対策

| リスク | 対策 |
|---|---|
| `unsafe_op_in_unsafe_fn` の警告 72 件の対応で作業が長期化 | §3-3 の段階的移行を採用。allow は TODO 付きの一時措置、解除までをタスク化。76% が `window.rs` 集中なので実質数時間規模 |
| `windows` 0.58 → 0.62.2 の破壊的変更が広範囲に及ぶ | edition 移行 (step 7) と **同時に行わない**。1 コミット 1 目的を守り、切り分け可能にする |
| ツールチェーン更新で clippy の新規 lint が大量に出る | pinned ジョブでブロックし、stable ジョブで先行検知する運用 (§3-6) により、一度に来ないようにする。ただし alert 通知が必須 |
| `windows` 更新で IME 挙動が変わる | IMM32 関連 (`ImmGetCompositionStringW`, `ImmSetCompositionWindow`, `ImmSetCandidateWindow`) は型シグネチャが変わりやすい。**ATOK / Microsoft IME / Google 日本語入力での実機確認を完了条件に含める** (§3-4 の 4 項目) |
| `resolver = "3"` 化 (step 3) で dep resolution が変わりビルドが壊れる | step 3 の直後に `cargo build --workspace && cargo test --workspace` で確認。壊れた場合、step 5 の rust-version 削除まで一時保留し、原因調査 |
| CI stable ジョブが常に赤で放置される | alert 通知 (§3-6) を必須要件化。手段が無いなら stable ジョブ自体を設けない |
| ARM64 Windows で動かなくなる (将来対応時) | 本 Phase 0 では x86_64 のみ対応。ARM64 は実需要時に別 Phase として追加 (rust-toolchain.toml の targets 追加 + CI setup action 追加 + `windows-11-arm` runner cost 判断) |

---

## 6. 本決定を再検討する条件

- crates.io に公開する crate をワークスペースから切り出すことが決定した場合 → その crate に限り MSRV 宣言を復活させる (§3-2 の例外規定に従う)
- `windows` crate の最新版で解決不能な回帰が発生した場合 → バージョンを固定した上で、固定理由と解除条件をコメントで明記する (MSRV 経由での間接的な固定は行わない)
- ARM64 Windows 対応の実需要が出た場合 → rust-toolchain.toml の `targets` に `aarch64-pc-windows-msvc` 追加 + CI に MSVC ARM64 toolset setup action 追加 + `windows-11-arm` runner の cost 判断
- `windows` crate の MSRV が Rust 1.98.1 (本 spec で pin する版) を追い越した場合 → §3-7 の 6 週間更新ポリシーに従い channel を bump

なお「更新作業が面倒」「警告が多い」は再検討の理由にならない。それらは §1-1 の依存固定を回避する対価として受け入れた前提。

---

## 参考

- **本 spec 対象の ADR:** [`../../adr/0002-msrv-pin-removed-toolchain-file-adopted.md`](../../adr/0002-msrv-pin-removed-toolchain-file-adopted.md)
- **前提となる UI アーキテクチャ決定:** [`2026-09-11-noriba-ui-architecture-decision.md`](2026-09-11-noriba-ui-architecture-decision.md) (本 Phase 0 完了後、§5 実装着手)
- **上位 design doc:** [`2026-09-05-noriba-design.md`](2026-09-05-noriba-design.md)

### 外部参考

- [Rust Edition Guide — Cargo Resolver](https://doc.rust-lang.org/edition-guide/rust-2024/cargo-resolver.html)
- [Rust Edition Guide — unsafe-op-in-unsafe-fn](https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-op-in-unsafe-fn.html)
- [RFC 3537 MSRV Resolver](https://rust-lang.github.io/rfcs/3537-msrv-resolver.html)
- [Rust 1.84.0 blog (MSRV-aware resolver stable)](https://blog.rust-lang.org/2025/01/09/Rust-1.84.0/)
- [Rust 1.85.0 blog (edition 2024 stable)](https://blog.rust-lang.org/2025/02/20/Rust-1.85.0/)
- [docs.rs windows 0.62.2 Cargo.toml.orig](https://docs.rs/crate/windows/0.62.2/source/Cargo.toml.orig)
- [rustup — The toolchain file](https://rust-lang.github.io/rustup/overrides.html#the-toolchain-file)
- [microsoft/windows-rs Releases](https://github.com/microsoft/windows-rs/releases)
- [microsoft/windows-rs #3334 (CHANGELOG request)](https://github.com/microsoft/windows-rs/issues/3334)
