//! Protection status and Defender scans for the Security screen
//! (docs/15-malware-scan.md). The Defender calls live in
//! `verity_sys::defender`; this module adds the service's scan state.

use std::time::Instant;

use serde::Serialize;
use serde_json::{json, Value as Json};
use verity_sys::defender::{self, Defender, Scan, ScanResult};

/// Every antivirus Security Center knows, and Defender's own state when it
/// answers (it may be missing on a PC where another product replaced it).
pub fn status() -> Result<Json, String> {
    let products = verity_sys::wsc::antivirus_products().map_err(|e| e.to_string())?;
    let defender = defender::status().ok();
    Ok(json!({
        "products": products
            .iter()
            .map(|p| json!({ "name": p.name, "state": p.state, "up_to_date": p.up_to_date }))
            .collect::<Vec<_>>(),
        "can_scan": defender.as_ref().is_some_and(Defender::can_scan),
        "defender": defender,
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanKind {
    Quick,
    Full,
}

/// Runs a quick or full scan and waits for it. The service has no way to
/// scan a path: custom scans run in the app.
pub fn scan(kind: ScanKind) -> Result<ScanResult, String> {
    defender::scan(match kind {
        ScanKind::Quick => Scan::Quick,
        ScanKind::Full => Scan::Full,
    })
}

pub use defender::update_signatures;

/// The scan the service is running or last ran; in memory only.
#[derive(Debug, Default)]
pub struct ScanState {
    pub kind: Option<ScanKind>,
    pub started: Option<Instant>,
    pub finished: Option<Instant>,
    pub outcome: Option<Result<ScanResult, String>>,
}

impl ScanState {
    pub fn running(&self) -> bool {
        self.started.is_some() && self.finished.is_none()
    }

    pub fn to_json(&self) -> Json {
        let state = match (&self.started, &self.outcome) {
            (None, _) => "idle",
            (Some(_), None) => "running",
            (Some(_), Some(Ok(r))) if r.result == 0 => "done",
            (Some(_), Some(_)) => "failed",
        };
        let elapsed = self.started.map(|s| {
            self.finished
                .unwrap_or_else(Instant::now)
                .duration_since(s)
                .as_secs()
        });
        let (result, threats, error) = match &self.outcome {
            Some(Ok(r)) => (Some(r.result), r.threats.clone(), None),
            Some(Err(e)) => (None, Vec::new(), Some(e.clone())),
            None => (None, Vec::new(), None),
        };
        json!({
            "state": state,
            "kind": self.kind,
            "elapsed_s": elapsed,
            "result": result,
            "error": error,
            "threats": threats,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_state_json() {
        let mut s = ScanState::default();
        assert_eq!(s.to_json()["state"], "idle");
        s.kind = Some(ScanKind::Quick);
        s.started = Some(Instant::now());
        assert!(s.running());
        assert_eq!(s.to_json()["state"], "running");
        assert_eq!(s.to_json()["kind"], "quick");
        s.finished = Some(Instant::now());
        s.outcome = Some(Ok(ScanResult {
            result: 0,
            threats: vec![],
        }));
        assert!(!s.running());
        assert_eq!(s.to_json()["state"], "done");
        s.outcome = Some(Ok(ScanResult {
            result: 0x8004_1001,
            threats: vec![],
        }));
        assert_eq!(s.to_json()["state"], "failed");
        s.outcome = Some(Err("off".into()));
        assert_eq!(s.to_json()["error"], "off");
    }

    #[test]
    fn reads_this_pc() {
        let s = status().unwrap();
        assert!(!s["products"].as_array().unwrap().is_empty(), "{s}");
    }
}
