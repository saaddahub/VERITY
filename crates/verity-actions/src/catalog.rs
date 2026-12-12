//! The action catalog (docs/05-actions.md). Only these run; a client can name
//! an id and parameters, never a mechanism.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use verity_core::actions::{
    ActionSys, Executor, ProcKey, RegValue, Scope, StartupPlace, Throttle, EXECUTION_SPEED,
    GRAPHICS_DRIVERS_KEY, PROC_BOOST_MODE, PROC_EPP, PROC_MIN_CORES, PROC_MIN_STATE,
    SESSION_SCHEME,
};

use crate::{params, snapshot_of, Action, ActionError, ActionInfo, Risk};

/// Session actions in the order a session applies them.
pub const SESSION_ORDER: [&str; 8] = [
    "power.session_scheme",
    "power.session_overlay",
    "services.session_pause",
    "memory.standby_purge",
    "net.do_background_limit",
    "sched.background_ecoqos",
    "sched.background_cpusets",
    "sched.game_priority",
];

pub fn all() -> [&'static dyn Action; 20] {
    [
        &SessionScheme,
        &PowerOverlay,
        &ServicePause,
        &StandbyPurge,
        &EcoQos,
        &CpuSets,
        &GamePriority,
        &GpuPreference,
        &MaxRefresh,
        &GameMode,
        &DxGlobal,
        &StartupDisable,
        &HagsToggle,
        &IfeoPriority,
        &crate::rules::RuleApply,
        &crate::net::AppDscp,
        &crate::net::AppUploadLimit,
        &crate::net::AppBlock,
        &crate::net::DoBackgroundLimit,
        &crate::net::QosNla,
    ]
}

pub fn find(id: &str) -> Option<&'static dyn Action> {
    all().into_iter().find(|a| a.info().id == id)
}

pub(crate) fn na(why: impl Into<String>) -> ActionError {
    ActionError::NotApplicable(why.into())
}

/* ---------------- power.session_overlay ---------------- */

pub const BEST_PERFORMANCE: &str = "ded574b5-45a0-4f42-8737-46345c09c238";

/// The Windows name of a power mode overlay GUID.
pub fn overlay_name(g: &str) -> String {
    match g {
        BEST_PERFORMANCE => "Best performance".into(),
        "00000000-0000-0000-0000-000000000000" => "Balanced".into(),
        "961cc777-2547-4f9d-8174-7d86181b8a7a" => "Best power efficiency".into(),
        other => format!("custom mode {other}"),
    }
}

pub struct PowerOverlay;

static POWER_OVERLAY: ActionInfo = ActionInfo {
    id: "power.session_overlay",
    title: "Best performance power mode while you play",
    scope: Scope::Session,
    executor: Executor::Service,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: true,
    what: "Sets the Windows power mode to Best performance for the session, only while plugged in.",
    why: "Lets the CPU boost sooner and stay boosted.",
    downside: "More heat and fan noise during the session.",
    undo: "Your power mode is put back when the game closes.",
};

#[derive(Serialize, Deserialize)]
struct OverlaySnap {
    overlay: String,
}

fn plugged_in(sys: &dyn ActionSys) -> Result<bool, ActionError> {
    Ok(sys.on_ac()? == Some(true))
}

impl Action for PowerOverlay {
    fn info(&self) -> &'static ActionInfo {
        &POWER_OVERLAY
    }
    fn plan(&self, sys: &dyn ActionSys, _: &Value) -> Result<String, ActionError> {
        if !plugged_in(sys)? {
            return Err(na(
                "on battery: Verity never changes battery power settings",
            ));
        }
        let Some(cur) = sys.power_overlay()? else {
            return Err(na("this version of Windows has no power mode setting"));
        };
        if cur == BEST_PERFORMANCE {
            return Err(na("the power mode is already Best performance"));
        }
        Ok(format!(
            "Power mode (plugged in): {} -> Best performance",
            overlay_name(&cur)
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        let overlay = sys
            .power_overlay()?
            .ok_or_else(|| na("this version of Windows has no power mode setting"))?;
        Ok(json!(OverlaySnap { overlay }))
    }
    fn apply(&self, sys: &dyn ActionSys, _: &Value) -> Result<(), ActionError> {
        Ok(sys.set_power_overlay(BEST_PERFORMANCE)?)
    }
    fn applied(&self, sys: &dyn ActionSys, _: &Value) -> Result<bool, ActionError> {
        // On battery Windows reports the battery mode, which says nothing about
        // the plugged-in one Verity changed.
        if !plugged_in(sys)? {
            return Err(deferred());
        }
        Ok(sys.power_overlay()?.as_deref() == Some(BEST_PERFORMANCE))
    }
    fn revert(&self, sys: &dyn ActionSys, _: &Value, snap: &Value) -> Result<(), ActionError> {
        if !plugged_in(sys)? {
            return Err(deferred());
        }
        let s: OverlaySnap = snapshot_of(snap)?;
        Ok(sys.set_power_overlay(&s.overlay)?)
    }
}

/* ---------------- power.session_scheme ---------------- */

/// Plugged-in processor values of the session plan: full minimum speed, the
/// energy preference at performance, aggressive boost, every core awake.
const SESSION_VALUES: [(&str, u32, &str); 4] = [
    (PROC_MIN_STATE, 100, "Minimum processor speed"),
    (PROC_EPP, 0, "Energy preference (0 = performance)"),
    (PROC_BOOST_MODE, 2, "Boost mode (2 = aggressive)"),
    (PROC_MIN_CORES, 100, "Cores kept awake"),
];

pub struct SessionScheme;

static SESSION_SCHEME_INFO: ActionInfo = ActionInfo {
    id: "power.session_scheme",
    title: "Full-speed power plan while you play",
    scope: Scope::Session,
    executor: Executor::Service,
    risk: Risk::Medium,
    needs_reboot: false,
    default_enabled: false,
    what: "Switches to a copy of your power plan, named \"Verity game session\", in which the processor runs at full speed, boosts aggressively and keeps every core awake while plugged in.",
    why: "The processor does not slow down between busy moments, so frame times stay steadier.",
    downside: "More heat, fan noise and power use while you play. Battery settings are not changed. Test it in the Lab first.",
    undo: "Your own power plan comes back when the game closes, and the copy is deleted.",
};

#[derive(Serialize, Deserialize)]
struct SchemeSnap {
    scheme: String,
}

impl Action for SessionScheme {
    fn info(&self) -> &'static ActionInfo {
        &SESSION_SCHEME_INFO
    }
    fn plan(&self, sys: &dyn ActionSys, _: &Value) -> Result<String, ActionError> {
        let cur = sys.active_scheme()?;
        if cur == SESSION_SCHEME {
            return Err(na("the Verity game session plan is already active"));
        }
        let mut changes = Vec::new();
        for (k, v, name) in SESSION_VALUES {
            let now = sys.scheme_value(&cur, k)?;
            if now != Some(v) {
                let was = now.map_or("not set".into(), |n| n.to_string());
                changes.push(format!("{name}: {was} -> {v}"));
            }
        }
        if changes.is_empty() {
            return Err(na(
                "your power plan already runs the processor at full speed when plugged in",
            ));
        }
        Ok(format!(
            "Power plan {cur} -> copy \"Verity game session\" (plugged in only): {}",
            changes.join("; ")
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        Ok(json!(SchemeSnap {
            scheme: sys.active_scheme()?
        }))
    }
    fn apply(&self, sys: &dyn ActionSys, _: &Value) -> Result<(), ActionError> {
        let from = sys.active_scheme()?;
        let values: Vec<(&str, u32)> = SESSION_VALUES.iter().map(|(k, v, _)| (*k, *v)).collect();
        sys.make_session_scheme(&from, &values)?;
        Ok(sys.set_active_scheme(SESSION_SCHEME)?)
    }
    fn applied(&self, sys: &dyn ActionSys, _: &Value) -> Result<bool, ActionError> {
        Ok(sys.active_scheme()? == SESSION_SCHEME)
    }
    fn revert(&self, sys: &dyn ActionSys, _: &Value, snap: &Value) -> Result<(), ActionError> {
        let s: SchemeSnap = snapshot_of(snap)?;
        sys.set_active_scheme(&s.scheme)?;
        Ok(sys.delete_session_scheme()?)
    }
}

fn deferred() -> ActionError {
    ActionError::Deferred(
        "the power mode is put back once the PC is plugged in, so the battery setting is never touched"
            .into(),
    )
}

/* ---------------- services.session_pause ---------------- */

/// The only services Verity may stop (docs/05-actions.md, allowlist v1).
pub const PAUSABLE_SERVICES: [&str; 1] = ["WSearch"];

pub struct ServicePause;

static SERVICE_PAUSE: ActionInfo = ActionInfo {
    id: "services.session_pause",
    title: "Pause Windows Search indexing while you play",
    scope: Scope::Session,
    executor: Executor::Service,
    risk: Risk::Medium,
    needs_reboot: false,
    default_enabled: false,
    what: "Stops the Windows Search indexer for the session and starts it again afterwards. Its startup setting is never changed.",
    why: "Indexing reads the disk and uses the CPU in bursts, which can show up as stutter.",
    downside: "Search in Start and File Explorer may miss files changed during the session until the indexer catches up.",
    undo: "The indexer starts again when the game closes.",
};

#[derive(Serialize, Deserialize)]
struct ServicesSnap {
    /// Allowlisted services that were running before the session.
    running: Vec<String>,
}

fn running_services(sys: &dyn ActionSys) -> Result<Vec<String>, ActionError> {
    let mut out = Vec::new();
    for name in PAUSABLE_SERVICES {
        if sys.service_running(name)? == Some(true) {
            out.push(name.to_string());
        }
    }
    Ok(out)
}

impl Action for ServicePause {
    fn info(&self) -> &'static ActionInfo {
        &SERVICE_PAUSE
    }
    fn plan(&self, sys: &dyn ActionSys, _: &Value) -> Result<String, ActionError> {
        let running = running_services(sys)?;
        if running.is_empty() {
            return Err(na("Windows Search indexing is not running"));
        }
        Ok(format!(
            "Stop service {} for the session (start type unchanged)",
            running.join(", ")
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        Ok(json!(ServicesSnap {
            running: running_services(sys)?
        }))
    }
    fn apply(&self, sys: &dyn ActionSys, _: &Value) -> Result<(), ActionError> {
        for name in running_services(sys)? {
            sys.set_service_running(&name, false)?;
        }
        Ok(())
    }
    fn applied(&self, sys: &dyn ActionSys, _: &Value) -> Result<bool, ActionError> {
        for name in PAUSABLE_SERVICES {
            if sys.service_running(name)? == Some(true) {
                return Ok(false);
            }
        }
        Ok(true)
    }
    fn revert(&self, sys: &dyn ActionSys, _: &Value, snap: &Value) -> Result<(), ActionError> {
        let s: ServicesSnap = snapshot_of(snap)?;
        for name in s.running {
            // Only allowlisted names, whatever the stored snapshot says.
            if PAUSABLE_SERVICES.contains(&name.as_str()) {
                sys.set_service_running(&name, true)?;
            }
        }
        Ok(())
    }
}

/* ---------------- memory.standby_purge ---------------- */

/// Gate: free memory (available minus standby) under this share of RAM...
const PURGE_FREE_BELOW: f64 = 0.15;
/// ...while the standby cache holds more than this share.
const PURGE_STANDBY_ABOVE: f64 = 0.25;

pub struct StandbyPurge;

static STANDBY_PURGE: ActionInfo = ActionInfo {
    id: "memory.standby_purge",
    title: "Clear the standby memory cache once at game start, when memory is short",
    scope: Scope::Session,
    executor: Executor::Service,
    risk: Risk::Medium,
    needs_reboot: false,
    default_enabled: false,
    what: "When a game starts and free memory is low because the standby cache holds most of it, clears that cache once.",
    why: "Gives the game free memory straight away instead of waiting for Windows to repurpose cached pages.",
    downside: "Files and apps you used earlier load from disk again the first time, so the next minutes can be slower.",
    undo: "Nothing to put back: Windows refills the cache as files are read.",
};

fn gb(b: u64) -> f64 {
    b as f64 / f64::from(1u32 << 30)
}

impl Action for StandbyPurge {
    fn info(&self) -> &'static ActionInfo {
        &STANDBY_PURGE
    }
    fn plan(&self, sys: &dyn ActionSys, _: &Value) -> Result<String, ActionError> {
        let m = sys.memory_lists()?;
        if m.total == 0 {
            return Err(na("Windows reported no memory size"));
        }
        // Windows counts the standby cache inside available memory.
        let free = m.available.saturating_sub(m.standby);
        let (free_share, standby_share) = (
            free as f64 / m.total as f64,
            m.standby as f64 / m.total as f64,
        );
        if free_share >= PURGE_FREE_BELOW || standby_share <= PURGE_STANDBY_ABOVE {
            return Err(na(format!(
                "memory is not short: {:.0}% free and {:.0}% standby cache (clears only below {:.0}% free with over {:.0}% standby)",
                100.0 * free_share,
                100.0 * standby_share,
                100.0 * PURGE_FREE_BELOW,
                100.0 * PURGE_STANDBY_ABOVE
            )));
        }
        Ok(format!(
            "Clear the standby cache once: {:.1} GB of {:.1} GB (free now {:.1} GB); nothing to put back",
            gb(m.standby),
            gb(m.total),
            gb(free)
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        // For the record only: a cleared cache has nothing to restore.
        Ok(json!(sys.memory_lists()?))
    }
    fn apply(&self, sys: &dyn ActionSys, _: &Value) -> Result<(), ActionError> {
        if !sys.purge_standby()? {
            return Err(na("this version of Windows cannot clear the standby cache"));
        }
        Ok(())
    }
    fn applied(&self, _: &dyn ActionSys, _: &Value) -> Result<bool, ActionError> {
        // One-shot: it stays done, and there is no value anyone could drift.
        Ok(true)
    }
    fn revert(&self, _: &dyn ActionSys, _: &Value, _: &Value) -> Result<(), ActionError> {
        Ok(())
    }
}

/* ---------------- process-targeted: shared ---------------- */

/// A process, by identity. A client may send only the pid; `prepare` fills
/// in the rest from Windows.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcParams {
    pub pid: u32,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub name: String,
}

impl ProcParams {
    pub(crate) fn key(&self) -> ProcKey {
        ProcKey {
            pid: self.pid,
            created: self.created,
        }
    }
}

/// Fills in a process's identity from Windows when only its pid is given. A
/// full identity is kept as is: every later call opens the process by pid and
/// creation time and fails with `Gone` if they do not match.
fn prepare_proc(sys: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
    let mut p: ProcParams = params(&v)?;
    if p.name.len() > 260 {
        return Err(ActionError::Params("name too long".into()));
    }
    if p.created != 0 && !p.name.is_empty() {
        return Ok(json!(p));
    }
    let procs = sys.processes()?;
    let found = procs
        .iter()
        .find(|i| i.key.pid == p.pid && (p.created == 0 || i.key.created == p.created))
        .ok_or_else(|| na(format!("no running process with pid {}", p.pid)))?;
    if found.key.created == 0 {
        return Err(na("Windows does not let Verity see this process"));
    }
    p.created = found.key.created;
    p.name = found.name.clone();
    Ok(json!(p))
}

/// Checks a process-targeted request from a client, at the trust boundary.
/// The identity and name always come from Windows, never from the request,
/// and anti-cheat software and games (`game_exes`, file names) are refused:
/// Verity never changes either (docs/09-safety.md, "Hands off the game").
/// A request without a pid is not process-targeted and passes unchanged.
pub fn verify_client_target(
    sys: &dyn ActionSys,
    v: Value,
    game_exes: &[String],
) -> Result<Value, ActionError> {
    if v.get("pid").is_none() {
        return Ok(v);
    }
    let mut p: ProcParams = params(&v)?;
    p.name.clear();
    let p: ProcParams = params(&prepare_proc(sys, json!(p))?)?;
    if crate::exclude::ANTI_CHEAT
        .iter()
        .any(|n| n.eq_ignore_ascii_case(&p.name))
    {
        return Err(na("Verity never changes anti-cheat software"));
    }
    if game_exes.iter().any(|g| g.eq_ignore_ascii_case(&p.name)) {
        return Err(na("Verity never changes a game's process"));
    }
    Ok(json!(p))
}

/* ---------------- sched.background_ecoqos ---------------- */

pub struct EcoQos;

static ECOQOS: ActionInfo = ActionInfo {
    id: "sched.background_ecoqos",
    title: "Efficiency mode for background apps",
    scope: Scope::Session,
    executor: Executor::Service,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: true,
    what: "Marks background apps as efficiency-class (EcoQoS), the same as Task Manager's efficiency mode.",
    why: "Background work gets slower, lower-power cores and clocks, leaving more headroom for the game.",
    downside: "Background apps (downloads, builds, browser tabs) run slower during the session.",
    undo: "Each app is put back when the game closes, unless it changed the setting itself.",
};

pub(crate) fn eco_on(t: Throttle) -> bool {
    t.control & EXECUTION_SPEED != 0 && t.state & EXECUTION_SPEED != 0
}

impl Action for EcoQos {
    fn info(&self) -> &'static ActionInfo {
        &ECOQOS
    }
    fn prepare(&self, sys: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
        prepare_proc(sys, v)
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: ProcParams = params(v)?;
        let t = sys.throttling(p.key())?;
        if eco_on(t) {
            return Err(na("already in efficiency mode"));
        }
        if t.control & EXECUTION_SPEED != 0 {
            return Err(na("the app asked Windows not to slow it down"));
        }
        Ok(format!("{} (pid {}): efficiency mode on", p.name, p.pid))
    }
    fn snapshot(&self, sys: &dyn ActionSys, v: &Value) -> Result<Value, ActionError> {
        let p: ProcParams = params(v)?;
        Ok(json!(sys.throttling(p.key())?))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: ProcParams = params(v)?;
        let t = sys.throttling(p.key())?;
        let on = Throttle {
            control: t.control | EXECUTION_SPEED,
            state: t.state | EXECUTION_SPEED,
        };
        Ok(sys.set_throttling(p.key(), on)?)
    }
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: ProcParams = params(v)?;
        Ok(eco_on(sys.throttling(p.key())?))
    }
    fn revert(&self, sys: &dyn ActionSys, v: &Value, snap: &Value) -> Result<(), ActionError> {
        let p: ProcParams = params(v)?;
        let before: Throttle = snapshot_of(snap)?;
        Ok(sys.set_throttling(p.key(), before)?)
    }
}

/* ---------------- sched.background_cpusets ---------------- */

pub struct CpuSets;

static CPUSETS: ActionInfo = ActionInfo {
    id: "sched.background_cpusets",
    title: "Background apps on efficiency cores",
    scope: Scope::Session,
    executor: Executor::Service,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: true,
    what: "On CPUs with efficiency cores, asks Windows to run background apps on those cores.",
    why: "Keeps the performance cores free for the game.",
    downside: "Background apps run slower. Does nothing on CPUs without efficiency cores.",
    undo: "Each app is put back when the game closes, unless it chose its own cores since.",
};

#[derive(Serialize, Deserialize)]
struct SetsSnap {
    sets: Vec<u32>,
}

pub(crate) fn sorted(mut v: Vec<u32>) -> Vec<u32> {
    v.sort_unstable();
    v
}

impl Action for CpuSets {
    fn info(&self) -> &'static ActionInfo {
        &CPUSETS
    }
    fn prepare(&self, sys: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
        if sys.efficiency_cpu_sets()?.is_none() {
            return Err(na("this CPU has no efficiency cores"));
        }
        prepare_proc(sys, v)
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: ProcParams = params(v)?;
        let eff = sys
            .efficiency_cpu_sets()?
            .ok_or_else(|| na("this CPU has no efficiency cores"))?;
        if !sys.default_cpu_sets(p.key())?.is_empty() {
            return Err(na("the app already chose its own cores"));
        }
        Ok(format!(
            "{} (pid {}): runs on efficiency cores (CPU sets {:?})",
            p.name, p.pid, eff
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, v: &Value) -> Result<Value, ActionError> {
        let p: ProcParams = params(v)?;
        Ok(json!(SetsSnap {
            sets: sys.default_cpu_sets(p.key())?
        }))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: ProcParams = params(v)?;
        let eff = sys
            .efficiency_cpu_sets()?
            .ok_or_else(|| na("this CPU has no efficiency cores"))?;
        Ok(sys.set_default_cpu_sets(p.key(), &eff)?)
    }
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: ProcParams = params(v)?;
        let eff = sys.efficiency_cpu_sets()?.unwrap_or_default();
        Ok(sorted(sys.default_cpu_sets(p.key())?) == sorted(eff))
    }
    fn revert(&self, sys: &dyn ActionSys, v: &Value, snap: &Value) -> Result<(), ActionError> {
        let p: ProcParams = params(v)?;
        let s: SetsSnap = snapshot_of(snap)?;
        Ok(sys.set_default_cpu_sets(p.key(), &s.sets)?)
    }
}

/* ---------------- gpu.preference ---------------- */

const GPU_KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

pub struct GpuPreference;

static GPU_PREFERENCE: ActionInfo = ActionInfo {
    id: "gpu.preference",
    title: "Run a game on the high-performance GPU",
    scope: Scope::Persistent,
    executor: Executor::Agent,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: false,
    what: "Sets the game to the high-performance GPU, the same as Settings > Display > Graphics.",
    why: "On laptops with two GPUs a game can end up on the slower built-in one.",
    downside: "More power use and heat when the game runs on battery.",
    undo: "Verity can put the previous setting back at any time.",
};

#[derive(Serialize, Deserialize)]
struct ExeParams {
    exe: String,
}

#[derive(Serialize, Deserialize)]
struct StrSnap {
    value: Option<String>,
}

/// `C:\...\game.exe`, the form Windows uses for the value name.
fn valid_exe(s: &str) -> Result<(), ActionError> {
    let b = s.as_bytes();
    let drive = b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    if !drive || s.len() > 1024 || s.contains('\0') || !s.to_ascii_lowercase().ends_with(".exe") {
        return Err(ActionError::Params(
            "exe must be a full path like C:\\Games\\game.exe".into(),
        ));
    }
    Ok(())
}

/// Sets one `name=value;` token in a DirectX preference string, keeping the others.
fn set_token(current: Option<&str>, name: &str, value: &str) -> String {
    let mut out: Vec<String> = current
        .unwrap_or("")
        .split(';')
        .filter(|t| !t.is_empty() && t.split('=').next() != Some(name))
        .map(str::to_string)
        .collect();
    out.push(format!("{name}={value}"));
    out.join(";") + ";"
}

fn token<'a>(current: Option<&'a str>, name: &str) -> Option<&'a str> {
    current?
        .split(';')
        .find_map(|t| t.strip_prefix(name)?.strip_prefix('='))
}

fn reg_str(sys: &dyn ActionSys, key: &str, name: &str) -> Result<Option<String>, ActionError> {
    Ok(match sys.reg_get(key, name)? {
        Some(RegValue::Str(s)) => Some(s),
        _ => None,
    })
}

impl Action for GpuPreference {
    fn info(&self) -> &'static ActionInfo {
        &GPU_PREFERENCE
    }
    fn prepare(&self, _: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
        let p: ExeParams = params(&v)?;
        valid_exe(&p.exe)?;
        Ok(json!(p))
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: ExeParams = params(v)?;
        let cur = reg_str(sys, GPU_KEY, &p.exe)?;
        if token(cur.as_deref(), "GpuPreference") == Some("2") {
            return Err(na("already set to the high-performance GPU"));
        }
        Ok(format!(
            "HKCU\\{GPU_KEY}: \"{}\" = \"{}\" (was {})",
            p.exe,
            set_token(cur.as_deref(), "GpuPreference", "2"),
            cur.map_or("not set".into(), |c| format!("\"{c}\""))
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, v: &Value) -> Result<Value, ActionError> {
        let p: ExeParams = params(v)?;
        Ok(json!(StrSnap {
            value: reg_str(sys, GPU_KEY, &p.exe)?
        }))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: ExeParams = params(v)?;
        let cur = reg_str(sys, GPU_KEY, &p.exe)?;
        let new = set_token(cur.as_deref(), "GpuPreference", "2");
        Ok(sys.reg_set(GPU_KEY, &p.exe, &RegValue::Str(new))?)
    }
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: ExeParams = params(v)?;
        Ok(token(reg_str(sys, GPU_KEY, &p.exe)?.as_deref(), "GpuPreference") == Some("2"))
    }
    fn revert(&self, sys: &dyn ActionSys, v: &Value, snap: &Value) -> Result<(), ActionError> {
        let p: ExeParams = params(v)?;
        let s: StrSnap = snapshot_of(snap)?;
        match s.value {
            Some(old) => sys.reg_set(GPU_KEY, &p.exe, &RegValue::Str(old))?,
            None => sys.reg_delete(GPU_KEY, &p.exe)?,
        }
        Ok(())
    }
}

/* ---------------- display.max_refresh ---------------- */

pub struct MaxRefresh;

static MAX_REFRESH: ActionInfo = ActionInfo {
    id: "display.max_refresh",
    title: "Highest refresh rate for the display",
    scope: Scope::Persistent,
    executor: Executor::Agent,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: false,
    what: "Sets the display to its highest refresh rate at the current resolution.",
    why: "Windows often leaves high-refresh screens at 60 Hz, so games feel less smooth.",
    downside: "Slightly more power use; the screen blinks once while it switches.",
    undo: "Verity can put the previous refresh rate back at any time.",
};

#[derive(Serialize, Deserialize)]
struct DisplayParams {
    #[serde(default)]
    device: String,
    /// The target rate, filled in by `prepare`.
    #[serde(default)]
    hz: u32,
}

#[derive(Serialize, Deserialize)]
struct HzSnap {
    hz: u32,
}

impl Action for MaxRefresh {
    fn info(&self) -> &'static ActionInfo {
        &MAX_REFRESH
    }
    fn prepare(&self, sys: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
        let mut p: DisplayParams = params(&v)?;
        if p.device.is_empty() {
            p.device = sys.primary_display()?;
        }
        if !p.device.starts_with(r"\\.\DISPLAY") || p.device.len() > 32 {
            return Err(ActionError::Params(
                "device must look like \\\\.\\DISPLAY1".into(),
            ));
        }
        let cur = sys.display_mode(&p.device)?;
        p.hz = sys
            .display_modes(&p.device)?
            .into_iter()
            .filter(|m| m.width == cur.width && m.height == cur.height && m.bits == cur.bits)
            .map(|m| m.hz)
            .max()
            .unwrap_or(cur.hz);
        Ok(json!(p))
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: DisplayParams = params(v)?;
        let cur = sys.display_mode(&p.device)?;
        if p.hz <= cur.hz {
            return Err(na(format!(
                "already at its highest refresh rate ({} Hz)",
                cur.hz
            )));
        }
        Ok(format!(
            "{}: {} Hz -> {} Hz at {}x{}",
            p.device, cur.hz, p.hz, cur.width, cur.height
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, v: &Value) -> Result<Value, ActionError> {
        let p: DisplayParams = params(v)?;
        Ok(json!(HzSnap {
            hz: sys.display_mode(&p.device)?.hz
        }))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: DisplayParams = params(v)?;
        Ok(sys.set_display_hz(&p.device, p.hz)?)
    }
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: DisplayParams = params(v)?;
        Ok(sys.display_mode(&p.device)?.hz == p.hz)
    }
    fn revert(&self, sys: &dyn ActionSys, v: &Value, snap: &Value) -> Result<(), ActionError> {
        let p: DisplayParams = params(v)?;
        let s: HzSnap = snapshot_of(snap)?;
        Ok(sys.set_display_hz(&p.device, s.hz)?)
    }
}

/* ---------------- gamemode.enable ---------------- */

const GAMEBAR_KEY: &str = r"Software\Microsoft\GameBar";
/// Windows 11 reads `AutoGameModeEnabled`; older builds wrote
/// `AllowAutoGameMode`. Either at 0 turns Game Mode off; absent means on.
const GAME_MODE_VALUES: [&str; 2] = ["AutoGameModeEnabled", "AllowAutoGameMode"];

pub struct GameMode;

static GAME_MODE: ActionInfo = ActionInfo {
    id: "gamemode.enable",
    title: "Turn on Game Mode",
    scope: Scope::Persistent,
    executor: Executor::Agent,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: false,
    what: "Turns on Windows Game Mode, the same as Settings > Gaming > Game Mode.",
    why: "Windows holds back updates and background work while a game runs.",
    downside: "Rarely, a game or overlay behaves worse with it on.",
    undo: "Verity can put the previous setting back at any time.",
};

#[derive(Serialize, Deserialize)]
struct ValuesSnap {
    values: Vec<(String, Option<RegValue>)>,
}

fn game_mode_on(sys: &dyn ActionSys) -> Result<bool, ActionError> {
    for name in GAME_MODE_VALUES {
        if sys.reg_get(GAMEBAR_KEY, name)? == Some(RegValue::Dword(0)) {
            return Ok(false);
        }
    }
    Ok(true)
}

impl Action for GameMode {
    fn info(&self) -> &'static ActionInfo {
        &GAME_MODE
    }
    fn plan(&self, sys: &dyn ActionSys, _: &Value) -> Result<String, ActionError> {
        if game_mode_on(sys)? {
            return Err(na("Game Mode is already on"));
        }
        Ok(format!(
            "HKCU\\{GAMEBAR_KEY}: AutoGameModeEnabled = 1 (and AllowAutoGameMode = 1 if present)"
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        let mut values = Vec::new();
        for name in GAME_MODE_VALUES {
            values.push((name.to_string(), sys.reg_get(GAMEBAR_KEY, name)?));
        }
        Ok(json!(ValuesSnap { values }))
    }
    fn apply(&self, sys: &dyn ActionSys, _: &Value) -> Result<(), ActionError> {
        sys.reg_set(GAMEBAR_KEY, GAME_MODE_VALUES[0], &RegValue::Dword(1))?;
        if sys.reg_get(GAMEBAR_KEY, GAME_MODE_VALUES[1])?.is_some() {
            sys.reg_set(GAMEBAR_KEY, GAME_MODE_VALUES[1], &RegValue::Dword(1))?;
        }
        Ok(())
    }
    fn applied(&self, sys: &dyn ActionSys, _: &Value) -> Result<bool, ActionError> {
        game_mode_on(sys)
    }
    fn revert(&self, sys: &dyn ActionSys, _: &Value, snap: &Value) -> Result<(), ActionError> {
        let s: ValuesSnap = snapshot_of(snap)?;
        for (name, v) in s.values {
            if !GAME_MODE_VALUES.contains(&name.as_str()) {
                continue;
            }
            match v {
                Some(v) => sys.reg_set(GAMEBAR_KEY, &name, &v)?,
                None => sys.reg_delete(GAMEBAR_KEY, &name)?,
            }
        }
        Ok(())
    }
}

/* ---------------- dx.global_settings ---------------- */

/// Read by Windows' `directxdatabasehelper.dll` (all three tokens) and
/// `dxgi.dll` (the swap-effect one); verified on build 26200.
const DX_GLOBAL: &str = "DirectXUserGlobalSettings";
/// Settings > Display > Graphics: "Optimizations for windowed games" and
/// "Variable refresh rate".
const DX_TOKENS: [&str; 2] = ["SwapEffectUpgradeEnable", "VRROptimizeEnable"];

pub struct DxGlobal;

static DX_GLOBAL_INFO: ActionInfo = ActionInfo {
    id: "dx.global_settings",
    title: "Optimizations for windowed games and variable refresh rate",
    scope: Scope::Persistent,
    executor: Executor::Agent,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: false,
    what: "Turns on Optimizations for windowed games and Variable refresh rate, the same as Settings > Display > Graphics.",
    why: "Windowed and borderless games present the way full-screen ones do: lower latency, and VRR where the display supports it.",
    downside: "A few older games show flicker or capture problems with it on.",
    undo: "Verity can put the previous setting back at any time.",
};

fn dx_on(cur: Option<&str>) -> bool {
    DX_TOKENS.iter().all(|t| token(cur, t) == Some("1"))
}

fn dx_new(cur: Option<&str>) -> String {
    DX_TOKENS
        .iter()
        .fold(cur.map(str::to_string), |acc, t| {
            Some(set_token(acc.as_deref(), t, "1"))
        })
        .unwrap_or_default()
}

impl Action for DxGlobal {
    fn info(&self) -> &'static ActionInfo {
        &DX_GLOBAL_INFO
    }
    fn plan(&self, sys: &dyn ActionSys, _: &Value) -> Result<String, ActionError> {
        let cur = reg_str(sys, GPU_KEY, DX_GLOBAL)?;
        if dx_on(cur.as_deref()) {
            return Err(na("both settings are already on"));
        }
        Ok(format!(
            "HKCU\\{GPU_KEY}: {DX_GLOBAL} = \"{}\" (was {})",
            dx_new(cur.as_deref()),
            cur.map_or("not set".into(), |c| format!("\"{c}\""))
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        Ok(json!(StrSnap {
            value: reg_str(sys, GPU_KEY, DX_GLOBAL)?
        }))
    }
    fn apply(&self, sys: &dyn ActionSys, _: &Value) -> Result<(), ActionError> {
        let cur = reg_str(sys, GPU_KEY, DX_GLOBAL)?;
        Ok(sys.reg_set(GPU_KEY, DX_GLOBAL, &RegValue::Str(dx_new(cur.as_deref())))?)
    }
    fn applied(&self, sys: &dyn ActionSys, _: &Value) -> Result<bool, ActionError> {
        Ok(dx_on(reg_str(sys, GPU_KEY, DX_GLOBAL)?.as_deref()))
    }
    fn revert(&self, sys: &dyn ActionSys, _: &Value, snap: &Value) -> Result<(), ActionError> {
        let s: StrSnap = snapshot_of(snap)?;
        match s.value {
            Some(old) => sys.reg_set(GPU_KEY, DX_GLOBAL, &RegValue::Str(old))?,
            None => sys.reg_delete(GPU_KEY, DX_GLOBAL)?,
        }
        Ok(())
    }
}

/* ---------------- sched.game_priority ---------------- */

const BASE_NORMAL: i32 = 8;
const BASE_ABOVE_NORMAL: i32 = 10;

pub struct GamePriority;

static GAME_PRIORITY: ActionInfo = ActionInfo {
    id: "sched.game_priority",
    title: "Game at Above normal priority while you play",
    scope: Scope::Session,
    executor: Executor::Service,
    risk: Risk::Medium,
    needs_reboot: false,
    default_enabled: false,
    what: "Raises the game's CPU priority one step, to Above normal, for the session. Verity opens the game only to set its priority, and never for a game with anti-cheat.",
    why: "When background work competes for the CPU, the game's threads are scheduled first.",
    downside: "Background apps, voice chat included, get less CPU while the game is busy. Test it in the Lab first.",
    undo: "The game goes back to Normal when the session ends, unless something else changed its priority since.",
};

#[derive(Serialize, Deserialize)]
struct BaseSnap {
    base: i32,
}

impl Action for GamePriority {
    fn info(&self) -> &'static ActionInfo {
        &GAME_PRIORITY
    }
    fn prepare(&self, sys: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
        prepare_proc(sys, v)
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: ProcParams = params(v)?;
        match sys.base_priority(p.key())? {
            BASE_NORMAL => Ok(format!(
                "{} (pid {}): priority Normal to Above normal",
                p.name, p.pid
            )),
            BASE_ABOVE_NORMAL => Err(na("already at Above normal priority")),
            // Someone else chose a priority; Verity does not overrule it.
            b => Err(na(format!("its priority was already changed (base {b})"))),
        }
    }
    fn snapshot(&self, sys: &dyn ActionSys, v: &Value) -> Result<Value, ActionError> {
        let p: ProcParams = params(v)?;
        Ok(json!(BaseSnap {
            base: sys.base_priority(p.key())?
        }))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: ProcParams = params(v)?;
        Ok(sys.set_priority_class(p.key(), verity_core::actions::ABOVE_NORMAL_PRIORITY)?)
    }
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: ProcParams = params(v)?;
        Ok(sys.base_priority(p.key())? == BASE_ABOVE_NORMAL)
    }
    fn revert(&self, sys: &dyn ActionSys, v: &Value, snap: &Value) -> Result<(), ActionError> {
        let p: ProcParams = params(v)?;
        let s: BaseSnap = snapshot_of(snap)?;
        if s.base != BASE_NORMAL {
            return Err(ActionError::Journal(format!(
                "unexpected snapshot: base {}",
                s.base
            )));
        }
        Ok(sys.set_priority_class(p.key(), verity_core::actions::NORMAL_PRIORITY)?)
    }
}

/* ---------------- gpu.hags_toggle ---------------- */

const HWSCH: &str = "HwSchMode";
const HWSCH_ON: u32 = 2;
const HWSCH_OFF: u32 = 1;

pub struct HagsToggle;

static HAGS_TOGGLE: ActionInfo = ActionInfo {
    id: "gpu.hags_toggle",
    title: "Turn hardware-accelerated GPU scheduling on or off",
    scope: Scope::Persistent,
    executor: Executor::Service,
    risk: Risk::Medium,
    needs_reboot: true,
    default_enabled: false,
    what: "Sets the Windows switch for hardware-accelerated GPU scheduling, which lets the graphics card manage its own work queue.",
    why: "On some PCs it lowers latency and steadies frame times; on others it does the opposite. Only a long-form Lab test on this PC can tell.",
    downside: "Takes effect only after a restart. Used by the long-form Lab, which asks before each restart.",
    undo: "Verity puts the previous setting back; it takes effect after the next restart.",
};

#[derive(Serialize, Deserialize)]
struct HagsParams {
    on: bool,
}

#[derive(Serialize, Deserialize)]
struct HagsSnap {
    value: Option<u32>,
}

fn hwsch(sys: &dyn ActionSys) -> Result<Option<u32>, ActionError> {
    Ok(match sys.machine_reg_get(GRAPHICS_DRIVERS_KEY, HWSCH)? {
        Some(RegValue::Dword(v)) => Some(v),
        _ => None,
    })
}

impl Action for HagsToggle {
    fn info(&self) -> &'static ActionInfo {
        &HAGS_TOGGLE
    }
    fn prepare(&self, _: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
        let p: HagsParams = params(&v)?;
        Ok(json!(p))
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: HagsParams = params(v)?;
        let Some(now) = sys.hags()? else {
            return Err(na(
                "no graphics adapter here supports hardware-accelerated GPU scheduling",
            ));
        };
        let want = if p.on { HWSCH_ON } else { HWSCH_OFF };
        let cur = hwsch(sys)?;
        if cur == Some(want) || (cur.is_none() && now == p.on) {
            return Err(na(if p.on {
                "GPU scheduling is already on"
            } else {
                "GPU scheduling is already off"
            }));
        }
        let was = cur.map_or("not set".into(), |c| c.to_string());
        Ok(format!(
            "HKLM\\{GRAPHICS_DRIVERS_KEY}: {HWSCH} = {want} ({}; was {was}). Takes effect after a restart.",
            if p.on { "on" } else { "off" }
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        Ok(json!(HagsSnap { value: hwsch(sys)? }))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: HagsParams = params(v)?;
        let want = if p.on { HWSCH_ON } else { HWSCH_OFF };
        Ok(sys.machine_reg_set(GRAPHICS_DRIVERS_KEY, HWSCH, &RegValue::Dword(want))?)
    }
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: HagsParams = params(v)?;
        Ok(hwsch(sys)? == Some(if p.on { HWSCH_ON } else { HWSCH_OFF }))
    }
    fn revert(&self, sys: &dyn ActionSys, _: &Value, snap: &Value) -> Result<(), ActionError> {
        let s: HagsSnap = snapshot_of(snap)?;
        Ok(match s.value {
            Some(v) => sys.machine_reg_set(GRAPHICS_DRIVERS_KEY, HWSCH, &RegValue::Dword(v)),
            None => sys.machine_reg_delete(GRAPHICS_DRIVERS_KEY, HWSCH),
        }?)
    }
}

/* ---------------- sched.game_priority_ifeo ---------------- */

/// `CpuPriorityClass` for Above normal. **(verify)** with the admin test
/// `ifeo_priority`, which starts a process and reads its priority class.
pub const IFEO_ABOVE_NORMAL: u32 = 6;

pub struct IfeoPriority;

static IFEO_PRIORITY: ActionInfo = ActionInfo {
    id: "sched.game_priority_ifeo",
    title: "Start a game at Above normal priority",
    scope: Scope::Persistent,
    executor: Executor::Service,
    risk: Risk::Medium,
    needs_reboot: false,
    default_enabled: false,
    what: "Asks Windows to start the game at Above normal CPU priority, through Image File Execution Options. Verity never opens the game's process.",
    why: "When background work competes for the CPU, the game's threads are scheduled first.",
    downside: "Background apps, voice chat included, get less CPU while the game is busy. Takes effect the next time the game starts. Never applied to games with anti-cheat.",
    undo: "Verity can remove the setting at any time; it takes effect at the next launch.",
};

#[derive(Serialize, Deserialize)]
struct ExeName {
    exe: String,
}

#[derive(Serialize, Deserialize)]
struct IfeoSnap {
    class: Option<u32>,
}

impl Action for IfeoPriority {
    fn info(&self) -> &'static ActionInfo {
        &IFEO_PRIORITY
    }
    fn prepare(&self, _: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
        let p: ExeName = params(&v)?;
        // The Windows layer checks the name strictly; this is the plain-words error.
        if p.exe.contains(['\\', '/', ':', '\0']) || !p.exe.to_ascii_lowercase().ends_with(".exe") {
            return Err(ActionError::Params(
                "exe must be a file name like game.exe".into(),
            ));
        }
        Ok(json!(p))
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: ExeName = params(v)?;
        let cur = sys.ifeo_priority(&p.exe)?;
        if cur == Some(IFEO_ABOVE_NORMAL) {
            return Err(na("already starts at Above normal priority"));
        }
        if let Some(c) = cur {
            // Someone else chose a priority; Verity does not overrule it.
            return Err(na(format!(
                "a priority is already set for {} (class {c})",
                p.exe
            )));
        }
        Ok(format!(
            "HKLM\\...\\Image File Execution Options\\{}\\PerfOptions: CpuPriorityClass = {IFEO_ABOVE_NORMAL} (Above normal; was not set)",
            p.exe
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, v: &Value) -> Result<Value, ActionError> {
        let p: ExeName = params(v)?;
        Ok(json!(IfeoSnap {
            class: sys.ifeo_priority(&p.exe)?
        }))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: ExeName = params(v)?;
        Ok(sys.set_ifeo_priority(&p.exe, Some(IFEO_ABOVE_NORMAL))?)
    }
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: ExeName = params(v)?;
        Ok(sys.ifeo_priority(&p.exe)? == Some(IFEO_ABOVE_NORMAL))
    }
    fn revert(&self, sys: &dyn ActionSys, v: &Value, snap: &Value) -> Result<(), ActionError> {
        let p: ExeName = params(v)?;
        let s: IfeoSnap = snapshot_of(snap)?;
        Ok(sys.set_ifeo_priority(&p.exe, s.class)?)
    }
}

/* ---------------- startup.disable_item ---------------- */

const APPROVED_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

pub struct StartupDisable;

static STARTUP_DISABLE: ActionInfo = ActionInfo {
    id: "startup.disable_item",
    title: "Stop a program starting with Windows",
    scope: Scope::Persistent,
    executor: Executor::Agent,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: false,
    what:
        "Disables one startup program the same way Task Manager does. The program is not removed.",
    why: "Fewer programs starting with Windows means a faster start and less background work.",
    downside: "The program no longer starts on its own; start it yourself when you need it.",
    undo: "Verity can turn it back on at any time.",
};

#[derive(Serialize, Deserialize)]
struct StartupParams {
    name: String,
    place: StartupPlace,
}

#[derive(Serialize, Deserialize)]
struct BytesSnap {
    value: Option<Vec<u8>>,
}

fn approved_key(place: StartupPlace) -> String {
    let sub = match place {
        StartupPlace::Run => "Run",
        StartupPlace::StartupFolder => "StartupFolder",
    };
    format!(r"{APPROVED_KEY}\{sub}")
}

fn approved(sys: &dyn ActionSys, p: &StartupParams) -> Result<Option<Vec<u8>>, ActionError> {
    Ok(match sys.reg_get(&approved_key(p.place), &p.name)? {
        Some(RegValue::Binary(b)) => Some(b),
        _ => None,
    })
}

/// Task Manager's flag: an odd first byte means disabled.
fn is_disabled(v: Option<&[u8]>) -> bool {
    v.and_then(|b| b.first()).is_some_and(|f| f & 1 == 1)
}

/// FILETIME now, from the Unix clock.
fn filetime_now() -> u64 {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() / 100) as u64;
    unix + 116_444_736_000_000_000
}

impl Action for StartupDisable {
    fn info(&self) -> &'static ActionInfo {
        &STARTUP_DISABLE
    }
    fn prepare(&self, sys: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
        let p: StartupParams = params(&v)?;
        if p.name.is_empty() || p.name.len() > 260 || p.name.contains(['\0', '\\']) {
            return Err(ActionError::Params(
                "name must be a startup item's name".into(),
            ));
        }
        if !sys
            .startup_items()?
            .iter()
            .any(|i| i.name == p.name && i.place == p.place)
        {
            return Err(ActionError::Params(format!(
                "no startup item named \"{}\"",
                p.name
            )));
        }
        Ok(json!(p))
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: StartupParams = params(v)?;
        if is_disabled(approved(sys, &p)?.as_deref()) {
            return Err(na("already disabled"));
        }
        Ok(format!(
            "HKCU\\{}: \"{}\" = disabled (03 00 00 00 + time); the program and its Run entry stay",
            approved_key(p.place),
            p.name
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, v: &Value) -> Result<Value, ActionError> {
        let p: StartupParams = params(v)?;
        Ok(json!(BytesSnap {
            value: approved(sys, &p)?
        }))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: StartupParams = params(v)?;
        let mut flag = vec![3u8, 0, 0, 0];
        flag.extend_from_slice(&filetime_now().to_le_bytes());
        Ok(sys.reg_set(&approved_key(p.place), &p.name, &RegValue::Binary(flag))?)
    }
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: StartupParams = params(v)?;
        Ok(is_disabled(approved(sys, &p)?.as_deref()))
    }
    fn revert(&self, sys: &dyn ActionSys, v: &Value, snap: &Value) -> Result<(), ActionError> {
        let p: StartupParams = params(v)?;
        let s: BytesSnap = snapshot_of(snap)?;
        let key = approved_key(p.place);
        match s.value {
            Some(b) => sys.reg_set(&key, &p.name, &RegValue::Binary(b))?,
            None => sys.reg_delete(&key, &p.name)?,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeSys, MemJournal};
    use crate::{Engine, RevertOutcome};
    use verity_core::actions::{DisplayMode, JournalStore, StartupItem};

    #[test]
    fn client_targets_get_their_name_from_windows_and_spare_games() {
        let sys = FakeSys::default();
        let key = |pid| ProcKey { pid, created: 7 };
        sys.add_proc(key(10), 1, "vgc.exe");
        sys.add_proc(key(11), 1, "VALORANT-Win64-Shipping.exe");
        sys.add_proc(key(12), 1, "notepad.exe");
        let games = vec!["valorant-win64-shipping.exe".to_string()];
        // A lying name does not get anti-cheat past the check.
        let lie = json!({"pid": 10, "created": 7, "name": "notepad.exe"});
        assert!(verify_client_target(&sys, lie, &games).is_err());
        assert!(verify_client_target(&sys, json!({"pid": 11}), &games).is_err());
        let ok = verify_client_target(&sys, json!({"pid": 12, "name": "x"}), &games).unwrap();
        assert_eq!(ok["name"], "notepad.exe");
        assert_eq!(ok["created"], 7);
        // Not process-targeted: unchanged.
        assert_eq!(
            verify_client_target(&sys, json!({"x": 1}), &games).unwrap(),
            json!({"x": 1})
        );
    }

    /// Apply, verify, revert, compare, then the same with drift.
    fn round_trip(
        sys: &FakeSys,
        id: &str,
        p: Value,
        drift: impl Fn(&FakeSys),
        unchanged: impl Fn(&FakeSys) -> bool,
    ) {
        let j = MemJournal::default();
        let e = Engine { sys, journal: &j };
        let a = find(id).unwrap();
        let prepared = a.prepare(sys, p.clone()).unwrap();
        let plan = a.plan(sys, &prepared).unwrap();
        assert!(unchanged(sys), "plan changed something: {plan}");
        let row = e.apply(a, p.clone(), "t", "").unwrap();
        assert!(a
            .applied(sys, &j.journal_get(row).unwrap().unwrap().row.params)
            .unwrap());
        assert!(matches!(
            a.plan(sys, &prepared),
            Err(ActionError::NotApplicable(_))
        ));
        assert_eq!(
            e.revert(&j.journal_get(row).unwrap().unwrap()),
            RevertOutcome::Reverted
        );
        assert!(
            unchanged(sys),
            "{id} revert did not restore the prior state"
        );

        let row = e.apply(a, p, "t", "").unwrap();
        drift(sys);
        assert_eq!(
            e.revert(&j.journal_get(row).unwrap().unwrap()),
            RevertOutcome::Superseded
        );
    }

    #[test]
    fn hags_round_trip_and_capability() {
        let sys = FakeSys::default();
        let a = find("gpu.hags_toggle").unwrap();
        assert!(a.info().needs_reboot);
        // No supporting adapter: not offered.
        assert!(matches!(
            a.plan(&sys, &json!({"on": true})),
            Err(ActionError::NotApplicable(_))
        ));
        sys.set_hags(Some(true));
        // On by Windows' default and asked on: nothing to do.
        assert!(matches!(
            a.plan(&sys, &json!({"on": true})),
            Err(ActionError::NotApplicable(_))
        ));
        round_trip(
            &sys,
            "gpu.hags_toggle",
            json!({"on": false}),
            |s| {
                s.machine_reg_set(GRAPHICS_DRIVERS_KEY, "HwSchMode", &RegValue::Dword(2))
                    .unwrap()
            },
            |s| {
                s.machine_reg_get(GRAPHICS_DRIVERS_KEY, "HwSchMode")
                    .unwrap()
                    .is_none()
            },
        );
    }

    #[test]
    fn session_scheme_round_trip_and_leaves_a_full_speed_plan_alone() {
        let sys = FakeSys::default();
        let mine = "381b4222-f694-41f0-9685-ff5bb260df2e";
        sys.set_scheme(
            mine,
            &[
                (PROC_MIN_STATE, 5),
                (PROC_EPP, 50),
                (PROC_BOOST_MODE, 1),
                (PROC_MIN_CORES, 10),
            ],
        );
        round_trip(
            &sys,
            "power.session_scheme",
            json!({}),
            |s| s.set_active_scheme(mine).unwrap(),
            |s| s.active_scheme().unwrap() == mine && !s.has_scheme(SESSION_SCHEME),
        );
        // The copy keeps everything else and changes only plugged-in processor values.
        let a = find("power.session_scheme").unwrap();
        a.apply(&sys, &json!({})).unwrap();
        assert_eq!(
            sys.scheme_value(SESSION_SCHEME, PROC_MIN_STATE).unwrap(),
            Some(100)
        );
        assert_eq!(sys.scheme_value(mine, PROC_MIN_STATE).unwrap(), Some(5));
        sys.set_active_scheme(mine).unwrap();

        let turbo = "6fecc5ae-f350-48a5-b669-b472cb895ccf";
        sys.set_scheme(
            turbo,
            &[
                (PROC_MIN_STATE, 100),
                (PROC_EPP, 0),
                (PROC_BOOST_MODE, 2),
                (PROC_MIN_CORES, 100),
            ],
        );
        assert!(matches!(
            a.plan(&sys, &json!({})),
            Err(ActionError::NotApplicable(_))
        ));
    }

    #[test]
    fn power_overlay_round_trip_and_battery_rules() {
        let sys = FakeSys::default();
        sys.set_power(Some(true), Some("00000000-0000-0000-0000-000000000000"));
        round_trip(
            &sys,
            "power.session_overlay",
            json!({}),
            |s| s.set_power(Some(true), Some("961cc777-2547-4f9d-8174-7d86181b8a7a")),
            |s| s.overlay().as_deref() == Some("00000000-0000-0000-0000-000000000000"),
        );

        let a = find("power.session_overlay").unwrap();
        sys.set_power(Some(false), Some("00000000-0000-0000-0000-000000000000"));
        assert!(matches!(
            a.plan(&sys, &json!({})),
            Err(ActionError::NotApplicable(_))
        ));
        sys.set_power(Some(true), None);
        assert!(matches!(
            a.plan(&sys, &json!({})),
            Err(ActionError::NotApplicable(_))
        ));

        // Applied while plugged in, then unplugged: the revert waits.
        sys.set_power(Some(true), Some("00000000-0000-0000-0000-000000000000"));
        let j = MemJournal::default();
        let e = Engine {
            sys: &sys,
            journal: &j,
        };
        let id = e.apply(a, json!({}), "t", "").unwrap();
        sys.set_power(Some(false), Some(BEST_PERFORMANCE));
        let row = j.journal_get(id).unwrap().unwrap();
        assert!(matches!(e.revert(&row), RevertOutcome::Deferred(_)));
        assert!(j.journal_get(id).unwrap().unwrap().state.open());
        sys.set_power(Some(true), Some(BEST_PERFORMANCE));
        assert_eq!(e.revert(&row), RevertOutcome::Reverted);
        assert_eq!(
            sys.overlay().as_deref(),
            Some("00000000-0000-0000-0000-000000000000")
        );
    }

    #[test]
    fn ecoqos_round_trip_and_respects_the_apps_choice() {
        let sys = FakeSys::default();
        let k = ProcKey { pid: 9, created: 3 };
        sys.add_proc(k, 1, "app.exe");
        round_trip(
            &sys,
            "sched.background_ecoqos",
            json!({"pid": 9}),
            |s| s.set_throttle(k, Throttle::default()),
            |s| s.throttle(k) == Throttle::default(),
        );
        let a = find("sched.background_ecoqos").unwrap();
        sys.set_throttle(
            k,
            Throttle {
                control: EXECUTION_SPEED,
                state: 0,
            },
        );
        let p = a.prepare(&sys, json!({"pid": 9})).unwrap();
        assert!(matches!(
            a.plan(&sys, &p),
            Err(ActionError::NotApplicable(_))
        ));
        sys.deny(9);
        assert!(matches!(
            a.plan(&sys, &p),
            Err(ActionError::Proc(verity_core::actions::ProcError::Denied))
        ));
        assert!(a.prepare(&sys, json!({"pid": 99})).is_err());
    }

    #[test]
    fn cpusets_round_trip_only_on_hybrid_cpus() {
        let sys = FakeSys::default();
        let k = ProcKey { pid: 9, created: 3 };
        sys.add_proc(k, 1, "app.exe");
        let a = find("sched.background_cpusets").unwrap();
        assert!(matches!(
            a.prepare(&sys, json!({"pid": 9})),
            Err(ActionError::NotApplicable(_))
        ));
        sys.set_efficiency(Some(vec![264, 265]));
        round_trip(
            &sys,
            "sched.background_cpusets",
            json!({"pid": 9}),
            |s| s.set_default_cpu_sets(k, &[256]).unwrap(),
            |s| s.sets(k).is_empty(),
        );
    }

    #[test]
    fn gpu_preference_keeps_other_tokens() {
        let sys = FakeSys::default();
        let exe = r"C:\Games\g.exe";
        sys.put_reg(
            GPU_KEY,
            exe,
            RegValue::Str("SwapEffectUpgradeEnable=1;GpuPreference=1;".into()),
        );
        round_trip(
            &sys,
            "gpu.preference",
            json!({"exe": exe}),
            |s| s.put_reg(GPU_KEY, exe, RegValue::Str("GpuPreference=1;".into())),
            |s| {
                s.reg(GPU_KEY, exe)
                    == Some(RegValue::Str(
                        "SwapEffectUpgradeEnable=1;GpuPreference=1;".into(),
                    ))
            },
        );
        assert_eq!(
            set_token(
                Some("SwapEffectUpgradeEnable=1;GpuPreference=1;"),
                "GpuPreference",
                "2"
            ),
            "SwapEffectUpgradeEnable=1;GpuPreference=2;"
        );
        let a = find("gpu.preference").unwrap();
        assert!(a.prepare(&sys, json!({"exe": "g.exe"})).is_err());
        // Not set before: the revert removes the value.
        let fresh = r"C:\Games\new.exe";
        let j = MemJournal::default();
        let e = Engine {
            sys: &sys,
            journal: &j,
        };
        let id = e.apply(a, json!({"exe": fresh}), "t", "").unwrap();
        assert_eq!(
            sys.reg(GPU_KEY, fresh),
            Some(RegValue::Str("GpuPreference=2;".into()))
        );
        assert_eq!(
            e.revert(&j.journal_get(id).unwrap().unwrap()),
            RevertOutcome::Reverted
        );
        assert_eq!(sys.reg(GPU_KEY, fresh), None);
    }

    #[test]
    fn max_refresh_round_trip() {
        let sys = FakeSys::default();
        let m = |hz| DisplayMode {
            width: 1920,
            height: 1080,
            bits: 32,
            hz,
        };
        sys.set_display(
            m(60),
            vec![
                m(60),
                m(144),
                DisplayMode {
                    width: 1280,
                    height: 720,
                    bits: 32,
                    hz: 240,
                },
            ],
        );
        round_trip(
            &sys,
            "display.max_refresh",
            json!({}),
            |s| s.set_display_hz("", 60).unwrap(),
            |s| s.hz() == 60,
        );
        let a = find("display.max_refresh").unwrap();
        let p = a.prepare(&sys, json!({})).unwrap();
        assert_eq!(p["hz"], 144);
        assert!(a.prepare(&sys, json!({"device": "C:\\x"})).is_err());
    }

    #[test]
    fn game_mode_round_trip() {
        let sys = FakeSys::default();
        sys.put_reg(GAMEBAR_KEY, "AutoGameModeEnabled", RegValue::Dword(0));
        sys.put_reg(GAMEBAR_KEY, "AllowAutoGameMode", RegValue::Dword(0));
        round_trip(
            &sys,
            "gamemode.enable",
            json!({}),
            |s| s.put_reg(GAMEBAR_KEY, "AutoGameModeEnabled", RegValue::Dword(0)),
            |s| {
                s.reg(GAMEBAR_KEY, "AutoGameModeEnabled") == Some(RegValue::Dword(0))
                    && s.reg(GAMEBAR_KEY, "AllowAutoGameMode") == Some(RegValue::Dword(0))
            },
        );
    }

    #[test]
    fn startup_disable_round_trip() {
        let sys = FakeSys::default();
        sys.set_startup(vec![StartupItem {
            name: "Steam".into(),
            place: StartupPlace::Run,
            enabled: true,
        }]);
        let key = approved_key(StartupPlace::Run);
        sys.put_reg(
            &key,
            "Steam",
            RegValue::Binary(vec![2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
        );
        round_trip(
            &sys,
            "startup.disable_item",
            json!({"name": "Steam", "place": "run"}),
            |s| s.put_reg(&key, "Steam", RegValue::Binary(vec![2; 12])),
            |s| {
                s.reg(&key, "Steam")
                    == Some(RegValue::Binary(vec![2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]))
            },
        );
        let a = find("startup.disable_item").unwrap();
        assert!(a
            .prepare(&sys, json!({"name": "Nope", "place": "run"}))
            .is_err());
        assert!(a
            .prepare(&sys, json!({"name": "a\\b", "place": "run"}))
            .is_err());
    }

    #[test]
    fn dx_global_keeps_auto_hdr_and_round_trips() {
        let sys = FakeSys::default();
        let before = "AutoHDREnable=1;SwapEffectUpgradeEnable=0;";
        sys.put_reg(GPU_KEY, DX_GLOBAL, RegValue::Str(before.into()));
        round_trip(
            &sys,
            "dx.global_settings",
            json!({}),
            |s| {
                s.put_reg(
                    GPU_KEY,
                    DX_GLOBAL,
                    RegValue::Str("SwapEffectUpgradeEnable=0;".into()),
                )
            },
            |s| s.reg(GPU_KEY, DX_GLOBAL) == Some(RegValue::Str(before.into())),
        );
        assert_eq!(
            dx_new(Some(before)),
            "AutoHDREnable=1;SwapEffectUpgradeEnable=1;VRROptimizeEnable=1;"
        );
        // Not set at all: written, then removed again on undo.
        let sys = FakeSys::default();
        round_trip(
            &sys,
            "dx.global_settings",
            json!({}),
            |s| s.put_reg(GPU_KEY, DX_GLOBAL, RegValue::Str(String::new())),
            |s| s.reg(GPU_KEY, DX_GLOBAL).is_none(),
        );
    }

    #[test]
    fn service_pause_round_trip_and_allowlist() {
        let sys = FakeSys::default();
        sys.set_service("WSearch", true);
        round_trip(
            &sys,
            "services.session_pause",
            json!({}),
            |s| s.set_service("WSearch", true),
            |s| s.service_running("WSearch").unwrap() == Some(true),
        );
        // Not running or not installed: nothing to do.
        let a = find("services.session_pause").unwrap();
        sys.set_service("WSearch", false);
        assert!(matches!(
            a.plan(&sys, &json!({})),
            Err(ActionError::NotApplicable(_))
        ));
        assert!(matches!(
            a.plan(&FakeSys::default(), &json!({})),
            Err(ActionError::NotApplicable(_))
        ));
        // A tampered snapshot cannot start anything off the allowlist.
        sys.set_service("Other", false);
        a.revert(&sys, &json!({}), &json!({"running": ["Other"]}))
            .unwrap();
        assert_eq!(sys.service_running("Other").unwrap(), Some(false));
    }

    #[test]
    fn standby_purge_only_when_free_memory_is_short() {
        const G: u64 = 1 << 30;
        let sys = FakeSys::default();
        let a = find("memory.standby_purge").unwrap();
        // 16 GB, 6 GB available of which 5 GB standby: 1 GB free (6%), 31% standby.
        sys.set_memory(16 * G, 6 * G, 5 * G);
        let plan = a.plan(&sys, &json!({})).unwrap();
        assert!(plan.contains("5.0 GB"), "{plan}");
        assert_eq!(sys.purges(), 0, "plan changes nothing");
        let j = MemJournal::default();
        let e = Engine {
            sys: &sys,
            journal: &j,
        };
        let row = e.apply(a, json!({}), "t", "").unwrap();
        assert_eq!(sys.purges(), 1);
        assert_eq!(
            e.revert(&j.journal_get(row).unwrap().unwrap()),
            RevertOutcome::Reverted
        );
        assert_eq!(sys.purges(), 1, "nothing to put back");
        // Plenty free, or little standby: left alone.
        sys.set_memory(16 * G, 8 * G, 5 * G);
        assert!(matches!(
            a.plan(&sys, &json!({})),
            Err(ActionError::NotApplicable(_))
        ));
        sys.set_memory(16 * G, 3 * G, 2 * G);
        assert!(matches!(
            a.plan(&sys, &json!({})),
            Err(ActionError::NotApplicable(_))
        ));
    }

    #[test]
    fn game_priority_round_trip_and_leaves_a_set_priority_alone() {
        let sys = FakeSys::default();
        let k = ProcKey { pid: 7, created: 3 };
        sys.add_proc(k, 1, "game.exe");
        round_trip(
            &sys,
            "sched.game_priority",
            json!({"pid": 7, "created": 3, "name": "game.exe"}),
            |s| s.set_prio(k, verity_core::actions::IDLE_PRIORITY, 5),
            |s| s.prio(k).0 == verity_core::actions::NORMAL_PRIORITY,
        );
        sys.set_prio(k, 0x80, 5); // High, set by someone else
        let a = find("sched.game_priority").unwrap();
        assert!(matches!(
            a.plan(&sys, &json!({"pid": 7, "created": 3, "name": "game.exe"})),
            Err(ActionError::NotApplicable(_))
        ));
    }

    #[test]
    fn ifeo_priority_round_trip_and_leaves_others_alone() {
        let sys = FakeSys::default();
        round_trip(
            &sys,
            "sched.game_priority_ifeo",
            json!({"exe": "game.exe"}),
            |s| s.set_ifeo_priority("game.exe", Some(2)).unwrap(),
            |s| s.ifeo("game.exe").is_none(),
        );
        let a = find("sched.game_priority_ifeo").unwrap();
        // A priority someone else set is not overruled.
        sys.set_ifeo_priority("other.exe", Some(3)).unwrap();
        assert!(matches!(
            a.plan(&sys, &json!({"exe": "other.exe"})),
            Err(ActionError::NotApplicable(_))
        ));
        for bad in [r"C:\g\game.exe", "../game.exe", "game.dll"] {
            assert!(a.prepare(&sys, json!({"exe": bad})).is_err(), "{bad}");
        }
    }

    #[test]
    fn catalog_ids_are_unique_and_described() {
        let ids: Vec<_> = all().iter().map(|a| a.info().id).collect();
        let mut dedup = ids.clone();
        dedup.sort_unstable();
        dedup.dedup();
        assert_eq!(ids.len(), dedup.len());
        for a in all() {
            let i = a.info();
            assert!(
                !i.what.is_empty() && !i.downside.is_empty() && !i.undo.is_empty(),
                "{}",
                i.id
            );
        }
        for id in SESSION_ORDER {
            assert_eq!(find(id).unwrap().info().scope, Scope::Session);
        }
    }
}
