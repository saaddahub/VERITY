//! Admin-only handle audit (docs/11-roadmap.md M8, docs/09-safety.md §2): in
//! strict passive mode Verity never opens the game's process, even with
//! `sched.game_priority` switched on. Every OpenProcess call is watched with
//! the Microsoft-Windows-Kernel-Audit-API-Calls ETW provider, so a handle
//! opened and closed within a millisecond is still seen.
//! Run from an elevated terminal after a service reinstall:
//!     powershell -ExecutionPolicy Bypass -File tools\m8-admin.ps1

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use verity_core::actions::{ActionSys, ProcKey};
use verity_ipc::{Client, Role, PIPE_NAME};
use verity_sys::actions::WinActionSys;
use verity_sys::etw::{Config, Provider, Trace};

/// Microsoft-Windows-Kernel-Audit-API-Calls.
const AUDIT_API: u128 = 0xe02a841c_75a3_4fa7_afc8_ae09cf9b7f23;
/// Its OpenProcess event; the payload starts with the target pid (u32).
/// (verify) by the positive control below, which this test runs first.
const OPEN_PROCESS: u16 = 5;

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

/// (caller pid, target pid) of every OpenProcess call while the trace runs.
type Opens = Arc<Mutex<Vec<(u32, u32)>>>;

fn audit() -> (Trace, Opens) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let trace = Trace::start(
        Config {
            name: "VerityHandleAudit",
            guid: 0x5a1e7e57_0000_4000_8000_000000000a0d,
            kernel_flags: 0,
            providers: vec![Provider {
                guid: AUDIT_API,
                keywords: u64::MAX,
                level: 5,
            }],
        },
        Box::new(move |e| {
            if e.id == OPEN_PROCESS && e.data.len() >= 4 {
                let target = u32::from_le_bytes([e.data[0], e.data[1], e.data[2], e.data[3]]);
                sink.lock().unwrap().push((e.pid, target));
            }
        }),
    )
    .expect("start the audit trace (elevated terminal?)");
    (trace, seen)
}

fn wait_seen(seen: &Mutex<Vec<(u32, u32)>>, pair: (u32, u32), limit: Duration) -> bool {
    let t = Instant::now();
    while t.elapsed() < limit {
        if seen.lock().unwrap().contains(&pair) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

#[test]
#[ignore = "elevated; about 40 s"]
fn strict_passive_game_is_never_opened() {
    let exe = tool("framegen.exe");
    let game_id = rpc(
        "games.add",
        json!({ "exe_path": exe.to_string_lossy(), "name": "framegen" }),
    )["id"]
        .as_i64()
        .expect("game id");
    let before = rpc("profile.get", json!({ "game_id": game_id }))["profile"].clone();
    let mut profile = before.clone();
    profile["strict_passive"] = json!(true);
    profile["actions"]["sched.game_priority"] = json!({ "enabled": true });
    rpc(
        "profile.set",
        json!({ "game_id": game_id, "profile": profile }),
    );
    rpc("session.enable", json!({ "on": true }));

    let (trace, seen) = audit();
    let mut g = Command::new(&exe)
        .args(["--fps", "60", "--duration", "40"])
        .spawn()
        .expect("framegen");
    let game = g.id();
    // Positive control: this test's own open of the game must be reported,
    // or the trace or the payload layout is wrong and silence proves nothing.
    std::thread::sleep(Duration::from_secs(1));
    let created = WinActionSys
        .processes()
        .unwrap()
        .into_iter()
        .find(|p| p.key.pid == game)
        .map(|p| p.key.created)
        .expect("framegen running");
    let _ = WinActionSys.priority_class(ProcKey { pid: game, created });
    assert!(
        wait_seen(&seen, (std::process::id(), game), Duration::from_secs(10)),
        "the audit trace did not report this test's own OpenProcess"
    );

    // Stand in for the desktop app: report the game in front.
    let front = Arc::new(AtomicU32::new(game));
    let stop = Arc::new(AtomicBool::new(false));
    let beat = {
        let (front, stop) = (front.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                let _ = try_rpc(
                    "agent.foreground",
                    json!({ "pid": front.load(Ordering::Relaxed), "audio": [] }),
                );
                std::thread::sleep(Duration::from_secs(2));
            }
        })
    };
    let t = Instant::now();
    while rpc("session.status", json!({ "since": u64::MAX }))["status"]["state"] != "active" {
        assert!(t.elapsed() < Duration::from_secs(30), "no active session");
        std::thread::sleep(Duration::from_millis(250));
    }
    std::thread::sleep(Duration::from_secs(8));
    let _ = g.kill();
    let _ = g.wait();
    std::thread::sleep(Duration::from_secs(5));
    stop.store(true, Ordering::Relaxed);
    let _ = beat.join();
    trace.stop();
    rpc(
        "profile.set",
        json!({ "game_id": game_id, "profile": before }),
    );

    // Verity's processes: the service and anything it started (PresentMon).
    let procs = WinActionSys.processes().unwrap();
    let service = procs
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case("verity-service.exe"))
        .map(|p| p.key.pid)
        .expect("verity-service.exe running");
    let ours: Vec<u32> = procs
        .iter()
        .filter(|p| p.key.pid == service || p.parent == service)
        .map(|p| p.key.pid)
        .collect();
    let opened: Vec<(u32, u32)> = seen
        .lock()
        .unwrap()
        .iter()
        .copied()
        .filter(|(caller, target)| *target == game && ours.contains(caller))
        .collect();
    println!(
        "OpenProcess calls seen: {}; by Verity on the game: {opened:?}",
        seen.lock().unwrap().len()
    );
    assert!(
        opened.is_empty(),
        "Verity opened the strict passive game: {opened:?}"
    );
}
