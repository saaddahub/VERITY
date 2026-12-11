//! Process rules in the service (docs/12-process-rules.md): the engine that
//! applies enabled rules to matching processes and puts them back, and the
//! data the `rules.*`, `topology.get` and `processes.live` methods return.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::Serialize;
use serde_json::{json, Value};
use verity_actions::rules::{excluded, Rule, RuleApply};
use verity_actions::{ActionError, Engine, RevertOutcome};
use verity_core::actions::{
    ActionSys, Executor, JournalFilter, JournalRow, JournalStore, ProcError, ProcInfo, ProcKey,
    Scope,
};
use verity_core::topology::Topology;
use verity_store::Store;
use verity_sys::actions::WinActionSys;

use crate::actions::Locked;

/// Journal transactions of rule applications start with this.
pub const TXN_PREFIX: &str = "rule-";

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn txn(rule: i64) -> String {
    format!("{TXN_PREFIX}{rule}")
}

fn rule_of(row: &JournalRow) -> Option<i64> {
    row.row.txn_id.strip_prefix(TXN_PREFIX)?.parse().ok()
}

fn key_of(row: &JournalRow) -> Option<ProcKey> {
    Some(ProcKey {
        pid: row.row.params.get("pid")?.as_u64()? as u32,
        created: row.row.params.get("created")?.as_u64()?,
    })
}

/// Rules from the store; a body that no longer parses is skipped.
pub fn load(store: &Store) -> Vec<Rule> {
    store
        .rules()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|r| {
            let mut rule: Rule = serde_json::from_str(&r.body).ok()?;
            rule.id = r.id;
            rule.enabled = r.enabled;
            Some(rule)
        })
        .collect()
}

/// Open rule applications, oldest first.
pub fn open_rows(store: &Mutex<Store>) -> Vec<JournalRow> {
    lock(store)
        .journal_list(&JournalFilter {
            scope: Some(Scope::Session),
            executor: Some(Executor::Service),
            open_only: true,
            ..Default::default()
        })
        .unwrap_or_default()
        .into_iter()
        .filter(|r| r.row.txn_id.starts_with(TXN_PREFIX))
        .collect()
}

/// Exe file names of library games, lowercase.
pub fn game_exes(store: &Store) -> HashSet<String> {
    store
        .games()
        .unwrap_or_default()
        .iter()
        .filter_map(|g| Path::new(&g.exe_path).file_name())
        .map(|n| n.to_string_lossy().to_ascii_lowercase())
        .collect()
}

/// Why a rule waits: rules on library games are not applied until the Lab
/// can prove them, and never in strict passive mode (docs/09-safety.md §2).
pub fn paused_reason(rule: &Rule, games: &HashSet<String>) -> Option<&'static str> {
    games
        .contains(&rule.exe.to_ascii_lowercase())
        .then_some("This is a game. Rules on games wait until the Lab can prove them; Verity opens no handle to it.")
}

pub struct RuleEngine {
    store: Arc<Mutex<Store>>,
    rules: Vec<Rule>,
    games: HashSet<String>,
    topo: Option<Topology>,
    /// Applications already tried, kept so a panic or a refusal is not
    /// undone by trying again. A new process instance is a new key.
    tried: HashSet<(i64, ProcKey)>,
    last_sync: Option<Instant>,
}

impl RuleEngine {
    pub fn new(store: Arc<Mutex<Store>>) -> Self {
        let topo = verity_sys::topology::topology()
            .map_err(|e| tracing::warn!("cpu topology unavailable: {e}"))
            .ok();
        let mut e = Self {
            store,
            rules: Vec::new(),
            games: HashSet::new(),
            topo,
            tried: HashSet::new(),
            last_sync: None,
        };
        e.reload();
        e
    }

    pub fn reload(&mut self) {
        let s = lock(&self.store);
        self.rules = load(&s);
        self.games = game_exes(&s);
        drop(s);
        let live: HashSet<i64> = self
            .rules
            .iter()
            .filter(|r| r.enabled)
            .map(|r| r.id)
            .collect();
        self.tried.retain(|(id, _)| live.contains(id));
    }

    fn active(&self) -> impl Iterator<Item = &Rule> {
        self.rules
            .iter()
            .filter(|r| r.enabled && paused_reason(r, &self.games).is_none())
    }

    fn with_engine<R>(&self, f: impl FnOnce(&Engine) -> R) -> R {
        let journal = Locked(&self.store);
        f(&Engine {
            sys: &WinActionSys,
            journal: &journal,
        })
    }

    fn apply_one(&mut self, rule: &Rule, p: &ProcInfo) {
        if !self.tried.insert((rule.id, p.key)) || excluded(p, std::process::id()).is_some() {
            return;
        }
        let params = match rule.params_for(p, self.topo.as_ref()) {
            Ok(v) => v,
            Err(e) => {
                tracing::info!(rule = rule.id, "rule not applied: {e}");
                return;
            }
        };
        match self.with_engine(|eng| eng.apply(&RuleApply, params, &txn(rule.id), "")) {
            Ok(id) => tracing::info!(rule = rule.id, id, pid = p.key.pid, "rule applied"),
            Err(ActionError::NotApplicable(_)) | Err(ActionError::Proc(ProcError::Gone)) => {}
            Err(ActionError::Proc(ProcError::Denied)) => {
                tracing::info!(rule = rule.id, name = %p.name, "Windows does not allow changing this app")
            }
            Err(e) => tracing::warn!(rule = rule.id, "rule apply failed: {e}"),
        }
    }

    /// A process started (from the process watch).
    pub fn on_start(&mut self, pid: u32, created: u64, image: &str) {
        let name = verity_telemetry::kernel::file_name(image);
        let Some(rule) = self.active().find(|r| r.matches(name)).cloned() else {
            return;
        };
        // The session id comes from the process list, which opens no process.
        let Some(p) = WinActionSys.processes().ok().and_then(|ps| {
            ps.into_iter()
                .find(|p| p.key.pid == pid && p.key.created == created)
        }) else {
            return;
        };
        self.apply_one(&rule, &p);
    }

    /// Puts back what rules that are off or gone changed, closes rows of
    /// exited processes, and applies enabled rules to running matches.
    pub fn sync(&mut self) {
        self.last_sync = Some(Instant::now());
        let open = open_rows(&self.store);
        let rules: Vec<Rule> = self.active().cloned().collect();
        if open.is_empty() && rules.is_empty() {
            return;
        }
        let procs = match WinActionSys.processes() {
            Ok(p) => p,
            Err(e) => {
                tracing::warn!("process list unavailable: {e}");
                return;
            }
        };
        let alive: HashSet<ProcKey> = procs.iter().map(|p| p.key).collect();
        let active: HashSet<i64> = rules.iter().map(|r| r.id).collect();
        let stale: Vec<JournalRow> = open
            .iter()
            .filter(|r| {
                !rule_of(r).is_some_and(|id| active.contains(&id))
                    || !key_of(r).is_some_and(|k| alive.contains(&k))
            })
            .cloned()
            .collect();
        if !stale.is_empty() {
            self.with_engine(|eng| eng.revert_all(&stale));
        }
        for rule in &rules {
            for p in procs.iter().filter(|p| rule.matches(&p.name)) {
                self.apply_one(rule, p);
            }
        }
    }

    /// Every 30 s from the runner's tick, and only when there is work.
    pub fn tick(&mut self) {
        if self.last_sync.is_none_or(|t| t.elapsed().as_secs() >= 30) {
            self.sync();
        }
    }

    /// Service stop and suspend: every rule application is put back. After a
    /// suspend the next sync applies the rules again.
    pub fn revert_all(&mut self, reapply: bool) -> Vec<(i64, RevertOutcome)> {
        let open = open_rows(&self.store);
        let out = self.with_engine(|eng| eng.revert_all(&open));
        if reapply {
            self.tried.clear();
        }
        out
    }
}

/* ---------------- processes.live ---------------- */

#[derive(Serialize)]
struct LiveProc {
    pid: u32,
    name: String,
    cpu_pct: Option<f64>,
    priority: &'static str,
    rule: Option<i64>,
    /// The CPU sets a rule gave it; None for all cores.
    cpu_sets: Option<Vec<u32>>,
    /// Why no rule can touch it.
    excluded: Option<&'static str>,
}

fn priority_label(base: i32) -> &'static str {
    match base {
        i32::MIN..=4 => "idle",
        5..=6 => "below_normal",
        7..=9 => "normal",
        10..=12 => "above_normal",
        13..=23 => "high",
        _ => "realtime",
    }
}

/// CPU time from the previous call, for CPU % between two calls.
#[derive(Default)]
pub struct CpuSampler {
    last: Option<(Instant, HashMap<ProcKey, u64>)>,
}

impl CpuSampler {
    /// Every process with CPU % since the previous call (None on the first).
    /// Reads two snapshots that open no process (docs/09-safety.md §2).
    pub fn live(&mut self, store: &Mutex<Store>, logical: usize) -> Result<Value, String> {
        let procs = WinActionSys.processes().map_err(|e| e.to_string())?;
        let snap = verity_sys::undocumented::process_snapshot()
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        let now = Instant::now();
        let by_key: HashMap<ProcKey, (u64, i32)> = snap
            .iter()
            .map(|s| {
                (
                    ProcKey {
                        pid: s.pid,
                        created: s.created,
                    },
                    (s.cpu, s.base_priority),
                )
            })
            .collect();
        let ruled: HashMap<ProcKey, (i64, Option<Vec<u32>>)> = open_rows(store)
            .iter()
            .filter_map(|r| {
                let sets =
                    r.row.params.get("cpu_sets").and_then(|v| {
                        serde_json::from_value::<Option<Vec<u32>>>(v.clone()).ok()?
                    });
                Some((key_of(r)?, (rule_of(r)?, sets)))
            })
            .collect();
        let prev = self.last.take();
        let span = prev
            .as_ref()
            .map(|(t, _)| now.duration_since(*t).as_secs_f64() * 1e7 * logical.max(1) as f64);
        let own = std::process::id();
        let mut out: Vec<LiveProc> = procs
            .iter()
            .filter(|p| p.key.pid != 0)
            .map(|p| {
                let (cpu, base) = by_key.get(&p.key).copied().unwrap_or((0, 8));
                let pct = match (&prev, span) {
                    (Some((_, before)), Some(span)) if span > 0.0 => before
                        .get(&p.key)
                        .map(|b| (cpu.saturating_sub(*b) as f64 / span * 100.0).min(100.0)),
                    _ => None,
                };
                let (rule, cpu_sets) = ruled.get(&p.key).cloned().unzip();
                LiveProc {
                    pid: p.key.pid,
                    name: p.name.clone(),
                    cpu_pct: pct.map(|v| (v * 10.0).round() / 10.0),
                    priority: priority_label(base),
                    rule,
                    cpu_sets: cpu_sets.flatten(),
                    excluded: excluded(p, own),
                }
            })
            .collect();
        out.sort_by(|a, b| {
            b.cpu_pct
                .unwrap_or(0.0)
                .total_cmp(&a.cpu_pct.unwrap_or(0.0))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        self.last = Some((now, by_key.into_iter().map(|(k, v)| (k, v.0)).collect()));
        Ok(json!({ "processes": out, "logical": logical }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_labels_follow_base_priority() {
        assert_eq!(priority_label(4), "idle");
        assert_eq!(priority_label(6), "below_normal");
        assert_eq!(priority_label(8), "normal");
        assert_eq!(priority_label(10), "above_normal");
        assert_eq!(priority_label(13), "high");
        assert_eq!(priority_label(24), "realtime");
    }

    #[test]
    fn rule_rows_name_their_rule() {
        assert_eq!(txn(7), "rule-7");
    }
}
