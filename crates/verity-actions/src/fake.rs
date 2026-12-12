//! In-memory Windows and journal for unit tests.

use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

use verity_core::actions::{
    ActionSys, DisplayMode, JournalFilter, JournalRow, JournalState, JournalStore, NewJournalRow,
    ProcError, ProcInfo, ProcKey, QosPolicy, RegValue, StartupItem, Throttle,
};
use verity_core::OsError;

#[derive(Default)]
struct State {
    procs: BTreeMap<u32, (ProcInfo, Throttle, Vec<u32>)>,
    listings: usize,
    denied: Vec<u32>,
    fail_sets: bool,
    efficiency: Option<Vec<u32>>,
    ac: Option<bool>,
    overlay: Option<String>,
    reg: HashMap<(String, String), RegValue>,
    startup: Vec<StartupItem>,
    modes: Vec<DisplayMode>,
    current: Option<DisplayMode>,
    services: HashMap<String, bool>,
    memory: Option<verity_core::actions::MemoryLists>,
    purges: usize,
    ifeo: HashMap<String, u32>,
    /// Priority class and memory priority per pid; Normal and 5 when unset.
    prio: HashMap<u32, (u32, u32)>,
    machine_reg: HashMap<(String, String), RegValue>,
    qos: HashMap<String, QosPolicy>,
    fw: HashMap<String, String>,
    paths: HashMap<String, String>,
    /// Power plans: GUID to processor setting values; and the active one.
    schemes: HashMap<String, HashMap<String, u32>>,
    active: String,
    hags: Option<bool>,
}

#[derive(Default)]
pub struct FakeSys(Mutex<State>);

fn os(api: &'static str) -> OsError {
    OsError { api, code: 5 }
}

impl FakeSys {
    fn s(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }
    pub fn add_proc(&self, key: ProcKey, session: u32, name: &str) {
        self.add_child(key, session, name, 4);
    }
    pub fn add_child(&self, key: ProcKey, session: u32, name: &str, parent: u32) {
        let info = ProcInfo {
            key,
            parent,
            session,
            name: name.into(),
        };
        self.s()
            .procs
            .insert(key.pid, (info, Throttle::default(), Vec::new()));
    }
    /// How many times the process list was read (it is slow on real Windows).
    pub fn listings(&self) -> usize {
        self.s().listings
    }
    pub fn remove_proc(&self, pid: u32) {
        self.s().procs.remove(&pid);
    }
    pub fn deny(&self, pid: u32) {
        self.s().denied.push(pid);
    }
    pub fn fail_sets(&self, on: bool) {
        self.s().fail_sets = on;
    }
    pub fn throttle(&self, k: ProcKey) -> Throttle {
        self.s().procs[&k.pid].1
    }
    pub fn set_throttle(&self, k: ProcKey, t: Throttle) {
        self.s().procs.get_mut(&k.pid).unwrap().1 = t;
    }
    pub fn sets(&self, k: ProcKey) -> Vec<u32> {
        self.s().procs[&k.pid].2.clone()
    }
    pub fn add_path(&self, exe: &str, path: &str) {
        self.s().paths.insert(exe.to_ascii_lowercase(), path.into());
    }
    pub fn machine_value(&self, key: &str, name: &str) -> Option<RegValue> {
        self.s()
            .machine_reg
            .get(&(key.into(), name.into()))
            .cloned()
    }
    pub fn qos(&self, name: &str) -> Option<QosPolicy> {
        self.s().qos.get(name).cloned()
    }
    pub fn edit_qos(&self, name: &str, p: QosPolicy) {
        self.s().qos.insert(name.into(), p);
    }
    pub fn set_efficiency(&self, e: Option<Vec<u32>>) {
        self.s().efficiency = e;
    }
    pub fn set_memory(&self, total: u64, available: u64, standby: u64) {
        self.s().memory = Some(verity_core::actions::MemoryLists {
            total,
            available,
            standby,
        });
    }
    pub fn ifeo(&self, exe: &str) -> Option<u32> {
        self.s().ifeo.get(&exe.to_ascii_lowercase()).copied()
    }
    /// (priority class, memory priority) of a process.
    pub fn prio(&self, k: ProcKey) -> (u32, u32) {
        self.s()
            .prio
            .get(&k.pid)
            .copied()
            .unwrap_or((verity_core::actions::NORMAL_PRIORITY, 5))
    }
    pub fn set_prio(&self, k: ProcKey, class: u32, memory: u32) {
        self.s().prio.insert(k.pid, (class, memory));
    }
    pub fn purges(&self) -> usize {
        self.s().purges
    }
    /// Installs (or changes the state of) a service.
    pub fn set_service(&self, name: &str, running: bool) {
        self.s().services.insert(name.into(), running);
    }
    /// Adds power plan `guid` with these processor values and makes it active.
    pub fn set_scheme(&self, guid: &str, values: &[(&str, u32)]) {
        let mut s = self.s();
        s.schemes.insert(
            guid.into(),
            values.iter().map(|(k, v)| (k.to_string(), *v)).collect(),
        );
        s.active = guid.into();
    }
    pub fn set_hags(&self, v: Option<bool>) {
        self.s().hags = v;
    }
    pub fn has_scheme(&self, guid: &str) -> bool {
        self.s().schemes.contains_key(guid)
    }
    pub fn set_power(&self, ac: Option<bool>, overlay: Option<&str>) {
        let mut s = self.s();
        s.ac = ac;
        s.overlay = overlay.map(str::to_string);
    }
    pub fn overlay(&self) -> Option<String> {
        self.s().overlay.clone()
    }
    pub fn reg(&self, key: &str, name: &str) -> Option<RegValue> {
        self.s().reg.get(&(key.into(), name.into())).cloned()
    }
    pub fn put_reg(&self, key: &str, name: &str, v: RegValue) {
        self.s().reg.insert((key.into(), name.into()), v);
    }
    pub fn set_startup(&self, items: Vec<StartupItem>) {
        self.s().startup = items;
    }
    pub fn set_display(&self, current: DisplayMode, modes: Vec<DisplayMode>) {
        let mut s = self.s();
        s.current = Some(current);
        s.modes = modes;
    }
    pub fn hz(&self) -> u32 {
        self.s().current.unwrap().hz
    }

    fn live(&self, k: ProcKey) -> Result<(), ProcError> {
        let s = self.s();
        match s.procs.get(&k.pid) {
            Some((i, _, _)) if i.key == k => {}
            _ => return Err(ProcError::Gone),
        }
        if s.denied.contains(&k.pid) {
            return Err(ProcError::Denied);
        }
        Ok(())
    }
}

impl ActionSys for FakeSys {
    fn processes(&self) -> Result<Vec<ProcInfo>, OsError> {
        let mut s = self.s();
        s.listings += 1;
        Ok(s.procs.values().map(|p| p.0.clone()).collect())
    }
    fn throttling(&self, p: ProcKey) -> Result<Throttle, ProcError> {
        self.live(p)?;
        Ok(self.throttle(p))
    }
    fn set_throttling(&self, p: ProcKey, t: Throttle) -> Result<(), ProcError> {
        self.live(p)?;
        if self.s().fail_sets && t.state != 0 {
            return Err(ProcError::Os(os("SetProcessInformation")));
        }
        self.set_throttle(p, t);
        Ok(())
    }
    fn default_cpu_sets(&self, p: ProcKey) -> Result<Vec<u32>, ProcError> {
        self.live(p)?;
        Ok(self.sets(p))
    }
    fn set_default_cpu_sets(&self, p: ProcKey, sets: &[u32]) -> Result<(), ProcError> {
        self.live(p)?;
        self.s().procs.get_mut(&p.pid).unwrap().2 = sets.to_vec();
        Ok(())
    }
    fn base_priority(&self, p: ProcKey) -> Result<i32, ProcError> {
        self.live(p)?;
        Ok(match self.prio(p).0 {
            0x40 => 4,
            0x4000 => 6,
            0x8000 => 10,
            0x80 => 13,
            0x100 => 24,
            _ => 8,
        })
    }
    fn priority_class(&self, p: ProcKey) -> Result<u32, ProcError> {
        self.live(p)?;
        Ok(self.prio(p).0)
    }
    fn set_priority_class(&self, p: ProcKey, class: u32) -> Result<(), ProcError> {
        self.live(p)?;
        assert!(verity_core::actions::settable_priority(class), "{class:#x}");
        let m = self.prio(p).1;
        self.set_prio(p, class, m);
        Ok(())
    }
    fn memory_priority(&self, p: ProcKey) -> Result<u32, ProcError> {
        self.live(p)?;
        Ok(self.prio(p).1)
    }
    fn set_memory_priority(&self, p: ProcKey, priority: u32) -> Result<(), ProcError> {
        self.live(p)?;
        let c = self.prio(p).0;
        self.set_prio(p, c, priority);
        Ok(())
    }
    fn efficiency_cpu_sets(&self) -> Result<Option<Vec<u32>>, OsError> {
        Ok(self.s().efficiency.clone())
    }
    fn on_ac(&self) -> Result<Option<bool>, OsError> {
        Ok(self.s().ac)
    }
    fn power_overlay(&self) -> Result<Option<String>, OsError> {
        Ok(self.s().overlay.clone())
    }
    fn set_power_overlay(&self, guid: &str) -> Result<(), OsError> {
        let mut s = self.s();
        if s.overlay.is_none() {
            return Err(os("PowerSetActiveOverlayScheme"));
        }
        s.overlay = Some(guid.into());
        Ok(())
    }
    fn hags(&self) -> Result<Option<bool>, OsError> {
        Ok(self.s().hags)
    }
    fn active_scheme(&self) -> Result<String, OsError> {
        Ok(self.s().active.clone())
    }
    fn set_active_scheme(&self, guid: &str) -> Result<(), OsError> {
        let mut s = self.s();
        if !s.schemes.contains_key(guid) {
            return Err(os("PowerSetActiveScheme"));
        }
        s.active = guid.into();
        Ok(())
    }
    fn scheme_value(&self, scheme: &str, setting: &str) -> Result<Option<u32>, OsError> {
        Ok(self
            .s()
            .schemes
            .get(scheme)
            .and_then(|m| m.get(setting).copied()))
    }
    fn make_session_scheme(&self, from: &str, values: &[(&str, u32)]) -> Result<(), OsError> {
        let mut s = self.s();
        let mut copy = s
            .schemes
            .get(from)
            .cloned()
            .ok_or(os("PowerDuplicateScheme"))?;
        for (k, v) in values {
            copy.insert(k.to_string(), *v);
        }
        s.schemes
            .insert(verity_core::actions::SESSION_SCHEME.into(), copy);
        Ok(())
    }
    fn delete_session_scheme(&self) -> Result<(), OsError> {
        let mut s = self.s();
        if s.active == verity_core::actions::SESSION_SCHEME {
            return Err(os("PowerDeleteScheme"));
        }
        s.schemes.remove(verity_core::actions::SESSION_SCHEME);
        Ok(())
    }
    fn reg_get(&self, key: &str, name: &str) -> Result<Option<RegValue>, OsError> {
        Ok(self.reg(key, name))
    }
    fn reg_set(&self, key: &str, name: &str, v: &RegValue) -> Result<(), OsError> {
        self.put_reg(key, name, v.clone());
        Ok(())
    }
    fn reg_delete(&self, key: &str, name: &str) -> Result<(), OsError> {
        self.s().reg.remove(&(key.into(), name.into()));
        Ok(())
    }
    fn startup_items(&self) -> Result<Vec<StartupItem>, OsError> {
        Ok(self.s().startup.clone())
    }
    fn primary_display(&self) -> Result<String, OsError> {
        Ok(r"\\.\DISPLAY1".into())
    }
    fn display_mode(&self, _: &str) -> Result<DisplayMode, OsError> {
        self.s().current.ok_or_else(|| os("EnumDisplaySettingsW"))
    }
    fn display_modes(&self, _: &str) -> Result<Vec<DisplayMode>, OsError> {
        Ok(self.s().modes.clone())
    }
    fn set_display_hz(&self, _: &str, hz: u32) -> Result<(), OsError> {
        let mut s = self.s();
        let cur = s.current.ok_or_else(|| os("ChangeDisplaySettingsExW"))?;
        if !s
            .modes
            .iter()
            .any(|m| m.hz == hz && m.width == cur.width && m.height == cur.height)
        {
            return Err(os("ChangeDisplaySettingsExW"));
        }
        s.current = Some(DisplayMode { hz, ..cur });
        Ok(())
    }
    fn service_running(&self, name: &str) -> Result<Option<bool>, OsError> {
        Ok(self.s().services.get(name).copied())
    }
    fn set_service_running(&self, name: &str, run: bool) -> Result<(), OsError> {
        match self.s().services.get_mut(name) {
            Some(r) => {
                *r = run;
                Ok(())
            }
            None => Err(OsError {
                api: "OpenServiceW",
                code: 1060,
            }),
        }
    }
    fn memory_lists(&self) -> Result<verity_core::actions::MemoryLists, OsError> {
        self.s().memory.ok_or_else(|| os("GlobalMemoryStatusEx"))
    }
    fn ifeo_priority(&self, exe: &str) -> Result<Option<u32>, OsError> {
        Ok(self.ifeo(exe))
    }
    fn machine_reg_get(&self, key: &str, name: &str) -> Result<Option<RegValue>, OsError> {
        Ok(self
            .s()
            .machine_reg
            .get(&(key.into(), name.into()))
            .cloned())
    }
    fn machine_reg_set(&self, key: &str, name: &str, v: &RegValue) -> Result<(), OsError> {
        self.s()
            .machine_reg
            .insert((key.into(), name.into()), v.clone());
        Ok(())
    }
    fn machine_reg_delete(&self, key: &str, name: &str) -> Result<(), OsError> {
        self.s().machine_reg.remove(&(key.into(), name.into()));
        Ok(())
    }
    fn qos_policy(&self, name: &str) -> Result<Option<QosPolicy>, OsError> {
        Ok(self.s().qos.get(name).cloned())
    }
    fn set_qos_policy(&self, name: &str, p: Option<&QosPolicy>) -> Result<(), OsError> {
        match p {
            Some(p) => self.s().qos.insert(name.into(), p.clone()),
            None => self.s().qos.remove(name),
        };
        Ok(())
    }
    fn fw_block(&self, name: &str) -> Result<Option<String>, OsError> {
        Ok(self.s().fw.get(name).cloned())
    }
    fn set_fw_block(&self, name: &str, app: Option<&str>) -> Result<(), OsError> {
        match app {
            Some(a) => self.s().fw.insert(name.into(), a.into()),
            None => self.s().fw.remove(name),
        };
        Ok(())
    }
    fn exe_path(&self, exe: &str) -> Result<Option<String>, OsError> {
        Ok(self.s().paths.get(&exe.to_ascii_lowercase()).cloned())
    }
    fn set_ifeo_priority(&self, exe: &str, class: Option<u32>) -> Result<(), OsError> {
        let key = exe.to_ascii_lowercase();
        match class {
            Some(c) => self.s().ifeo.insert(key, c),
            None => self.s().ifeo.remove(&key),
        };
        Ok(())
    }
    fn purge_standby(&self) -> Result<bool, OsError> {
        let mut s = self.s();
        s.purges += 1;
        if let Some(m) = &mut s.memory {
            m.standby = 0;
        }
        Ok(true)
    }
}

#[derive(Default)]
pub struct MemJournal {
    rows: Mutex<Vec<JournalRow>>,
    seen: Mutex<HashMap<i64, Vec<&'static str>>>,
}

impl MemJournal {
    pub fn states_seen(&self, id: i64) -> Vec<&'static str> {
        self.seen
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .unwrap_or_default()
    }
}

impl JournalStore for MemJournal {
    fn journal_insert(&self, row: &NewJournalRow) -> Result<i64, String> {
        let mut rows = self.rows.lock().unwrap();
        let id = rows.len() as i64 + 1;
        rows.push(JournalRow {
            id,
            row: row.clone(),
            state: JournalState::Pending,
            created_utc: "now".into(),
            applied_utc: None,
            reverted_utc: None,
            error: None,
        });
        self.seen
            .lock()
            .unwrap()
            .entry(id)
            .or_default()
            .push("pending");
        Ok(id)
    }
    fn journal_set_state(
        &self,
        id: i64,
        state: JournalState,
        error: Option<&str>,
    ) -> Result<(), String> {
        let mut rows = self.rows.lock().unwrap();
        let r = rows.iter_mut().find(|r| r.id == id).ok_or("no row")?;
        r.state = state;
        r.error = error.map(str::to_string);
        self.seen
            .lock()
            .unwrap()
            .entry(id)
            .or_default()
            .push(state.as_str());
        Ok(())
    }
    fn journal_get(&self, id: i64) -> Result<Option<JournalRow>, String> {
        Ok(self
            .rows
            .lock()
            .unwrap()
            .iter()
            .find(|r| r.id == id)
            .cloned())
    }
    fn journal_list(&self, f: &JournalFilter) -> Result<Vec<JournalRow>, String> {
        Ok(self
            .rows
            .lock()
            .unwrap()
            .iter()
            .filter(|r| f.txn_id.is_none_or(|t| r.row.txn_id == t))
            .filter(|r| f.scope.is_none_or(|s| r.row.scope == s))
            .filter(|r| f.executor.is_none_or(|e| r.row.executor == e))
            .filter(|r| f.owner.is_none_or(|o| r.row.owner == o))
            .filter(|r| !f.open_only || r.state.open())
            .cloned()
            .collect())
    }
}
