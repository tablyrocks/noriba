use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CrashReport {
    /// Schema version. Bump on breaking changes; readers should reject
    /// unknown versions gracefully.
    pub schema_version: u32, // 1
    /// ISO8601 UTC, e.g. "2026-09-24T14:32:11.048Z"
    pub timestamp: String,
    /// env!("CARGO_PKG_VERSION")
    pub noriba_version: String,
    /// build.rs で埋め込まれた rustc バージョン
    pub rust_toolchain: String,
    /// トリガ (Rust panic / SEH exception)
    pub trigger: TriggerKind,
    /// システム環境 (無条件収集)
    pub system_env: SystemEnv,
    /// アプリ状態 (opt-in、無効時 None)
    pub state_snapshot: Option<StateSnapshot>,
    /// ペアの .dmp ファイル名 (成功時 Some、失敗時 None)
    pub minidump_filename: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TriggerKind {
    RustPanic {
        message: String,
        location: Option<PanicLocation>,
        backtrace: Vec<BacktraceFrame>,
    },
    SehException {
        exception_code: u32,            // e.g. 0xC0000005
        exception_name: String,         // "EXCEPTION_ACCESS_VIOLATION"
        fault_address: Option<u64>,     // AV の場合の対象アドレス
        instruction_pointer: u64,       // RIP レジスタ値
        backtrace: Vec<BacktraceFrame>, // SEH 内では通常空 Vec
    },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PanicLocation {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BacktraceFrame {
    pub index: u32,
    pub symbol: Option<String>, // demangled Rust symbol (best-effort)
    pub file: Option<String>,   // ソースファイル (debug info があれば)
    pub line: Option<u32>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SystemEnv {
    pub os_version: String,  // "Windows 11 Pro (Build 26200)"
    pub os_build: u32,       // 26200
    pub gpu_adapter: String, // DXGI adapter description
    pub physical_memory_bytes: u64,
    pub process_memory_bytes: u64,
    pub monitors: Vec<MonitorInfo>,
    pub primary_dpi: u32,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MonitorInfo {
    pub width_px: u32,
    pub height_px: u32,
    pub dpi: u32,
    pub position_x: i32,
    pub position_y: i32,
    pub is_primary: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct StateSnapshot {
    pub project_count: usize,
    pub session_count: usize,
    pub sessions: Vec<SessionSnapshot>,
    /// opt-in: `include_pty_output` true の時のみ populate
    pub pty_output_tails: HashMap<String, Vec<String>>, // sid → 直近 50 行
    /// opt-in: `include_action_history` true の時のみ populate
    pub action_history: Vec<ActionEvent>, // 直近 100 件
    pub workspace_summary: WorkspaceSummary,
    pub settings_summary: SettingsSummary,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionSnapshot {
    pub session_id: String, // TerminalId の string 表現
    pub name: String,       // display_name (cwd basename / OSC 0-2 title)
    pub shell: String,      // "PowerShell 7" / "WSL (Ubuntu)" 等
    pub status: String,     // "Alive" / "Dead" / "Running" / "Idle"
    pub project_id: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ActionEvent {
    /// クラッシュ時刻からの負のオフセット (ms)。ring buffer 開始時刻起点で
    /// 相対的な順序を保証。
    pub timestamp_offset_ms: u64,
    pub kind: ActionKind,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActionKind {
    KeyDown { vk: u32 }, // Unicode scalar は含めない (privacy)
    Click { widget_id: String },
    ModalOpen { modal_kind: String },
    ModalClose,
    TerminalSwitch { tid: String },
    ProjectSwitch { pid: String },
    Dispatch { action_variant: String },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct WorkspaceSummary {
    pub project_names: Vec<String>,
    pub cwd_hashes: Vec<String>, // path を SHA-256 で hash (privacy)
    pub active_project: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SettingsSummary {
    pub font_family: String,
    pub font_size: f32,
    pub cursor_style: String,
    pub color_scheme: String,
    pub bell_style: String,
    // secrets は絶対含めない (現状 settings に secret フィールドはないが将来追加防止用の allowlist 方式)
}
