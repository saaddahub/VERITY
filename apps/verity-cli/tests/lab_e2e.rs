//! Admin-only end-to-end tests of M7 (the Lab) against the installed service,
//! with framegen as the game (docs/08-lab.md, "Tests"): an A/A experiment
//! must not return improves or hurts, and one where arm B runs framegen with
//! a 10% lower frame cost must return improves. The A/A experiment is
//! interrupted by a service restart halfway and must resume.
//! Run from an elevated terminal after a service reinstall:
//!     powershell -ExecutionPolicy Bypass -File tools\m7-admin.ps1

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use verity_ipc::{Client, Role, PIPE_NAME};

/// framegen's frame cost in arm A; arm B of the real test runs 10% cheaper.
const COST_MS: f64 = 10.0;

fn try_rpc(method: &str, params: Value) -> Result<Value, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let mut c = Client::connect(PIPE_NAME, Role::Cli)
                .await
                .map_err(|e| e.to_string())?;
            c.call(method, params).await.map_err(|e| e.to_string())
        })
}

fn rpc(method: &str, params: Value) -> Value {
    try_rpc(method, params).unwrap_or_else(|e| panic!("{method} failed: {e}"))
}

fn tool(name: &str) -> PathBuf {
    let p = PathBuf::from(env!("CARGO_BIN_EXE_verity")).with_file_name(name);
    assert!(
        p.is_file(),
        "build the workspace first: {} is missing",
        p.display()
    );
    p
}

fn framegen_game() -> i64 {
    let exe = tool("framegen.exe");
    rpc(
        "games.add",
        json!({ "exe_path": exe.to_string_lossy(), "name": "framegen" }),
    )["id"]
        .as_i64()
        .expect("game id")
}

fn framegen(cost_ms: f64) -> Child {
    Command::new(tool("framegen.exe"))
        .args([
            "--uncapped",
            "--cost-ms",
            &cost_ms.to_string(),
            "--duration",
            "90",
        ])
        .spawn()
        .expect("start framegen")
}

fn restart_service() {
    let sc = |verb: &str| {
        Command::new("sc.exe")
            .args([verb, "Verity"])
            .output()
            .expect("sc.exe");
    };
    sc("stop");
    std::thread::sleep(Duration::from_secs(4));
    sc("start");
    let t = Instant::now();
    while try_rpc("lab.list", json!({})).is_err() {
        assert!(
            t.elapsed() < Duration::from_secs(30),
            "service did not come back"
        );
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Plays every step of an experiment: arm B at `cost_b`, everything else at
/// `COST_MS`, standing in for the desktop app's foreground reports.
/// `restart_after` restarts the service after that many recorded runs.
fn drive(id: i64, cost_b: f64, restart_after: Option<usize>) -> Value {
    let front = Arc::new(AtomicU32::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let beat = {
        let (front, stop) = (front.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let pid = front.load(Ordering::Relaxed);
                if pid != 0 {
                    let _ = try_rpc("agent.foreground", json!({ "pid": pid }));
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        })
    };
    let mut restarted = restart_after.is_none();
    let result = loop {
        let e = rpc("lab.get", json!({ "id": id }));
        if e["status"] == "done" {
            break e["result"].clone();
        }
        assert!(
            matches!(e["status"].as_str(), Some("created" | "running")),
            "experiment stopped: {e}"
        );
        if !restarted && e["runs"].as_array().map_or(0, Vec::len) >= restart_after.unwrap_or(0) {
            restart_service();
            restarted = true;
            continue;
        }
        let cost = if e["step"]["change_on"] == true {
            cost_b
        } else {
            COST_MS
        };
        let mut g = framegen(cost);
        front.store(g.id(), Ordering::Relaxed);
        std::thread::sleep(Duration::from_secs(2));
        rpc("lab.start", json!({ "id": id }));
        let t = Instant::now();
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let e = rpc("lab.get", json!({ "id": id }));
            if e["running"].is_null() {
                assert!(e["last"]["error"].is_null(), "run failed: {}", e["last"]);
                break;
            }
            assert!(t.elapsed() < Duration::from_secs(120), "run did not finish");
        }
        front.store(0, Ordering::Relaxed);
        let _ = g.kill();
        let _ = g.wait();
    };
    stop.store(true, Ordering::Relaxed);
    let _ = beat.join();
    result
}

fn new_experiment(game_id: i64, name: &str) -> i64 {
    rpc(
        "lab.new",
        json!({
            "game_id": game_id,
            "manual": name,
            "mode": "rigorous",
            "protocol": "benchmark",
            "blocks": 6,
            "warmup_s": 5.0,
            "measure_s": 10.0,
        }),
    )["id"]
        .as_i64()
        .expect("experiment id")
}

#[test]
#[ignore = "elevated; about 6 minutes"]
fn a_a_experiment_claims_nothing_and_survives_a_restart() {
    let game = framegen_game();
    let id = new_experiment(game, "nothing (A/A)");
    let result = drive(id, COST_MS, Some(5));
    let verdict = result["analysis"]["verdict"].as_str().unwrap_or_default();
    println!(
        "A/A verdict: {verdict}; primary {}",
        result["analysis"]["primary"]
    );
    assert!(
        !matches!(verdict, "improves" | "hurts"),
        "A/A returned {verdict}"
    );
}

#[test]
#[ignore = "elevated; about 6 minutes"]
fn a_ten_percent_cheaper_frame_improves() {
    let game = framegen_game();
    let id = new_experiment(game, "framegen 10% cheaper");
    let result = drive(id, COST_MS * 0.9, None);
    let verdict = result["analysis"]["verdict"].as_str().unwrap_or_default();
    println!(
        "10% verdict: {verdict}; primary {}",
        result["analysis"]["primary"]
    );
    assert_eq!(verdict, "improves");
}
