//! The Lab in the service (docs/08-lab.md): experiments are stored, run one
//! at a time and resumed from their stored runs after a restart. The change
//! under test goes through Session Mode's journal-backed actions, so every
//! apply is snapshotted first and put back by the usual recovery.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::oneshot;
use verity_actions::catalog::{self, SESSION_ORDER};
use verity_core::actions::ActionSys;
use verity_core::metrics::Thresholds;
use verity_core::telemetry::{resolve_target, ProcessApi};
use verity_core::SystemInfoApi;
use verity_lab::plan::{self, invalid_reason};
use verity_lab::{Arm, Mode, Noise, Outcome, Plan, Run, RunFacts, RunMetrics, Verdict};
use verity_session::machine::{Input, ProcId};
use verity_store::{ExperimentRow, NewSession, RunRow, Store};
use verity_sys::actions::WinActionSys;
use verity_sys::pdh::PdhCounters;
use verity_sys::process::{qpc_freq, WinProcesses};
use verity_sys::WinSystemInfo;
use verity_telemetry::capture::{self, CaptureConfig};

use crate::security::ScanState;
use crate::session_mode::{Handle, Msg};

/// Run timing from docs/08-lab.md, "Run".
const WARMUP_S: f64 = 30.0;
const MEASURE_S: f64 = 90.0;
const SETTLE_S: f64 = 10.0;
/// A manual change's name, in the user's words.
const MAX_NAME: usize = 80;
const MAX_SCENE: usize = 60;
pub const MANUAL: &str = "manual";
/// Session Mode was on when the Lab turned it off; turned back on at the end.
const SETTING_RESTORE: &str = "lab.restore_session_mode";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Protocol {
    pub plan: Plan,
    /// "guided" (the user replays a route) or "benchmark" (a built-in benchmark).
    pub kind: String,
    pub scene: String,
    pub warmup_s: f64,
    pub measure_s: f64,
    pub settle_s: f64,
}

#[derive(Deserialize)]
pub struct NewParams {
    game_id: i64,
    /// A session action id, or none for a manual change named in `manual`.
    action_id: Option<String>,
    manual: Option<String>,
    mode: Mode,
    #[serde(default = "guided")]
    protocol: String,
    #[serde(default)]
    scene: String,
    blocks: Option<usize>,
    /// Shorter runs for tests and short benchmarks; defaults from the spec.
    warmup_s: Option<f64>,
    measure_s: Option<f64>,
}

fn guided() -> String {
    "guided".into()
}

/// The run in progress, for `lab.get`.
#[derive(Default)]
struct Job {
    experiment: Option<i64>,
    practice: bool,
    started: Option<Instant>,
    settle_s: f64,
    warmup_s: f64,
    measure_s: f64,
    /// Experiments whose practice run happened in this sitting.
    practiced: HashSet<i64>,
    /// The last run's outcome or error, per experiment.
    last: Option<(i64, Value)>,
}

#[derive(Clone)]
pub struct Lab {
    store: Arc<Mutex<Store>>,
    capturing: Arc<tokio::sync::Mutex<()>>,
    presentmon: PathBuf,
    session: Handle,
    scan: Arc<Mutex<ScanState>>,
    /// The agent's latest foreground report.
    foreground: Arc<Mutex<Option<u32>>>,
    job: Arc<Mutex<Job>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Lab {
    pub fn new(
        store: Arc<Mutex<Store>>,
        capturing: Arc<tokio::sync::Mutex<()>>,
        presentmon: PathBuf,
        session: Handle,
        scan: Arc<Mutex<ScanState>>,
    ) -> Self {
        Self {
            store,
            capturing,
            presentmon,
            session,
            scan,
            foreground: Arc::default(),
            job: Arc::default(),
        }
    }

    pub fn foreground(&self, pid: u32) {
        *lock(&self.foreground) = Some(pid);
    }

    /// A run (with the change possibly applied) is in progress.
    pub fn busy(&self) -> bool {
        lock(&self.job).experiment.is_some()
    }

    pub fn create(&self, p: NewParams) -> Result<i64, String> {
        let mut store = lock(&self.store);
        store.game(p.game_id).map_err(err)?;
        let (action_id, name) = match (p.action_id.as_deref(), p.manual.as_deref()) {
            (Some(id), None) => {
                if !SESSION_ORDER.contains(&id) {
                    return Err(format!("{id} cannot be tested in the Lab"));
                }
                let title = catalog::find(id).map_or(id, |a| a.info().title);
                (id.to_string(), title.to_string())
            }
            (None, Some(name)) => {
                let name = name.trim();
                if name.is_empty() || name.chars().count() > MAX_NAME {
                    return Err(format!("name the change in 1 to {MAX_NAME} characters"));
                }
                (MANUAL.to_string(), name.to_string())
            }
            _ => return Err("give either action_id or manual".into()),
        };
        if !matches!(p.protocol.as_str(), "guided" | "benchmark") {
            return Err("protocol must be guided or benchmark".into());
        }
        let scene = p.scene.trim().chars().take(MAX_SCENE).collect::<String>();
        let blocks = match (p.blocks, p.mode) {
            (Some(b), _) => Some(b),
            (None, Mode::Rigorous) => suggested_blocks(&store, p.game_id, &scene),
            _ => None,
        };
        let seed = seed();
        let plan = Plan::new(p.mode, blocks, seed)?;
        let secs = |v: Option<f64>, d: f64, lo: f64, hi: f64| match v {
            None => Ok(d),
            Some(s) if (lo..=hi).contains(&s) => Ok(s),
            Some(_) => Err(format!("run times must be between {lo} and {hi} seconds")),
        };
        let protocol = Protocol {
            plan,
            kind: p.protocol,
            scene,
            warmup_s: secs(p.warmup_s, WARMUP_S, 5.0, 120.0)?,
            measure_s: secs(p.measure_s, MEASURE_S, 10.0, 600.0)?,
            settle_s: SETTLE_S,
        };
        let protocol = serde_json::to_string(&protocol).map_err(err)?;
        store
            .insert_experiment(p.game_id, &name, &action_id, "{}", &protocol, seed)
            .map_err(err)
    }

    pub fn list(&self) -> Result<Value, String> {
        let store = lock(&self.store);
        let games = store.games().map_err(err)?;
        let rows = store.experiments().map_err(err)?;
        Ok(rows
            .into_iter()
            .map(|e| {
                let proto: Option<Protocol> = serde_json::from_str(&e.protocol_json).ok();
                let outcome: Option<Outcome> = e
                    .result_json
                    .as_deref()
                    .and_then(|r| serde_json::from_str(r).ok());
                json!({
                    "id": e.id,
                    "game_id": e.game_id,
                    "game": games.iter().find(|g| g.id == e.game_id).map(|g| g.name.clone()),
                    "name": e.name,
                    "action_id": e.action_id,
                    "mode": proto.as_ref().map(|p| p.plan.mode),
                    "scene": proto.as_ref().map(|p| p.scene.clone()),
                    "status": e.status,
                    "verdict": outcome.map(|o| o.analysis.verdict),
                    "created_utc": e.created_utc,
                })
            })
            .collect())
    }

    /// An experiment with its runs, next step, run in progress and result.
    pub fn get(&self, id: i64) -> Result<Value, String> {
        let (e, proto, runs) = self.load(id)?;
        let job = lock(&self.job);
        let step = step(&e, &proto, &runs, job.practiced.contains(&id));
        let running = (job.experiment == Some(id)).then(|| {
            let elapsed = job.started.map_or(0.0, |t| t.elapsed().as_secs_f64());
            let phase = if job.practice {
                "practice"
            } else if elapsed < job.settle_s {
                "settling"
            } else if elapsed < job.settle_s + job.warmup_s {
                "warmup"
            } else {
                "measuring"
            };
            json!({
                "phase": phase,
                "elapsed_s": elapsed,
                "total_s": job.settle_s + job.warmup_s + job.measure_s,
            })
        });
        let last = job
            .last
            .as_ref()
            .filter(|(i, _)| *i == id)
            .map(|(_, v)| v.clone());
        drop(job);
        let result: Option<Value> = e
            .result_json
            .as_deref()
            .and_then(|r| serde_json::from_str(r).ok());
        let planned = proto.plan.slots().len();
        Ok(json!({
            "id": e.id,
            "game_id": e.game_id,
            "name": e.name,
            "action_id": e.action_id,
            "status": e.status,
            "created_utc": e.created_utc,
            "protocol": proto,
            "runs": runs,
            "planned_runs": planned,
            "step": step,
            "running": running,
            "last": last,
            "result": result,
        }))
    }

    fn load(&self, id: i64) -> Result<(ExperimentRow, Protocol, Vec<Run>), String> {
        let store = lock(&self.store);
        let e = store
            .experiment(id)
            .map_err(err)?
            .ok_or_else(|| format!("experiment {id} not found"))?;
        let proto: Protocol = serde_json::from_str(&e.protocol_json).map_err(err)?;
        let runs = store
            .runs(id)
            .map_err(err)?
            .into_iter()
            .map(|r| Run {
                block: r.block as usize,
                arm: if r.arm == "B" { Arm::B } else { Arm::A },
                valid: r.valid,
                invalid_reason: r.invalid_reason,
                metrics: r
                    .metrics_json
                    .as_deref()
                    .and_then(|m| serde_json::from_str(m).ok()),
                session_id: r.session_id,
            })
            .collect();
        Ok((e, proto, runs))
    }

    /// Starts the next run (or the sitting's practice run) in the background.
    pub async fn start(&self, id: i64) -> Result<Value, String> {
        let (e, proto, runs) = self.load(id)?;
        if matches!(e.status.as_str(), "done" | "aborted") {
            return Err(format!("this experiment is {}", e.status));
        }
        let practice = !lock(&self.job).practiced.contains(&id);
        let slot = plan::next_slot(&proto.plan, &runs);
        if slot.is_none() && !practice {
            return Err("every run is done".into());
        }
        let exe = exe_name(&lock(&self.store).game(e.game_id).map_err(err)?.exe_path);
        let target = WinProcesses
            .processes()
            .map_err(err)
            .and_then(|ps| resolve_target(&ps, None, Some(&exe)))
            .map_err(|_| format!("Start {exe} first, then press Start."))?;
        {
            let mut job = lock(&self.job);
            if job.experiment.is_some() {
                return Err("a Lab run is already in progress".into());
            }
            job.experiment = Some(id);
            job.practice = practice;
            job.started = Some(Instant::now());
            job.settle_s = proto.settle_s;
            job.warmup_s = proto.warmup_s;
            job.measure_s = proto.measure_s;
        }
        if e.status == "created" {
            self.take_over_session_mode().await;
            lock(&self.store)
                .set_experiment_status(id, "running", None)
                .map_err(err)?;
        }
        let lab = self.clone();
        tokio::spawn(async move {
            let out = if practice {
                lab.practice(id, &proto).await
            } else {
                match slot {
                    Some((i, block, arm)) => lab.run(&e, &proto, target.pid, i, block, arm).await,
                    None => Err("every run is done".into()),
                }
            };
            let last = out.unwrap_or_else(|e| json!({ "error": e }));
            let mut job = lock(&lab.job);
            job.experiment = None;
            job.started = None;
            job.last = Some((id, last));
        });
        Ok(json!({ "started": true, "practice": practice }))
    }

    /// The unrecorded first run of a sitting: the user and the game warm up.
    async fn practice(&self, id: i64, proto: &Protocol) -> Result<Value, String> {
        self.set_arm(None).await;
        tokio::time::sleep(Duration::from_secs_f64(proto.warmup_s + proto.measure_s)).await;
        lock(&self.job).practiced.insert(id);
        Ok(json!({ "practice": true }))
    }

    async fn run(
        &self,
        e: &ExperimentRow,
        proto: &Protocol,
        pid: u32,
        order_idx: usize,
        block: usize,
        arm: Arm,
    ) -> Result<Value, String> {
        let apply = proto.plan.applies(arm) && e.action_id != MANUAL;
        self.set_arm(apply.then(|| (ProcId { pid, start: 0 }, e.action_id.clone())))
            .await;
        tokio::time::sleep(Duration::from_secs_f64(proto.settle_s)).await;

        let _one = self
            .capturing
            .clone()
            .try_lock_owned()
            .map_err(|_| "another recording is running; wait for it to finish".to_string())?;
        let target = WinProcesses
            .processes()
            .map_err(err)
            .and_then(|ps| resolve_target(&ps, Some(pid), None))
            .map_err(|_| "the game closed before the run started".to_string())?;
        let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
        let watch = tokio::spawn(self.clone().watch_run(pid, proto.warmup_s, stop_rx));
        let mut counters = PdhCounters::new().map_err(err)?;
        let started_utc = verity_store::utc_now();
        let cfg = CaptureConfig {
            presentmon: self.presentmon.clone(),
            pid,
            duration: Some(Duration::from_secs_f64(proto.warmup_s + proto.measure_s)),
            sample_period: Duration::from_secs(1),
            control: None,
        };
        let cap = capture::run(&cfg, &mut counters, &WinProcesses).await;
        let _ = stop_tx.send(true);
        let watched = watch.await.unwrap_or_default();
        let cap = cap.map_err(err)?;

        let info = WinSystemInfo.system_info().map_err(err)?;
        let freq = qpc_freq();
        let thresholds = Thresholds {
            warmup_s: proto.warmup_s,
            ..Thresholds::default()
        };
        let summary = capture::summarize_capture(
            &cap,
            &target,
            &info.gpus,
            freq,
            info.cpu.logical.len(),
            &thresholds,
        );
        let session_id = if cap.frames.is_empty() {
            None
        } else {
            Some(
                lock(&self.store)
                    .insert_session(&NewSession {
                        pid,
                        started_qpc: cap.start_qpc,
                        ended_qpc: cap.end_qpc,
                        qpc_freq: freq,
                        started_utc: &started_utc,
                        summary: &summary,
                        frames: &cap.frames,
                        series: &capture::series(&cap, pid),
                        gaps: &cap.gaps,
                        process_start_filetime: 0,
                        game_id: Some(e.game_id),
                        profile_json: None,
                        events: &[],
                    })
                    .map_err(err)?,
            )
        };
        let s = &summary.stats;
        let facts = RunFacts {
            expected_s: proto.measure_s,
            measured_s: s.duration_s,
            frames: s.frame_count,
            capture_gap: !summary.capture_gaps.is_empty(),
            ..watched
        };
        let reason = invalid_reason(&facts);
        let metrics = RunMetrics {
            avg_fps: s.avg_fps,
            low_1pct_fps: s.low_1pct_fps,
            low_01pct_fps: s.low_01pct_fps,
            hitch_rate_per_min: s.hitch_rate_per_min,
            pacing_spread_ms: s.pacing_spread_ms,
        };
        let row = RunRow {
            block: block as i64,
            arm: if arm == Arm::B { "B" } else { "A" }.into(),
            order_idx: order_idx as i64,
            session_id,
            valid: reason.is_none(),
            invalid_reason: reason.clone(),
            metrics_json: Some(serde_json::to_string(&metrics).map_err(err)?),
        };
        lock(&self.store).insert_run(e.id, &row).map_err(err)?;
        tracing::info!(
            experiment = e.id,
            block,
            ?arm,
            valid = reason.is_none(),
            "lab run stored"
        );

        let (_, _, runs) = self.load(e.id)?;
        if plan::next_slot(&proto.plan, &runs).is_none() {
            self.finish(e.id, proto, &runs).await?;
        }
        Ok(
            json!({ "valid": reason.is_none(), "reason": reason, "metrics": metrics, "session_id": session_id }),
        )
    }

    /// Watches the measured window for what makes a run invalid.
    async fn watch_run(
        self,
        pid: u32,
        warmup_s: f64,
        mut stop: tokio::sync::watch::Receiver<bool>,
    ) -> RunFacts {
        let mut f = RunFacts::default();
        let started = Instant::now();
        let ac = WinActionSys.on_ac().ok().flatten();
        loop {
            tokio::select! {
                _ = stop.changed() => break,
                _ = tokio::time::sleep(Duration::from_secs(1)) => {}
            }
            if started.elapsed().as_secs_f64() < warmup_s {
                continue;
            }
            let now_ac = WinActionSys.on_ac().ok().flatten();
            f.power_changed |= ac.is_some() && now_ac != ac;
            // Without agent reports the foreground cannot be checked.
            f.lost_foreground |= lock(&self.foreground).is_some_and(|fg| fg != pid);
            f.scan_active |= lock(&self.scan).running();
        }
        f
    }

    async fn finish(&self, id: i64, proto: &Protocol, runs: &[Run]) -> Result<(), String> {
        let (game_id, scene) = {
            let store = lock(&self.store);
            let e = store
                .experiment(id)
                .map_err(err)?
                .ok_or_else(|| "experiment gone".to_string())?;
            (e.game_id, proto.scene.clone())
        };
        let noise = calibration(&lock(&self.store), game_id, &scene).map(|(_, n)| n);
        let outcome = plan::finish(&proto.plan, runs, noise.as_ref());
        let mut result = serde_json::to_value(&outcome).map_err(err)?;
        result["finished_utc"] = json!(verity_store::utc_now());
        result["version"] = json!(env!("CARGO_PKG_VERSION"));
        lock(&self.store)
            .set_experiment_status(id, "done", Some(&result.to_string()))
            .map_err(err)?;
        self.set_arm(None).await;
        self.release_session_mode().await;
        Ok(())
    }

    /// Stops an experiment: puts the change back and keeps completed runs.
    pub async fn abort(&self, id: i64) -> Result<(), String> {
        if lock(&self.job).experiment == Some(id) {
            return Err("wait for the current run to finish, then stop".into());
        }
        let (e, _, _) = self.load(id)?;
        if matches!(e.status.as_str(), "done" | "aborted") {
            return Ok(());
        }
        lock(&self.store)
            .set_experiment_status(id, "aborted", None)
            .map_err(err)?;
        if e.status == "running" {
            self.set_arm(None).await;
            self.release_session_mode().await;
        }
        Ok(())
    }

    /// "Keep for this game": enables the action in the game's profile with
    /// `proven_by`. Only an "improves" verdict on a catalog action qualifies.
    pub fn keep(&self, id: i64) -> Result<Value, String> {
        let (e, _, _) = self.load(id)?;
        let outcome: Outcome = e
            .result_json
            .as_deref()
            .and_then(|r| serde_json::from_str(r).ok())
            .ok_or("this experiment has no result yet")?;
        if outcome.analysis.verdict != Verdict::Improves || e.action_id == MANUAL {
            return Err("only a change the Lab proved and can apply can be kept".into());
        }
        let mut store = lock(&self.store);
        let stored = store.profile(Some(e.game_id)).map_err(err)?;
        let fallback = store.profile(None).map_err(err)?;
        let mut profile = verity_session::profile::load(stored.or(fallback).as_deref());
        profile.actions.insert(
            e.action_id.clone(),
            verity_session::profile::ActionSetting {
                enabled: true,
                params: Value::Null,
                proven_by: Some(id),
            },
        );
        let json = serde_json::to_string(&profile).map_err(err)?;
        store.set_profile(Some(e.game_id), &json).map_err(err)?;
        Ok(json!({ "kept": e.action_id, "game_id": e.game_id }))
    }

    /// Blocks a rigorous test likely needs, from this scene's calibration.
    pub fn plan_hint(&self, game_id: i64, scene: &str) -> Value {
        let store = lock(&self.store);
        match calibration(&store, game_id, scene) {
            Some((cal_id, noise)) => json!({
                "calibration_id": cal_id,
                "noise": noise,
                "blocks": noise.blocks_needed(verity_lab::Metric::Low1pctFps, verity_lab::analysis::DEFAULT_THRESHOLD),
            }),
            None => json!({ "calibration_id": null, "blocks": null }),
        }
    }

    async fn set_arm(&self, change: Option<(ProcId, String)>) {
        let (tx, rx) = oneshot::channel();
        if self.session.tx.send(Msg::Lab(change, tx)).is_ok() {
            let _ = tokio::time::timeout(Duration::from_secs(30), rx).await;
        }
    }

    /// Session Mode stands aside for the experiment: it would record the game
    /// and apply its own profile on top of the arm under test.
    async fn take_over_session_mode(&self) {
        let on = self
            .session
            .view
            .lock()
            .map(|v| v.status["enabled"] == true)
            .unwrap_or(false);
        if on {
            let _ = lock(&self.store).set_setting(SETTING_RESTORE, "1");
            self.session.input(Input::SetEnabled(false)).await;
        }
    }

    async fn release_session_mode(&self) {
        let restore = {
            let mut store = lock(&self.store);
            let still_running = store
                .experiments()
                .map(|es| es.iter().any(|e| e.status == "running"))
                .unwrap_or(false);
            let wanted = store.setting(SETTING_RESTORE).ok().flatten().as_deref() == Some("1");
            if wanted && !still_running {
                let _ = store.set_setting(SETTING_RESTORE, "0");
            }
            wanted && !still_running
        };
        if restore {
            self.session.input(Input::SetEnabled(true)).await;
        }
    }
}

/// What the user does next, in words.
fn step(e: &ExperimentRow, proto: &Protocol, runs: &[Run], practiced: bool) -> Value {
    if matches!(e.status.as_str(), "done" | "aborted") {
        return json!({ "kind": e.status });
    }
    let start = if proto.kind == "benchmark" {
        "start the game's benchmark"
    } else {
        "play your route"
    };
    if !practiced {
        return json!({
            "kind": "practice",
            "text": format!("Practice run: press Start, switch to the game and {start}. It is not counted; it warms up the game and you."),
        });
    }
    let total = proto.plan.slots().len();
    match plan::next_slot(&proto.plan, runs) {
        Some((i, block, arm)) => {
            let on = proto.plan.applies(arm);
            let repeat = runs
                .iter()
                .rev()
                .find(|r| r.block == block && r.arm == arm && !r.valid)
                .and_then(|r| r.invalid_reason.clone());
            let set = if e.action_id == MANUAL && proto.plan.mode != Mode::Calibration {
                if on {
                    format!("Turn your change on ({}). ", e.name)
                } else {
                    "Turn your change off (back to how it was). ".to_string()
                }
            } else {
                String::new()
            };
            json!({
                "kind": "run",
                "index": i + 1,
                "total": total,
                "block": block + 1,
                "arm": arm,
                "change_on": on,
                "repeat_reason": repeat,
                "text": format!("Run {} of {total}. {set}Press Start, switch to the game within {:.0} seconds and {start}.", i + 1, proto.settle_s),
            })
        }
        None => json!({ "kind": "analyzing" }),
    }
}

/// The newest finished calibration of this game and scene, with its noise.
fn calibration(store: &Store, game_id: i64, scene: &str) -> Option<(i64, Noise)> {
    store.experiments().ok()?.into_iter().find_map(|e| {
        let proto: Protocol = serde_json::from_str(&e.protocol_json).ok()?;
        if e.game_id != game_id
            || e.status != "done"
            || proto.plan.mode != Mode::Calibration
            || proto.scene != scene
        {
            return None;
        }
        let out: Outcome = serde_json::from_str(e.result_json.as_deref()?).ok()?;
        Some((e.id, out.noise?))
    })
}

fn suggested_blocks(store: &Store, game_id: i64, scene: &str) -> Option<usize> {
    calibration(store, game_id, scene).and_then(|(_, n)| {
        n.blocks_needed(
            verity_lab::Metric::Low1pctFps,
            verity_lab::analysis::DEFAULT_THRESHOLD,
        )
    })
}

/// Catalog actions the Lab found no help (or harm) for on this game, so
/// Doctor stops suggesting them: (action id, verdict).
pub fn settled_against(store: &Store, game_id: i64) -> Vec<(String, Verdict)> {
    store
        .experiments()
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.game_id == game_id && e.status == "done" && e.action_id != MANUAL)
        .filter_map(|e| {
            let out: Outcome = serde_json::from_str(e.result_json.as_deref()?).ok()?;
            let proto: Protocol = serde_json::from_str(&e.protocol_json).ok()?;
            (proto.plan.mode == Mode::Rigorous
                && matches!(
                    out.analysis.verdict,
                    Verdict::Hurts | Verdict::NoMeasurableEffect
                ))
            .then_some((e.action_id, out.analysis.verdict))
        })
        .collect()
}

fn exe_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

/// A fresh seed, stored with the experiment so its order can be reproduced.
fn seed() -> u64 {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    t ^ (u64::from(std::process::id()) << 32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(status: &str, action: &str) -> ExperimentRow {
        ExperimentRow {
            id: 1,
            game_id: 1,
            name: "Overlay".into(),
            action_id: action.into(),
            params_json: "{}".into(),
            protocol_json: String::new(),
            seed: 1,
            status: status.into(),
            result_json: None,
            created_utc: String::new(),
        }
    }

    fn proto(mode: Mode) -> Protocol {
        Protocol {
            plan: Plan::new(mode, None, 3).unwrap(),
            kind: "guided".into(),
            scene: String::new(),
            warmup_s: 30.0,
            measure_s: 90.0,
            settle_s: 10.0,
        }
    }

    #[test]
    fn steps_practice_then_runs_then_repeat() {
        let p = proto(Mode::Quick);
        let e = row("running", MANUAL);
        assert_eq!(step(&e, &p, &[], false)["kind"], "practice");
        let s = step(&e, &p, &[], true);
        assert_eq!(
            (s["kind"].as_str(), s["index"].as_u64()),
            (Some("run"), Some(1))
        );
        assert!(s["text"].as_str().unwrap().contains("Turn your change"));
        let (_, block, arm) = plan::next_slot(&p.plan, &[]).unwrap();
        let bad = Run {
            block,
            arm,
            valid: false,
            invalid_reason: Some("the charger was plugged in or pulled out".into()),
            metrics: None,
            session_id: None,
        };
        let s = step(&e, &p, &[bad], true);
        assert_eq!(s["index"], 1);
        assert!(s["repeat_reason"].as_str().unwrap().contains("charger"));
        assert_eq!(step(&row("done", MANUAL), &p, &[], true)["kind"], "done");
    }

    #[test]
    fn calibration_never_asks_to_flip_the_change() {
        let s = step(
            &row("running", MANUAL),
            &proto(Mode::Calibration),
            &[],
            true,
        );
        assert!(!s["text"].as_str().unwrap().contains("Turn your change"));
        assert_eq!(s["change_on"], false);
    }

    #[test]
    fn exe_name_from_path() {
        assert_eq!(exe_name(r"C:\Games\x\game.exe"), "game.exe");
    }
}
