//! Microsoft Defender through its documented WMI classes
//! (docs/15-malware-scan.md). Verity only reads Defender's state and asks it
//! to scan or update; it never changes a Defender setting. Detection file
//! paths are never read, so they cannot be stored or logged.
//!
//! Shared by the service (quick and full scans) and the app (a file or
//! folder the user picked, so the path never reaches the service).

use std::collections::HashSet;
use std::path::Path;

use serde::Serialize;

use crate::wmi::{Row, Value, Wmi};

const NS: &str = r"ROOT\Microsoft\Windows\Defender";
const STATUS_PROPS: [&str; 6] = [
    "AMRunningMode",
    "RealTimeProtectionEnabled",
    "AntivirusSignatureAge",
    "QuickScanAge",
    "FullScanAge",
    "AntivirusEnabled",
];
const DETECTION_PROPS: [&str; 3] = ["ThreatID", "InitialDetectionTime", "ThreatStatusID"];
const NOT_ACTIVE: &str = "Microsoft Defender is not the active antivirus on this PC";
/// E_ACCESSDENIED and WBEM_E_ACCESS_DENIED.
const ACCESS_DENIED: [u32; 2] = [0x8007_0005, 0x8004_1003];

/// Defender's view of itself, from `MSFT_MpComputerStatus`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Defender {
    /// "Normal", "Passive", "SxS Passive", "EDR Block Mode" or "Not running".
    pub mode: String,
    pub real_time: bool,
    pub signature_age_days: Option<u64>,
    pub quick_scan_days: Option<u64>,
    pub full_scan_days: Option<u64>,
}

impl Defender {
    /// Defender is the active antivirus, so its scans can run and act on threats.
    pub fn can_scan(&self) -> bool {
        self.mode == "Normal"
    }
}

/// Ages in days; Defender reports "never" or "unknown" as 65535 or
/// 0xFFFFFFFF (read back as -1).
fn days(v: Option<&Value>) -> Option<u64> {
    v.and_then(Value::as_u64).filter(|d| *d < 65_535)
}

pub fn defender_from(r: &Row) -> Defender {
    Defender {
        mode: r
            .first()
            .and_then(Value::as_str)
            .unwrap_or("Not running")
            .to_string(),
        real_time: r.get(1).and_then(Value::as_bool).unwrap_or(false),
        signature_age_days: days(r.get(2)),
        quick_scan_days: days(r.get(3)),
        full_scan_days: days(r.get(4)),
    }
}

fn read(w: &Wmi) -> Result<Defender, String> {
    let rows = w
        .query("SELECT * FROM MSFT_MpComputerStatus", &STATUS_PROPS)
        .map_err(|e| e.to_string())?;
    rows.first()
        .map(defender_from)
        .ok_or_else(|| "Defender reported no status".to_string())
}

/// Defender's state, or an error when it does not answer (it may be missing
/// on a PC where another product replaced it).
pub fn status() -> Result<Defender, String> {
    read(&Wmi::connect(NS).map_err(|e| e.to_string())?)
}

/// One threat Defender found, in Defender's own words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Threat {
    pub name: String,
    pub severity: &'static str,
    pub status: &'static str,
}

/// `MSFT_MpThreat.SeverityID`, as documented.
fn severity(id: Option<u64>) -> &'static str {
    match id {
        Some(1) => "Low",
        Some(2) => "Moderate",
        Some(4) => "High",
        Some(5) => "Severe",
        _ => "Unknown",
    }
}

/// `MSFT_MpThreatDetection.ThreatStatusID`, as documented.
fn threat_status(id: Option<u64>) -> &'static str {
    match id {
        Some(1) => "Detected",
        Some(2) => "Cleaned",
        Some(3) => "Quarantined",
        Some(4) => "Removed",
        Some(5) => "Allowed",
        Some(6) => "Blocked",
        Some(102) => "Quarantine failed",
        Some(103) => "Remove failed",
        Some(104) => "Allow failed",
        Some(105) => "Abandoned",
        Some(107) => "Block failed",
        _ => "Needs action",
    }
}

/// A detection's identity: threat id and first detection time, as Defender wrote them.
fn key(r: &Row) -> (Option<u64>, String) {
    (
        r.first().and_then(Value::as_u64),
        r.get(1)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
    )
}

/// Detections in `after` that were not in `before`, named from `threats`
/// (rows of `ThreatID, ThreatName, SeverityID`).
pub fn new_threats(
    before: &HashSet<(Option<u64>, String)>,
    after: &[Row],
    threats: &[Row],
) -> Vec<Threat> {
    after
        .iter()
        .filter(|r| !before.contains(&key(r)))
        .map(|r| {
            let id = r.first().and_then(Value::as_u64);
            let t = threats
                .iter()
                .find(|t| id.is_some() && t.first().and_then(Value::as_u64) == id);
            Threat {
                name: t
                    .and_then(|t| t.get(1))
                    .and_then(Value::as_str)
                    .unwrap_or("Unnamed threat")
                    .to_string(),
                severity: severity(t.and_then(|t| t.get(2)).and_then(Value::as_u64)),
                status: threat_status(r.get(2).and_then(Value::as_u64)),
            }
        })
        .collect()
}

fn detections(w: &Wmi) -> Result<Vec<Row>, String> {
    w.query("SELECT * FROM MSFT_MpThreatDetection", &DETECTION_PROPS)
        .map_err(|e| e.to_string())
}

/// What a finished scan reports.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ScanResult {
    /// `MSFT_MpScan.Start`'s return value; 0 is success.
    pub result: u64,
    pub threats: Vec<Threat>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scan<'a> {
    Quick,
    Full,
    /// A file or folder the user picked in the app. The service never builds this.
    Custom(&'a Path),
}

/// Runs a Defender scan and waits for it (a full scan can take hours).
/// Blocking; refuses when Defender is not the active antivirus.
pub fn scan(what: Scan) -> Result<ScanResult, String> {
    let w = Wmi::connect(NS).map_err(|e| e.to_string())?;
    if !read(&w)?.can_scan() {
        return Err(NOT_ACTIVE.into());
    }
    let before: HashSet<_> = detections(&w)?.iter().map(key).collect();
    let args = match what {
        Scan::Quick => vec![("ScanType", Value::Int(1))],
        Scan::Full => vec![("ScanType", Value::Int(2))],
        Scan::Custom(p) => vec![
            ("ScanType", Value::Int(3)),
            ("ScanPath", Value::Text(p.to_string_lossy().into_owned())),
        ],
    };
    let result = w
        .call("MSFT_MpScan", "MSFT_MpScan", "Start", &args)
        .map_err(|e| {
            if ACCESS_DENIED.contains(&e.code) {
                "Windows did not let Verity start this scan without administrator rights. \
                 In File Explorer, right-click it and choose \"Scan with Microsoft Defender\"."
                    .to_string()
            } else {
                e.to_string()
            }
        })?;
    let threats = w
        .query(
            "SELECT * FROM MSFT_MpThreat",
            &["ThreatID", "ThreatName", "SeverityID"],
        )
        .map_err(|e| e.to_string())?;
    Ok(ScanResult {
        result,
        threats: new_threats(&before, &detections(&w)?, &threats),
    })
}

/// Asks Defender to update its definitions and waits for it. Defender makes
/// the network connection, not Verity. Returns the method's result (0 is success).
pub fn update_signatures() -> Result<u64, String> {
    let w = Wmi::connect(NS).map_err(|e| e.to_string())?;
    if !read(&w)?.can_scan() {
        return Err(NOT_ACTIVE.into());
    }
    w.call("MSFT_MpSignature", "MSFT_MpSignature", "Update", &[])
        .map_err(|e| update_error(&e.to_string()))
}

/// RPC_S_CALL_FAILED: Defender dropped the call before the update finished
/// (seen on the owner's laptop, 2026-12-15).
const RPC_CALL_FAILED: &str = "0x800706be";

fn update_error(raw: &str) -> String {
    if raw.to_ascii_lowercase().contains(RPC_CALL_FAILED) {
        "Defender stopped answering before the update finished (Windows error 0x800706BE). \
         Windows Update keeps the definitions current too; to update now, open Windows \
         Security, then Virus & threat protection updates."
            .into()
    } else {
        raw.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Value {
        Value::Text(s.into())
    }

    #[test]
    fn a_dropped_update_call_reads_plainly() {
        let e = update_error("IWbemServices::ExecMethod failed with code 0x800706be");
        assert!(e.starts_with("Defender stopped answering") && e.contains("0x800706BE"));
        assert_eq!(update_error("other"), "other");
    }

    #[test]
    fn reads_defender_status_and_unknown_ages() {
        let d = defender_from(&vec![
            text("Normal"),
            Value::Bool(true),
            Value::Int(0),
            Value::Int(3),
            Value::Int(-1),
            Value::Bool(true),
        ]);
        assert!(d.can_scan());
        assert!(d.real_time);
        assert_eq!(d.signature_age_days, Some(0));
        assert_eq!(d.quick_scan_days, Some(3));
        assert_eq!(d.full_scan_days, None);

        // What this laptop reports with Bitdefender active.
        let off = defender_from(&vec![
            text("Not running"),
            Value::Bool(false),
            Value::Int(65_535),
            Value::Int(-1),
            Value::Int(-1),
            Value::Bool(false),
        ]);
        assert!(!off.can_scan());
        assert_eq!(off.signature_age_days, None);
        assert!(!defender_from(&vec![text("Passive")]).can_scan());
        assert_eq!(defender_from(&vec![]).mode, "Not running");
    }

    #[test]
    fn reports_only_detections_new_since_the_scan_started() {
        let old = vec![
            Value::Int(7),
            text("20261101000000.000000+000"),
            Value::Int(3),
        ];
        let before: HashSet<_> = [key(&old)].into();
        let eicar = vec![
            Value::Int(2_147_519_003),
            text("20261201100000.000000+000"),
            Value::Int(3),
        ];
        let unnamed = vec![
            Value::Int(9),
            text("20261201100001.000000+000"),
            Value::Null,
        ];
        let threats = vec![
            vec![
                Value::Int(2_147_519_003),
                text("Virus:DOS/EICAR_Test_File"),
                Value::Int(5),
            ],
            vec![Value::Int(7), text("Old:Threat"), Value::Int(1)],
        ];
        let found = new_threats(&before, &[old, eicar, unnamed], &threats);
        assert_eq!(
            found,
            vec![
                Threat {
                    name: "Virus:DOS/EICAR_Test_File".into(),
                    severity: "Severe",
                    status: "Quarantined",
                },
                Threat {
                    name: "Unnamed threat".into(),
                    severity: "Unknown",
                    status: "Needs action",
                },
            ]
        );
    }
}
