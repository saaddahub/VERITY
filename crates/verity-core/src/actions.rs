//! What reversible actions need from Windows (docs/05-actions.md), and the
//! journal they are recorded in. `verity-sys` implements [`ActionSys`];
//! `verity-store` implements [`JournalStore`]; tests use fakes.

use serde::{Deserialize, Serialize};

use crate::OsError;

/// A process identity: its pid plus its creation time (FILETIME). A bare pid
/// can be reused by another process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProcKey {
    pub pid: u32,
    pub created: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcInfo {
    pub key: ProcKey,
    pub parent: u32,
    /// Windows session; 0 holds services and system processes.
    pub session: u32,
    /// File name only, like `chrome.exe`.
    pub name: String,
}

/// EcoQoS as Windows reports it: the bits the process asked to control, and
/// their values (`PROCESS_POWER_THROTTLING_STATE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Throttle {
    pub control: u32,
    pub state: u32,
}

/// `PROCESS_POWER_THROTTLING_EXECUTION_SPEED`.
pub const EXECUTION_SPEED: u32 = 1;

/// Priority classes (`SetPriorityClass`). Verity sets only the first four;
/// High and Realtime are on the never-do list (docs/09-safety.md).
pub const IDLE_PRIORITY: u32 = 0x40;
pub const BELOW_NORMAL_PRIORITY: u32 = 0x4000;
pub const NORMAL_PRIORITY: u32 = 0x20;
pub const ABOVE_NORMAL_PRIORITY: u32 = 0x8000;

/// The priority classes Verity may set.
pub fn settable_priority(class: u32) -> bool {
    matches!(
        class,
        IDLE_PRIORITY | BELOW_NORMAL_PRIORITY | NORMAL_PRIORITY | ABOVE_NORMAL_PRIORITY
    )
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProcError {
    #[error("the process has exited")]
    Gone,
    /// Protected processes and other users' processes; a normal result.
    #[error("Windows refused access to the process")]
    Denied,
    #[error(transparent)]
    Os(#[from] OsError),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum RegValue {
    Dword(u32),
    Str(String),
    Binary(Vec<u8>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    pub bits: u32,
    pub hz: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartupPlace {
    /// `HKCU\...\CurrentVersion\Run`.
    Run,
    /// The user's Startup folder.
    StartupFolder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartupItem {
    pub name: String,
    pub place: StartupPlace,
    pub enabled: bool,
}

/// Physical memory, in bytes. Windows counts the standby cache inside
/// `available`; free memory is `available - standby`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryLists {
    pub total: u64,
    pub available: u64,
    pub standby: u64,
}

/// Verity's own power plan for game sessions (`power.session_scheme`): a
/// fixed GUID so crash recovery and the uninstaller find it.
pub const SESSION_SCHEME: &str = "5f7e1c2a-9b3d-4e6f-8a1b-0c2d3e4f5a6b";
/// Processor power settings (subgroup `SUB_PROCESSOR`), verified with
/// `powercfg /qh` on Windows 11 build 26300.
pub const PROC_MIN_STATE: &str = "893dee8e-2bef-41e0-89c6-b55d0929964c";
pub const PROC_EPP: &str = "36687f9e-e3a5-4dbf-b1dc-15eb381c6863";
pub const PROC_BOOST_MODE: &str = "be337238-0d82-4146-a960-4f3749d470c7";
pub const PROC_MIN_CORES: &str = "0cc5b647-c1df-4637-891a-dec35c318583";

/// The Windows calls actions make. The service uses the process and power
/// parts; the user agent uses the registry (current user only) and display parts.
pub trait ActionSys: Send + Sync {
    fn processes(&self) -> Result<Vec<ProcInfo>, OsError>;
    fn throttling(&self, p: ProcKey) -> Result<Throttle, ProcError>;
    fn set_throttling(&self, p: ProcKey, t: Throttle) -> Result<(), ProcError>;
    fn default_cpu_sets(&self, p: ProcKey) -> Result<Vec<u32>, ProcError>;
    /// An empty list clears the process's default CPU sets.
    fn set_default_cpu_sets(&self, p: ProcKey, sets: &[u32]) -> Result<(), ProcError>;
    /// Base priority (8 normal, 10 above normal, ...) from the system-wide
    /// process snapshot, which opens no process: how a game's priority is
    /// read (docs/09-safety.md §2).
    fn base_priority(&self, p: ProcKey) -> Result<i32, ProcError>;
    /// The priority class (`GetPriorityClass`).
    fn priority_class(&self, p: ProcKey) -> Result<u32, ProcError>;
    /// Refuses any class but the four [`settable_priority`] ones.
    fn set_priority_class(&self, p: ProcKey, class: u32) -> Result<(), ProcError>;
    /// Memory priority, `MEMORY_PRIORITY_VERY_LOW` (1) to `_NORMAL` (5).
    fn memory_priority(&self, p: ProcKey) -> Result<u32, ProcError>;
    fn set_memory_priority(&self, p: ProcKey, priority: u32) -> Result<(), ProcError>;
    /// CPU set ids of the efficiency cores: those with the lowest efficiency
    /// class. None when every core has the same class (not a hybrid CPU).
    fn efficiency_cpu_sets(&self) -> Result<Option<Vec<u32>>, OsError>;

    /// None when Windows does not know the power source.
    fn on_ac(&self) -> Result<Option<bool>, OsError>;
    /// The power mode overlay GUID in force while plugged in, lowercase. None
    /// when this Windows has no power-mode API.
    fn power_overlay(&self) -> Result<Option<String>, OsError>;
    fn set_power_overlay(&self, guid: &str) -> Result<(), OsError>;
    /// Hardware-accelerated GPU scheduling now: None when no graphics
    /// adapter supports it, else whether a supporting adapter has it on.
    fn hags(&self) -> Result<Option<bool>, OsError>;
    /// The active power plan's GUID, lowercase.
    fn active_scheme(&self) -> Result<String, OsError>;
    fn set_active_scheme(&self, guid: &str) -> Result<(), OsError>;
    /// A processor setting's plugged-in value in `scheme`; None when absent.
    fn scheme_value(&self, scheme: &str, setting: &str) -> Result<Option<u32>, OsError>;
    /// Copies plan `from` as [`SESSION_SCHEME`] (replacing an old copy) and
    /// sets these processor settings' plugged-in values; battery values stay.
    fn make_session_scheme(&self, from: &str, values: &[(&str, u32)]) -> Result<(), OsError>;
    /// Removes [`SESSION_SCHEME`]; succeeds when it does not exist.
    fn delete_session_scheme(&self) -> Result<(), OsError>;

    /// Values under `HKEY_CURRENT_USER\<key>`.
    fn reg_get(&self, key: &str, name: &str) -> Result<Option<RegValue>, OsError>;
    fn reg_set(&self, key: &str, name: &str, v: &RegValue) -> Result<(), OsError>;
    /// Deleting a value that does not exist succeeds.
    fn reg_delete(&self, key: &str, name: &str) -> Result<(), OsError>;
    /// The current user's startup programs and whether each is enabled.
    fn startup_items(&self) -> Result<Vec<StartupItem>, OsError>;

    /// Device name of the primary display, like `\\.\DISPLAY1`.
    fn primary_display(&self) -> Result<String, OsError>;
    fn display_mode(&self, device: &str) -> Result<DisplayMode, OsError>;
    fn display_modes(&self, device: &str) -> Result<Vec<DisplayMode>, OsError>;
    /// Tests the mode first, then applies it and saves it for the user.
    fn set_display_hz(&self, device: &str, hz: u32) -> Result<(), OsError>;

    /// Whether a service is running (or starting); None when it is not
    /// installed. Callers pass only names from a compiled-in allowlist.
    fn service_running(&self, name: &str) -> Result<Option<bool>, OsError>;
    /// Stops or starts a service and waits until it gets there. Its start
    /// type is never touched.
    fn set_service_running(&self, name: &str, run: bool) -> Result<(), OsError>;

    fn memory_lists(&self) -> Result<MemoryLists, OsError>;
    /// Clears the standby list once. False when this Windows cannot.
    fn purge_standby(&self) -> Result<bool, OsError>;

    /// An exe's `CpuPriorityClass` under Image File Execution Options.
    fn ifeo_priority(&self, exe: &str) -> Result<Option<u32>, OsError>;
    /// Sets or (None) removes it; the exe name must be a bare file name.
    fn set_ifeo_priority(&self, exe: &str, class: Option<u32>) -> Result<(), OsError>;

    /// Values under `HKEY_LOCAL_MACHINE\<key>`. Only keys on verity-sys's
    /// compiled-in allowlist are touched; any other key is refused.
    fn machine_reg_get(&self, key: &str, name: &str) -> Result<Option<RegValue>, OsError>;
    fn machine_reg_set(&self, key: &str, name: &str, v: &RegValue) -> Result<(), OsError>;
    fn machine_reg_delete(&self, key: &str, name: &str) -> Result<(), OsError>;

    /// The policy-based QoS policy `name` in the persistent (`localhost`) store.
    fn qos_policy(&self, name: &str) -> Result<Option<QosPolicy>, OsError>;
    /// Creates the policy or, with None, removes it.
    fn set_qos_policy(&self, name: &str, p: Option<&QosPolicy>) -> Result<(), OsError>;
    /// The program blocked by Windows Firewall rules `<name> (in)` and
    /// `<name> (out)`; None unless both exist.
    fn fw_block(&self, name: &str) -> Result<Option<String>, OsError>;
    /// Adds both block rules for `app` (a full path) or, with None, removes them.
    fn set_fw_block(&self, name: &str, app: Option<&str>) -> Result<(), OsError>;
    /// Full path of a running program with this file name, found without
    /// opening any process. None when none is running.
    fn exe_path(&self, exe: &str) -> Result<Option<String>, OsError>;
}

/// Delivery Optimization policy key (`net.do_background_limit`).
pub const DO_POLICY_KEY: &str = r"SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization";
/// Where "Do not use NLA" lives (`net.qos_nla`, Microsoft KB 2733528).
pub const TCPIP_QOS_KEY: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip\QoS";
/// The only `HKEY_LOCAL_MACHINE` keys `machine_reg_*` may touch.
/// Hardware-accelerated GPU scheduling (`gpu.hags_toggle`), value `HwSchMode`.
pub const GRAPHICS_DRIVERS_KEY: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
pub const MACHINE_KEYS: [&str; 3] = [DO_POLICY_KEY, TCPIP_QOS_KEY, GRAPHICS_DRIVERS_KEY];

/// One QoS policy matching an app by its file name (outbound traffic only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QosPolicy {
    /// File name like `app.exe`.
    pub app: String,
    /// DSCP value 0..=63 set on the app's outbound packets.
    pub dscp: Option<u8>,
    /// Upload limit in bits per second.
    pub throttle_bps: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Session,
    Persistent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Executor {
    Service,
    Agent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalState {
    Pending,
    Applied,
    Reverted,
    RevertFailed,
    Superseded,
}

impl JournalState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Applied => "applied",
            Self::Reverted => "reverted",
            Self::RevertFailed => "revert_failed",
            Self::Superseded => "superseded",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "pending" => Self::Pending,
            "applied" => Self::Applied,
            "reverted" => Self::Reverted,
            "revert_failed" => Self::RevertFailed,
            "superseded" => Self::Superseded,
            _ => return None,
        })
    }

    /// Still in effect, or possibly in effect (a crash between the journal
    /// write and the change).
    pub fn open(self) -> bool {
        matches!(self, Self::Pending | Self::Applied)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewJournalRow {
    /// Groups the rows of one session or one user request.
    pub txn_id: String,
    pub action_id: String,
    pub scope: Scope,
    pub executor: Executor,
    pub params: serde_json::Value,
    pub snapshot: serde_json::Value,
    /// The user an agent row belongs to (their SID); empty for service rows.
    pub owner: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalRow {
    pub id: i64,
    #[serde(flatten)]
    pub row: NewJournalRow,
    pub state: JournalState,
    pub created_utc: String,
    pub applied_utc: Option<String>,
    pub reverted_utc: Option<String>,
    pub error: Option<String>,
}

/// Which rows to list.
#[derive(Debug, Clone, Default)]
pub struct JournalFilter<'a> {
    pub txn_id: Option<&'a str>,
    pub scope: Option<Scope>,
    pub executor: Option<Executor>,
    pub owner: Option<&'a str>,
    pub open_only: bool,
}

/// Durable storage for journal rows. Every write is committed before it returns.
pub trait JournalStore {
    fn journal_insert(&self, row: &NewJournalRow) -> Result<i64, String>;
    fn journal_set_state(
        &self,
        id: i64,
        state: JournalState,
        error: Option<&str>,
    ) -> Result<(), String>;
    fn journal_get(&self, id: i64) -> Result<Option<JournalRow>, String>;
    /// Rows in the order they were written.
    fn journal_list(&self, filter: &JournalFilter) -> Result<Vec<JournalRow>, String>;
}
