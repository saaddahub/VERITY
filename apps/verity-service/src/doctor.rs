//! `doctor.run` (docs/04-doctor.md): fills the Doctor context with what the
//! service can read (system, power mode, drives, library, a stored session)
//! and the facts the user agent read in the user's own session.
//!
//! The agent's facts are only shown back to it; nothing here acts on them.
//! Self-contained so `tools/probes` can run the same code unelevated.

use serde::Deserialize;
use verity_actions::catalog;
use verity_core::actions::ActionSys;
use verity_core::metrics::{after_warmup, Thresholds};
use verity_core::SystemInfoApi;
use verity_doctor::{
    AgentFacts, Config, DoctorContext, PowerMode, RemedyKind, Report, SessionFacts, VolumeFacts,
};
use verity_store::{GameRow, Store, StoreError};
use verity_sys::actions::WinActionSys;
use verity_sys::WinSystemInfo;

/// Most entries kept from each list the agent sends.
const MAX_ITEMS: usize = 500;
const MAX_DISPLAYS: usize = 16;
/// Longest string kept from the agent.
const MAX_TEXT: usize = 1024;

#[derive(Debug, Deserialize)]
pub struct DoctorParams {
    pub session_id: Option<i64>,
    #[serde(default)]
    pub agent: AgentFacts,
}

/// Bounds what an untrusted client sent before it is echoed back.
fn bound(a: &mut AgentFacts) {
    let trim = |v: &mut Vec<String>| {
        v.retain(|s| s.len() <= MAX_TEXT);
        v.truncate(MAX_ITEMS);
    };
    if let Some(v) = &mut a.games_without_gpu_pref {
        trim(v);
    }
    if let Some(v) = &mut a.startup_enabled {
        trim(v);
    }
    if let Some(d) = &mut a.displays {
        d.retain(|d| d.device.len() <= 64);
        d.truncate(MAX_DISPLAYS);
    }
}

fn power_mode(sys: &dyn ActionSys) -> Option<PowerMode> {
    let g = sys.power_overlay().ok()??;
    Some(PowerMode {
        name: catalog::overlay_name(&g),
        best_performance: g == catalog::BEST_PERFORMANCE,
    })
}

/// Same drive letter: `C:\Games\x.exe` is on `C:\`.
fn on_drive(path: &str, root: &str) -> bool {
    match (path.get(..2), root.get(..2)) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => false,
    }
}

fn volumes(games: &[GameRow]) -> Option<Vec<VolumeFacts>> {
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let drives = verity_sys::files::drives()
        .map_err(|e| tracing::warn!("doctor: drives unavailable: {e}"))
        .ok()?;
    Some(
        drives
            .into_iter()
            .map(|d| {
                let root = d.root.to_string_lossy().into_owned();
                VolumeFacts {
                    seek_penalty: verity_sys::files::seek_penalty(&root).ok().flatten(),
                    system: on_drive(&system, &root),
                    games: games
                        .iter()
                        .filter(|g| on_drive(&g.exe_path, &root))
                        .map(|g| g.name.clone())
                        .collect(),
                    size: d.total,
                    free: d.free,
                    root,
                }
            })
            .collect(),
    )
}

fn session(store: &Store, id: i64, games: &[GameRow]) -> Result<SessionFacts, StoreError> {
    let row = store.get(id)?;
    let b = store.bounds(id)?;
    let frames = store.all_frames(id)?;
    let counted = after_warmup(&frames, b.started_qpc, b.qpc_freq, &Thresholds::default());
    let game = b.game_id.and_then(|gid| games.iter().find(|g| g.id == gid));
    Ok(SessionFacts {
        id,
        exe_path: game.map(|g| g.exe_path.clone()),
        // Findings name the game as the library does ("VALORANT", not its exe).
        exe: game.map_or(row.summary.exe, |g| g.name.clone()),
        capture_mode: row.summary.capture_mode,
        gpu_adapter: row.summary.gpu_adapter,
        duration_s: row.summary.capture_s,
        qpc_freq: b.qpc_freq,
        frames: counted.to_vec(),
        events: store.events(id)?,
    })
}

/// Blocking: reads Windows and the store.
pub fn run(store: &Store, mut p: DoctorParams) -> Result<Report, StoreError> {
    bound(&mut p.agent);
    let mut system = WinSystemInfo
        .system_info()
        .map_err(|e| tracing::warn!("doctor: system info unavailable: {e}"))
        .ok();
    if let Some(s) = &mut system {
        // The service sits in session 0; only the agent sees the real displays.
        s.displays = p.agent.displays.clone().unwrap_or_default();
    }
    let games = store.games()?;
    let session = match p.session_id {
        Some(id) => Some(session(store, id, &games)?),
        None => None,
    };
    let mut report = verity_doctor::report(&DoctorContext {
        system,
        agent: p.agent,
        power_mode: power_mode(&WinActionSys),
        volumes: volumes(&games),
        session,
        config: Config::default(),
    });
    if let Some(id) = p.session_id {
        history(store, id, &mut report)?;
    }
    Ok(report)
}

/// Keeps this session's findings, then compares them with the game's recent
/// sessions (docs/04-doctor.md, "Verified fixes").
fn history(store: &Store, id: i64, report: &mut Report) -> Result<(), StoreError> {
    let own = serde_json::to_string(&verity_doctor::history::session_findings(report))
        .map_err(|e| StoreError::Codec(e.to_string()))?;
    store.put_session_cache(id, "doctor", &own)?;
    let Some(game) = store.bounds(id)?.game_id else {
        return Ok(());
    };
    // shortcut: sessions whose Doctor was never opened are not in the history.
    let past: Vec<(i64, Vec<verity_doctor::Finding>)> = store
        .session_cache_before(
            id,
            "doctor",
            Some(game),
            verity_doctor::history::HISTORY_SESSIONS,
        )?
        .into_iter()
        .filter_map(|(sid, j)| Some((sid, serde_json::from_str(&j).ok()?)))
        .collect();
    verity_doctor::history::apply(report, &past);
    Ok(())
}

/// The Lab already found no help (or harm) from these actions on this game:
/// Doctor stops suggesting them and says why (docs/08-lab.md, "Keeping a change").
pub fn drop_tested(report: &mut Report, settled: &[String]) {
    for f in &mut report.findings {
        if f.remedy.kind != RemedyKind::LabSuggestion {
            continue;
        }
        let before = f.remedy.actions.len();
        f.remedy.actions.retain(|a| !settled.contains(&a.id));
        if f.remedy.actions.len() < before {
            f.remedy.steps.push(
                "Already tested in the Lab on this game: it did not help, so Verity no longer suggests it."
                    .into(),
            );
            if f.remedy.actions.is_empty() {
                f.remedy.kind = RemedyKind::Guide;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lab_settled_actions_leave_doctor_suggestions() {
        let finding = |actions: &[&str]| {
            serde_json::json!({
                "rule_id": "D020", "kind": "session", "severity": "medium",
                "confidence": "medium", "title": "t", "evidence": [], "explanation": "e",
                "remedy": {
                    "kind": "lab_suggestion",
                    "actions": actions.iter().map(|a| serde_json::json!({"id": a, "params": null})).collect::<Vec<_>>(),
                    "steps": []
                }
            })
        };
        let mut r: Report = serde_json::from_value(serde_json::json!({
            "schema": 1, "session_id": 1, "rules_checked": [],
            "findings": [finding(&["sched.background_ecoqos", "sched.background_cpusets"]),
                         finding(&["sched.background_ecoqos"])]
        }))
        .unwrap();
        drop_tested(&mut r, &["sched.background_ecoqos".to_string()]);
        assert_eq!(r.findings[0].remedy.actions.len(), 1);
        assert_eq!(r.findings[0].remedy.kind, RemedyKind::LabSuggestion);
        assert_eq!(r.findings[1].remedy.kind, RemedyKind::Guide);
        assert!(r.findings[1].remedy.steps[0].contains("Lab"));
    }

    #[test]
    fn drive_matching_and_bounds() {
        assert!(on_drive(r"c:\Games\a.exe", r"C:\"));
        assert!(!on_drive(r"D:\a.exe", r"C:\"));
        assert!(!on_drive("", r"C:\"));
        assert!(!on_drive("é", r"C:\"), "no panic on a multibyte start");

        let mut a = AgentFacts {
            startup_enabled: Some(
                std::iter::repeat_n("x".to_string(), 600)
                    .chain(Some("y".repeat(2000)))
                    .collect(),
            ),
            ..Default::default()
        };
        bound(&mut a);
        let s = a.startup_enabled.unwrap();
        assert_eq!(s.len(), MAX_ITEMS);
        assert!(s.iter().all(|x| x == "x"));
    }

    #[test]
    fn session_facts_skip_the_warmup_and_find_the_game() {
        use verity_core::metrics::{Frame, FrameStats};
        use verity_core::telemetry::{SessionSummary, SysEvent};
        use verity_store::{NewGame, NewSession};

        let mut store = Store::open_in_memory().unwrap();
        let gid = store
            .add_game(&NewGame {
                name: "Game",
                exe_path: r"C:\G\game.exe",
                source: "manual",
                launcher_id: None,
            })
            .unwrap();
        let frames: Vec<Frame> = (0..100)
            .map(|i| Frame {
                qpc: i * 1000,
                frame_time_ms: 10.0,
                cpu_busy_ms: 5.0,
                gpu_busy_ms: 5.0,
                displayed_time_ms: 10.0,
                display_latency_ms: f32::NAN,
                present_mode: 1,
                flags: 0,
            })
            .collect();
        let summary = SessionSummary {
            exe: "game.exe".into(),
            pid: 1,
            capture_mode: "standard".into(),
            capture_s: 100.0,
            warmup_excluded_s: 5.0,
            total_frames: 100,
            stats: FrameStats {
                frame_count: 0,
                duration_s: 0.0,
                avg_fps: 0.0,
                low_1pct_fps: 0.0,
                low_01pct_fps: 0.0,
                pacing_spread_ms: 0.0,
                hitch_groups: vec![],
                hitch_rate_per_min: 0.0,
                paused_s: 0.0,
            },
            gpu_adapter: Some("GPU".into()),
            capture_gaps: vec![],
            unparsed_rows: 0,
            samples: 0,
            overhead_cpu_pct: 0.0,
            overhead_budget_pct: 1.0,
        };
        let id = store
            .insert_session(&NewSession {
                pid: 1,
                started_qpc: 0,
                ended_qpc: 100_000,
                qpc_freq: 1000,
                started_utc: "2026-12-08T00:00:00Z",
                summary: &summary,
                frames: &frames,
                series: &[],
                gaps: &[],
                process_start_filetime: 0,
                game_id: Some(gid),
                profile_json: None,
                events: &[SysEvent {
                    qpc: 0,
                    duration_ticks: 1000,
                    kind: "cpu_share".into(),
                    subject: "x.exe".into(),
                    magnitude: 1.0,
                }],
            })
            .unwrap();
        let games = store.games().unwrap();
        let s = session(&store, id, &games).unwrap();
        assert_eq!(s.frames.len(), 95, "5 s warm-up at 1 frame/s dropped");
        assert_eq!(s.exe_path.as_deref(), Some(r"C:\G\game.exe"));
        assert_eq!(s.exe, "Game");
        assert_eq!(s.events.len(), 1);
        assert!(session(&store, 999, &games).is_err());
    }
}
