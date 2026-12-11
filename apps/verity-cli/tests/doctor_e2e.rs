//! Admin-only end-to-end tests of M2 (Doctor) against the installed service:
//! framegen sessions shaped GPU-heavy, CPU-heavy, capped and with a CPU
//! stressor beside them, each checked for the rule it must fire.
//! Run from an elevated terminal after a service reinstall:
//!     powershell -ExecutionPolicy Bypass -File tools\m2-admin.ps1

use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use verity_ipc::{Client, Role, PIPE_NAME};

fn rpc(method: &str, params: Value) -> Value {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(async {
            let mut c = Client::connect(PIPE_NAME, Role::Cli)
                .await
                .expect("service running");
            c.call(method, params).await
        })
        .unwrap_or_else(|e| panic!("{method} failed: {e}"))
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

fn state_name() -> String {
    rpc("session.status", json!({ "since": u64::MAX }))["status"]["state"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn wait_for(want: &str, limit: Duration) {
    let t = Instant::now();
    while t.elapsed() < limit {
        if state_name() == want {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    panic!("Session Mode did not reach {want} within {limit:?}");
}

fn last_notice_id() -> u64 {
    rpc("session.status", json!({ "since": 0 }))["notices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| n["id"].as_u64())
        .max()
        .unwrap_or(0)
}

fn session_end(since: u64) -> i64 {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(90) {
        let v = rpc("session.status", json!({ "since": since }));
        for n in v["notices"].as_array().into_iter().flatten() {
            if n["kind"] == "session_end" {
                return n["session_id"].as_i64().expect("session id");
            }
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    panic!("no session_end notice");
}

fn framegen(args: &[&str]) -> Child {
    let log = std::env::temp_dir().join(format!("verity-doctor-e2e-{}.csv", std::process::id()));
    Command::new(tool("framegen.exe"))
        .args(args)
        .arg("--log")
        .arg(log)
        .spawn()
        .expect("start framegen")
}

/// Plays one Session Mode session of framegen with `args` (and runs `during`
/// once it is active), then returns Doctor's report for it.
fn session(args: &[&str], during: impl FnOnce()) -> Value {
    rpc("session.enable", json!({ "on": true }));
    let exe = tool("framegen.exe");
    rpc(
        "games.add",
        json!({ "exe_path": exe.to_string_lossy(), "name": "framegen" }),
    );
    wait_for("idle", Duration::from_secs(30));
    let since = last_notice_id();
    let mut g = framegen(args);
    wait_for("active", Duration::from_secs(25));
    during();
    g.wait().expect("framegen exit");
    let id = session_end(since);
    let r = rpc("doctor.run", json!({ "session_id": id, "agent": {} }));
    println!(
        "session {id}: {}",
        serde_json::to_string_pretty(&r).unwrap()
    );
    assert_eq!(r["schema"], 1);
    r
}

fn finding<'a>(r: &'a Value, id: &str) -> Option<&'a Value> {
    r["findings"]
        .as_array()?
        .iter()
        .find(|f| f["rule_id"] == id)
}

fn ids(r: &Value) -> Vec<String> {
    r["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["rule_id"].as_str().map(str::to_string))
        .collect()
}

#[test]
#[ignore = "elevated; needs the installed service; about 1 min"]
fn gpu_heavy_framegen_is_gpu_bound() {
    let r = session(
        &["--uncapped", "--gpu-load", "8", "--duration", "40"],
        || {},
    );
    assert!(finding(&r, "D050").is_some(), "D050 missing: {:?}", ids(&r));
    assert!(finding(&r, "D051").is_none() && finding(&r, "D052").is_none());
}

#[test]
#[ignore = "elevated; needs the installed service; about 1 min"]
fn cpu_heavy_framegen_is_cpu_bound() {
    // 19 ms a frame (52.6 FPS) sits on no refresh divisor or common cap.
    let r = session(
        &["--uncapped", "--cost-ms", "19", "--duration", "40"],
        || {},
    );
    assert!(finding(&r, "D051").is_some(), "D051 missing: {:?}", ids(&r));
    assert!(finding(&r, "D050").is_none() && finding(&r, "D052").is_none());
}

#[test]
#[ignore = "elevated; needs the installed service; about 1 min"]
fn capped_framegen_reports_the_cap() {
    let r = session(&["--fps", "60", "--duration", "40"], || {});
    let f = finding(&r, "D052").unwrap_or_else(|| panic!("D052 missing: {:?}", ids(&r)));
    let cap = f["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "frame cap")
        .and_then(|e| e["value"].as_f64())
        .expect("frame cap evidence");
    assert!((cap - 60.0).abs() < 1.5, "cap {cap}");
}

#[test]
#[ignore = "elevated; needs the installed service; about 1 min"]
fn cpu_stressor_during_play_is_named_with_its_share() {
    let mut stress: Option<Child> = None;
    let r = session(&["--fps", "60", "--duration", "45"], || {
        stress = Some(
            Command::new(tool("stress.exe"))
                .args(["cpu", "--threads", "2", "--ms", "38000"])
                .spawn()
                .expect("start stress"),
        );
    });
    if let Some(mut s) = stress {
        let _ = s.wait();
    }
    let f = finding(&r, "D020").unwrap_or_else(|| panic!("D020 missing: {:?}", ids(&r)));
    let share = f["evidence"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "stress.exe")
        .and_then(|e| e["value"].as_f64())
        .unwrap_or_else(|| panic!("stress.exe not named: {f}"));
    assert!(share > 5.0, "stress.exe share {share}%");
}
