//! Admin-only end-to-end tests of M10 (Process Rules) against the installed
//! service. The target is a copy of ping.exe under a name no game uses, since
//! rules on library games wait for the Lab.
//! Run from an elevated terminal after a service reinstall:
//!     powershell -ExecutionPolicy Bypass -File tools\m10-admin.ps1

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use verity_core::actions::{ActionSys, ProcKey, Throttle, NORMAL_PRIORITY};
use verity_ipc::{Client, Role, PIPE_NAME};
use verity_sys::actions::WinActionSys;

const PROBE: &str = "rulepeek.exe";

fn rpc(method: &str, params: Value) -> Result<Value, String> {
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

fn call(method: &str, params: Value) -> Value {
    rpc(method, params).unwrap_or_else(|e| panic!("{method} failed: {e}"))
}

fn probe_exe() -> PathBuf {
    let dir = std::env::temp_dir().join("verity-rules-e2e");
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join(PROBE);
    if !exe.is_file() {
        std::fs::copy(r"C:\Windows\System32\PING.EXE", &exe).unwrap();
    }
    exe
}

fn spawn() -> (Child, ProcKey) {
    let child = Command::new(probe_exe())
        .args(["-n", "120", "127.0.0.1"])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let key = WinActionSys
        .processes()
        .unwrap()
        .into_iter()
        .find(|p| p.key.pid == child.id())
        .unwrap()
        .key;
    (child, key)
}

fn remove_old_rule() {
    for r in call("rules.list", json!({})).as_array().unwrap() {
        if r["rule"]["exe"].as_str() == Some(PROBE) {
            call("rules.delete", json!({ "id": r["rule"]["id"] }));
        }
    }
}

type Values = (Vec<u32>, u32, Throttle, u32);

fn read(k: ProcKey) -> Values {
    let s = WinActionSys;
    (
        s.default_cpu_sets(k).unwrap(),
        s.priority_class(k).unwrap(),
        s.throttling(k).unwrap(),
        s.memory_priority(k).unwrap(),
    )
}

/// What a fresh process has before any rule.
fn defaults() -> Values {
    (Vec::new(), NORMAL_PRIORITY, Throttle::default(), 5)
}

fn wait_until(what: &str, limit: Duration, mut f: impl FnMut() -> bool) {
    let t = Instant::now();
    while t.elapsed() < limit {
        if f() {
            println!("{what}: {} ms", t.elapsed().as_millis());
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{what} did not happen within {limit:?}");
}

fn live_row(pid: u32) -> Option<Value> {
    call("processes.live", json!({}))["processes"]
        .as_array()?
        .iter()
        .find(|p| p["pid"].as_u64() == Some(pid as u64))
        .cloned()
}

fn set_rule(sets: &[u32]) -> i64 {
    call(
        "rules.set",
        json!({ "rule": {
            "enabled": true, "exe": PROBE,
            "cpu": { "kind": "cpu_sets", "ids": sets },
            "priority": "below_normal", "efficiency": true, "memory_priority": "low"
        }}),
    )["id"]
        .as_i64()
        .unwrap()
}

fn rule_rows(id: i64) -> Vec<Value> {
    call("journal.list", json!({ "open_only": false }))
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["txn_id"].as_str() == Some(&format!("rule-{id}")))
        .cloned()
        .collect()
}

#[test]
#[ignore]
fn high_priority_is_rejected_by_the_schema() {
    let e = rpc(
        "rules.set",
        json!({ "rule": { "enabled": true, "exe": PROBE, "priority": "high" } }),
    )
    .unwrap_err();
    println!("refused: {e}");
    assert!(e.contains("unknown variant"), "{e}");
}

#[test]
#[ignore]
fn rule_applies_on_start_shows_live_and_reverts_when_off() {
    remove_old_rule();
    let topo = call("topology.get", json!({}));
    let sets: Vec<u32> = topo["cpus"].as_array().unwrap()[..2]
        .iter()
        .map(|c| c["set_id"].as_u64().unwrap() as u32)
        .collect();
    let id = set_rule(&sets);

    let (mut child, key) = spawn();
    let want_on = (sets.clone(), 0x4000u32, 2u32);
    wait_until("rule applied after start", Duration::from_secs(3), || {
        let v = read(key);
        (v.0.clone(), v.1, v.3) == want_on
    });
    wait_until(
        "rule shows in processes.live",
        Duration::from_secs(5),
        || live_row(key.pid).is_some_and(|r| r["rule"].as_i64() == Some(id)),
    );

    // Off: every value is back as the snapshot recorded it.
    call("rules.enable", json!({ "id": id, "on": false }));
    assert_eq!(read(key), defaults());

    // Drift: on again, another tool moves the app, off keeps the move.
    call("rules.enable", json!({ "id": id, "on": true }));
    wait_until("rule applied again", Duration::from_secs(3), || {
        read(key).1 == 0x4000
    });
    WinActionSys.set_default_cpu_sets(key, &sets[..1]).unwrap();
    call("rules.enable", json!({ "id": id, "on": false }));
    let after = read(key);
    assert_eq!(
        after.0,
        sets[..1].to_vec(),
        "the other tool's cores are kept"
    );
    assert_eq!(
        (after.1, after.2, after.3),
        (NORMAL_PRIORITY, Throttle::default(), 5)
    );
    assert!(rule_rows(id)
        .iter()
        .any(|r| r["state"].as_str() == Some("superseded")));

    call("rules.delete", json!({ "id": id }));
    let _ = child.kill();
    let _ = child.wait();
}

#[test]
#[ignore]
fn crash_recovery_restores_the_prior_values() {
    remove_old_rule();
    let id = call(
        "rules.set",
        json!({ "rule": { "enabled": true, "exe": PROBE, "priority": "below_normal" } }),
    )["id"]
        .as_i64()
        .unwrap();
    let (mut child, key) = spawn();
    wait_until("rule applied", Duration::from_secs(3), || {
        read(key).1 == 0x4000
    });
    let before_kill: Vec<i64> = rule_rows(id)
        .iter()
        .filter(|r| r["state"].as_str() == Some("applied"))
        .map(|r| r["id"].as_i64().unwrap())
        .collect();
    assert_eq!(before_kill.len(), 1);

    // Kill the service outright, then start it again.
    let st = Command::new("taskkill")
        .args(["/F", "/IM", "verity-service.exe"])
        .status()
        .unwrap();
    assert!(st.success());
    std::thread::sleep(Duration::from_secs(2));
    let verity = PathBuf::from(env!("CARGO_BIN_EXE_verity"));
    assert!(Command::new(verity)
        .args(["service", "start"])
        .status()
        .unwrap()
        .success());
    wait_until("service back", Duration::from_secs(20), || {
        rpc("rules.list", json!({})).is_ok()
    });

    // Recovery put the old row back; the still-enabled rule applies anew.
    let rows = rule_rows(id);
    let old = rows
        .iter()
        .find(|r| r["id"].as_i64() == Some(before_kill[0]))
        .unwrap();
    assert_eq!(old["state"].as_str(), Some("reverted"), "{old}");
    wait_until(
        "rule applied again after restart",
        Duration::from_secs(5),
        || read(key).1 == 0x4000,
    );

    call("rules.delete", json!({ "id": id }));
    assert_eq!(read(key).1, NORMAL_PRIORITY);
    let _ = child.kill();
    let _ = child.wait();
}
