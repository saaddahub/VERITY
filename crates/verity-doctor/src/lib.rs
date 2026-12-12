//! Doctor (docs/04-doctor.md): small rules that find what is actually wrong,
//! each producing a finding with numbers in it.
//!
//! Pure. The service and the user agent fill one [`DoctorContext`]; a rule
//! whose data is missing does not fire, so a partly filled context is safe.

pub mod bottleneck;
pub mod history;
mod rules;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use verity_core::metrics::Frame;
use verity_core::telemetry::SysEvent;
use verity_core::{Display, SystemInfo};

pub use rules::RULES;

/// Bumped when the `doctor --json` shape changes (docs/04-doctor.md, "JSON").
pub const SCHEMA_VERSION: u32 = 1;

/// Expected size of the effect. Ordered most severe first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Critical,
    High,
    Medium,
    Info,
}

/// How sure the detection is. Ordered most sure first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleKind {
    /// Reads current system state.
    Static,
    /// Needs a recorded session.
    Session,
}

/// A named value with its unit ("" when it has none).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Evidence {
    pub name: String,
    pub value: EvidenceValue,
    pub unit: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum EvidenceValue {
    Number(f64),
    Text(String),
}

/// A catalog action that addresses the finding, with its parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionRef {
    pub id: String,
    pub params: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemedyKind {
    Action,
    Guide,
    LabSuggestion,
    None,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Remedy {
    pub kind: RemedyKind,
    /// Catalog actions, for `action`.
    pub actions: Vec<ActionRef>,
    /// Plain steps for the user, for `guide` (also shown beside actions).
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub rule_id: String,
    pub kind: RuleKind,
    pub severity: Severity,
    pub confidence: Confidence,
    pub title: String,
    pub evidence: Vec<Evidence>,
    pub explanation: String,
    pub remedy: Remedy,
}

/// Default thresholds from the spec; each is a config value.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// D013: share of the session with the CPU performance limit engaged.
    pub throttle_share: f64,
    /// D020: all background processes together, percent of total CPU.
    pub background_total_pct: f64,
    /// D020: any one background process, percent of total CPU.
    pub background_single_pct: f64,
    /// D025: free space below this share of the drive.
    pub free_share: f64,
    /// D026: this many enabled startup items or more.
    pub startup_items: usize,
    pub gpu_bound_share: f64,
    pub cpu_bound_share: f64,
    pub capped_share: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            throttle_share: 0.10,
            background_total_pct: 10.0,
            background_single_pct: 5.0,
            free_share: 0.10,
            startup_items: 8,
            gpu_bound_share: 0.70,
            cpu_bound_share: 0.50,
            capped_share: 0.70,
        }
    }
}

/// What the user agent (desktop app or CLI) reads in the user's own session
/// and sends with `doctor.run`. Facts only: the service shows them back and
/// never acts on them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentFacts {
    /// The service sits in session 0 and cannot see the user's displays.
    pub displays: Option<Vec<Display>>,
    pub game_mode_on: Option<bool>,
    /// Full paths of library games without a high-performance GPU preference.
    pub games_without_gpu_pref: Option<Vec<String>>,
    /// Names of the startup items that are enabled.
    pub startup_enabled: Option<Vec<String>>,
}

/// The Windows power mode while plugged in (D012).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PowerMode {
    pub name: String,
    pub best_performance: bool,
}

/// A fixed drive with what Doctor needs to know about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VolumeFacts {
    /// `C:\`.
    pub root: String,
    pub size: u64,
    pub free: u64,
    /// True on a spinning hard disk; None when the drive does not say.
    pub seek_penalty: Option<bool>,
    pub system: bool,
    /// Names of the library games installed on it.
    pub games: Vec<String>,
}

/// One recorded session (D001, D010, D011, D013, D020, D050–D052).
#[derive(Debug, Clone, PartialEq)]
pub struct SessionFacts {
    pub id: i64,
    /// The library game's name, or the exe name when it is not in the library.
    pub exe: String,
    /// Full path of the game, when it is in the library.
    pub exe_path: Option<String>,
    /// "light" sessions have frames only; "standard" ones also have events.
    pub capture_mode: String,
    pub gpu_adapter: Option<String>,
    pub duration_s: f64,
    pub qpc_freq: u64,
    /// Frames after the warm-up.
    pub frames: Vec<Frame>,
    pub events: Vec<SysEvent>,
}

impl SessionFacts {
    /// Only Standard captures record events; a Light one has none to read.
    pub fn has_events(&self) -> bool {
        self.capture_mode != "light"
    }
}

#[derive(Debug, Clone, Default)]
pub struct DoctorContext {
    pub system: Option<SystemInfo>,
    pub agent: AgentFacts,
    pub power_mode: Option<PowerMode>,
    pub volumes: Option<Vec<VolumeFacts>>,
    pub session: Option<SessionFacts>,
    pub config: Config,
}

/// One rule of the catalog.
pub struct Rule {
    pub id: &'static str,
    pub kind: RuleKind,
    pub eval: fn(&DoctorContext) -> Option<Finding>,
}

/// Every rule that fires, most severe first, then most sure.
pub fn evaluate(ctx: &DoctorContext) -> Vec<Finding> {
    let mut out: Vec<Finding> = RULES.iter().filter_map(|r| (r.eval)(ctx)).collect();
    out.sort_by_key(|f| (f.severity, f.confidence));
    out
}

/// `doctor.run`'s reply and `verity doctor --json`'s output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub schema: u32,
    pub session_id: Option<i64>,
    /// Rules that ran (whether or not they fired).
    pub rules_checked: Vec<String>,
    pub findings: Vec<Finding>,
    /// Session findings that stopped firing on this game.
    #[serde(default)]
    pub verified_fixed: Vec<history::FixedFinding>,
}

pub fn report(ctx: &DoctorContext) -> Report {
    Report {
        schema: SCHEMA_VERSION,
        session_id: ctx.session.as_ref().map(|s| s.id),
        rules_checked: RULES
            .iter()
            .filter(|r| r.kind == RuleKind::Static || ctx.session.is_some())
            .map(|r| r.id.to_string())
            .collect(),
        findings: evaluate(ctx),
        verified_fixed: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape documented in docs/04-doctor.md, "JSON".
    #[test]
    fn report_json_matches_the_documented_schema() {
        let f = Finding {
            rule_id: "D052".into(),
            kind: RuleKind::Session,
            severity: Severity::Info,
            confidence: Confidence::High,
            title: "t".into(),
            evidence: vec![
                Evidence {
                    name: "frame cap".into(),
                    value: EvidenceValue::Number(60.0),
                    unit: "FPS".into(),
                },
                Evidence {
                    name: "power mode".into(),
                    value: EvidenceValue::Text("Balanced".into()),
                    unit: String::new(),
                },
            ],
            explanation: "e".into(),
            remedy: Remedy {
                kind: RemedyKind::LabSuggestion,
                actions: vec![ActionRef {
                    id: "gamemode.enable".into(),
                    params: serde_json::json!({}),
                }],
                steps: vec![],
            },
        };
        let r = Report {
            schema: SCHEMA_VERSION,
            session_id: None,
            rules_checked: vec!["D052".into()],
            findings: vec![f],
            verified_fixed: vec![],
        };
        let v = serde_json::to_value(&r).unwrap();
        let keys = |v: &Value| {
            let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
            k.sort();
            k
        };
        assert_eq!(
            keys(&v),
            [
                "findings",
                "rules_checked",
                "schema",
                "session_id",
                "verified_fixed"
            ]
        );
        assert_eq!(v["schema"], 1);
        assert!(v["session_id"].is_null());
        let f = &v["findings"][0];
        assert_eq!(
            keys(f),
            [
                "confidence",
                "evidence",
                "explanation",
                "kind",
                "remedy",
                "rule_id",
                "severity",
                "title"
            ]
        );
        assert_eq!(
            (
                f["kind"].as_str(),
                f["severity"].as_str(),
                f["confidence"].as_str()
            ),
            (Some("session"), Some("info"), Some("high"))
        );
        assert_eq!(f["evidence"][0]["value"], 60.0);
        assert_eq!(f["evidence"][1]["value"], "Balanced");
        assert_eq!(keys(&f["evidence"][0]), ["name", "unit", "value"]);
        assert_eq!(f["remedy"]["kind"], "lab_suggestion");
        assert_eq!(keys(&f["remedy"]), ["actions", "kind", "steps"]);
        assert_eq!(keys(&f["remedy"]["actions"][0]), ["id", "params"]);
        // And it reads back.
        assert_eq!(serde_json::from_value::<Report>(v).unwrap(), r);
    }
}
