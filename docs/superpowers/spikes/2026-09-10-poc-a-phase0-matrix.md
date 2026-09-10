# PoC-A Phase 0: Matrix (paper analysis) findings

**実施日:** 2026-09-10
**Spec:** [../specs/2026-09-10-noriba-poc-a-ui-framework-design.md](../specs/2026-09-10-noriba-poc-a-ui-framework-design.md) §6

> **Note (2026-09-11 restore):** 本 findings は当初 `spike/poc-a-phase1-smoke` branch 上で作成された (commit `6173171`) が、PoC-A 中止決定 (spec v2: [`../specs/2026-09-11-noriba-ui-architecture-decision.md`](../specs/2026-09-11-noriba-ui-architecture-decision.md)) に伴い branch 削除 → main 上に findings が残らない状態になっていた。**将来の再検討時に候補評価根拠を失わないため、本ファイルを main に restore した。**

## 判定基準 (hard constraint)

| # | 軸 | Pass 条件 |
|---|---|---|
| M1 | MSRV | Rust 1.80.0 で cargo build が通る |
| M2 | Windows target | Windows 10 22H2 / Windows 11 で公式サポート |
| M3 | IME doc | Windows IME 抽象がドキュメント化されている |
| M4 | License | GPL / Apache / MIT / MPL のいずれか |
| M5 | 生存 | 直近 6 ヶ月以内に commit + release |

## 判定表

| 候補 | 最新 version | M1 MSRV | M2 Win | M3 IME | M4 License | M5 生存 | Phase 1 進出 |
|---|---|---|---|---|---|---|---|
| 0 現構成 (D2D + Win32) | (自明) | ✅ | ✅ | ✅ (実装済) | 自由 | ✅ | ✅ |
| 1 Slint | 1.17.1 (2026-07-07) | ❌ (`rust-version` 1.92) | ✅ | ⚠️ (API はあるが Windows IME フリーズ既知バグ) | ✅ (GPL-3.0 系) | ✅ | ❌ |
| 2 iced | 0.14.0 (2025-12-07) | ❌ (`rust-version` 1.88 + edition2024) | ✅ | ✅ (preedit IME 対応進行中) | ✅ (MIT) | ✅ | ❌ |
| 3 egui + eframe | 0.36.2 (2026-09-08) | ❌ (`rust-version` 1.95 + edition2024) | ✅ | ⚠️ (Windows IME の過去 issue あり、現状未確認) | ✅ (MIT/Apache-2.0) | ✅ | ❌ |
| 4 winit + wgpu + glyphon | winit 0.30.13 / wgpu 30.0.1 / glyphon 0.12.0 | ⚠️ (winit のみ✅、wgpu/glyphon は旧版固定が必要) | ✅ | ✅ (`WindowEvent::Ime` 明文化、Windows 実装あり) | ✅ (MIT/Apache-2.0 系) | ✅ | ⚠️ 条件付き |

**M1 に関する全体所見 (想定外の結果):** 4 候補中 3 候補 (Slint / iced / egui+eframe) が **現在の最新版では M1 (Rust 1.80.0 MSRV) をハード fail** した。Slint は `rust-version = "1.92"`、egui/eframe は `rust-version = "1.95"` かつ `edition = "2024"`、iced も `rust-version = "1.88"` かつ `edition = "2024"` — CLAUDE.md に明記されている「edition2024 を要求する依存は禁止 (`clap_lex` を理由に clap を採用しなかった経緯と同じ)」に正面から抵触する。winit + wgpu + glyphon のみが winit 単体で M1 を満たすが、wgpu/glyphon は最新版 (wgpu 30.0.1 = `rust-version 1.87`) だと fail し、2024 年当時の版 (wgpu v22.0.0 = `rust-version 1.74`) まで pin すれば通る、という条件付きの結果になった。

## 候補別根拠

### Slint
- 最新 version: 1.17.1 (2026-07-07 リリース) [source: lib.rs/crates/slint](https://lib.rs/crates/slint)
- MSRV: `rust-version = "1.92"` (workspace.package, タグ `v1.17.1` の Cargo.toml で直接確認) [source: raw.githubusercontent.com/slint-ui/slint/v1.17.1/Cargo.toml](https://raw.githubusercontent.com/slint-ui/slint/v1.17.1/Cargo.toml)
- Windows: 公式サポート対象 (README / examples に Windows ビルド記載あり、Direct2D/Skia/FemtoVG バックエンド経由) [source: github.com/slint-ui/slint](https://github.com/slint-ui/slint)
- IME: `TextInput` の composition (preedit) イベントは `i-slint-core` にドキュメント化されているが、Windows の Microsoft Pinyin IME 切り替え時に UI がフリーズする既知バグが未解決で残っている (Issue #8716, 2026 年時点でオープン) [source: github.com/slint-ui/slint/issues/8716](https://github.com/slint-ui/slint/issues/8716) [source: deepwiki.com/slint-ui/slint/2.4-input-event-processing](https://deepwiki.com/slint-ui/slint/2.4-input-event-processing)
- License: `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0` — GPL-3.0 branch は noriba の OSS 方針上 許容可 [source: raw.githubusercontent.com/slint-ui/slint/v1.17.1/Cargo.toml](https://raw.githubusercontent.com/slint-ui/slint/v1.17.1/Cargo.toml)
- 生存: 活発。直近 commit 2026-09-03、直近リリース 2026-07-07 (1.17.1) [source: github.com/slint-ui/slint/releases](https://github.com/slint-ui/slint/releases)
- 判定: **M1 ❌ (hard fail)**。他軸は概ね良好だが MSRV 1.92 は現行 workspace ピン (1.80.0) から乖離が大きく、旧版に固定しても API/バックエンドの変化が速いため現実的な回避策にならない。**Phase 1 進出: ❌**

### iced
- 最新 version: 0.14.0 (2025-12-07 リリース、開発 trunk は 0.15.0-dev) [source: lib.rs/crates/iced](https://lib.rs/crates/iced)
- MSRV: `rust-version = "1.88"`、`edition = "2024"` (タグ `0.14.0` の Cargo.toml で直接確認) [source: raw.githubusercontent.com/iced-rs/iced/0.14.0/Cargo.toml](https://raw.githubusercontent.com/iced-rs/iced/0.14.0/Cargo.toml)
- Windows: winit バックエンド経由で Tier 1 サポート。System76 Cosmic デスクトップ (Linux 中心) での実運用実績があるが、iced 自体はクロスプラットフォームでバイナリ配布・examples も Windows 対応 [source: phoronix.com/news/COSMIC-Desktop-Iced-Toolkit](https://www.phoronix.com/news/COSMIC-Desktop-Iced-Toolkit)
- IME: 0.14.0 で「variable text size for preedit IME window」対応が入るなど、preedit (IME 変換中表示) 周りの改善が継続的に行われている [source: github.com/iced-rs/iced/releases/tag/0.14.0](https://github.com/iced-rs/iced/releases/tag/0.14.0)
- License: MIT [source: raw.githubusercontent.com/iced-rs/iced/0.14.0/Cargo.toml](https://raw.githubusercontent.com/iced-rs/iced/0.14.0/Cargo.toml)
- 生存: 活発。0.14.0 (2025-12-07) 以降も trunk で 0.15.0-dev の開発が継続 [source: lib.rs/crates/iced](https://lib.rs/crates/iced)
- 判定: **M1 ❌ (hard fail)**。`edition = "2024"` は CLAUDE.md が明示的に禁止している制約 (edition2024 系 transitive dep 拒否の前例と同じ理由) に直接抵触する。**Phase 1 進出: ❌**

### egui + eframe
- 最新 version: eframe 0.36.2 (2026-09-08 リリース) [source: lib.rs/crates/eframe](https://lib.rs/crates/eframe)
- MSRV: `rust-version = "1.95"`、`edition = "2024"` (タグ `0.36.2` の egui workspace Cargo.toml で直接確認) [source: raw.githubusercontent.com/emilk/egui/0.36.2/Cargo.toml](https://raw.githubusercontent.com/emilk/egui/0.36.2/Cargo.toml)
- Windows: eframe のネイティブバックエンド (wgpu/glow) で最も一般的なターゲットの一つ。公式に Windows サポート [source: lib.rs/crates/eframe](https://lib.rs/crates/eframe)
- IME: `egui_winit::State` が IME composition イベントを処理する設計だが、Windows 固有の不具合報告が過去に複数あり (例: Issue #2317 「Windows 11 で IME を切り替えられない」)、現行バージョンでの解消状況は本調査 (paper analysis) の範囲では確認できず、Phase 1 の実機検証が必要 [source: github.com/emilk/egui/issues/2317](https://github.com/emilk/egui/issues/2317) [source: deepwiki.com/emilk/egui/4.5-text-input-and-editing](https://deepwiki.com/emilk/egui/4.5-text-input-and-editing)
- License: `MIT OR Apache-2.0` [source: raw.githubusercontent.com/emilk/egui/0.36.2/Cargo.toml](https://raw.githubusercontent.com/emilk/egui/0.36.2/Cargo.toml)
- 生存: 非常に活発 (週次に近いリリース頻度、直近リリース 2026-09-08、コントリビューター97名) [source: lib.rs/crates/eframe](https://lib.rs/crates/eframe)
- 判定: **M1 ❌ (hard fail)**。iced と同じ理由 (`edition = "2024"` + MSRV 1.95) で workspace 1.80.0 ピンと両立しない。**Phase 1 進出: ❌**

### winit + wgpu + glyphon
- 最新 version: winit 0.30.13 (2026-03-02) / wgpu 30.0.1 (2026-08-22) / glyphon 0.12.0 (2026-07-09) [source: lib.rs/crates/winit](https://lib.rs/crates/winit) [source: lib.rs/crates/wgpu](https://lib.rs/crates/wgpu) [source: lib.rs/crates/glyphon](https://lib.rs/crates/glyphon)
- MSRV:
  - winit 0.30.13: `rust-version = "1.70.0"`, `edition = "2021"` (タグ `v0.30.13` の Cargo.toml で直接確認) — **M1 ✅ 単体で通過** [source: raw.githubusercontent.com/rust-windowing/winit/v0.30.13/Cargo.toml](https://raw.githubusercontent.com/rust-windowing/winit/v0.30.13/Cargo.toml)
  - wgpu 30.0.1 (最新): `rust-version` は v29 で 1.87、v28 で 1.92 (「stable - 3」ポリシーで推移) — **最新版は M1 ❌**。ただし 2024 年当時の wgpu v22.0.0 は `rust-version = "1.74"` (タグ `v22.0.0` の Cargo.toml で直接確認) であり、この旧版まで pin すれば **M1 ✅** [source: raw.githubusercontent.com/gfx-rs/wgpu/v22.0.0/Cargo.toml](https://raw.githubusercontent.com/gfx-rs/wgpu/v22.0.0/Cargo.toml) [source: github.com/gfx-rs/wgpu/blob/trunk/CHANGELOG.md](https://github.com/gfx-rs/wgpu/blob/trunk/CHANGELOG.md)
  - glyphon 0.12.0: 明示的な `rust-version` フィールドなし。wgpu (+ cosmic-text) に依存するため、実質的に組み合わせる wgpu のバージョンに MSRV が引きずられる [source: raw.githubusercontent.com/grovesNL/glyphon/main/Cargo.toml](https://raw.githubusercontent.com/grovesNL/glyphon/main/Cargo.toml)
  - **総合判定: ⚠️ 条件付き**。winit は最新版のまま使えるが、wgpu/glyphon は 2024 年前後の版まで pin する必要がある。最新の wgpu/glyphon の恩恵 (バグ修正・新機能・セキュリティ修正) を受けられなくなる技術的負債を抱える。
- Windows: winit/wgpu ともに Windows は Tier 1 ターゲットであり公式サポート。glyphon もクロスプラットフォームで Windows 動作報告あり [source: lib.rs/crates/winit](https://lib.rs/crates/winit)
- IME: `winit::event::WindowEvent::Ime` として明文化された抽象があり、Windows 実装も存在 (Preedit のカーソル位置計算修正など継続的な改善が入っている)。ただし `Window::set_ime_allowed` 等の旧 API が非推奨化され新方式へ移行中であり、API が過渡期にある点は留意が必要 [source: docs.rs/winit/latest/winit/event/enum.Ime.html](https://docs.rs/winit/latest/winit/event/enum.Ime.html) [source: docs.rs/winit/latest/winit/changelog/index.html](https://docs.rs/winit/latest/winit/changelog/index.html)
- License: winit `Apache-2.0` / wgpu `MIT OR Apache-2.0` / glyphon `MIT OR Apache-2.0 OR Zlib` — いずれも noriba の許容ライセンスに合致 [source: raw.githubusercontent.com/rust-windowing/winit/v0.30.13/Cargo.toml](https://raw.githubusercontent.com/rust-windowing/winit/v0.30.13/Cargo.toml)
- 生存: 3 crate ともに非常に活発 (winit 3.68M DL/月・5,050+ crate から利用、wgpu 3.5M+ DL/月、glyphon 直近リリース 2026-07-09) [source: lib.rs/crates/winit](https://lib.rs/crates/winit) [source: lib.rs/crates/wgpu](https://lib.rs/crates/wgpu)
- 判定: **M1 ⚠️ 条件付き ✅** (wgpu/glyphon を旧版 pin する前提)、他 4 軸は ✅。**Phase 1 進出: ⚠️ 条件付き** — 洋一郎さんの判断が必要な論点 (下記参照)。

## Phase 1 進出候補

**確定候補: 0 現構成 (D2D + Win32) のみ無条件で残存。winit + wgpu + glyphon は条件付き。Slint / iced / egui+eframe の 3 候補は M1 (Rust 1.80.0 MSRV) でハード落選。**

### 落選理由 (Slint / iced / egui+eframe)

3 候補すべてが「最新の安定版が Rust 1.80.0 ワークスペースピンでビルドできない」という同一理由で落選した。

- **iced 0.14.0** と **egui/eframe 0.36.2** は `edition = "2024"` を要求する。noriba の CLAUDE.md には「edition2024 を要求する依存は追加しない (`clap_lex` を理由に `clap` を採用しなかったのと同じ判断)」という既存方針があり、これに正面から抵触するため、MSRV の数値以前に方針レベルで不採用。
- **Slint 1.17.1** は edition2024 は要求しないが `rust-version = "1.92"` であり、workspace ピン (1.80.0) との乖離が大きすぎる。旧版に固定する回避策も、Slint は API/バックエンドの変更速度が速く現実的でないと判断。

### 条件付き進出候補: winit + wgpu + glyphon

5 軸中 M1 以外はすべて ✅ (Windows 公式サポート、`WindowEvent::Ime` という明文化された IME 抽象、寛容なライセンス、活発な保守)。M1 のみ「winit は最新版のままで良いが、wgpu/glyphon は 2024 年頃の版 (wgpu ~v22.0.0 系, `rust-version 1.74`) まで pin する必要がある」という条件付きの結果。

**洋一郎さんへの論点 (Phase 1 進出の可否判断に必要):**
1. wgpu/glyphon を意図的に旧版 pin してでも Phase 1 (smoke test) に進むか。この場合、将来的な unpin (= noriba 自身の Rust MSRV 引き上げ) を見据えた技術的負債として明示的に管理する必要がある。
2. あるいは、noriba の `rust-toolchain.toml` (1.80.0 ピン) 自体を引き上げる方針転換を検討するか (これは v0.0.1 スコープ外の大きな決定であり、本 PoC-A の範囲を超える)。
3. いずれも見送り、baseline (現構成 D2D + Win32) を維持する方針で Phase 1 以降を進めるか。

Phase 1 進出リストの最終確定 (= どの候補で smoke test を行うか) は、上記論点について洋一郎さんの明示的な GO を得てから確定する。

## 決定 (2026-09-11 追記)

**上記論点は 2026-09-11 に決着: Alternative 3 (baseline 維持、UI フレームワーク不採用) が採用された。**

詳細は spec v2 (`../specs/2026-09-11-noriba-ui-architecture-decision.md`) および ADR 0001 (`../../adr/0001-ui-framework-not-adopted.md`) 参照。本 Phase 0 findings は ADR の Alternatives Considered セクションの根拠として引用されている。
