//! Runs Doctor in-process, unelevated, on this machine: the agent facts read
//! here plus the service's own `doctor.rs` over a copy of the database.
//!
//! usage: doctor [<path to a copy of verity.db> [<session id>]]

#[path = "../../../../apps/verity-service/src/doctor.rs"]
#[allow(dead_code)]
mod doctor;

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let store = match args.first() {
        Some(p) => verity_store::Store::open(Path::new(p)).expect("open the database copy"),
        None => verity_store::Store::open_in_memory().expect("in-memory store"),
    };
    let session_id = args.get(1).map(|s| s.parse::<i64>().expect("session id"));
    let exes: Vec<String> = store
        .games()
        .expect("games")
        .into_iter()
        .map(|g| g.exe_path)
        .collect();
    let agent = verity_ipc::agent::doctor_facts(&exes);
    println!(
        "agent facts: {}",
        serde_json::to_string_pretty(&agent).unwrap()
    );
    let p: doctor::DoctorParams = serde_json::from_value(serde_json::json!({
        "session_id": session_id,
        "agent": agent,
    }))
    .expect("params");
    let report = doctor::run(&store, p).expect("doctor");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
