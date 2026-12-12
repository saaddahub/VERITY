//! Network actions (docs/13-network.md): per-app QoS policies and firewall
//! block rules, the Delivery Optimization background limit during a game
//! session, and the "Do not use NLA" switch DSCP needs outside a domain.
//! Every policy and rule carries Verity's name, so undo removes only what
//! Verity added.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use verity_core::actions::{ActionSys, Executor, QosPolicy, RegValue, Scope};

use crate::catalog::na;
use crate::{params, snapshot_of, Action, ActionError, ActionInfo, Risk};

/// A bare file name like `app.exe`, lowercased.
pub(crate) fn exe_name(v: &Value) -> Result<String, ActionError> {
    let exe = v["exe"].as_str().unwrap_or_default();
    // The Windows layer checks the name strictly too; this is the plain-words error.
    if exe.is_empty()
        || exe.len() > 260
        || exe.contains(['\\', '/', ':', '\0'])
        || !exe.to_ascii_lowercase().ends_with(".exe")
    {
        return Err(ActionError::Params(
            "exe must be a file name like app.exe".into(),
        ));
    }
    Ok(exe.to_ascii_lowercase())
}

/// The QoS policy name for an app: one Verity policy per app at a time.
pub fn policy_name(exe: &str) -> String {
    format!("Verity-{}", exe.to_ascii_lowercase())
}

/// The firewall rule name for an app; Windows adds " (in)" and " (out)".
pub fn rule_name(exe: &str) -> String {
    format!("Verity: {}", exe.to_ascii_lowercase())
}

fn no_policy_yet(sys: &dyn ActionSys, exe: &str) -> Result<(), ActionError> {
    if sys.qos_policy(&policy_name(exe))?.is_some() {
        return Err(na(format!(
            "{exe} already has a Verity network level; undo it first"
        )));
    }
    Ok(())
}

/* ---------------- net.app_dscp ---------------- */

pub struct AppDscp;

static APP_DSCP: ActionInfo = ActionInfo {
    id: "net.app_dscp",
    title: "Mark an app's uploads as urgent",
    scope: Scope::Persistent,
    executor: Executor::Service,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: false,
    what: "Adds a Windows QoS policy that tags the app's outgoing packets with a priority value (DSCP).",
    why: "On Wi-Fi with QoS support, tagged packets are sent ahead of others, which can lower latency for games and calls.",
    downside: "Most home routers ignore the tag on the internet side, so the effect may be nothing. Downloads are not affected.",
    undo: "Verity removes its policy at any time; your own policies are never touched.",
};

#[derive(Serialize, Deserialize)]
struct DscpParams {
    exe: String,
    dscp: u8,
}

/// Snapshot of a policy action: nothing existed before (plan refuses otherwise).
#[derive(Serialize, Deserialize)]
struct NoneBefore {}

fn dscp_policy(p: &DscpParams) -> QosPolicy {
    QosPolicy {
        app: p.exe.clone(),
        dscp: Some(p.dscp),
        throttle_bps: None,
    }
}

impl Action for AppDscp {
    fn info(&self) -> &'static ActionInfo {
        &APP_DSCP
    }
    fn prepare(&self, _: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
        let exe = exe_name(&v)?;
        let p: DscpParams = params(&v)?;
        if p.dscp > 63 {
            return Err(ActionError::Params("dscp must be 0 to 63".into()));
        }
        Ok(json!(DscpParams { exe, dscp: p.dscp }))
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: DscpParams = params(v)?;
        no_policy_yet(sys, &p.exe)?;
        Ok(format!(
            "QoS policy \"{}\" (localhost store): app {}, DSCP {}",
            policy_name(&p.exe),
            p.exe,
            p.dscp
        ))
    }
    fn snapshot(&self, _: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        Ok(json!(NoneBefore {}))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: DscpParams = params(v)?;
        Ok(sys.set_qos_policy(&policy_name(&p.exe), Some(&dscp_policy(&p)))?)
    }
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: DscpParams = params(v)?;
        Ok(sys.qos_policy(&policy_name(&p.exe))? == Some(dscp_policy(&p)))
    }
    fn revert(&self, sys: &dyn ActionSys, v: &Value, _: &Value) -> Result<(), ActionError> {
        let p: DscpParams = params(v)?;
        Ok(sys.set_qos_policy(&policy_name(&p.exe), None)?)
    }
}

/* ---------------- net.app_upload_limit ---------------- */

/// DSCP CS1 ("lower effort"), set with every upload limit (docs/13 "Low").
pub const DSCP_LOW: u8 = 8;

pub struct AppUploadLimit;

static APP_UPLOAD_LIMIT: ActionInfo = ActionInfo {
    id: "net.app_upload_limit",
    title: "Limit an app's upload speed",
    scope: Scope::Persistent,
    executor: Executor::Service,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: false,
    what: "Adds a Windows QoS policy that caps the app's upload speed and tags its packets as low priority.",
    why: "A backup, cloud sync or upload no longer fills the connection, so games and calls keep low latency.",
    downside: "The app uploads more slowly. Downloads cannot be limited without a driver.",
    undo: "Verity removes its policy at any time; your own policies are never touched.",
};

#[derive(Serialize, Deserialize)]
struct LimitParams {
    exe: String,
    /// Kilobytes (1000 bytes) per second.
    kb_per_s: u32,
}

fn limit_policy(p: &LimitParams) -> QosPolicy {
    QosPolicy {
        app: p.exe.clone(),
        dscp: Some(DSCP_LOW),
        throttle_bps: Some(u64::from(p.kb_per_s) * 8000),
    }
}

impl Action for AppUploadLimit {
    fn info(&self) -> &'static ActionInfo {
        &APP_UPLOAD_LIMIT
    }
    fn prepare(&self, _: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
        let exe = exe_name(&v)?;
        let p: LimitParams = params(&v)?;
        if !(8..=125_000).contains(&p.kb_per_s) {
            return Err(ActionError::Params(
                "kb_per_s must be 8 to 125000 (1 Gbit/s)".into(),
            ));
        }
        Ok(json!(LimitParams {
            exe,
            kb_per_s: p.kb_per_s
        }))
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: LimitParams = params(v)?;
        no_policy_yet(sys, &p.exe)?;
        Ok(format!(
            "QoS policy \"{}\" (localhost store): app {}, upload limit {} KB/s ({} bit/s), DSCP {DSCP_LOW}",
            policy_name(&p.exe),
            p.exe,
            p.kb_per_s,
            u64::from(p.kb_per_s) * 8000
        ))
    }
    fn snapshot(&self, _: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        Ok(json!(NoneBefore {}))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: LimitParams = params(v)?;
        Ok(sys.set_qos_policy(&policy_name(&p.exe), Some(&limit_policy(&p)))?)
    }
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: LimitParams = params(v)?;
        Ok(sys.qos_policy(&policy_name(&p.exe))? == Some(limit_policy(&p)))
    }
    fn revert(&self, sys: &dyn ActionSys, v: &Value, _: &Value) -> Result<(), ActionError> {
        let p: LimitParams = params(v)?;
        Ok(sys.set_qos_policy(&policy_name(&p.exe), None)?)
    }
}

/* ---------------- net.app_block ---------------- */

pub struct AppBlock;

static APP_BLOCK: ActionInfo = ActionInfo {
    id: "net.app_block",
    title: "Block an app from the network",
    scope: Scope::Persistent,
    executor: Executor::Service,
    risk: Risk::Medium,
    needs_reboot: false,
    default_enabled: false,
    what: "Adds two Windows Firewall rules that block the app's incoming and outgoing connections.",
    why: "Stops an app you do not need online from using the connection at all.",
    downside: "The app cannot use the internet or the local network until you unblock it.",
    undo: "Verity removes its two rules at any time; your own rules are never touched.",
};

#[derive(Serialize, Deserialize)]
struct BlockParams {
    exe: String,
    /// Filled in by `prepare` from the running program; never from a client.
    path: String,
}

/// Windows' own programs (svchost.exe and friends) carry the network for
/// everything else, so they are never blocked.
fn in_windows_dir(path: &str) -> bool {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let root = format!("{}\\", root.trim_end_matches('\\')).to_ascii_lowercase();
    path.to_ascii_lowercase().starts_with(&root)
}

impl Action for AppBlock {
    fn info(&self) -> &'static ActionInfo {
        &APP_BLOCK
    }
    fn prepare(&self, sys: &dyn ActionSys, v: Value) -> Result<Value, ActionError> {
        let exe = exe_name(&v)?;
        if exe.starts_with("verity") {
            return Err(na("Verity does not block itself"));
        }
        let path = sys
            .exe_path(&exe)?
            .ok_or_else(|| na(format!("start {exe} once so Verity can find its file")))?;
        if in_windows_dir(&path) {
            return Err(na(format!(
                "{exe} is part of Windows; blocking it can cut off every app"
            )));
        }
        Ok(json!(BlockParams { exe, path }))
    }
    fn plan(&self, sys: &dyn ActionSys, v: &Value) -> Result<String, ActionError> {
        let p: BlockParams = params(v)?;
        if sys.fw_block(&rule_name(&p.exe))?.is_some() {
            return Err(na(format!("{} is already blocked by Verity", p.exe)));
        }
        Ok(format!(
            "Windows Firewall: block rules \"{0} (in)\" and \"{0} (out)\" for {1}",
            rule_name(&p.exe),
            p.path
        ))
    }
    fn snapshot(&self, _: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        Ok(json!(NoneBefore {}))
    }
    fn apply(&self, sys: &dyn ActionSys, v: &Value) -> Result<(), ActionError> {
        let p: BlockParams = params(v)?;
        Ok(sys.set_fw_block(&rule_name(&p.exe), Some(&p.path))?)
    }
    fn applied(&self, sys: &dyn ActionSys, v: &Value) -> Result<bool, ActionError> {
        let p: BlockParams = params(v)?;
        Ok(sys
            .fw_block(&rule_name(&p.exe))?
            .is_some_and(|a| a.eq_ignore_ascii_case(&p.path)))
    }
    fn revert(&self, sys: &dyn ActionSys, v: &Value, _: &Value) -> Result<(), ActionError> {
        let p: BlockParams = params(v)?;
        Ok(sys.set_fw_block(&rule_name(&p.exe), None)?)
    }
}

/* ---------------- machine registry values ---------------- */

#[derive(Serialize, Deserialize)]
struct MachineSnap {
    value: Option<RegValue>,
}

/// One HKLM value set for the change and put back on undo.
struct MachineValue {
    key: &'static str,
    name: &'static str,
    value: fn() -> RegValue,
    already: &'static str,
}

impl MachineValue {
    fn plan(&self, sys: &dyn ActionSys) -> Result<String, ActionError> {
        let cur = sys.machine_reg_get(self.key, self.name)?;
        if cur == Some((self.value)()) {
            return Err(na(self.already));
        }
        Ok(format!(
            "HKLM\\{}: {} = {:?} (was {})",
            self.key,
            self.name,
            (self.value)(),
            cur.map_or("not set".into(), |c| format!("{c:?}"))
        ))
    }
    fn snapshot(&self, sys: &dyn ActionSys) -> Result<Value, ActionError> {
        Ok(json!(MachineSnap {
            value: sys.machine_reg_get(self.key, self.name)?
        }))
    }
    fn apply(&self, sys: &dyn ActionSys) -> Result<(), ActionError> {
        Ok(sys.machine_reg_set(self.key, self.name, &(self.value)())?)
    }
    fn applied(&self, sys: &dyn ActionSys) -> Result<bool, ActionError> {
        Ok(sys.machine_reg_get(self.key, self.name)? == Some((self.value)()))
    }
    fn revert(&self, sys: &dyn ActionSys, snap: &Value) -> Result<(), ActionError> {
        let s: MachineSnap = snapshot_of(snap)?;
        match s.value {
            Some(v) => sys.machine_reg_set(self.key, self.name, &v)?,
            None => sys.machine_reg_delete(self.key, self.name)?,
        }
        Ok(())
    }
}

/* ---------------- net.do_background_limit ---------------- */

/// Delivery Optimization policy key. **(verify)** that DO reads a changed
/// value without a restart of its service (`tools/m11-admin.ps1`).
pub const DO_KEY: &str = verity_core::actions::DO_POLICY_KEY;
pub const DO_VALUE: &str = "DOPercentageMaxBackgroundBandwidth";
/// Share of the measured download speed background downloads may use.
pub const DO_PERCENT: u32 = 10;

static DO_LIMIT: MachineValue = MachineValue {
    key: DO_KEY,
    name: DO_VALUE,
    value: || RegValue::Dword(DO_PERCENT),
    already: "Windows Update downloads are already limited to 10%",
};

pub struct DoBackgroundLimit;

static DO_BACKGROUND: ActionInfo = ActionInfo {
    id: "net.do_background_limit",
    title: "Hold back Windows Update downloads",
    scope: Scope::Session,
    executor: Executor::Service,
    risk: Risk::Low,
    needs_reboot: false,
    default_enabled: false,
    what: "Limits background Windows Update and Store downloads to 10% of the connection while you play.",
    why: "A large update downloading in the background no longer competes with the game for the connection.",
    downside: "Updates download more slowly during the session.",
    undo: "Put back automatically when the session ends.",
};

impl Action for DoBackgroundLimit {
    fn info(&self) -> &'static ActionInfo {
        &DO_BACKGROUND
    }
    fn plan(&self, sys: &dyn ActionSys, _: &Value) -> Result<String, ActionError> {
        DO_LIMIT.plan(sys)
    }
    fn snapshot(&self, sys: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        DO_LIMIT.snapshot(sys)
    }
    fn apply(&self, sys: &dyn ActionSys, _: &Value) -> Result<(), ActionError> {
        DO_LIMIT.apply(sys)
    }
    fn applied(&self, sys: &dyn ActionSys, _: &Value) -> Result<bool, ActionError> {
        DO_LIMIT.applied(sys)
    }
    fn revert(&self, sys: &dyn ActionSys, _: &Value, snap: &Value) -> Result<(), ActionError> {
        DO_LIMIT.revert(sys, snap)
    }
}

/* ---------------- net.qos_nla ---------------- */

/// Microsoft KB 2733528: DSCP from policy-based QoS on a PC outside a domain.
pub const NLA_KEY: &str = verity_core::actions::TCPIP_QOS_KEY;
pub const NLA_VALUE: &str = "Do not use NLA";

static NLA: MachineValue = MachineValue {
    key: NLA_KEY,
    name: NLA_VALUE,
    value: || RegValue::Str("1".into()),
    already: "priority tags are already allowed on this PC",
};

pub struct QosNla;

static QOS_NLA: ActionInfo = ActionInfo {
    id: "net.qos_nla",
    title: "Let priority tags work outside a work network",
    scope: Scope::Persistent,
    executor: Executor::Service,
    risk: Risk::Medium,
    needs_reboot: true,
    default_enabled: false,
    what: "Sets the Windows value \"Do not use NLA\", which lets QoS priority tags apply on a home PC that is not in a company domain.",
    why: "Without it, Windows may ignore the priority tags Verity sets for apps.",
    downside: "May need a restart before it takes effect.",
    undo: "Verity can put the previous value back at any time; a restart may be needed again.",
};

impl Action for QosNla {
    fn info(&self) -> &'static ActionInfo {
        &QOS_NLA
    }
    fn plan(&self, sys: &dyn ActionSys, _: &Value) -> Result<String, ActionError> {
        NLA.plan(sys)
    }
    fn snapshot(&self, sys: &dyn ActionSys, _: &Value) -> Result<Value, ActionError> {
        NLA.snapshot(sys)
    }
    fn apply(&self, sys: &dyn ActionSys, _: &Value) -> Result<(), ActionError> {
        NLA.apply(sys)
    }
    fn applied(&self, sys: &dyn ActionSys, _: &Value) -> Result<bool, ActionError> {
        NLA.applied(sys)
    }
    fn revert(&self, sys: &dyn ActionSys, _: &Value, snap: &Value) -> Result<(), ActionError> {
        NLA.revert(sys, snap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::find;
    use crate::fake::{FakeSys, MemJournal};
    use crate::{Engine, RevertOutcome};

    fn engine<'a>(sys: &'a FakeSys, j: &'a MemJournal) -> Engine<'a> {
        Engine { sys, journal: j }
    }

    fn row(j: &MemJournal, id: i64) -> verity_core::actions::JournalRow {
        use verity_core::actions::JournalStore;
        j.journal_get(id).unwrap().unwrap()
    }

    #[test]
    fn upload_limit_applies_and_undoes_only_its_policy() {
        let (sys, j) = (FakeSys::default(), MemJournal::default());
        sys.edit_qos(
            "Mine",
            QosPolicy {
                app: "other.exe".into(),
                dscp: Some(46),
                throttle_bps: None,
            },
        );
        let e = engine(&sys, &j);
        let a = find("net.app_upload_limit").unwrap();
        let id = e
            .apply(a, json!({"exe": "Sync.EXE", "kb_per_s": 500}), "t", "")
            .unwrap();
        let p = sys.qos("Verity-sync.exe").unwrap();
        assert_eq!(p.throttle_bps, Some(4_000_000));
        assert_eq!(p.dscp, Some(DSCP_LOW));
        // A second level for the same app is refused until the first is undone.
        assert!(e
            .apply(
                find("net.app_dscp").unwrap(),
                json!({"exe": "sync.exe", "dscp": 46}),
                "t",
                ""
            )
            .is_err());
        assert_eq!(e.revert(&row(&j, id)), RevertOutcome::Reverted);
        assert!(sys.qos("Verity-sync.exe").is_none());
        assert!(sys.qos("Mine").is_some());
    }

    #[test]
    fn edited_policy_is_superseded_and_kept() {
        let (sys, j) = (FakeSys::default(), MemJournal::default());
        let e = engine(&sys, &j);
        let id = e
            .apply(
                find("net.app_dscp").unwrap(),
                json!({"exe": "game.exe", "dscp": 46}),
                "t",
                "",
            )
            .unwrap();
        sys.edit_qos(
            "Verity-game.exe",
            QosPolicy {
                app: "game.exe".into(),
                dscp: Some(34),
                throttle_bps: None,
            },
        );
        assert_eq!(e.revert(&row(&j, id)), RevertOutcome::Superseded);
        assert!(sys.qos("Verity-game.exe").is_some());
    }

    #[test]
    fn bad_params_are_refused() {
        let (sys, j) = (FakeSys::default(), MemJournal::default());
        let e = engine(&sys, &j);
        let dscp = find("net.app_dscp").unwrap();
        let limit = find("net.app_upload_limit").unwrap();
        for (a, p) in [
            (dscp, json!({"exe": r"C:\x\game.exe", "dscp": 46})),
            (dscp, json!({"exe": "game.exe", "dscp": 64})),
            (dscp, json!({"exe": "game.bat", "dscp": 8})),
            (limit, json!({"exe": "a.exe", "kb_per_s": 0})),
            (limit, json!({"exe": "a.exe", "kb_per_s": 200_000})),
        ] {
            assert!(matches!(
                e.apply(a, p, "t", ""),
                Err(ActionError::Params(_))
            ));
        }
    }

    #[test]
    fn block_uses_the_running_path_never_a_client_one() {
        let (sys, j) = (FakeSys::default(), MemJournal::default());
        let e = engine(&sys, &j);
        let a = find("net.app_block").unwrap();
        // Not running: nothing to find.
        assert!(e.apply(a, json!({"exe": "app.exe"}), "t", "").is_err());
        sys.add_path("app.exe", r"D:\Apps\app.exe");
        let id = e
            .apply(
                a,
                json!({"exe": "app.exe", "path": r"C:\evil.exe"}),
                "t",
                "",
            )
            .unwrap();
        assert_eq!(
            sys.fw_block("Verity: app.exe").unwrap().as_deref(),
            Some(r"D:\Apps\app.exe")
        );
        assert_eq!(e.revert(&row(&j, id)), RevertOutcome::Reverted);
        assert_eq!(sys.fw_block("Verity: app.exe").unwrap(), None);
    }

    #[test]
    fn windows_programs_and_verity_are_never_blocked() {
        let (sys, j) = (FakeSys::default(), MemJournal::default());
        let e = engine(&sys, &j);
        let a = find("net.app_block").unwrap();
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        sys.add_path("svchost.exe", &format!(r"{root}\System32\svchost.exe"));
        sys.add_path("verity-ui.exe", r"C:\Program Files\Verity\verity-ui.exe");
        for exe in ["svchost.exe", "verity-ui.exe"] {
            assert!(matches!(
                e.apply(a, json!({ "exe": exe }), "t", ""),
                Err(ActionError::NotApplicable(_))
            ));
        }
    }

    #[test]
    fn machine_values_restore_what_was_there() {
        let (sys, j) = (FakeSys::default(), MemJournal::default());
        let e = engine(&sys, &j);
        sys.machine_reg_set(DO_KEY, DO_VALUE, &RegValue::Dword(50))
            .unwrap();
        let id = e
            .apply(find("net.do_background_limit").unwrap(), json!({}), "t", "")
            .unwrap();
        assert_eq!(
            sys.machine_value(DO_KEY, DO_VALUE),
            Some(RegValue::Dword(DO_PERCENT))
        );
        e.revert(&row(&j, id));
        assert_eq!(
            sys.machine_value(DO_KEY, DO_VALUE),
            Some(RegValue::Dword(50))
        );

        let id = e
            .apply(find("net.qos_nla").unwrap(), json!({}), "t", "")
            .unwrap();
        assert_eq!(
            sys.machine_value(NLA_KEY, NLA_VALUE),
            Some(RegValue::Str("1".into()))
        );
        e.revert(&row(&j, id));
        assert_eq!(sys.machine_value(NLA_KEY, NLA_VALUE), None);
    }

    /// docs/09-safety.md section 8: a revert never overwrites what someone
    /// changed after Verity.
    #[test]
    fn block_and_machine_values_are_superseded_after_drift() {
        let (sys, j) = (FakeSys::default(), MemJournal::default());
        let e = engine(&sys, &j);
        sys.add_path("app.exe", r"D:\Apps\app.exe");
        let id = e
            .apply(
                find("net.app_block").unwrap(),
                json!({"exe": "app.exe"}),
                "t",
                "",
            )
            .unwrap();
        sys.set_fw_block("Verity: app.exe", Some(r"E:\Other\app.exe"))
            .unwrap();
        assert_eq!(e.revert(&row(&j, id)), RevertOutcome::Superseded);
        assert!(sys.fw_block("Verity: app.exe").unwrap().is_some());

        for (id, key, value, theirs) in [
            (
                "net.do_background_limit",
                DO_KEY,
                DO_VALUE,
                RegValue::Dword(70),
            ),
            ("net.qos_nla", NLA_KEY, NLA_VALUE, RegValue::Str("0".into())),
        ] {
            let row_id = e.apply(find(id).unwrap(), json!({}), "t", "").unwrap();
            sys.machine_reg_set(key, value, &theirs).unwrap();
            assert_eq!(
                e.revert(&row(&j, row_id)),
                RevertOutcome::Superseded,
                "{id}"
            );
            assert_eq!(sys.machine_value(key, value), Some(theirs), "{id}");
        }
    }
}
