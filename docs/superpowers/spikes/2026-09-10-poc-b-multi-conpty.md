# PoC-B Phase 2: 定量 bench harness Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.
>
> **前提:** Phase 1 (`docs/superpowers/spikes/2026-09-10-poc-b-phase1-quick.md`) の findings で「Phase 2 実施 GO」判定が出ていること。Phase 1 で見つかった問題があれば本 plan の scenario / measurement 対象に反映してから着手する。

**Goal:** 現行の `noriba-pty` (WindowsPty + portable-pty + reader thread + mpsc channel + optional WakeFn) が v0.3.0 (Multi-terminal workspace) 相当の 5〜15 個の ConPTY セッションを同時に安定運用できるかを headless bench で **定量的に** 実測し、PTY 基盤を大改修すべきか / そのまま流用できるかを CSV + p50/p95/p99 latency で判断する。Phase 1 (`conpty_smoke.rs` の目視観察) で「大きな破綻はなさそう」を確認済みの状態から始まる。

**Architecture:** `noriba-pty` crate に headless bench binary (`examples/bench_multi_conpty.rs`) を追加。CLI で指定した N (default 5) 個の PowerShell 5 セッションを spawn し、それぞれに固定 script を投入して 30 秒間動作させる。バックグラウンドスレッドで 1 秒間隔に process metrics (working set / handle count / thread count) をサンプリング、各セッションの byte/line/read-latency 統計を取り、終了時に CSV + 標準出力の summary table を出力。既存 production コードには一切手を入れない purely additive な bench。GUI は使わない (UI framework 選定 (PoC-A) から独立させる目的)。

**Tech Stack:** Rust 1.80 / `windows-rs =0.58.0` (dev-dep として bench でのみ使用) / 既存 `noriba-pty::WindowsPty` / Windows API (`K32GetProcessMemoryInfo`, `GetProcessHandleCount`, `CreateToolhelp32Snapshot` + `Thread32First`/`Next` for thread count) / `std::sync::mpsc`

**Spec:** 本 doc の [PoC-B が答えるべき問い](#poc-b-が答えるべき問い-spec-surrogate) セクション参照。正式 spec doc は作らず、2026-09-10 の完成イメージ議論 (`C:\Users\yoichiro\Desktop\stitch_multi_project_terminal_workspace\`) から抽出した技術要件 #2「N 並行 ConPTY セッション」を検証対象とする。

---

## Global Constraints

- Rust edition 2021、rustc 1.80.0 (`rust-toolchain.toml` で pin)
- `windows-rs = "=0.58.0"` に固定 (bench で追加 API を使う際も新バージョンに jump しない、workspace = true で参照)
- Bench は **Windows only** (非 Windows は stub `main` で `eprintln! + exit(1)` に落とす、既存 `conpty.rs` の cfg gate と方針を合わせる)
- `noriba-terminal` / `noriba-input` への依存追加禁止 (本 PoC は `noriba-pty` 単体で完結)
- **既存 production コード (`crates/noriba-pty/src/`) は変更しない** — 純粋に example 追加のみ。もし bench 中に production 側の変更が必要と分かった場合は plan を止めて洋一郎さんに相談
- 各タスク末で以下 4 コマンドがすべて緑:
  - `cargo test --workspace`
  - `cargo fmt --all --check`
  - `cargo clippy --workspace -- -D warnings`
  - `cargo build -p noriba-pty --example bench_multi_conpty` (Windows でのみ)
- Branch は `spike/poc-b-multi-conpty` (memory `feedback_spike_workflow.md` 準拠)。実行完了後、findings に価値ありなら PR 化、無ければ捨てる判断は洋一郎さん
- コミットメッセージは英語 1 行、Conventional Commits (`feat(bench):`, `docs(spike):`, `chore(deps):`)
- clippy warnings は CI で errors 扱い (`-D warnings`) — 常にゼロを維持

---

## PoC-B が答えるべき問い (spec surrogate)

Task 8 (Findings) は必ずこの 7 問に定量的に回答すること:

| # | 問い | 答え方 |
|---|---|---|
| Q1 | **spawn の成否**: N = 5 / 10 / 15 で全セッションが spawn 成功するか | 成功セッション数 / 失敗時のエラー種別 (stringified) |
| Q2 | **メモリ増分**: セッション数 vs process working set の関係 | Baseline (N=0) と各 N での peak working set を MB で対照、1 セッションあたり平均増分 |
| Q3 | **スレッド数増分**: 1 セッション = 1 reader thread の実装で total thread count がどう推移 | Baseline との差、N=15 での total thread、`thread/session` 比 |
| Q4 | **handle count 増分**: Windows は 1 プロセス実用上限 ~16384 handle。1 セッションあたりの handle 消費量 | 各 N での peak handle count、`handle/session` 比 |
| Q5 | **burst 読み込みレイテンシ**: 全 N セッション同時 burst 中の `Pty::read` byte 到達 latency | p50 / p95 / p99 (ms 単位) |
| Q6 | **runaway セッション時の影響**: 1 セッションが `while ($true) { Write-Host "x" }` を走らせている時、他 N-1 セッションのスループット劣化率 | control run (全部普通の負荷) と比較して bytes/sec の減少 % |
| Q7 | **spawn / teardown 所要時間**: N セッション同時 spawn wall time、`drop(sessions)` の完了までの時間 | ms 単位、N=5/10/15 それぞれ |
| Q8 | **系統的な "threads -3 late" 現象の正体** (Phase 1 findings で発見: pump 開始 ~24s 後に total thread が常に -3 する) | Task 9 の per-thread ID snapshot で消える 3 threads を identify、runtime thread / reader thread / IOCP worker のいずれか特定、影響評価 |

**判断基準** (Findings で明示):
- **✅ 現行 PTY 基盤で N=10 は安定運用可** → v0.3.0 では PTY 層は現状据え置き、UI 側の PoC-A/C に集中
- **⚠️ 一部懸念あり (e.g. thread 数線形増、大量 burst で drop)** → v0.3.0 前 or 中に対策 task を追加 (thread pool 化 / async 化検討)
- **❌ N=10 で明確な破綻 (spawn 失敗 / read drop / memory 爆発)** → v0.3.0 着手前に PTY 層の再設計 PoC を挟む

---

## File Structure

| ファイル | 種別 | 責務 |
|---|---|---|
| `crates/noriba-pty/examples/bench_multi_conpty.rs` | **新規** | Bench harness 本体 (~250 行想定、Windows-only) |
| `crates/noriba-pty/Cargo.toml` | 変更 | `[target.'cfg(target_os = "windows")'.dev-dependencies]` に `windows` crate 追加 (bench の Win32 API 用) |
| `docs/superpowers/spikes/2026-09-10-poc-b-multi-conpty.md` | 本 doc | Plan + Task 7 で findings template 追記 + Task 8 で実測値を埋める |
| **無変更**: `crates/noriba-pty/src/**` | — | production コードは触らない |
| **無変更**: 他 crate | — | `noriba-terminal` / `noriba-input` / `noriba-render` / `noriba-gui` への波及なし |

### 依存追加の理由

`noriba-pty` に `windows` crate の direct 依存は現状ない (`portable-pty` 経由で transitive dep のみ)。bench で `K32GetProcessMemoryInfo` 等の Win32 API を呼ぶために dev-dependency として追加する:

```toml
[target.'cfg(target_os = "windows")'.dev-dependencies]
windows = { workspace = true, features = [
    "Win32_System_ProcessStatus",
    "Win32_System_Threading",
    "Win32_System_Diagnostics_ToolHelp",
    "Win32_Foundation",
] }
```

`windows = { workspace = true }` で workspace 側 (`=0.58.0` pin) を継承。dev-dep なので production ビルドサイズには影響しない。

---

## Task 1: bench skeleton (1 セッション spawn → `echo hello` → read → print → teardown)

**Files:**
- Create: `crates/noriba-pty/examples/bench_multi_conpty.rs`
- Modify: `crates/noriba-pty/Cargo.toml` (dev-dependency 追加)

**Interfaces:**
- Consumes: `noriba_pty::{WindowsPty, PtySpec, Pty, PtyError}` (既存 public API)
- Produces:
  - `struct BenchSession { pty: WindowsPty, idx: usize, name: String }` (Task 2+ が使用)
  - `fn spawn_powershell(idx: usize) -> Result<BenchSession, PtyError>` (Task 2 が呼ぶ)

- [ ] **Step 1: `Cargo.toml` に dev-dep 追加**

`crates/noriba-pty/Cargo.toml` に追記:

```toml
[target.'cfg(target_os = "windows")'.dev-dependencies]
windows = { workspace = true, features = [
    "Win32_System_ProcessStatus",
    "Win32_System_Threading",
    "Win32_System_Diagnostics_ToolHelp",
    "Win32_Foundation",
] }
```

**注意:** workspace root の `Cargo.toml` に `windows = { version = "=0.58.0" }` が定義されていることを事前に確認 (無ければ本 Task を止めて洋一郎さんに相談)。あるはず (CLAUDE.md に pin 記載あり)。

- [ ] **Step 2: bench skeleton ファイル作成**

Create `crates/noriba-pty/examples/bench_multi_conpty.rs`:

```rust
//! bench_multi_conpty — headless benchmark for concurrent ConPTY sessions.
//!
//! Purpose: measure whether the current noriba-pty implementation (one
//! reader thread per session + mpsc channel) scales cleanly to the N=5..15
//! concurrent sessions that v0.3.0's multi-terminal workspace will demand.
//!
//! Windows only — ConPTY has no equivalent on other platforms. The stub
//! main on non-Windows exists so `cargo build --examples` succeeds on CI
//! matrices that build for Linux/macOS.

#[cfg(not(target_os = "windows"))]
fn main() {
    eprintln!("bench_multi_conpty is Windows-only (requires ConPTY).");
    std::process::exit(1);
}

#[cfg(target_os = "windows")]
mod imp {
    use noriba_pty::{Pty, PtyError, PtySpec, WindowsPty};
    use std::ffi::OsString;
    use std::path::PathBuf;

    pub struct BenchSession {
        pub pty: WindowsPty,
        pub idx: usize,
        pub name: String,
    }

    /// Spawn one PowerShell 5 session (`powershell.exe -NoLogo -NoExit`).
    /// Uses the system-provided PowerShell binary; caller is expected to
    /// be on a machine where it is on PATH (all Windows 10/11 boxes are).
    pub fn spawn_powershell(idx: usize) -> Result<BenchSession, PtyError> {
        let spec = PtySpec {
            exe: PathBuf::from("powershell.exe"),
            args: vec![OsString::from("-NoLogo"), OsString::from("-NoExit")],
            cols: 120,
            rows: 40,
        };
        let pty = WindowsPty::spawn(spec)?;
        Ok(BenchSession {
            pty,
            idx,
            name: format!("session-{idx:02}"),
        })
    }

    pub fn run() {
        eprintln!("[bench] spawning 1 PowerShell session (skeleton)...");
        let mut session = spawn_powershell(0).expect("spawn failed");
        eprintln!("[bench] spawned: {}", session.name);

        // Give the shell time to print its banner, then send `echo hello`.
        std::thread::sleep(std::time::Duration::from_millis(500));
        session
            .pty
            .write(b"echo hello\r\n")
            .expect("write failed");

        // Poll read for up to 2 s, collecting any bytes.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut buf = [0u8; 8192];
        let mut total = 0usize;
        while std::time::Instant::now() < deadline {
            match session.pty.read(&mut buf) {
                Ok(0) => std::thread::sleep(std::time::Duration::from_millis(20)),
                Ok(n) => {
                    total += n;
                    // Print the raw bytes as best-effort UTF-8.
                    let s = String::from_utf8_lossy(&buf[..n]);
                    print!("{s}");
                }
                Err(e) => {
                    eprintln!("[bench] read error: {e:?}");
                    break;
                }
            }
        }
        eprintln!("[bench] total bytes read: {total}");
        eprintln!("[bench] tearing down session...");
        drop(session);
        eprintln!("[bench] done.");
    }
}

#[cfg(target_os = "windows")]
fn main() {
    imp::run();
}
```

- [ ] **Step 3: build 緑を確認**

Run:
```powershell
cargo build -p noriba-pty --example bench_multi_conpty
```
Expected: 成功 (windows dev-dep が正しく解決される)。もし `windows` の `workspace = true` が効かないエラーが出たら、workspace root Cargo.toml を確認して `windows = { version = "=0.58.0" }` があるか見る。

- [ ] **Step 4: 実行して hello が返ることを確認**

Run:
```powershell
cargo run -p noriba-pty --example bench_multi_conpty
```
Expected 出力例:
```
[bench] spawning 1 PowerShell session (skeleton)...
[bench] spawned: session-00
PS C:\...> echo hello
hello
PS C:\...>
[bench] total bytes read: <非ゼロ>
[bench] tearing down session...
[bench] done.
```

**もし失敗する場合**:
- `powershell.exe` が PATH に無い環境 → Task を止めて洋一郎さんに相談 (別 shell か full path 指定を検討)
- spawn error → `noriba-pty` の既存動作を疑うのではなく、bench の呼び出し方 (args, working dir) を疑う
- read が 0 byte のまま 2 秒 timeout → child が起動直前に終了している可能性、`is_alive()` で確認

- [ ] **Step 5: 全体緑 & fmt/clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-pty/examples/bench_multi_conpty.rs crates/noriba-pty/Cargo.toml
git commit -m "feat(bench): add multi-conpty bench skeleton with single-session hello test"
```

---

## Task 2: N セッション同時 spawn (CLI `--sessions N` 対応)

**Files:**
- Modify: `crates/noriba-pty/examples/bench_multi_conpty.rs`

**Interfaces:**
- Consumes: Task 1 の `BenchSession`, `spawn_powershell`
- Produces:
  - `struct Args { sessions: usize, duration_secs: u64, csv: Option<PathBuf>, scenario: Scenario }` (Task 3+ が拡張)
  - `enum Scenario { Idle, NormalLoad, BurstLoad, Runaway }` (Task 3+ の scenario 分岐で使用)
  - `fn parse_args() -> Args`
  - `fn spawn_sessions(n: usize) -> (Vec<BenchSession>, Vec<PtyError>)` (Task 3+ が使用)
  - `Scenario::from_arg(&str) -> Option<Scenario>`

- [ ] **Step 1: CLI パーサ (依存なし手書き) 追加**

`imp` mod の先頭付近に追加:

```rust
    use std::path::PathBuf;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Scenario {
        Idle,
        NormalLoad,
        BurstLoad,
        Runaway,
    }

    impl Scenario {
        pub fn from_arg(s: &str) -> Option<Self> {
            match s {
                "idle" => Some(Self::Idle),
                "normal" => Some(Self::NormalLoad),
                "burst" => Some(Self::BurstLoad),
                "runaway" => Some(Self::Runaway),
                _ => None,
            }
        }
    }

    #[derive(Debug)]
    pub struct Args {
        pub sessions: usize,
        pub duration_secs: u64,
        pub csv: Option<PathBuf>,
        pub scenario: Scenario,
    }

    impl Default for Args {
        fn default() -> Self {
            Self {
                sessions: 5,
                duration_secs: 30,
                csv: None,
                scenario: Scenario::NormalLoad,
            }
        }
    }

    /// Hand-rolled CLI (no clap — see CLAUDE.md rust-version pin at 1.80).
    /// Supported flags:
    ///   --sessions N       number of PTYs (default 5)
    ///   --duration-secs S  test length (default 30)
    ///   --csv PATH         write per-second sample CSV (default: no CSV)
    ///   --scenario NAME    idle | normal | burst | runaway (default normal)
    ///   -h | --help        print usage and exit(0)
    pub fn parse_args() -> Args {
        let mut a = Args::default();
        let mut it = std::env::args().skip(1);
        while let Some(flag) = it.next() {
            match flag.as_str() {
                "-h" | "--help" => {
                    print_usage();
                    std::process::exit(0);
                }
                "--sessions" => {
                    let v = it.next().expect("--sessions requires a value");
                    a.sessions = v.parse().expect("--sessions must be a positive integer");
                }
                "--duration-secs" => {
                    let v = it.next().expect("--duration-secs requires a value");
                    a.duration_secs = v.parse().expect("--duration-secs must be a positive integer");
                }
                "--csv" => {
                    let v = it.next().expect("--csv requires a path");
                    a.csv = Some(PathBuf::from(v));
                }
                "--scenario" => {
                    let v = it.next().expect("--scenario requires a name");
                    a.scenario = Scenario::from_arg(&v).unwrap_or_else(|| {
                        eprintln!("unknown scenario: {v}");
                        std::process::exit(2);
                    });
                }
                other => {
                    eprintln!("unknown argument: {other}");
                    print_usage();
                    std::process::exit(2);
                }
            }
        }
        a
    }

    fn print_usage() {
        eprintln!(
            "usage: bench_multi_conpty [--sessions N] [--duration-secs S] \
             [--csv PATH] [--scenario idle|normal|burst|runaway]"
        );
    }
```

- [ ] **Step 2: N セッション spawn 関数追加**

`imp` mod に追加:

```rust
    /// Spawn `n` PowerShell sessions concurrently (from this thread, in a
    /// tight loop). Returns the successfully-spawned sessions plus any
    /// errors — the caller decides whether partial success is acceptable.
    pub fn spawn_sessions(n: usize) -> (Vec<BenchSession>, Vec<PtyError>) {
        let mut sessions = Vec::with_capacity(n);
        let mut errors = Vec::new();
        for idx in 0..n {
            match spawn_powershell(idx) {
                Ok(s) => sessions.push(s),
                Err(e) => errors.push(e),
            }
        }
        (sessions, errors)
    }
```

- [ ] **Step 3: `run` を CLI 駆動に書き換え**

`run` の中身を差し替え:

```rust
    pub fn run() {
        let args = parse_args();
        eprintln!(
            "[bench] config: sessions={}, duration={}s, scenario={:?}, csv={:?}",
            args.sessions, args.duration_secs, args.scenario, args.csv
        );

        let spawn_start = std::time::Instant::now();
        let (mut sessions, errors) = spawn_sessions(args.sessions);
        let spawn_elapsed = spawn_start.elapsed();
        eprintln!(
            "[bench] spawn: {} succeeded, {} failed in {:.3}s",
            sessions.len(),
            errors.len(),
            spawn_elapsed.as_secs_f64()
        );
        for e in &errors {
            eprintln!("[bench]   spawn error: {e:?}");
        }
        if sessions.is_empty() {
            eprintln!("[bench] no sessions spawned; aborting.");
            std::process::exit(1);
        }

        // Placeholder: Task 3 will send load; Task 4 will pump reads.
        // For now, wait 500ms and drain any startup banner bytes.
        std::thread::sleep(std::time::Duration::from_millis(500));
        let mut buf = [0u8; 8192];
        let mut total = 0usize;
        for s in sessions.iter_mut() {
            while let Ok(n) = s.pty.read(&mut buf) {
                if n == 0 {
                    break;
                }
                total += n;
            }
        }
        eprintln!("[bench] drained {total} startup bytes across {} sessions", sessions.len());

        let td_start = std::time::Instant::now();
        drop(sessions);
        eprintln!("[bench] teardown: {:.3}s", td_start.elapsed().as_secs_f64());
    }
```

- [ ] **Step 4: 動作確認 (N=5)**

```powershell
cargo run -p noriba-pty --example bench_multi_conpty -- --sessions 5 --duration-secs 5
```
Expected: 5 sessions spawn 成功、startup bytes 非ゼロ、teardown 数百ms 以内に完了。

- [ ] **Step 5: N=15 で spawn 成否を軽くチェック (先取り)**

```powershell
cargo run -p noriba-pty --example bench_multi_conpty -- --sessions 15 --duration-secs 5
```
- 15 全部 spawn 成功なら Q1 の予備データとして OK
- 一部失敗するなら失敗パターン (`PtyError` variant) を Task 8 の findings に控えておく

- [ ] **Step 6: 全体緑 & fmt/clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 7: コミット**

```powershell
git add crates/noriba-pty/examples/bench_multi_conpty.rs
git commit -m "feat(bench): spawn N sessions with CLI args and scenario enum"
```

---

## Task 3: Controlled load driver (scenario 別 script 投入)

**Files:**
- Modify: `crates/noriba-pty/examples/bench_multi_conpty.rs`

**Interfaces:**
- Consumes: Task 2 の `Args`, `Scenario`, `BenchSession`
- Produces:
  - `fn script_for(scenario: Scenario, session_idx: usize, total_sessions: usize) -> String` (PowerShell one-liner を返す)
  - `fn send_load(session: &mut BenchSession, scenario: Scenario, total_sessions: usize) -> Result<(), PtyError>`

**Scenario 別 script** (何を投入するか):

| Scenario | 各セッションに送る PowerShell | ねらい |
|---|---|---|
| `Idle` | 何も送らない | Baseline (idle 中のリソース使用) |
| `NormalLoad` | `1..3000 \| ForEach-Object { Write-Host "line $_" ; Start-Sleep -Milliseconds 10 }` | 100 行/秒 × 30 秒 = 3000 行 / セッション (v0.3.0 の想定 dev server ログ相当) |
| `BurstLoad` | `1..30000 \| ForEach-Object { Write-Host "burst-line $_" }` | rate limit なし、可能な限り速く 30000 行 → 全セッション同時 burst のワースト |
| `Runaway` | `idx == 0` のセッションだけ `while ($true) { Write-Host "runaway" }`、他は NormalLoad | 1 セッション暴走時の他への影響測定 |

- [ ] **Step 1: `script_for` と `send_load` 追加**

`imp` mod に追加:

```rust
    /// Return the PowerShell script to feed into `session_idx` under
    /// `scenario`. Scripts terminate on their own except `Runaway`,
    /// which relies on the harness teardown to kill the child.
    pub fn script_for(scenario: Scenario, session_idx: usize, _total_sessions: usize) -> String {
        match scenario {
            Scenario::Idle => String::new(),
            Scenario::NormalLoad => {
                // ~100 lines/s for 30 s. Start-Sleep at 10ms is coarse
                // enough that PowerShell's scheduler dominates, so treat
                // "100 lines/s" as target, not guarantee.
                "1..3000 | ForEach-Object { Write-Host \"line $_\" ; Start-Sleep -Milliseconds 10 }\r\n".to_string()
            }
            Scenario::BurstLoad => {
                // No sleep — as fast as PowerShell can emit. Expect
                // several MB of output per session.
                "1..30000 | ForEach-Object { Write-Host \"burst-line $_\" }\r\n".to_string()
            }
            Scenario::Runaway => {
                if session_idx == 0 {
                    // Never terminates on its own.
                    "while ($true) { Write-Host \"runaway\" }\r\n".to_string()
                } else {
                    "1..3000 | ForEach-Object { Write-Host \"line $_\" ; Start-Sleep -Milliseconds 10 }\r\n".to_string()
                }
            }
        }
    }

    pub fn send_load(
        session: &mut BenchSession,
        scenario: Scenario,
        total_sessions: usize,
    ) -> Result<(), PtyError> {
        let script = script_for(scenario, session.idx, total_sessions);
        if script.is_empty() {
            return Ok(());
        }
        session.pty.write(script.as_bytes())
    }
```

- [ ] **Step 2: `run` から load 投入を呼び出す**

`run` の startup byte drain の直後に追加:

```rust
        eprintln!("[bench] injecting scenario {:?}...", args.scenario);
        for s in sessions.iter_mut() {
            if let Err(e) = send_load(s, args.scenario, args.sessions.max(1)) {
                eprintln!("[bench] send_load {}: {e:?}", s.name);
            }
        }
```

- [ ] **Step 3: 動作確認 (`--scenario normal` で 5 秒だけ回す)**

```powershell
cargo run -p noriba-pty --example bench_multi_conpty -- --sessions 3 --scenario normal --duration-secs 5
```
現時点では `duration_secs` は待つロジックがまだ無いので、startup drain + script write 直後に teardown。**次 Task で読み取りループを追加してから真の確認**。ここでは write が error 無く完了することだけ確認。

- [ ] **Step 4: 全体緑 & fmt/clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 5: コミット**

```powershell
git add crates/noriba-pty/examples/bench_multi_conpty.rs
git commit -m "feat(bench): add scenario-driven load scripts (idle/normal/burst/runaway)"
```

---

## Task 4: Byte / line counter + read-latency サンプラ (per session)

**Files:**
- Modify: `crates/noriba-pty/examples/bench_multi_conpty.rs`

**Interfaces:**
- Consumes: Task 2 の `BenchSession`, Task 3 の scenario 投入後の session 群
- Produces:
  - `struct SessionStats { bytes: u64, lines: u64, read_calls: u64, empty_reads: u64, first_byte_ms: Option<u64>, last_byte_ms: Option<u64>, read_latencies_us: Vec<u32> }`
  - `impl SessionStats { fn new() -> Self; fn percentile_us(&self, p: f64) -> Option<u32> }` (Task 6 の summary で使用)
  - `fn pump_all(sessions: &mut [BenchSession], stats: &mut [SessionStats], deadline: Instant, start: Instant)` — 全 session を round-robin で `read` して stats 更新

**測り方の設計メモ:**
- `read_latencies_us`: 「非 zero read を発行してから byte が返るまで」の時間ではなく、「1 回の `pty.read()` 呼び出しの wall time (nonzero 時のみ)」を記録。真の end-to-end latency (書き込み→受信) は PowerShell の scheduler が支配的で PTY 層の性能は測れない。純粋に `Pty::read` の応答時間を測る目的に絞る
- `lines`: `\n` の出現回数で近似 (CRLF も含む — `\r\n` は `\n` として 1 カウント)
- `first_byte_ms` / `last_byte_ms`: `start` (run 開始 Instant) からの経過 ms

- [ ] **Step 1: `SessionStats` 定義**

```rust
    use std::time::Instant;

    #[derive(Debug, Default)]
    pub struct SessionStats {
        pub bytes: u64,
        pub lines: u64,
        pub read_calls: u64,
        pub empty_reads: u64,
        pub first_byte_ms: Option<u64>,
        pub last_byte_ms: Option<u64>,
        pub read_latencies_us: Vec<u32>,
    }

    impl SessionStats {
        pub fn new() -> Self {
            Self::default()
        }

        /// Percentile in microseconds of `read_latencies_us`. Returns None
        /// on empty. `p` in [0.0, 100.0].
        pub fn percentile_us(&self, p: f64) -> Option<u32> {
            if self.read_latencies_us.is_empty() {
                return None;
            }
            let mut v = self.read_latencies_us.clone();
            v.sort_unstable();
            let idx = ((p / 100.0) * (v.len() - 1) as f64).round() as usize;
            Some(v[idx.min(v.len() - 1)])
        }
    }
```

- [ ] **Step 2: `pump_all` 関数追加**

```rust
    /// Round-robin over all sessions, calling `pty.read` and accumulating
    /// stats until `deadline`. Sleeps briefly when nothing was read across
    /// a full round to avoid burning CPU on a busy-wait.
    pub fn pump_all(
        sessions: &mut [BenchSession],
        stats: &mut [SessionStats],
        deadline: Instant,
        start: Instant,
    ) {
        assert_eq!(sessions.len(), stats.len(), "stats must be per-session");
        let mut buf = [0u8; 8192];
        while Instant::now() < deadline {
            let mut any_bytes_this_round = false;
            for (s, st) in sessions.iter_mut().zip(stats.iter_mut()) {
                let t0 = Instant::now();
                let res = s.pty.read(&mut buf);
                let dt_us = t0.elapsed().as_micros().min(u32::MAX as u128) as u32;
                st.read_calls += 1;
                match res {
                    Ok(0) => {
                        st.empty_reads += 1;
                    }
                    Ok(n) => {
                        any_bytes_this_round = true;
                        st.bytes += n as u64;
                        st.lines += buf[..n].iter().filter(|&&b| b == b'\n').count() as u64;
                        let now_ms = start.elapsed().as_millis() as u64;
                        if st.first_byte_ms.is_none() {
                            st.first_byte_ms = Some(now_ms);
                        }
                        st.last_byte_ms = Some(now_ms);
                        st.read_latencies_us.push(dt_us);
                    }
                    Err(_) => {
                        // Ignore per-read errors here; Task 6 reports
                        // liveness via is_alive() after the loop.
                    }
                }
            }
            if !any_bytes_this_round {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
    }
```

- [ ] **Step 3: `run` に pump ループを組み込む**

`send_load` 群の直後、`drop(sessions)` の前に追加:

```rust
        let start = std::time::Instant::now();
        let deadline = start + std::time::Duration::from_secs(args.duration_secs);
        let mut stats: Vec<SessionStats> = (0..sessions.len()).map(|_| SessionStats::new()).collect();
        eprintln!("[bench] pumping reads for {}s...", args.duration_secs);
        pump_all(&mut sessions, &mut stats, deadline, start);
        eprintln!("[bench] pump done. Per-session summary:");
        for (s, st) in sessions.iter().zip(stats.iter()) {
            eprintln!(
                "[bench]   {}: bytes={}, lines={}, read_calls={}, empty={}, \
                 first_ms={:?}, last_ms={:?}, p50={:?}us, p99={:?}us, alive={}",
                s.name,
                st.bytes,
                st.lines,
                st.read_calls,
                st.empty_reads,
                st.first_byte_ms,
                st.last_byte_ms,
                st.percentile_us(50.0),
                st.percentile_us(99.0),
                s.pty.is_alive(),
            );
        }
```

- [ ] **Step 4: 動作確認 (`--scenario normal --sessions 5 --duration-secs 10`)**

```powershell
cargo run -p noriba-pty --example bench_multi_conpty -- --sessions 5 --scenario normal --duration-secs 10
```
Expected: 各セッションが概ね 1000 行前後を受信、p50 latency は 1000us 未満程度 (mpsc drain なので速いはず)。

- [ ] **Step 5: 全体緑 & fmt/clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-pty/examples/bench_multi_conpty.rs
git commit -m "feat(bench): per-session byte/line/latency stats with pump loop"
```

---

## Task 5: Resource sampler (1 秒間隔で working set / handle / thread count)

**Files:**
- Modify: `crates/noriba-pty/examples/bench_multi_conpty.rs`

**Interfaces:**
- Consumes: 実行中のプロセス自身 (`GetCurrentProcess`)
- Produces:
  - `struct ResourceSample { ts_ms: u64, working_set_bytes: u64, handle_count: u32, thread_count: u32 }`
  - `fn sample_now(start: Instant) -> ResourceSample` (unsafe Win32 wrap)
  - `fn spawn_sampler(start: Instant, stop: Arc<AtomicBool>) -> (thread::JoinHandle<()>, mpsc::Receiver<ResourceSample>)`

**Win32 API 参照:**
- `K32GetProcessMemoryInfo` (`windows::Win32::System::ProcessStatus`) — `PROCESS_MEMORY_COUNTERS.WorkingSetSize`
- `GetProcessHandleCount` (`windows::Win32::System::Threading`) — pdwHandleCount out-param
- Thread count: `CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0)` → `Thread32First/Next` で `THREADENTRY32.th32OwnerProcessID == GetCurrentProcessId()` を数える
- `GetCurrentProcess()` / `GetCurrentProcessId()` (`windows::Win32::System::Threading`)

- [ ] **Step 1: `ResourceSample` と `sample_now` 追加**

```rust
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::sync::Arc;
    use std::thread;

    #[derive(Debug, Clone, Copy)]
    pub struct ResourceSample {
        pub ts_ms: u64,
        pub working_set_bytes: u64,
        pub handle_count: u32,
        pub thread_count: u32,
    }

    /// Query current process metrics. Uses three separate Win32 calls
    /// (memory info, handle count, thread snapshot); on any failure the
    /// respective field is left at 0 so the sampler keeps running.
    pub fn sample_now(start: Instant) -> ResourceSample {
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD,
            THREADENTRY32,
        };
        use windows::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        use windows::Win32::System::Threading::{
            GetCurrentProcess, GetCurrentProcessId, GetProcessHandleCount,
        };

        let ts_ms = start.elapsed().as_millis() as u64;
        let mut working_set_bytes: u64 = 0;
        let mut handle_count: u32 = 0;
        let mut thread_count: u32 = 0;

        unsafe {
            let hproc = GetCurrentProcess();

            let mut mem = PROCESS_MEMORY_COUNTERS::default();
            let mem_size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            if K32GetProcessMemoryInfo(hproc, &mut mem, mem_size).as_bool() {
                working_set_bytes = mem.WorkingSetSize as u64;
            }

            let mut hc: u32 = 0;
            if GetProcessHandleCount(hproc, &mut hc).is_ok() {
                handle_count = hc;
            }

            let my_pid = GetCurrentProcessId();
            if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) {
                let mut te = THREADENTRY32 {
                    dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                    ..Default::default()
                };
                if Thread32First(snap, &mut te).is_ok() {
                    loop {
                        if te.th32OwnerProcessID == my_pid {
                            thread_count += 1;
                        }
                        te = THREADENTRY32 {
                            dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                            ..Default::default()
                        };
                        if Thread32Next(snap, &mut te).is_err() {
                            break;
                        }
                    }
                }
                let _ = windows::Win32::Foundation::CloseHandle(snap);
            }
        }

        ResourceSample {
            ts_ms,
            working_set_bytes,
            handle_count,
            thread_count,
        }
    }
```

- [ ] **Step 2: `spawn_sampler` 追加**

```rust
    /// Sample every 1s until `stop` becomes true. Samples flow through
    /// the returned receiver; on shutdown the sender is dropped so the
    /// receiver observes EOF.
    pub fn spawn_sampler(
        start: Instant,
        stop: Arc<AtomicBool>,
    ) -> (thread::JoinHandle<()>, mpsc::Receiver<ResourceSample>) {
        let (tx, rx) = mpsc::channel::<ResourceSample>();
        let handle = thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let s = sample_now(start);
                if tx.send(s).is_err() {
                    break;
                }
                thread::sleep(std::time::Duration::from_millis(1000));
            }
        });
        (handle, rx)
    }
```

- [ ] **Step 3: `run` に sampler を組み込む**

`start = Instant::now()` の直後 (pump 開始前) に:

```rust
        // Take a baseline sample BEFORE injecting load so Q2/Q3/Q4 have
        // a "N sessions spawned, quiet" reference.
        let baseline = sample_now(start);
        eprintln!(
            "[bench] baseline: ws={:.1}MB, handles={}, threads={}",
            baseline.working_set_bytes as f64 / 1_048_576.0,
            baseline.handle_count,
            baseline.thread_count
        );

        let stop = Arc::new(AtomicBool::new(false));
        let (sampler_handle, sampler_rx) = spawn_sampler(start, stop.clone());
```

pump 終了直後、summary print の前に:

```rust
        stop.store(true, Ordering::Relaxed);
        sampler_handle.join().ok();
        let samples: Vec<ResourceSample> = sampler_rx.iter().collect();
        eprintln!("[bench] collected {} resource samples", samples.len());
        // Peaks (Q2/Q3/Q4):
        let peak_ws = samples.iter().map(|s| s.working_set_bytes).max().unwrap_or(0);
        let peak_handles = samples.iter().map(|s| s.handle_count).max().unwrap_or(0);
        let peak_threads = samples.iter().map(|s| s.thread_count).max().unwrap_or(0);
        eprintln!(
            "[bench] peak: ws={:.1}MB, handles={}, threads={}",
            peak_ws as f64 / 1_048_576.0,
            peak_handles,
            peak_threads
        );
        eprintln!(
            "[bench] delta vs baseline: ws={:+.1}MB, handles={:+}, threads={:+}",
            (peak_ws as i64 - baseline.working_set_bytes as i64) as f64 / 1_048_576.0,
            peak_handles as i32 - baseline.handle_count as i32,
            peak_threads as i32 - baseline.thread_count as i32
        );
```

- [ ] **Step 4: 動作確認**

```powershell
cargo run -p noriba-pty --example bench_multi_conpty -- --sessions 5 --scenario normal --duration-secs 15
```
Expected 追加出力:
```
[bench] baseline: ws=X.XMB, handles=Y, threads=Z
...pump...
[bench] collected 15 resource samples
[bench] peak: ws=X'.XMB, handles=Y', threads=Z'
[bench] delta vs baseline: ws=+A.AMB, handles=+B, threads=+C
```
Sanity check: `delta threads` は 5 前後 (per-session reader thread) + sampler thread 1 の合計に近いはず。

- [ ] **Step 5: 全体緑 & fmt/clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-pty/examples/bench_multi_conpty.rs
git commit -m "feat(bench): sample working set / handle / thread count at 1Hz"
```

---

## Task 6: CSV 出力 + 標準出力 summary table 整形

**Files:**
- Modify: `crates/noriba-pty/examples/bench_multi_conpty.rs`

**Interfaces:**
- Consumes: Task 4 の `Vec<SessionStats>`, Task 5 の `Vec<ResourceSample>`, Task 2 の `Args::csv`
- Produces:
  - `fn write_csv(path: &Path, samples: &[ResourceSample]) -> std::io::Result<()>`
  - `fn print_summary(scenario: Scenario, sessions: &[BenchSession], stats: &[SessionStats], samples: &[ResourceSample], spawn_elapsed: Duration, teardown_elapsed: Duration, baseline: ResourceSample)` — Q1〜Q7 に直接使える形の表を stdout に出す

**CSV schema** (1 行 = 1 sample):
```
ts_ms,working_set_bytes,handle_count,thread_count
```
シンプル。Excel/Numbers/pandas でそのまま食える。

- [ ] **Step 1: `write_csv` 追加**

```rust
    use std::fs::File;
    use std::io::{BufWriter, Write as _};
    use std::path::Path;

    pub fn write_csv(path: &Path, samples: &[ResourceSample]) -> std::io::Result<()> {
        let f = File::create(path)?;
        let mut w = BufWriter::new(f);
        writeln!(w, "ts_ms,working_set_bytes,handle_count,thread_count")?;
        for s in samples {
            writeln!(
                w,
                "{},{},{},{}",
                s.ts_ms, s.working_set_bytes, s.handle_count, s.thread_count
            )?;
        }
        w.flush()
    }
```

- [ ] **Step 2: `SessionSummary` + `print_summary` 追加**

`print_summary` は teardown 計測後に呼びたい (Task 6 Step 3 参照)。そのため `&[BenchSession]` を直接受け取らず、drop 前に切り出す軽量 struct を通す。

```rust
    use std::time::Duration;

    /// Post-teardown snapshot of one session, passed to `print_summary`.
    /// Lets the caller drop `sessions` (and measure real teardown time)
    /// before printing without losing per-session identity or liveness.
    pub struct SessionSummary {
        pub name: String,
        pub alive: bool,
    }

    pub fn print_summary(
        scenario: Scenario,
        sessions: &[SessionSummary],
        stats: &[SessionStats],
        samples: &[ResourceSample],
        spawn_elapsed: Duration,
        teardown_elapsed: Duration,
        baseline: ResourceSample,
    ) {
        let peak_ws = samples.iter().map(|s| s.working_set_bytes).max().unwrap_or(0);
        let peak_handles = samples.iter().map(|s| s.handle_count).max().unwrap_or(0);
        let peak_threads = samples.iter().map(|s| s.thread_count).max().unwrap_or(0);

        println!();
        println!("=== bench_multi_conpty summary ({:?}) ===", scenario);
        println!("Sessions spawned:  {}", sessions.len());
        println!("Spawn elapsed:     {:.3}s", spawn_elapsed.as_secs_f64());
        println!("Teardown elapsed:  {:.3}s", teardown_elapsed.as_secs_f64());
        println!();
        println!(
            "Baseline (N sessions, quiet): ws={:.1}MB handles={} threads={}",
            baseline.working_set_bytes as f64 / 1_048_576.0,
            baseline.handle_count,
            baseline.thread_count
        );
        println!(
            "Peak    (N sessions, busy):  ws={:.1}MB handles={} threads={}",
            peak_ws as f64 / 1_048_576.0,
            peak_handles,
            peak_threads
        );
        println!(
            "Delta:                        ws={:+.1}MB handles={:+} threads={:+}",
            (peak_ws as i64 - baseline.working_set_bytes as i64) as f64 / 1_048_576.0,
            peak_handles as i32 - baseline.handle_count as i32,
            peak_threads as i32 - baseline.thread_count as i32
        );
        println!();
        println!("Per-session stats:");
        println!(
            "  {:<12} {:>10} {:>8} {:>10} {:>10} {:>10} {:>6}",
            "name", "bytes", "lines", "reads", "p50 (us)", "p99 (us)", "alive"
        );
        for (s, st) in sessions.iter().zip(stats.iter()) {
            println!(
                "  {:<12} {:>10} {:>8} {:>10} {:>10} {:>10} {:>6}",
                s.name,
                st.bytes,
                st.lines,
                st.read_calls,
                st.percentile_us(50.0).map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
                st.percentile_us(99.0).map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
                s.alive,
            );
        }
    }
```

- [ ] **Step 3: `run` を summary 出力に差し替え (teardown → summary の順)**

`run` 末尾で以前追加した ad-hoc `eprintln!` の per-session summary と delta 出力を **削除** し、代わりに: **teardown 計測を summary の前に済ませ**、実 `teardown_elapsed` を `print_summary` に渡す (Phase 1 final review で指摘された placeholder quirk を回避)。

```rust
        // Snapshot per-session identity + liveness BEFORE drop so we can
        // measure real teardown time and still print per-session info
        // (drop invalidates &sessions).
        let session_summaries: Vec<SessionSummary> = sessions
            .iter()
            .map(|s| SessionSummary {
                name: s.name.clone(),
                alive: s.pty.is_alive(),
            })
            .collect();

        // Teardown BEFORE summary so print_summary gets the real elapsed.
        let td_start = Instant::now();
        drop(sessions);
        let teardown_elapsed = td_start.elapsed();

        if let Some(csv_path) = args.csv.as_deref() {
            match write_csv(csv_path, &samples) {
                Ok(()) => eprintln!("[bench] wrote {} samples to {}", samples.len(), csv_path.display()),
                Err(e) => eprintln!("[bench] csv write failed: {e}"),
            }
        }

        print_summary(
            args.scenario,
            &session_summaries,
            &stats,
            &samples,
            spawn_elapsed,
            teardown_elapsed,
            baseline,
        );
```

**変更のポイント:** `Duration::from_secs(0)` の placeholder と "Teardown (measured after summary print)" の追い printf は削除。Task 8 findings では summary 表内の "Teardown elapsed" 行が真の値。

- [ ] **Step 4: 動作確認 (CSV 出力)**

Scratchpad ディレクトリに CSV 出力:

```powershell
cargo run -p noriba-pty --example bench_multi_conpty -- --sessions 5 --scenario normal --duration-secs 10 --csv "$env:TEMP\claude\C--Users-yoichiro-projects-noriba\6daca3ec-ba2c-40c0-9a44-420d87ee869a\scratchpad\bench_normal_5s.csv"
```

Expected:
- CSV ファイルが生成される (`ts_ms,working_set_bytes,handle_count,thread_count` header + N 行)
- Summary table が stdout に出る

- [ ] **Step 5: 全体緑 & fmt/clippy**

```powershell
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace -- -D warnings
```

- [ ] **Step 6: コミット**

```powershell
git add crates/noriba-pty/examples/bench_multi_conpty.rs
git commit -m "feat(bench): CSV export and formatted summary table"
```

---

## Task 7: Findings section template を本 doc に追記

**Files:**
- Modify: `docs/superpowers/spikes/2026-09-10-poc-b-multi-conpty.md` (本 doc)

**Interfaces:**
- Consumes: なし
- Produces: なし (docs のみ)

- [ ] **Step 1: 本 doc の末尾に以下の section を追記**

```markdown
---

## Findings (Task 8 で埋める)

### 実行環境

| 項目 | 値 |
|---|---|
| 実施日 | (YYYY-MM-DD) |
| OS | Windows 11 Pro 26200.xxxx |
| CPU | (name / cores) |
| RAM | (GB) |
| PowerShell version | (`$PSVersionTable.PSVersion`) |
| noriba commit | (`git rev-parse HEAD`) |

### Q1: spawn の成否

| N | 成功 | 失敗 | エラー種別 |
|---|---|---|---|
| 5 | | | |
| 10 | | | |
| 15 | | | |

### Q2: メモリ増分 (working set)

| N | Baseline (MB) | Peak (MB) | Δ (MB) | Δ/session (MB) |
|---|---|---|---|---|
| 0 (bench 自身のみ) | | — | — | — |
| 5 | | | | |
| 10 | | | | |
| 15 | | | | |

### Q3: スレッド数増分

| N | Baseline | Peak | Δ | Δ/session |
|---|---|---|---|---|
| 5 | | | | |
| 10 | | | | |
| 15 | | | | |

### Q4: handle count 増分

| N | Baseline | Peak | Δ | Δ/session |
|---|---|---|---|---|
| 5 | | | | |
| 10 | | | | |
| 15 | | | | |

### Q5: burst 読み込みレイテンシ (`--scenario burst`)

| N | p50 (us) | p95 (us) | p99 (us) |
|---|---|---|---|
| 5 | | | |
| 10 | | | |

### Q6: runaway セッションの影響 (`--scenario runaway`, N=5)

| セッション | bytes | lines | p99 latency (us) | alive |
|---|---|---|---|---|
| session-00 (runaway) | | | | |
| session-01 (normal) | | | | |
| session-02 (normal) | | | | |
| session-03 (normal) | | | | |
| session-04 (normal) | | | | |

**control (全部 normal, N=5) と比較したときの平均スループット劣化率**: __%

### Q7: spawn / teardown 所要時間

| N | Spawn (s) | Teardown (s) |
|---|---|---|
| 5 | | |
| 10 | | |
| 15 | | |

### 判断

以下のいずれかに ✅ を付ける:

- [ ] **✅ 現行 PTY 基盤で N=10 は安定運用可** → v0.3.0 では PTY 層は現状据え置き、UI 側の PoC-A/C に集中
- [ ] **⚠️ 一部懸念あり** → 具体的懸念を列挙、v0.3.0 前 or 中に対策 task を追加
- [ ] **❌ N=10 で明確な破綻** → v0.3.0 着手前に PTY 層の再設計 PoC を挟む

### 発見された副次的知見 (自由記述)

(bench 中に見つけた予想外の挙動、次に取るべき spike 案、production コードの改善余地など)

---

## 実行コマンド一覧 (Task 8 で使う)

各シナリオごとの実行コマンドを scratchpad に CSV を残しつつ回す:

```powershell
$sc = "$env:TEMP\claude\C--Users-yoichiro-projects-noriba\6daca3ec-ba2c-40c0-9a44-420d87ee869a\scratchpad"

# Q1 / Q2 / Q3 / Q4: N を振って normal scenario で 30 秒
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 5  --scenario normal --duration-secs 30 --csv "$sc\normal_n05.csv"
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 10 --scenario normal --duration-secs 30 --csv "$sc\normal_n10.csv"
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 15 --scenario normal --duration-secs 30 --csv "$sc\normal_n15.csv"

# Q5: burst で latency 確認
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 5  --scenario burst --duration-secs 30 --csv "$sc\burst_n05.csv"
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 10 --scenario burst --duration-secs 30 --csv "$sc\burst_n10.csv"

# Q6: runaway 挙動確認 (N=5 で 1 個が while true)
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 5 --scenario runaway --duration-secs 30 --csv "$sc\runaway_n05.csv"

# Q2/Q3/Q4 baseline (idle) — N セッションを spawn して idle のまま計測
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 5  --scenario idle --duration-secs 15 --csv "$sc\idle_n05.csv"
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 10 --scenario idle --duration-secs 15 --csv "$sc\idle_n10.csv"
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 15 --scenario idle --duration-secs 15 --csv "$sc\idle_n15.csv"
```

`--release` を付ける理由: debug ビルドだと read loop 自体のオーバーヘッドが支配的になり、PTY 層の真の性能が測れなくなるため。
```

- [ ] **Step 2: コミット (findings は空欄のまま Task 8 で埋める)**

```powershell
git add docs/superpowers/spikes/2026-09-10-poc-b-multi-conpty.md
git commit -m "docs(spike): add findings template for PoC-B"
```

---

## Task 8: PoC 実行 + Findings 埋め

**Files:**
- Modify: `docs/superpowers/spikes/2026-09-10-poc-b-multi-conpty.md`

**Interfaces:**
- Consumes: Task 6 までで完成した bench binary、Task 7 の findings template
- Produces: 埋まった findings セクション

**注意:** このタスクは agentic executor に丸投げしない。**洋一郎さんの実機で対話的に実施**し、各 scenario 実行前に「今から N=X で normal を回します、OK?」と確認を取る。CPU / メモリ計測は他プロセスの状態に影響されるので、計測前に重い他タスク (Chrome の重いタブ、コンパイル中の cargo 等) を止めるよう洋一郎さんに依頼。

- [ ] **Step 1: 事前セットアップ**

洋一郎さんに以下を依頼:
- 他の重いプロセス (Chrome 重量タブ、Docker Desktop、Slack のビデオ通話等) を可能な限り停止
- ノートなら AC 電源に接続 (バッテリモードでの thermal throttle 回避)
- 実行前に `taskmgr` を開いておいてもらう (計測中に気になった時に横目で見られるように)

- [ ] **Step 2: 実行環境の記録**

以下を実行して findings の「実行環境」表を埋める:

```powershell
Get-ComputerInfo | Select-Object OsName, OsVersion, CsName
Get-CimInstance Win32_Processor | Select-Object Name, NumberOfCores, NumberOfLogicalProcessors
Get-CimInstance Win32_ComputerSystem | Select-Object TotalPhysicalMemory
$PSVersionTable
git rev-parse HEAD
```

- [ ] **Step 3: 全 scenario を実行 (Task 7 の実行コマンド一覧に沿って)**

各コマンドの stdout summary を保存 (scratchpad の txt に redirect):

```powershell
$sc = "$env:TEMP\claude\C--Users-yoichiro-projects-noriba\6daca3ec-ba2c-40c0-9a44-420d87ee869a\scratchpad"
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 5 --scenario normal --duration-secs 30 --csv "$sc\normal_n05.csv" | Tee-Object "$sc\normal_n05.stdout.txt"
# ...以下同様に 9 回...
```

- [ ] **Step 4: Findings 表を埋める**

各 CSV / stdout summary から値を拾って表に転記。特に:
- Baseline は idle_nXX の peak を使用
- Peak (busy) は normal_nXX / burst_nXX の peak を使用
- Δ = Peak - Baseline
- Δ/session = Δ ÷ N

- [ ] **Step 5: 判断項目に ✅ を入れる**

Q1〜Q7 の結果を眺めて、「安定」「一部懸念」「破綻」のいずれかを選択。**このステップは洋一郎さんと私で相談して決める** (私が独断で判定しない)。

- [ ] **Step 6: 副次的知見を自由記述**

Bench 実行中に発見した:
- 予想と違った挙動
- 次に PoC-C (thumbnail 描画) や PoC-A (UI framework) 側で気にすべき点
- Production 側 (`noriba-pty` / `noriba-terminal`) の改善余地
- v0.3.0 spec に反映すべき制約

- [ ] **Step 7: 最終コミット**

```powershell
git add docs/superpowers/spikes/2026-09-10-poc-b-multi-conpty.md
git commit -m "docs(spike): record PoC-B findings for N=5/10/15 conpty benchmark"
```

- [ ] **Step 8: PR 化するかを判断**

- Findings が「✅ 安定」→ bench コード + findings を main に merge して回帰計測基盤として残す
- Findings が「⚠️/❌」→ 判定と対策方針を洋一郎さんに提示、次 PoC or 再設計 spec に move。bench コード自体は main に merge する価値あり (今後の測定基盤)

いずれにせよ PR タイトル案: `spike(pty): PoC-B multi-conpty benchmark and findings`

---

## Task 9 (post-Task-8 follow-up): 系統的 "threads -3 late" 現象の原因調査 (Q8)

**Trigger:** Phase 1 findings で発見された「pump 開始 ~24s 後に 3 threads が常に exit する」現象の原因特定。Phase 2 bench (Tasks 1-8) の実装完了後、Task 8 執行時にこの現象が Phase 1 と同様に再現するのを確認してから着手する (Task 8 の観察が pre-condition)。

**Files:**
- Modify: `crates/noriba-pty/examples/bench_multi_conpty.rs` (Task 5 の resource sampler を per-thread ID snapshot 版に拡張)
- Modify: 本 doc の Findings セクションに Q8 の回答を追記

**Interfaces:**
- Consumes: 既存 Task 5 の `sample_now` / `ResourceSample`、Task 6 の `write_csv`
- Produces:
  - `fn snapshot_thread_ids() -> Vec<u32>` — 自プロセスの生 thread ID 列挙 (Toolhelp32 `Thread32First/Next` を `th32OwnerProcessID == GetCurrentProcessId()` で filter)
  - `ResourceSample` に `live_thread_ids: Vec<u32>` フィールド追加
  - CSV 出力に `thread_ids_semicolon_separated` 列追加

**手順:**

- [ ] **Step 1: `snapshot_thread_ids` 追加** (Task 5 の `sample_now` 内の Thread32 loop を流用、count でなく ID Vec を返す形にリファクタ)

```rust
    pub fn snapshot_thread_ids() -> Vec<u32> {
        use windows::Win32::System::Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD,
            THREADENTRY32,
        };
        use windows::Win32::System::Threading::GetCurrentProcessId;
        let mut ids = Vec::new();
        unsafe {
            let my_pid = GetCurrentProcessId();
            if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) {
                let mut te = THREADENTRY32 {
                    dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                    ..Default::default()
                };
                if Thread32First(snap, &mut te).is_ok() {
                    loop {
                        if te.th32OwnerProcessID == my_pid {
                            ids.push(te.th32ThreadID);
                        }
                        te = THREADENTRY32 {
                            dwSize: std::mem::size_of::<THREADENTRY32>() as u32,
                            ..Default::default()
                        };
                        if Thread32Next(snap, &mut te).is_err() {
                            break;
                        }
                    }
                }
                let _ = windows::Win32::Foundation::CloseHandle(snap);
            }
        }
        ids
    }
```

- [ ] **Step 2: `ResourceSample` に `live_thread_ids: Vec<u32>` 追加、`sample_now` 内で埋める** (`thread_count` は `live_thread_ids.len() as u32` で導出可)

- [ ] **Step 3: `write_csv` を拡張** — 各 sample 行の末尾に `,ids=<id1>;<id2>;...` 列を追加。既存 header に `,live_thread_ids` を足す。

- [ ] **Step 4: `run` を拡張** — spawn 直前 baseline snapshot `pre_spawn_ids`、spawn 直後 `post_spawn_ids` を取得、diff `post - pre` を "reader threads" として label log 出力 (どの ID が本当に reader かの参照データ)。

- [ ] **Step 5: Phase 2 bench (N=10, normal, 30s duration) を実行** し、CSV を保存。

- [ ] **Step 6: CSV 解析** — 各 sample 行の `live_thread_ids` セットを見て、pump 開始 ~24s 後に消える 3 IDs を特定。それが (a) `pre_spawn_ids` にあった runtime thread か、(b) `post_spawn - pre_spawn` の reader thread か、判定。

- [ ] **Step 7: Findings に Q8 の回答追記** — 消えた 3 threads の identity、および:
  - runtime thread なら「Rust std runtime の idle-out、無害」として判定 close
  - reader thread なら `noriba-pty::spawn_with_wake` の reader loop が予期せず exit している潜在バグ、production 側の修正 task を v0.3.0 前に追加検討

- [ ] **Step 8: コミット**

```powershell
git add crates/noriba-pty/examples/bench_multi_conpty.rs docs/superpowers/spikes/2026-09-10-poc-b-multi-conpty.md
git commit -m "feat(bench): capture per-thread IDs to investigate Q8 late-exit phenomenon"
```

**判定基準:**
- runtime thread が消える (無害) → Q8 close、Phase 2 全体 clean
- reader thread が消える → noriba-pty の潜在 bug、v0.3.0 実装前に production fix task を追加

---

## Self-Review (writing-plans skill 準拠)

**1. Spec coverage:** Q1〜Q8 の 8 問すべてに対して bench から数字が拾える設計:
- Q1 (spawn 成否): Task 2 の `spawn_sessions` 戻り値の (成功 Vec, 失敗 Vec) ✅
- Q2 (メモリ): Task 5 の working_set + Task 6 の baseline 比較 ✅
- Q3 (thread): Task 5 の thread_count + Task 6 の baseline 比較 ✅
- Q4 (handle): Task 5 の handle_count + Task 6 の baseline 比較 ✅
- Q5 (burst latency): Task 4 の read_latencies_us + `percentile_us(95/99)` ✅
- Q6 (runaway 影響): Task 3 の Runaway scenario + Task 4 の per-session stats + Task 8 で control 比較 ✅
- Q7 (spawn/teardown): Task 2 の spawn_elapsed + Task 6 の teardown 計測 (Task 6 Step 3 の順序修正で真の値を print_summary に渡す) ✅
- Q8 (threads -3 late 現象): Task 9 の `snapshot_thread_ids` + CSV per-sample ID diff → 消える 3 IDs の identity 特定 ✅

**2. Placeholder scan:** すべての Step にコード or 明確な action あり、TBD / TODO / "similar to Task N" なし。Task 6 Step 3 は真の teardown_elapsed を `print_summary` に渡す形に更新済み (Phase 1 final review の指摘対応)。

**3. Type consistency:** `BenchSession`, `SessionSummary`, `SessionStats`, `ResourceSample`, `Args`, `Scenario` の名前 / フィールドは全 Task で一貫。`percentile_us(p: f64) -> Option<u32>` の signature は Task 4 で定義、Task 6 でその通り使用。`spawn_powershell(idx: usize) -> Result<BenchSession, PtyError>` は Task 1 定義、Task 2 で使用一致。`print_summary` は `&[SessionSummary]` を受け取る形 (Task 6 Step 2 で定義、Step 3 で snapshot 化して渡す)。

**4. Global Constraints 遵守確認:**
- production コード変更なし ✅ (Task 1-6 は example のみ)
- windows-rs =0.58.0 pin: dev-dep は workspace = true で継承 ✅
- Windows only: non-Windows は stub main で exit(1) ✅
- clippy warnings zero: 各 Task 末で確認 step あり ✅
- Conventional Commits: `feat(bench):` / `docs(spike):` を使用 ✅

問題なし。実行 handoff に移る。

---

## Findings (Task 8 実施結果)

### 実行環境

| 項目 | 値 |
|---|---|
| 実施日 | 2026-09-10 |
| Host | DANDY |
| OS | Microsoft Windows 11 Pro 10.0.26200 |
| CPU | AMD Ryzen 7 5800X 8-Core Processor (8 cores / 16 logical) |
| RAM | 63.9 GB (68,595,077,120 bytes) |
| PowerShell version | 7.6.6 (Core) |
| noriba commit | d9a8e44 (bench + p95 addition, on spike/poc-b-multi-conpty) |

**測定方法:** `bench_multi_conpty --release` を 9 scenario (idle/normal × N=5/10/15, burst × N=5/10, runaway N=5) で実行。CSV + summary table を scratchpad に保存。Baseline は各 run の `sample_now` 直後 (N sessions spawned + drained, sampler thread なし)、Peak は 1Hz sampling の最大値 (sampler thread 起動後の busy phase)。「0 session baseline」は Phase 1 の実測値 (WS=5.1MB, handles=71, threads=5) を参照点として使用。

### Q1: spawn の成否

| N | 成功 | 失敗 | エラー種別 | 補足 |
|---|---|---|---|---|
| 5 | 5/5 | 0 | — | 全 scenario で 5/5 succeeded |
| 10 | 10/10 | 0 | — | 全 scenario で 10/10 succeeded |
| 15 | 15/15 | 0 | — | idle / normal で 15/15 succeeded (burst N=15 と runaway N=15 は Task 8 対象外) |

全 9 run で spawn 失敗ゼロ。Windows 11 上で N=15 まで問題なし。

### Q2: メモリ増分 (working set)

Baseline = 各 idle scenario の `sample_now` 直後値 (N sessions quiet)。Peak = 全 loaded scenario (normal/burst/runaway) の 1Hz sampling 最大値。0-session baseline は Phase 1 の 5.1 MB を参照。

| N | Baseline (MB) | Peak (MB) | Δ vs Baseline (MB) | Δ vs 0-session (MB) | Δ/session vs 0-session (KB) |
|---|---|---|---|---|---|
| 0 | 5.1 (Phase 1 参照値) | — | — | — | — |
| 5 | 5.9 (idle) | 5.8 (burst busy) | -0.1〜+0.3 (allocator noise) | +0.7 | ~140 KB |
| 10 | 5.6 (idle) | 6.4 (burst busy) | +0.8 | +1.3 | ~130 KB |
| 15 | 5.8 (idle) | 6.3 (normal busy) | +0.5 | +1.2 | ~80 KB |

**特記:** Δ (Baseline vs Peak) は allocator ノイズと同程度 (0.3-0.8MB) で、load induced growth は事実上検出不可。1 session あたり ~80-140 KB は極めて軽量。

### Q3: スレッド数増分

Baseline (idle scenario), Peak (loaded scenario)、Δ は sampler thread 分。0-session baseline は Phase 1 の 5 threads を参照。

| N | Baseline (idle) | Peak (loaded) | Δ (sampler 分) | Δ vs 0-session | Δ/session |
|---|---|---|---|---|---|
| 5 | 9 | 10 | +1 | +4〜+5 | 1.0 (=N reader threads) |
| 10 | 14 | 15 | +1 | +9〜+10 | 1.0 |
| 15 | 19 | 20 | +1 | +14〜+15 | 1.0 |

**特記:** 完全に 1 reader thread / session。sampler thread は +1 のみ。Phase 1 と同じ挙動。

### Q4: handle count 増分

Baseline (idle), Peak (loaded), Δ vs Baseline は sampler + toolhelp snapshot handle。0-session baseline は Phase 1 の 71 handles を参照。

| N | Baseline (idle) | Peak (loaded) | Δ vs Baseline | Δ vs 0-session | Δ/session vs 0-session |
|---|---|---|---|---|---|
| 5 | 113 | 115 | +2 | +42 | ~8.4 |
| 10 | 137 | 139 | +2 | +66 | ~6.6 |
| 15 | 167 | 169 | +2 | +96 | ~6.4 |

**特記:** ~6.5-8 handles/session、Windows 1 プロセス上限 (~16k) に対して十分低い (N=1000 まで理論上可)。N=5 だけ /session がやや高いのは startup 直後 handle が完全開放されていない可能性 (Phase 1 でも同傾向)。

### Q5: burst 読み込みレイテンシ (`--scenario burst`)

`Pty::read()` 呼び出しの wall time (release build)。全セッションの `read_latencies_us` を per-session に集計、bench summary 表の値。

| N | p50 (us) | p95 (us) | p99 (us) |
|---|---|---|---|
| 5 | 0-1 | 0-1 | 1-2 |
| 10 | 0-1 | 0-1 | 1-2 |

**特記:** 全 percentile が ≤ 2us、burst 下でも極めて安定。mpsc `try_recv` の応答時間は事実上 constant。normal / burst で latency 差が見えないほど mpsc channel に余裕あり。

### Q6: runaway セッションの影響 (`--scenario runaway`, N=5)

| セッション | bytes | lines | p50 (us) | p99 (us) | alive |
|---|---|---|---|---|---|
| session-00 (runaway) | 538,724 | 59,837 | 1 | 2 | true |
| session-01 (normal) | 19,542 | 1,859 | 0 | 1 | true |
| session-02 (normal) | 19,498 | 1,855 | 0 | 1 | true |
| session-03 (normal) | 19,520 | 1,857 | 0 | 1 | true |
| session-04 (normal) | 19,509 | 1,856 | 0 | 1 | true |

Runaway 計測は Q5 p95 追加より前の run なので p95 列なし。burst と normal で p95 が p99 と同じ 1us だった点から、runaway 下でも p95 は 1us と推定。

**control (normal N=5) と比較したときの平均スループット劣化率:**
- control (normal N=5) の 4 sessions 平均 lines/session = (1860+1860+1863+1867)/4 = 1862.5
- runaway N=5 の normal 4 sessions 平均 lines/session = (1859+1855+1857+1856)/4 = 1856.75
- **Δ = -0.31%** (実質ゼロ)

**判定:** runaway (60k lines/30s ≈ 2000 lines/s) が並走中でも他 4 normal sessions は control と統計誤差内で完走。**starvation なし** (Phase 1 と同じ結論)。

### Q7: spawn / teardown 所要時間

| N | Spawn (s) | Teardown (s) | 備考 |
|---|---|---|---|
| 5 | 0.041-0.052 | 0.000 | drop() は fire-and-forget kill |
| 10 | 0.098-0.104 | 0.000 | |
| 15 | 0.173-0.222 | 0.000 | |

**特記:** spawn 時間は N に対して概ね線形 (10ms/session)。teardown が全 0.000s なのは、`WindowsPty::drop` が child process の kill を非同期で発火するだけで待たないため (production の意図的な挙動)。

### Q8: 系統的な "threads -3 late" 現象の正体 (Task 9 で回答)

**方法:** Task 9 で `snapshot_thread_ids()` (Toolhelp32 の Thread32Enum で自プロセスの thread ID を列挙) を追加。`spawn_sessions` の直前 (`pre_spawn_ids`) と baseline sampling 直後 (`baseline.live_thread_ids`) の差分を取り、post - pre = **reader thread**、intersection = **runtime thread** として label 化。各 1Hz sample の `live_thread_ids` を CSV に列追加、dip サンプルの ID セットと比較して消えた thread の identity を特定。

**捕獲:** `task9_burst_n05.csv` にて ts=29851ms で tc=10→7 の -3 dip を捕獲 (dip 発生条件: script 完了直前 @ ~29-30s)。

- **Pre-spawn runtime IDs (4):** `[16412, 28796, 9604, 6292]`
- **Reader IDs (5) (post-spawn additions):** `[304, 36908, 36900, 38340, 38144]`
- **Sampler thread ID:** `11524` (bench 自身が spawn したもの、baseline sample 直後から constant に存在)
- **Baseline / peak thread_count:** 4 runtime + 5 reader + 1 sampler = 10 (一致)
- **Dip @ ts=29851 の live_thread_ids (7):** `[16412, 36908, 36900, 38144, 38340, 304, 11524]`
- **消えた 3 threads:** `28796`, `9604`, `6292` — **全て pre-spawn runtime thread**
- **残存 threads:** `16412` (runtime、main と推定) + reader 5 個全部 + sampler

**結論 (Q8):**
- 「-3 late dip」の正体は **Rust std / portable-pty / OS が抱える runtime worker thread の 3 本が pump 終了近辺で idle-out する** 現象
- **reader thread (noriba-pty::spawn_with_wake の loop) は 1 本も exit していない** → production コードに bug なし
- 全 session `alive=true` のまま (Q6 でも確認済み) → PTY 機能は完全に維持されている
- 影響評価: **無害**。noriba-pty 側の対策不要
- 未解明の細部: 消えた 3 IDs のうちどれが Rust std runtime か、portable-pty 内部か、OS scheduler か、は `SetThreadDescription` / `NtQuery` を叩かないと分からない。v0.3.0 の実装に影響しないので Q8 close で問題なし

**判定:** ✅ **runtime thread の無害な idle-out**、production 修正 task 不要、Q8 close。Phase 1 で「継続的 -3」だったのが Phase 2 で「1 sample dip のみ」に見えたのは、sampler thread の 1Hz 頻度で「exit の瞬間 → 次 sample 前に新 worker が別 ID で立ち上がり」を捕えるか否かのタイミングの違い (今回の捕獲では次 sample が来る前に pump が終了したため -3 が「最後の値」として残っただけ)。

### 判断

以下のいずれかに ✅ を付ける:

- [x] **✅ 現行 PTY 基盤で N=10 は安定運用可** → v0.3.0 では PTY 層は現状据え置き、UI 側の PoC-A/C に集中
- [ ] ⚠️ 一部懸念あり
- [ ] ❌ N=10 で明確な破綻

**判定根拠:**
1. **Q1**: N=5/10/15 で 100% spawn 成功、失敗ゼロ (9 scenarios 全て)
2. **Q2**: 1 session あたり WS 増分 ~80-140 KB、Windows の 1 プロセス実用限界 (~2GB) に対して余裕たっぷり
3. **Q3**: 完璧に 1 reader thread/session、runtime thread は N と無関係に固定 4 本
4. **Q4**: ~6.5/session handle、上限 (~16k) の 0.04% 消費 (N=15 で 96 handles)
5. **Q5**: burst 下でも p99 ≤ 2us、mpsc channel が満負荷でもボトルネック化しない
6. **Q6**: runaway 並走時の他セッション劣化 0.31% = 実質ゼロ、round-robin scheduling が正常
7. **Q7**: spawn 10ms/session, teardown 即完 — v0.3.0 の UI 側は spawn を async に持ち込む必要なし

v0.3.0 (5-10 sessions multi-terminal workspace) の想定に対して現行 `noriba-pty` は十分な性能。PTY 層の再設計は不要、UI 側 PoC (PoC-A framework 選定 / PoC-C thumbnail 描画) に注力してよい。

### 発見された副次的知見 (自由記述)

**1. Phase 1 の「threads -3 late」現象が Phase 2 で軽度に再現 (Task 9 の trigger 満たす):**
6 loaded scenarios のうち 4 で 1 sample だけ thread_count が -3 dip (常に 29.5-30.0s @ pump 終了直前):

| scenario | dip 発生時刻 | 変化 |
|---|---|---|
| burst_n05 | ts_ms=29,680 | 10 → 7 |
| burst_n10 | ts_ms=29,992 | 15 → 12 |
| normal_n15 | ts_ms=29,502 | 20 → 17 |
| runaway_n05 | ts_ms=29,497 | 10 → 7 |
| normal_n05 / normal_n10 | 出現せず | — |

タイミング的に「PowerShell script (`1..3000 | ...` or `1..30000 | ...`) が完了 → PowerShell 内部の runtime thread が cleanup」と解釈できる。session ID を追跡していないので特定は Task 9 の per-thread ID snapshot に委ねる。Phase 1 は「-3 して継続」だったが Phase 2 は「-3 dip 1 sample のみ」で違うので、Task 9 で正体特定の価値は依然としてある。

**2. `Pty::read` の release build latency は debug build の 1/10 以下:**
debug (Task 4 動作確認時) は p50=0-3us, p99=2-10us、release は p50=0-1us, p99=1-2us。production では常に release で回るので実運用は超快適。

**3. Working set の allocator ノイズ (N=5 idle が N=10 idle より高いなど):**
複数 run で N=5:5.9MB, N=10:5.6MB, N=15:5.8MB という「昇順にならない」現象。0.3MB 程度の Rust allocator (`jemalloc` ではなく system malloc) の未使用ヒープ保持が原因と推測。実害なし、bench の測定分解能の限界。

**4. spawn wall time が N に線形 (10ms/session):**
N=15 でも 0.222s 以内。v0.3.0 で「10 tabs 同時 spawn」しても 100ms 以下、UX 上の待ちなし。ただし現実装は sequential spawn (`for idx in 0..n { spawn }`)、UI 側で spawn を並列化すればさらに縮む可能性あり (優先度低)。

**5. Production 側で気になった点なし:**
- `WindowsPty::read` の `try_recv` は non-blocking で完全に well-designed
- `WindowsPty::drop` の fire-and-forget kill は意図通り、teardown で待つロジック要らず
- `spawn_with_wake` の reader thread は 1 セッション 1 本のシンプル実装、thread pool や async 化の必要性は現時点で無し

**6. v0.3.0 spec に反映すべき制約:**
- N=15 まで安定確認済み、v0.3.0 の spec 上限は N=10 が現実的、N=15 は「余裕 margin」として文書化
- Runaway 保護は PTY 層で不要 (Q6 で実証)、UI 側で「runaway detection UI」の実装優先度は低〜中に留めてよい

**7. bench 実装中に発見した plan と実装のギャップ (Task 8 中に修正):**
- Findings Q5 は p50/p95/p99 を求めるが Task 6 の `print_summary` は p50/p99 のみ → Task 8 中に p95 を追加 commit (`feat(bench): add p95 column to per-session summary`)
- runaway (Task 8 で最初に実行済み) は p95 未計測、burst 2 本を再実行して p95 補完

---

## 実行コマンド一覧 (Task 8 で使う)

各シナリオごとの実行コマンドを scratchpad に CSV を残しつつ回す (`$sc` は Task 8 実施時のセッション scratchpad を指す):

```powershell
$sc = "$env:TEMP\claude\C--Users-yoichiro-projects-noriba\<session-id>\scratchpad"

# Q1 / Q2 / Q3 / Q4: N を振って normal scenario で 30 秒
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 5  --scenario normal --duration-secs 30 --csv "$sc\normal_n05.csv"
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 10 --scenario normal --duration-secs 30 --csv "$sc\normal_n10.csv"
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 15 --scenario normal --duration-secs 30 --csv "$sc\normal_n15.csv"

# Q5: burst で latency 確認
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 5  --scenario burst --duration-secs 30 --csv "$sc\burst_n05.csv"
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 10 --scenario burst --duration-secs 30 --csv "$sc\burst_n10.csv"

# Q6: runaway 挙動確認 (N=5 で 1 個が while true)
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 5 --scenario runaway --duration-secs 30 --csv "$sc\runaway_n05.csv"

# Q2/Q3/Q4 baseline (idle) — N セッションを spawn して idle のまま計測
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 5  --scenario idle --duration-secs 15 --csv "$sc\idle_n05.csv"
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 10 --scenario idle --duration-secs 15 --csv "$sc\idle_n10.csv"
cargo run -p noriba-pty --example bench_multi_conpty --release -- --sessions 15 --scenario idle --duration-secs 15 --csv "$sc\idle_n15.csv"
```

`--release` を付ける理由: debug ビルドだと read loop 自体のオーバーヘッドが支配的になり、PTY 層の真の性能が測れなくなるため。

