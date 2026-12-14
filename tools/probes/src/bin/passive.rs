//! Prints, for each library game, whether Verity treats it as strict passive
//! (docs/09-safety.md §2) and why.
//!
//! usage: passive <path to a copy of verity.db>

use std::path::Path;

use verity_actions::anticheat::{strict_passive, GameFacts};
use verity_core::actions::ActionSys;
use verity_sys::actions::WinActionSys;

fn main() {
    let db = std::env::args()
        .nth(1)
        .expect("path to a copy of verity.db");
    let store = verity_store::Store::open(Path::new(&db)).expect("open the database copy");
    let running: Vec<String> = WinActionSys
        .processes()
        .expect("process list")
        .into_iter()
        .map(|p| p.name)
        .collect();
    let list = |d: &Path| -> Vec<String> {
        std::fs::read_dir(d)
            .map(|r| {
                r.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    };
    for g in store.games().expect("games") {
        let modules = store.game_modules(g.id).expect("modules");
        let why = strict_passive(
            &GameFacts {
                exe_path: &g.exe_path,
                source: &g.source,
                user_flag: false,
                modules: &modules,
            },
            list,
            &running,
        );
        println!(
            "{:<28} {:<8} {}",
            g.name,
            g.source,
            why.as_deref().unwrap_or("may be optimized")
        );
    }
}
