//! Process rules (docs/12-process-rules.md): the stored rule, its checks, and
//! `rule.apply`, the journaled change a rule makes to one process.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use verity_core::actions::{
    ActionSys, Executor, ProcInfo, Scope, Throttle, ABOVE_NORMAL_PRIORITY, BELOW_NORMAL_PRIORITY,
    EXECUTION_SPEED, IDLE_PRIORITY, NORMAL_PRIORITY,
};
use verity_core::topology::Topology;

use crate::catalog::{eco_on, na, sorted, ProcParams};
use crate::{params, snapshot_of, Action, ActionError, ActionInfo, Risk};

/// Priority classes a rule may set. High and Realtime cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    Idle,
    BelowNormal,
    Normal,
    AboveNormal,
}

impl Priority {
    pub fn class(self) -> u32 {
        match self {
            Self::Idle => IDLE_PRIORITY,
            Self::BelowNormal => BELOW_NORMAL_PRIORITY,
            Self::Normal => NORMAL_PRIORITY,
            Self::AboveNormal => ABOVE_NORMAL_PRIORITY,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryPriority {
    VeryLow,
    Low,
    Medium,
    BelowNormal,
    Normal,
}

impl MemoryPriority {
    /// `MEMORY_PRIORITY_VERY_LOW` (1) to `MEMORY_PRIORITY_NORMAL` (5).
    pub fn value(self) -> u32 {
        self as u32 + 1
    }
}

/// Where a rule lets the process run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Cpu {
    #[default]
    None,
    CpuSets {
        ids: Vec<u32>,
    },
    /// A preset id from `topology::presets`, resolved on this machine.
    Preset {
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// 0 for a rule not stored yet.
    #[serde(default)]
    pub id: i64,
    pub enabled: bool,
    /// The exe's file name, like `blender.exe`.
    pub exe: String,
    #[serde(default)]
    pub cpu: Cpu,
    #[serde(default)]
    pub priority: Option<Priority>,
    /// On: Efficiency mode. Off: Windows may not slow the app down.
    #[serde(default)]
    pub efficiency: Option<bool>,
    #[serde(default)]
    pub memory_priority: Option<MemoryPriority>,
}

const MAX_CPU_SETS: usize = 1024;

impl Rule {
    /// The checks at the trust boundary: a client sends rules.
    pub fn validate(&self) -> Result<(), String> {
        let e = &self.exe;
        if e.is_empty() || e.len() > 255 {
            return Err("the exe name must be 1 to 255 characters".into());
        }
        if e.chars().any(|c| {
            c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        }) || !e.to_ascii_lowercase().ends_with(".exe")
        {
            return Err("give the exe's file name, like app.exe".into());
        }
        match &self.cpu {
            Cpu::CpuSets { ids } if ids.is_empty() || ids.len() > MAX_CPU_SETS => {
                return Err("choose 1 to 1024 CPU sets".into())
            }
            Cpu::Preset { name } if name.is_empty() || name.len() > 40 => {
                return Err("unknown preset".into())
            }
            _ => {}
        }
        if self.cpu == Cpu::None
            && self.priority.is_none()
            && self.efficiency.is_none()
            && self.memory_priority.is_none()
        {
            return Err("the rule changes nothing".into());
        }
        Ok(())
    }

    pub fn matches(&self, image_name: &str) -> bool {
        self.exe.eq_ignore_ascii_case(image_name)
    }

    /// The `rule.apply` parameters for one process, with the CPU preset
    /// resolved on this machine.
    pub fn params_for(&self, p: &ProcInfo, topo: Option<&Topology>) -> Result<Value, String> {
        let cpu_sets = match &self.cpu {
            Cpu::None => None,
            Cpu::CpuSets { ids } => Some(ids.clone()),
            Cpu::Preset { name } => Some(
                topo.map(crate::topology::presets)
                    .unwrap_or_default()
                    .into_iter()
                    .find(|x| x.id == name)
                    .ok_or_else(|| format!("this CPU has no \"{name}\" preset"))?
                    .set_ids,
            ),
        };
        Ok(json!(RuleParams {
            proc: ProcParams {
                pid: p.key.pid,
                created: p.key.created,
                name: p.name.clone(),
            },
            rule: self.id,
            cpu_sets,
            priority: self.priority,
            efficiency: self.efficiency,
            memory_priority: self.memory_priority,
        }))
    }
}

/// Processes no rule touches (docs/12-process-rules.md, "Exclusions"), with
/// the reason shown to the user.
pub fn excluded(p: &ProcInfo, own_pid: u32) -> Option<&'static str> {
    let n = p.name.to_ascii_lowercase();
    if p.session == 0 {
        Some("a Windows service process")
    } else if p.key.pid == own_pid || n.starts_with("verity") {
        Some("Verity itself")
    } else if ["csrss.exe", "dwm.exe", "audiodg.exe", "winlogon.exe"].contains(&n.as_str()) {
        Some("a core part of Windows")
    } else if crate::exclude::ANTI_CHEAT.contains(&n.as_str()) {
        Some("anti-cheat software")
    } else if crate::exclude::SECURITY.contains(&n.as_str()) {
        Some("security software")
    } else {
        None
    }
}

/* ---------------- rule.apply ---------------- */

#[derive(Serialize, Deserialize)]
pub struct RuleParams {
    #[serde(flatten)]
    pub proc: ProcParams,
    pub rule: i64,
    #[serde(default)]
    pub cpu_sets: Option<Vec<u32>>,
    #[serde(default)]
    pub priority: Option<Priority>,
    #[serde(default)]
    pub efficiency: Option<bool>,
    #[serde(default)]
    pub memory_priority: Option<MemoryPriority>,
}

/// The prior value of every setting the rule changes; None where it changes nothing.
#[derive(Serialize, Deserialize)]
struct RuleSnap {
    cpu_sets: Option<Vec<u32>>,
    priority: Option<u32>,
    throttle: Option<Throttle>,
    memory_priority: Option<u32>,
}

pub struct RuleApply;

static RULE_APPLY: ActionInfo = ActionInfo {
    id: "rule.apply",
    title: "Process rule",
    scope: Scope::Session,
    executor: Executor::Service,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: false,
    what: "Applies one of your process rules to a running app: cores, priority, efficiency mode, memory priority.",
    why: "Lets an app you choose run where and how you want it.",
    downside: "Depends on the rule: fewer cores or a lower priority make the app slower.",
    undo: "Turning the rule off or deleting it puts every app back, unless the app or another tool changed the value since.",
};

fn eco_is(t: Throttle, on: bool) -> bool {
    if on {
        eco_on(t)
    } else {
        t.control & EXECUTION_SPEED != 0 && t.state & EXECUTION_SPEED == 0
    }
}

fn throttle_for(t: Throttle, on: bool) -> Throttle {
    Throttle {
        control: t.control | EXECUTION_SPEED,
        state: if on {
            t.state | EXECUTION_SPEED
        } else {
            t.state & !EXECUTION_SPEED
        },
    }
}

impl Action for RuleApply {
    fn info(&self) -> &'static ActionInfo {
        &RULE_APPLY
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: RuleParams = params(v)?;
        let k = p.proc.key();
        let mut parts = Vec::new();
        if let Some(sets) = &p.cpu_sets {
            if sets.is_empty() {
                return Err(ActionError::Params("no CPU sets".into()));
            }
            if sorted(sys.default_cpu_sets(k)?) != sorted(sets.clone()) {
                parts.push(format!("CPU sets {sets:?}"));
            }
        }
        if let Some(pr) = p.priority {
            let now = sys.priority_class(k)?;
            if !verity_core::actions::settable_priority(now) {
                return Err(na(
                    "its priority was set to High or Realtime by something else",
                ));
            }
            if now != pr.class() {
                parts.push(format!("priority {pr:?}"));
            }
        }
        if let Some(on) = p.efficiency {
            if !eco_is(sys.throttling(k)?, on) {
                parts.push(format!("efficiency mode {}", if on { "on" } else { "off" }));
            }
        }
        if let Some(m) = p.memory_priority {
            if sys.memory_priority(k)? != m.value() {
                parts.push(format!("memory priority {m:?}"));
            }
        }
        if parts.is_empty() {
            return Err(na("already set as the rule says"));
        }
        Ok(format!(
            "{} (pid {}): {}",
            p.proc.name,
            p.proc.pid,
            parts.join(", ")
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys, v: &Value) -> Result<Value, ActionError> {
        let p: RuleParams = params(v)?;
        let k = p.proc.key();
        Ok(json!(RuleSnap {
            cpu_sets: p
                .cpu_sets
                .as_ref()
                .map(|_| sys.default_cpu_sets(k))
                .transpose()?,
            priority: p.priority.map(|_| sys.priority_class(k)).transpose()?,
            throttle: p.efficiency.map(|_| sys.throttling(k)).transpose()?,
            memory_priority: p
                .memory_priority
                .map(|_| sys.memory_priority(k))
                .transpose()?,
        }))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: RuleParams = params(v)?;
        let k = p.proc.key();
        if let Some(sets) = &p.cpu_sets {
            sys.set_default_cpu_sets(k, sets)?;
        }
        if let Some(pr) = p.priority {
            sys.set_priority_class(k, pr.class())?;
        }
        if let Some(on) = p.efficiency {
            sys.set_throttling(k, throttle_for(sys.throttling(k)?, on))?;
        }
        if let Some(m) = p.memory_priority {
            sys.set_memory_priority(k, m.value())?;
        }
        Ok(())
    }
    /// True while any setting still holds the rule's value.
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: RuleParams = params(v)?;
        Ok(held(sys, &p)?.iter().any(|h| *h == Some(true)))
    }
    /// Puts back each setting that still holds the rule's value; a setting
    /// someone changed since is kept, and the row is marked superseded.
    fn revert(&self, sys: &dyn ActionSys, v: &Value, snap: &Value) -> Result<(), ActionError> {
        let p: RuleParams = params(v)?;
        let s: RuleSnap = snapshot_of(snap)?;
        let k = p.proc.key();
        let [sets, prio, eco, mem] = held(sys, &p)?;
        if let (Some(true), Some(before)) = (sets, &s.cpu_sets) {
            sys.set_default_cpu_sets(k, before)?;
        }
        if let (Some(true), Some(c)) = (prio, s.priority) {
            sys.set_priority_class(k, c)?;
        }
        if let (Some(true), Some(t)) = (eco, s.throttle) {
            sys.set_throttling(k, t)?;
        }
        if let (Some(true), Some(m)) = (mem, s.memory_priority) {
            sys.set_memory_priority(k, m)?;
        }
        if [sets, prio, eco, mem].contains(&Some(false)) {
            return Err(ActionError::PartlySuperseded);
        }
        Ok(())
    }
}

/// For each setting (CPU sets, priority, efficiency, memory priority):
/// None when the rule does not set it, else whether it still holds.
fn held(sys: &dyn ActionSys, p: &RuleParams) -> Result<[Option<bool>; 4], ActionError> {
    let k = p.proc.key();
    Ok([
        match &p.cpu_sets {
            Some(sets) => Some(sorted(sys.default_cpu_sets(k)?) == sorted(sets.clone())),
            None => None,
        },
        match p.priority {
            Some(pr) => Some(sys.priority_class(k)? == pr.class()),
            None => None,
        },
        match p.efficiency {
            Some(on) => Some(eco_is(sys.throttling(k)?, on)),
            None => None,
        },
        match p.memory_priority {
            Some(m) => Some(sys.memory_priority(k)? == m.value()),
            None => None,
        },
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{FakeSys, MemJournal};
    use crate::{Engine, RevertOutcome};
    use verity_core::actions::{JournalStore, ProcKey};

    fn key() -> ProcKey {
        ProcKey {
            pid: 50,
            created: 9,
        }
    }

    fn proc() -> ProcInfo {
        ProcInfo {
            key: key(),
            parent: 4,
            session: 1,
            name: "framegen.exe".into(),
        }
    }

    fn rule() -> Rule {
        serde_json::from_value(json!({
            "id": 3, "enabled": true, "exe": "FrameGen.exe",
            "cpu": {"kind": "cpu_sets", "ids": [256, 257]},
            "priority": "below_normal", "efficiency": true, "memory_priority": "low"
        }))
        .unwrap()
    }

    #[test]
    fn high_and_realtime_cannot_be_written() {
        for bad in ["high", "realtime"] {
            let r = serde_json::from_value::<Rule>(
                json!({"enabled": true, "exe": "a.exe", "priority": bad}),
            );
            assert!(r.is_err(), "{bad}");
        }
    }

    #[test]
    fn validation_wants_a_file_name_and_a_change() {
        assert!(rule().validate().is_ok());
        for exe in ["", r"C:\x\a.exe", "a.bat", "a?.exe", "../a.exe"] {
            let mut r = rule();
            r.exe = exe.into();
            assert!(r.validate().is_err(), "{exe}");
        }
        let empty: Rule = serde_json::from_value(json!({"enabled": true, "exe": "a.exe"})).unwrap();
        assert!(empty.validate().is_err());
        let mut r = rule();
        r.cpu = Cpu::CpuSets { ids: vec![] };
        assert!(r.validate().is_err());
    }

    #[test]
    fn exclusions_cover_windows_core_security_and_verity() {
        let mut p = proc();
        assert_eq!(excluded(&p, 1), None);
        for (name, session) in [
            ("dwm.exe", 1),
            ("MsMpEng.exe", 1),
            ("vgc.exe", 1),
            ("verity-agent.exe", 1),
            ("framegen.exe", 0),
        ] {
            p.name = name.into();
            p.session = session;
            assert!(excluded(&p, 1).is_some(), "{name}");
        }
    }

    #[test]
    fn apply_then_revert_restores_every_value() {
        let sys = FakeSys::default();
        sys.add_proc(key(), 1, "framegen.exe");
        sys.set_prio(key(), NORMAL_PRIORITY, 5);
        let j = MemJournal::default();
        let e = Engine {
            sys: &sys,
            journal: &j,
        };
        let p = rule().params_for(&proc(), None).unwrap();
        let id = e.apply(&RuleApply, p, "rule-3", "").unwrap();
        assert_eq!(sys.sets(key()), vec![256, 257]);
        assert_eq!(sys.prio(key()), (BELOW_NORMAL_PRIORITY, 2));
        assert!(eco_on(sys.throttle(key())));

        let row = j.journal_get(id).unwrap().unwrap();
        assert_eq!(e.revert(&row), RevertOutcome::Reverted);
        assert_eq!(sys.sets(key()), Vec::<u32>::new());
        assert_eq!(sys.prio(key()), (NORMAL_PRIORITY, 5));
        assert_eq!(sys.throttle(key()), Throttle::default());
    }

    #[test]
    fn drift_is_kept_and_marked_superseded() {
        let sys = FakeSys::default();
        sys.add_proc(key(), 1, "framegen.exe");
        let j = MemJournal::default();
        let e = Engine {
            sys: &sys,
            journal: &j,
        };
        let id = e
            .apply(
                &RuleApply,
                rule().params_for(&proc(), None).unwrap(),
                "rule-3",
                "",
            )
            .unwrap();
        // Another tool moves the app to other cores.
        sys.set_default_cpu_sets(key(), &[258]).unwrap();
        let row = j.journal_get(id).unwrap().unwrap();
        assert_eq!(e.revert(&row), RevertOutcome::Superseded);
        assert_eq!(sys.sets(key()), vec![258]);
        // The settings nobody touched are back.
        assert_eq!(sys.prio(key()), (NORMAL_PRIORITY, 5));
        assert_eq!(sys.throttle(key()), Throttle::default());
    }

    #[test]
    fn a_process_at_high_priority_is_left_alone() {
        let sys = FakeSys::default();
        sys.add_proc(key(), 1, "framegen.exe");
        sys.set_prio(key(), 0x80, 5);
        let p = rule().params_for(&proc(), None).unwrap();
        assert!(matches!(
            RuleApply.plan(&sys, &p),
            Err(ActionError::NotApplicable(_))
        ));
    }

    #[test]
    fn presets_resolve_on_this_machine_only() {
        let mut r = rule();
        r.cpu = Cpu::Preset {
            name: "performance_cores".into(),
        };
        assert!(r.params_for(&proc(), None).is_err());
        assert!(r.matches("framegen.exe"));
        assert!(!r.matches("framegen2.exe"));
    }
}
