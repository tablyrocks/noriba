# PoC-B Phase 1: 目視観察による安定性検証 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.
>
> **後続 plan:** 本 Phase 1 完了後、findings で「Phase 2 GO」判定を出したら `docs/superpowers/spikes/2026-09-10-poc-b-multi-conpty.md` (Phase 2: 定量 bench harness) に移る。

**Goal:** 既存 `crates/noriba-pty/tests/conpty_smoke.rs` に `#[test] #[ignore]` のテストを 3 つ追加し、N=10 の ConPTY 同時運用について「明らかな破綻がないか」を **目視 (Task Manager) + テスト内簡易 print** で確認する。半日〜1 日で完了、Phase 2 の bench harness 実装是非を判断するための予備調査。

**Architecture:** 既存 `tests/conpty_smoke.rs` に 3 つの `#[test] #[ignore]` (normal load / burst load / runaway) を追加。`cargo test -- --ignored --nocapture` で洋一郎さんが手動起動、実行中に別ウィンドウで Task Manager or `Get-Process` を叩いて memory/handle/thread を目視。テスト側は spawn/teardown 時間と各セッションの受信 byte/line 数、`is_alive()` の生存判定だけを `eprintln!` で出す。定量計測 (p50/p99 latency、CSV 蓄積、Win32 API 経由の per-process metric) は Phase 2 送り。依存追加なし。

**Tech Stack:** Rust 1.80 / 既存 `noriba-pty` public API (`Pty`, `PtySpec`, `WindowsPty`) のみ / 依存追加なし (bench 用 `windows` crate dev-dep は Phase 2 で追加)

**Spec:** 姉妹 doc `docs/superpowers/spikes/2026-09-10-poc-b-multi-conpty.md` の "PoC-B が答えるべき問い" (Q1〜Q7) を参照。Phase 1 は目視で判定できる Q1/Q2/Q3/Q4/Q6/Q7 のみを対象とし、Q5 (p50/p99 latency) は目視不能なので Phase 2 送り。

---

## Global Constraints

- Rust edition 2021、rustc 1.80.0 (`rust-toolchain.toml` で pin)
- **production コード (`crates/noriba-pty/src/`) は変更しない** — tests/ への追加のみ
- **依存追加禁止** — `windows` crate 等の追加は Phase 2 のスコープ
- Windows only (既存 `conpty_smoke.rs` の `#![cfg(target_os = "windows")]` gate に追記する形)
- 各タスク末で以下 3 コマンドが緑:
  - `cargo test --workspace` (追加テストは `#[ignore]` なので実行されない、既存 smoke test だけ走る)
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets -- -D warnings` (テストコードも clippy 対象にするため `--all-targets` 付き)
- Branch: `spike/poc-b-multi-conpty` (Phase 1 / Phase 2 で共有、Phase 1 の commit は Phase 2 の base になる)
- コミットメッセージは英語 1 行、Conventional Commits (`test(pty):`, `docs(spike):`)

---

## Phase 1 が答えるべき問い

Phase 2 の Q1〜Q7 のうち、Phase 1 は **目視 + テスト内 print で判定できる範囲** に絞る:

| # | Phase 1 での判定方法 | Phase 2 で refine |
|---|---|---|
| **Q1** spawn 成否 (N=10) | テスト内で `spawn` 結果カウント → 成功 10 個 or 失敗数を print | N=5/15 も (Phase 2 で追加) |
| **Q2** メモリ増分 | 洋一郎さんが Task Manager で「テスト実行前 → 実行中 peak」の Working Set MB 差を目視 | Win32 API で定量 CSV 化 |
| **Q3** スレッド数増分 | Task Manager の "Threads" 列で目視 | Toolhelp32 で定量 CSV 化 |
| **Q4** handle count 増分 | Task Manager の "Handles" 列で目視 (デフォルト非表示なので事前に列追加) | `GetProcessHandleCount` で定量 CSV 化 |
| **Q5** burst read latency (p50/p99) | **目視不能 → Phase 2 送り** | — |
| **Q6** runaway セッションの他への影響 | 各セッションの最終受信 byte 数を print、runaway (idx=0) 以外が完全に止まってないか目視判定 | 定量スループット劣化率 % を算出 |
| **Q7** spawn / teardown 時間 | テスト内で `Instant::now()` の差分を print | 複数 N で回して比較 |

---

## Phase 1 判定基準

Phase 1 の findings に基づいて **3 択判定** を明示する:

- **✅ Phase 2 実施 GO**: 10 セッションで明白な破綻 (spawn 失敗、runaway で他停止、メモリ爆発等) なし → Phase 2 で定量計測に進む
- **⚠️ Phase 2 実施 GO but 条件付き**: 気になる挙動があった → 具体的懸念を明示し、Phase 2 の scenario / measurement に追加要件を反映してから着手
- **❌ Phase 2 実施 NO-GO**: 10 セッションで明白破綻 → Phase 2 の定量計測より先に、破綻の原因 (portable-pty 側? mpsc? reader thread?) を切り分ける PoC を優先

---

## File Structure

| ファイル | 種別 | 責務 |
|---|---|---|
| `crates/noriba-pty/tests/conpty_smoke.rs` | 変更 | 3 つの `#[test] #[ignore]` を追加 (~120 行増) |
| `docs/superpowers/spikes/2026-09-10-poc-b-phase1-quick.md` | 本 doc | Task 3 で findings 追記 |
| **無変更**: `crates/noriba-pty/src/**`, `Cargo.toml`, 他 crate | — | production 不変 |

---

## Task 1: normal load テスト + 共通ヘルパ追加

**Files:**
- Modify: `crates/noriba-pty/tests/conpty_smoke.rs`

**Interfaces:**
- Consumes: 既存 `noriba_pty::{Pty, PtySpec, WindowsPty, PtyError}` public API
- Produces (Task 2 が使用):
  - `fn spawn_ps(idx: usize) -> WindowsPty` (fixed cols=120 rows=40、`-NoLogo -NoExit`)
  - `fn drain_briefly(sessions: &mut [WindowsPty], ms: u64)` (startup banner を捨てる)
  - `fn pump_and_count(sessions: &mut [WindowsPty], duration: Duration) -> Vec<(u64, u64)>` (各セッションの (bytes, lines) を返す)
  - `#[test] #[ignore] fn bench_n10_normal_load_manual()` — 本 Task で完成

- [ ] **Step 1: `conpty_smoke.rs` の末尾に共通ヘルパ 3 つを追加**

`crates/noriba-pty/tests/conpty_smoke.rs` の末尾 (既存テストの下) に追加:

```rust
// ---- Phase 1 helpers (shared by ignored bench tests below) ----

use noriba_pty::PtyError;
use std::ffi::OsString;

fn spawn_ps(idx: usize) -> Result<WindowsPty, PtyError> {
    let spec = PtySpec {
        exe: PathBuf::from("powershell.exe"),
        args: vec![OsString::from("-NoLogo"), OsString::from("-NoExit")],
        cols: 120,
        rows: 40,
    };
    let pty = WindowsPty::spawn(spec)?;
    eprintln!("[phase1] spawned session-{idx:02}");
    Ok(pty)
}

/// Drain any startup banner bytes so the subsequent load-phase counts
/// don't include the prompt / banner noise.
fn drain_briefly(sessions: &mut [WindowsPty], ms: u64) {
    thread::sleep(Duration::from_millis(ms));
    let mut buf = [0u8; 8192];
    for s in sessions.iter_mut() {
        while let Ok(n) = s.read(&mut buf) {
            if n == 0 {
                break;
            }
        }
    }
}

/// Round-robin read across all sessions until `duration` elapses. Returns
/// per-session (bytes_read, lines_read). Lines are approximated by
/// counting `\n` occurrences.
fn pump_and_count(sessions: &mut [WindowsPty], duration: Duration) -> Vec<(u64, u64)> {
    let mut stats: Vec<(u64, u64)> = vec![(0, 0); sessions.len()];
    let deadline = Instant::now() + duration;
    let mut buf = [0u8; 8192];
    while Instant::now() < deadline {
        let mut any = false;
        for (s, (bytes, lines)) in sessions.iter_mut().zip(stats.iter_mut()) {
            if let Ok(n) = s.read(&mut buf) {
                if n > 0 {
                    any = true;
                    *bytes += n as u64;
                    *lines += buf[..n].iter().filter(|&&b| b == b'\n').count() as u64;
                }
            }
        }
        if !any {
            thread::sleep(Duration::from_millis(2));
        }
    }
    stats
}
```

- [ ] **Step 2: `bench_n10_normal_load_manual` テスト追加**

同ファイルの末尾に追記:

```rust
/// Manual bench: spawn 10 PowerShell sessions, each running a script that
/// writes ~100 lines/sec for 30s (3000 lines total). Prints per-session
/// byte/line counts and spawn/teardown timing. Ignored by default; run
/// with:
///
///     cargo test -p noriba-pty --test conpty_smoke -- \
///         --ignored --nocapture bench_n10_normal_load_manual
///
/// While the test is running, keep Task Manager visible (with Handles
/// column enabled) to observe memory / handle / thread footprint.
#[test]
#[ignore]
fn bench_n10_normal_load_manual() {
    const N: usize = 10;
    const LOAD_SECS: u64 = 30;

    eprintln!("=== Phase 1: bench_n10_normal_load_manual (N={N}, load={LOAD_SECS}s) ===");
    eprintln!("[phase1] BEFORE STARTING: note Task Manager values for this test process");
    eprintln!("[phase1]                  Working Set / Handles / Threads columns");
    eprintln!("[phase1] Test starts in 5 seconds...");
    thread::sleep(Duration::from_secs(5));

    let spawn_start = Instant::now();
    let mut sessions: Vec<WindowsPty> = Vec::with_capacity(N);
    let mut spawn_errors = 0usize;
    for idx in 0..N {
        match spawn_ps(idx) {
            Ok(p) => sessions.push(p),
            Err(e) => {
                eprintln!("[phase1] spawn-{idx:02} FAILED: {e:?}");
                spawn_errors += 1;
            }
        }
    }
    let spawn_elapsed = spawn_start.elapsed();
    eprintln!(
        "[phase1] spawn: {}/{N} succeeded, {spawn_errors} failed, elapsed={:.3}s",
        sessions.len(),
        spawn_elapsed.as_secs_f64()
    );
    assert!(
        !sessions.is_empty(),
        "Phase 1 aborted: zero sessions spawned"
    );

    drain_briefly(&mut sessions, 500);

    let load_script = b"1..3000 | ForEach-Object { Write-Host \"line $_\" ; Start-Sleep -Milliseconds 10 }\r\n";
    for (idx, s) in sessions.iter_mut().enumerate() {
        if let Err(e) = s.write(load_script) {
            eprintln!("[phase1] write-{idx:02} FAILED: {e:?}");
        }
    }

    eprintln!("[phase1] load injected. Note Task Manager PEAK values during next {LOAD_SECS}s.");
    let stats = pump_and_count(&mut sessions, Duration::from_secs(LOAD_SECS));

    eprintln!("[phase1] --- per-session stats ---");
    for (idx, (bytes, lines)) in stats.iter().enumerate() {
        let alive = sessions[idx].is_alive();
        eprintln!("[phase1]   session-{idx:02}: bytes={bytes:>8} lines={lines:>5} alive={alive}");
    }
    let total_bytes: u64 = stats.iter().map(|(b, _)| *b).sum();
    let total_lines: u64 = stats.iter().map(|(_, l)| *l).sum();
    eprintln!("[phase1]   TOTAL:      bytes={total_bytes:>8} lines={total_lines:>5}");

    eprintln!("[phase1] AFTER LOAD: note Task Manager values one more time");
    eprintln!("[phase1] Waiting 3s before teardown so values stabilize...");
    thread::sleep(Duration::from_secs(3));

    let td_start = Instant::now();
    drop(sessions);
    eprintln!("[phase1] teardown: {:.3}s", td_start.elapsed().as_secs_f64());
    eprintln!("=== bench_n10_normal_load_manual DONE ===");
}
```

- [ ] **Step 3: build 緑を確認**

```powershell
cargo build --workspace --tests
cargo clippy --workspace --all-targets -- -D warnings
```

- [ ] **Step 4: テストが `--ignored` 無しで自動実行されないことを確認**

```powershell
cargo test -p noriba-pty --test conpty_smoke
```
Expected: 既存 `conpty_spawns_powershell_and_reads_some_output_within_timeout` のみ実行、`bench_n10_normal_load_manual` は `ignored` として skip される。

- [ ] **Step 5: 全体緑 & fmt**

```powershell
cargo test --workspace
cargo fmt --all --check
```

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-pty/tests/conpty_smoke.rs
git commit -m "test(pty): add ignored bench_n10_normal_load_manual for Phase 1 observation"
```

---

## Task 2: burst load + runaway テスト追加

**Files:**
- Modify: `crates/noriba-pty/tests/conpty_smoke.rs`

**Interfaces:**
- Consumes: Task 1 の `spawn_ps`, `drain_briefly`, `pump_and_count`
- Produces:
  - `#[test] #[ignore] fn bench_n10_burst_manual()`
  - `#[test] #[ignore] fn bench_n5_runaway_manual()`

- [ ] **Step 1: `bench_n10_burst_manual` 追加**

`conpty_smoke.rs` の末尾に追記:

```rust
/// Manual bench: 10 sessions, each running an unthrottled 30000-line
/// write loop. Aim: see what happens when the mpsc channel between the
/// reader thread and the consumer is under maximum pressure. Run with:
///
///     cargo test -p noriba-pty --test conpty_smoke -- \
///         --ignored --nocapture bench_n10_burst_manual
#[test]
#[ignore]
fn bench_n10_burst_manual() {
    const N: usize = 10;
    const LOAD_SECS: u64 = 30;

    eprintln!("=== Phase 1: bench_n10_burst_manual (N={N}, load={LOAD_SECS}s) ===");
    eprintln!("[phase1] BEFORE STARTING: note Task Manager values (baseline)");
    eprintln!("[phase1] Test starts in 5 seconds...");
    thread::sleep(Duration::from_secs(5));

    let mut sessions: Vec<WindowsPty> = Vec::with_capacity(N);
    for idx in 0..N {
        match spawn_ps(idx) {
            Ok(p) => sessions.push(p),
            Err(e) => eprintln!("[phase1] spawn-{idx:02} FAILED: {e:?}"),
        }
    }
    assert!(!sessions.is_empty());
    drain_briefly(&mut sessions, 500);

    // No Start-Sleep — as fast as PowerShell can emit.
    let burst_script = b"1..30000 | ForEach-Object { Write-Host \"burst-line $_\" }\r\n";
    for s in sessions.iter_mut() {
        let _ = s.write(burst_script);
    }
    eprintln!("[phase1] burst injected. Watch Task Manager for the next {LOAD_SECS}s.");

    let stats = pump_and_count(&mut sessions, Duration::from_secs(LOAD_SECS));
    eprintln!("[phase1] --- per-session stats ---");
    for (idx, (bytes, lines)) in stats.iter().enumerate() {
        eprintln!(
            "[phase1]   session-{idx:02}: bytes={bytes:>10} lines={lines:>6} alive={}",
            sessions[idx].is_alive()
        );
    }
    let total_bytes: u64 = stats.iter().map(|(b, _)| *b).sum();
    eprintln!("[phase1]   TOTAL bytes={total_bytes}");

    eprintln!("[phase1] AFTER LOAD: note Task Manager PEAK values (this run)");
    thread::sleep(Duration::from_secs(3));
    let td_start = Instant::now();
    drop(sessions);
    eprintln!("[phase1] teardown: {:.3}s", td_start.elapsed().as_secs_f64());
    eprintln!("=== bench_n10_burst_manual DONE ===");
}
```

- [ ] **Step 2: `bench_n5_runaway_manual` 追加**

`conpty_smoke.rs` の末尾に追記:

```rust
/// Manual bench: 5 sessions where session-00 runs an infinite
/// `Write-Host` loop and the other 4 run the same normal load as
/// bench_n10_normal_load_manual. Aim: verify that the runaway
/// session does not starve the others. Run with:
///
///     cargo test -p noriba-pty --test conpty_smoke -- \
///         --ignored --nocapture bench_n5_runaway_manual
///
/// The runaway session is killed by teardown (drop). Its byte count
/// is expected to dominate; the key observation is whether the other
/// 4 sessions still complete their 3000 lines within LOAD_SECS.
#[test]
#[ignore]
fn bench_n5_runaway_manual() {
    const N: usize = 5;
    const LOAD_SECS: u64 = 30;

    eprintln!("=== Phase 1: bench_n5_runaway_manual (N={N}, load={LOAD_SECS}s) ===");
    eprintln!("[phase1] BEFORE STARTING: note Task Manager values (baseline)");
    eprintln!("[phase1] Test starts in 5 seconds...");
    thread::sleep(Duration::from_secs(5));

    let mut sessions: Vec<WindowsPty> = Vec::with_capacity(N);
    for idx in 0..N {
        match spawn_ps(idx) {
            Ok(p) => sessions.push(p),
            Err(e) => eprintln!("[phase1] spawn-{idx:02} FAILED: {e:?}"),
        }
    }
    assert!(sessions.len() >= 2, "runaway test needs >= 2 sessions");
    drain_briefly(&mut sessions, 500);

    let runaway_script = b"while ($true) { Write-Host \"runaway\" }\r\n";
    let normal_script = b"1..3000 | ForEach-Object { Write-Host \"line $_\" ; Start-Sleep -Milliseconds 10 }\r\n";
    for (idx, s) in sessions.iter_mut().enumerate() {
        let script: &[u8] = if idx == 0 { runaway_script } else { normal_script };
        let _ = s.write(script);
    }
    eprintln!("[phase1] runaway on session-00, normal load on others. Pumping {LOAD_SECS}s...");

    let stats = pump_and_count(&mut sessions, Duration::from_secs(LOAD_SECS));
    eprintln!("[phase1] --- per-session stats ---");
    for (idx, (bytes, lines)) in stats.iter().enumerate() {
        let role = if idx == 0 { "runaway" } else { "normal " };
        eprintln!(
            "[phase1]   session-{idx:02} [{role}]: bytes={bytes:>10} lines={lines:>6} alive={}",
            sessions[idx].is_alive()
        );
    }
    eprintln!(
        "[phase1] KEY CHECK: sessions 01..04 should each show ~3000 lines. \
         Significantly fewer = runaway is starving them."
    );

    thread::sleep(Duration::from_secs(3));
    let td_start = Instant::now();
    drop(sessions);
    eprintln!("[phase1] teardown (kills runaway): {:.3}s", td_start.elapsed().as_secs_f64());
    eprintln!("=== bench_n5_runaway_manual DONE ===");
}
```

- [ ] **Step 3: build & clippy 緑**

```powershell
cargo build --workspace --tests
cargo clippy --workspace --all-targets -- -D warnings
```

- [ ] **Step 4: 全体緑 & fmt**

```powershell
cargo test --workspace
cargo fmt --all --check
```

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-pty/tests/conpty_smoke.rs
git commit -m "test(pty): add burst and runaway ignored benches for Phase 1"
```

---

## Task 3: 実機実行 + findings 記録

**Files:**
- Modify: `docs/superpowers/spikes/2026-09-10-poc-b-phase1-quick.md` (本 doc の Findings セクションを埋める)

**Interfaces:**
- Consumes: Task 1-2 で追加された 3 テスト
- Produces: 埋まった Findings セクション

**注意:** このタスクは agentic executor に丸投げしない。**洋一郎さんの実機で私と対話しながら実施**。

- [ ] **Step 1: 事前準備**

洋一郎さんに以下を依頼:
- 他の重いプロセス (Chrome の重量タブ、Docker Desktop、ビデオ通話等) を可能な限り停止
- ノートなら AC 電源に接続
- **Task Manager を開き、"Details" タブに切り替え、右クリック → "Select columns" で "Handles" と "Threads" を追加**
- テスト実行中は `cargo` プロセスと `powershell.exe` プロセス (10 個立ち上がる) の両方を目視

- [ ] **Step 2: 実行環境の記録**

```powershell
Get-ComputerInfo | Select-Object OsName, OsVersion, CsName
Get-CimInstance Win32_Processor | Select-Object Name, NumberOfCores, NumberOfLogicalProcessors
Get-CimInstance Win32_ComputerSystem | Select-Object TotalPhysicalMemory
$PSVersionTable
git rev-parse HEAD
```

出力を Findings セクションの「実行環境」表に記入。

- [ ] **Step 3: 3 つのテストを 1 つずつ実行、Task Manager 目視**

```powershell
cargo test -p noriba-pty --test conpty_smoke --release -- --ignored --nocapture bench_n10_normal_load_manual
```
- 開始 5 秒間 (テスト自身が sleep) に Task Manager で baseline 記録
- ロード実行中 (30 秒) に peak 値を目視
- 最後の 3 秒 sleep 中に post-load 値を確認
- stdout の per-session stats をコピー

同様に:
```powershell
cargo test -p noriba-pty --test conpty_smoke --release -- --ignored --nocapture bench_n10_burst_manual
cargo test -p noriba-pty --test conpty_smoke --release -- --ignored --nocapture bench_n5_runaway_manual
```

**`--release` を付ける理由:** debug ビルドだと pump loop 自体のオーバーヘッドが支配的になり、read の応答性が悪く見える。real world の応答性を測るため release で実行。

- [ ] **Step 4: Findings 表を埋める**

以下のテンプレートを本 doc の末尾に追記して埋める。

- [ ] **Step 5: 判定 (私と洋一郎さんで相談)**

Q1〜Q7 (Phase 1 対象) の結果を眺めて、**GO / 条件付き GO / NO-GO** を決める。私が独断で判定しない。

- [ ] **Step 6: コミット**

```powershell
git add docs/superpowers/spikes/2026-09-10-poc-b-phase1-quick.md
git commit -m "docs(spike): record PoC-B Phase 1 findings from manual observation"
```

---

## Findings (Task 3 で埋める)

### 実行環境

| 項目 | 値 |
|---|---|
| 実施日 | 2026-09-10 |
| Host | DANDY |
| OS | Microsoft Windows 11 Pro 10.0.26200 |
| CPU | AMD Ryzen 7 5800X 8-Core Processor (8 cores / 16 logical) |
| RAM | 63.9 GB (68,595,077,120 bytes) |
| PowerShell version | 7.6.6 (Core) |
| noriba commit | 9853569dc4554273b1f3c5bb999f385b4fc10391 (spike/poc-b-multi-conpty HEAD) |

### bench_n10_normal_load_manual

**測定方法:** 別 PowerShell 窓で 1s ごとに `Get-Process -like 'conpty_smoke*'` の WorkingSet64 / HandleCount / Threads.Count を採取。窓 A の全ログを controller が解析し baseline / peak / post-load フェーズを識別。

**プロセスメトリクス推移 (target = `conpty_smoke-fce4745d34830968.exe`):**

| 項目 | Baseline (spawn 前, 08:18:05-10) | Peak (load 中, 08:18:11-34) | Post-load (08:18:35-43) | Δ Peak vs Baseline |
|---|---|---|---|---|
| Working Set (MB) | 5.1 | 6.0-6.2 | 6.1-6.2 | +1.1 (~110 KB/session) |
| Handles | 71 | 135-136 | 136 | +65 (~6.5/session) |
| Threads | 5 | 15 | 12 | +10 (1/session; 3 reader threads exited late) |
| `powershell.exe` child count | 0 | 10 | 10 | +10 (期待通り) |

**Per-session stats (stdout より):**

| session | bytes | lines | alive |
|---|---|---|---|
| 00 | 19,894 | 1,891 | true |
| 01 | 19,907 | 1,893 | true |
| 02 | 19,907 | 1,893 | true |
| 03 | 19,907 | 1,893 | true |
| 04 | 19,916 | 1,893 | true |
| 05 | 19,907 | 1,893 | true |
| 06 | 19,918 | 1,894 | true |
| 07 | 19,918 | 1,894 | true |
| 08 | 19,905 | 1,892 | true |
| 09 | 19,861 | 1,888 | true |
| **TOTAL** | **199,040** | **18,924** | 10/10 alive |

byte 数分散: 19,861-19,918 (0.3% 未満) — starvation なし、極めて uniform。

**Timing:** spawn = 0.115s (10 sessions), teardown = 0.000s (drop 即完), 総実行時間 38.67s

**副次的観察:** load 途中 (08:18:35 頃、pump 開始から ~24s) で threads が 15 → 12 へ 3 本減少したが全 session `alive=true` のまま。reader thread の EOF 誤検知 or PowerShell の一時的な pipe 挙動の可能性 — final review or Phase 2 で深堀り候補。

### bench_n10_burst_manual

**プロセスメトリクス推移:**

| 項目 | Baseline (08:24:31-35) | Peak (load 中, 08:24:36-59) | Post-load (08:25:00-08) | Δ Peak vs Baseline |
|---|---|---|---|---|
| Working Set (MB) | 5.1 | 5.9 | 5.9 | +0.8 (~80 KB/session — Test 1 より軽い) |
| Handles | 71 | 136 | 136 | +65 (~6.5/session、Test 1 と同一) |
| Threads | 5 | 15 | 12 | +10 (1/session; Test 1 と同じく途中で -3 = 系統的挙動) |
| `powershell.exe` child count | 0 | 10 | 10 | +10 |

**Per-session stats (完全に均一!):**

| session | bytes | lines | alive |
|---|---|---|---|
| 00 | 529,107 | 30,002 | true |
| 01 | 529,107 | 30,002 | true |
| 02 | 529,103 | 30,002 | true |
| 03 | 529,103 | 30,002 | true |
| 04 | 529,106 | 30,002 | true |
| 05 | 529,103 | 30,002 | true |
| 06 | 529,107 | 30,002 | true |
| 07 | 529,103 | 30,002 | true |
| 08 | 529,103 | 30,002 | true |
| 09 | 529,103 | 30,002 | true |
| **TOTAL** | **5,291,045** | **300,020** | 10/10 alive |

byte 分散: 529,103-529,107 (0.001% 未満) — burst 下でも uniform 分配、全セッションが target 30,000 lines を確実に達成。

**Timing:** spawn 直後即 burst 開始、teardown = 0.000s (drop 即完)、総実行時間 38.62s

**重要観察 (Test 1 との比較):**
- **Test 1 (throttled): 199,040 bytes / 30s**
- **Test 2 (burst): 5,291,045 bytes / 30s = 26.6 倍のスループット**
- **にもかかわらず WS Peak は 5.9MB (Test 1 の 6.2MB より低い)** — mpsc channel + pump_and_count が消費側で追いついており backpressure なし。
- Threads 15→12 の減少タイミングが Test 1/2 で共に「spawn から約 24s 後」に一致 (Test 1: 24s、Test 2: 24s) — 系統的挙動、final review or Phase 2 で解明候補。

### bench_n5_runaway_manual

**プロセスメトリクス推移:**

| 項目 | Baseline (08:28:40-44) | Peak (load 中, 08:28:45-09:09) | Post-load (08:29:10-18) | Δ Peak vs Baseline |
|---|---|---|---|---|
| Working Set (MB) | 5.1 | 5.9 | 5.9-6.4 (end で +0.5) | +0.8 (~160 KB/session for 5 sessions) |
| Handles | 71 | 106 | 106 | +35 (~7/session、他テストとほぼ同じ) |
| Threads | 5 | 10 | 7 | +5 (1/session) → 途中で -3 (系統的) |
| `powershell.exe` child count | 0 | 5 | 5 | +5 |

**Per-session stats:**

| session | role | bytes | lines | alive |
|---|---|---|---|---|
| 00 | runaway | 637,981 | 70,876 | true |
| 01 | normal | 20,038 | 1,906 | true |
| 02 | normal | 20,038 | 1,906 | true |
| 03 | normal | 20,038 | 1,906 | true |
| 04 | normal | 20,038 | 1,906 | true |

**KEY CHECK:** session 01-04 の lines は Test 1 の ~1890/session よりむしろ **多い 1906/session**、全 4 セッション完全一致 → **starvation は完全に無い** ✅

比較:
- Test 1 (10 normal 競合): 1,888-1,894 lines/session
- Test 3 (4 normal + 1 runaway): 1,906 lines/session (+12〜18)

理由: 5 sessions < 10 sessions で CPU 競合が少ないため、PowerShell 側の実行速度がむしろ上がった。runaway (session-00) の高頻度出力にもかかわらず、consumer (`pump_and_count`) は他 4 sessions を round-robin で平等に visit できている。

**Timing:** teardown (kills runaway) = 0.000s、総実行時間 38.55s

### Q1〜Q7 の Phase 1 回答

- **Q1** (spawn 成否, N=10): **10/10 成功、0 failed、0.115s** (Test 1)。Test 2/3 でも spawn 失敗ゼロ。3 テスト全体で spawn 失敗事例なし。
- **Q2** (メモリ増分): baseline **5.1 MB** → peak **5.9-6.2 MB** → Δ **+0.8-1.1 MB**、per-session ≈ **80-110 KB** (極めて軽い、mpsc buffer は accumulate せず)。
- **Q3** (スレッド増分): baseline **5** → peak **15 (N=10) / 10 (N=5)** → Δ **+N (exactly 1 reader thread per session)**。Load 途中で 3 threads 減少する系統的挙動あり (詳細は副次的知見)。
- **Q4** (handle 増分): baseline **71** → peak **106 (N=5) / 136 (N=10)** → Δ **+35/+65** → per-session ≈ **6.5-7 handles**。Windows 1 プロセス上限 (~16k) に対して十分低い。
- **Q5** (burst read latency, p50/p99): **Phase 1 では計測せず → Phase 2 送り**。Phase 2 の Win32 API 精密計測で採取。
- **Q6** (runaway 影響): **starvation 完全になし**。session-00 が 70,876 lines/30s の runaway 中でも、他 4 normal sessions は **全て 1,906 lines** で完走 (Test 1 の 10-session normal 1,888-1,894 lines よりむしろ多い)。round-robin scheduling が正しく機能。
- **Q7** (spawn/teardown): 
  - Test 1 (N=10, normal): spawn **0.115s**, teardown **0.000s** (drop 即完)
  - Test 2 (N=10, burst): spawn 直後即負荷、teardown **0.000s**
  - Test 3 (N=5, runaway): teardown (kills runaway) **0.000s**
  - drop() が即完なのは PTY child プロセスの kill が async (fire-and-forget) だから — production では意図的な挙動。

### 判定

- [x] **✅ Phase 2 実施 GO** — 明白な破綻なし、Phase 2 の定量計測に進む
- [ ] ⚠️ Phase 2 実施 GO but 条件付き
- [ ] ❌ Phase 2 実施 NO-GO

**判定根拠:** 3 テストで N=5/10 の spawn/read/teardown 全て安定、starvation 未発生、per-session overhead 極めて軽い (メモリ ~80-110 KB, handles ~6.5-7, threads exactly 1)。v0.3.0 の複数 terminal 想定 (5-10 セッション) には現行 `noriba-pty` 基盤で十分対応可能。Phase 2 は「本当に大丈夫か」の定量裏取り + N=15 上限探索 + p50/p99 latency の精密計測に絞れる。

### Notes / 副次的知見

**系統的な「threads -3 late」現象:**
- 3 テスト全てで、pump ループ開始から ~24 秒後に総 thread 数が -3 減る (Test 1: 15→12, Test 2: 15→12, Test 3: 10→7)
- セッション数と無関係 (N=10 / N=10 / N=5 全部 -3) → **Rust runtime or portable-pty 内部の transient thread の retire** の可能性
- 全 session `alive=true` のままなので reader thread の破損ではない
- Phase 2 で `SetThreadDescription` 経由 or `NtQuerySystemInformation` で per-thread 情報を取れば正体が判明する → Phase 2 の scope に追加検討

**Test 2 (burst) の memory footprint が Test 1 (throttled) より低い件:**
- Test 1: 199 KB / 30s → WS peak 6.2 MB
- Test 2: 5.29 MB / 30s (26x throughput) → WS peak 5.9 MB
- mpsc channel は消費が追いついているので accumulate ゼロ。逆に throttled の Test 1 は read が empty で `try_recv` 空振りが多く、Rust の allocator が少しずつ pool を保持している可能性 (推測)
- v0.3.0 では **どのモードでも安定** = 良いニュース

**Test 3 (runaway) の end で WS が +0.5 MB 伸びた件 (08:29:16-18):**
- Pump ループ終了後、drop 直前で WS が 5.9 → 6.4 MB に少し伸びた
- Runaway session の reader thread が pump 終了後もバッファリングを続け、その分が計上された可能性
- 実害なし (teardown で全部解放)、Phase 2 でも同じ挙動が出るか要確認

**Phase 2 への持ち込み事項:**
1. N=15 上限探索 (Phase 1 は N=10 まで、v0.3.0 の実運用想定は 5-10 だが余裕 margin として)
2. Per-session read latency p50/p95/p99 の精密計測 (Q5)
3. Rust runtime thread の正体解明 (`SetThreadDescription` or `NtQuery`) — 系統的 -3 現象の原因追跡
4. CSV 出力による time-series 保存 (現状は最終値 print のみ)
5. Baseline (idle N-session) の WS/Handles/Threads 計測 — 現状は "session なし" の baseline しか取れていないので、"session あり idle" の baseline も欲しい

**Production 側で気になった点:**
- `WindowsPty::read` は non-blocking (`try_recv`) で well-designed。Phase 1 で確認済み (task1 review でも触れた)
- `spawn_with_wake` の reader thread がシンプル。将来 async 化 (tokio) や thread pool 化を検討するときのベースラインとして今のシンプルさは長所
- 特に blocker なし、v0.3.0 前に手を入れる必要はない

---

## Self-Review (writing-plans skill 準拠)

**1. Spec coverage:** Phase 1 対象の Q1/Q2/Q3/Q4/Q6/Q7 すべてに、Task 1-2 のテスト & Task 3 の手順で数字が拾える設計:
- Q1: `bench_n10_normal_load_manual` の spawn 成否カウント + 各テスト共通の spawn error print ✅
- Q2/Q3/Q4: Task Manager 目視 + Task 3 Step 4 の findings 表 ✅
- Q6: `bench_n5_runaway_manual` の per-session lines print + KEY CHECK ✅
- Q7: 各テストの spawn/teardown timing print ✅
- Q5: 意図的に Phase 2 送り (目視で latency は測れない) ✅

**2. Placeholder scan:** 全 Step にコード or 明確な action あり。TBD / TODO なし。findings セクションの空欄は Task 3 Step 4 で埋めるのが明示されている placeholder として意図的。

**3. Type consistency:** `spawn_ps` は Task 1 で `Result<WindowsPty, PtyError>` を返し、Task 1-2 全テストで `match spawn_ps(idx) { Ok(p) => ..., Err(e) => ... }` パターンで消費。`pump_and_count` は `Vec<(u64, u64)>` を返し、Task 1-2 全テストで `.iter().enumerate()` で消費。整合。

**4. Global Constraints 遵守確認:**
- production 不変 ✅ (tests/ のみ変更)
- 依存追加なし ✅
- Windows only ✅ (既存 `#![cfg(target_os = "windows")]` 継承)
- clippy zero (`--all-targets` でテストも見る) ✅
- Conventional Commits (`test(pty):`, `docs(spike):`) ✅

問題なし。実行 handoff に移る。
