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
    /// rustc version embedded by build.rs
    pub rust_toolchain: String,
    /// Trigger (Rust panic / SEH exception / POSIX signal)
    pub trigger: TriggerKind,
    /// System environment (collected unconditionally)
    pub system_env: SystemEnv,
    /// App state (opt-in; None when disabled)
    pub state_snapshot: Option<StateSnapshot>,
    /// Paired .dmp filename (Some on success, None on failure)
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
        fault_address: Option<u64>,     // target address for access violations
        instruction_pointer: u64,       // RIP register value
        backtrace: Vec<BacktraceFrame>, // usually empty inside SEH
    },
    /// v0.5.0-mac.5a: a fatal POSIX signal (SIGSEGV / SIGBUS / SIGILL /
    /// SIGFPE / SIGABRT / SIGTRAP) caught by the unix signal handler. The
    /// handler writes this JSON by hand (no serde in a signal handler), so
    /// every field is always present; `backtrace` is always empty — the
    /// symbolicated stack lives in the OS crash report (`.ips`).
    Signal {
        signal: i32,                      // e.g. 11
        signal_name: String,              // "SIGSEGV"
        fault_address: Option<u64>,       // siginfo_t.si_addr (None for SIGABRT)
        instruction_pointer: Option<u64>, // ucontext pc (arm64 __ss.__pc)
        backtrace: Vec<BacktraceFrame>,   // always empty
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
    pub file: Option<String>,   // source file, if debug info is available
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
    /// opt-in: populated only when `include_pty_output` is true
    pub pty_output_tails: HashMap<String, Vec<String>>, // sid -> last 50 lines
    /// opt-in: populated only when `include_action_history` is true
    pub action_history: Vec<ActionEvent>, // last 100 entries
    pub workspace_summary: WorkspaceSummary,
    pub settings_summary: SettingsSummary,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SessionSnapshot {
    pub session_id: String, // string representation of TerminalId
    pub name: String,       // display_name (cwd basename / OSC 0-2 title)
    pub shell: String,      // e.g. "PowerShell 7" / "WSL (Ubuntu)"
    pub status: String,     // "Alive" / "Dead" / "Running" / "Idle"
    pub project_id: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ActionEvent {
    /// Positive offset (in milliseconds) from the ring buffer's `started_at`
    /// anchor. Guarantees monotonically increasing values across entries so
    /// consumers can reconstruct action order at crash time.
    pub timestamp_offset_ms: u64,
    pub kind: ActionKind,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActionKind {
    KeyDown { vk: u32 }, // no Unicode scalar included (privacy)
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
    pub cwd_hashes: Vec<String>, // paths hashed with SHA-256 (privacy)
    pub active_project: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SettingsSummary {
    pub font_family: String,
    pub font_size: f32,
    pub cursor_style: String,
    pub color_scheme: String,
    pub bell_style: String,
    // Never add secrets here - settings has none today, but this struct is an
    // explicit allowlist to keep it that way as fields are added later.
}
