//! What the Windows installer runs (docs/11-roadmap.md, M9): `setup install`
//! after copying the files, `setup remove` before deleting them. Both need
//! an elevated process; the installer is one.

use std::path::Path;

use anyhow::Context;
use verity_core::actions::{ActionSys, SESSION_SCHEME};
use verity_ipc::agent;
use verity_sys::actions::WinActionSys;

use crate::{actions, service};

/// Windows' own Balanced plan; the fallback if the session plan is somehow
/// still active once every change is undone.
const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "Verity";

pub fn setup(args: &[&str]) -> anyhow::Result<()> {
    match args {
        ["install"] => install(),
        ["remove"] => remove(false),
        ["remove", "--purge"] => remove(true),
        _ => anyhow::bail!("usage: verity setup install | remove [--purge]"),
    }
}

/// Registers and starts the service from the folder the installer filled.
/// On an upgrade the old registration is replaced; changes stay as they are.
fn install() -> anyhow::Result<()> {
    if service::installed() {
        service::stop()?;
        service::unregister()?;
    }
    service::install(None)?;
    service::start()
}

/// Undoes every change Verity made, then removes the service. `purge` also
/// deletes the data folder (history, journal, logs).
fn remove(purge: bool) -> anyhow::Result<()> {
    if service::installed() {
        match service::start().and_then(|()| revert_everything()) {
            Ok(()) => {}
            // The uninstall goes on: Windows' own state is checked below and
            // the journal stays in the data folder unless it is purged.
            Err(e) => eprintln!("warning: could not undo changes through the service: {e:#}"),
        }
        service::stop()?;
        service::unregister()?;
    }
    leftovers();
    if purge {
        let dir = verity_sys::paths::data_dir();
        remove_dir(&dir)?;
    }
    println!("Verity is removed");
    Ok(())
}

fn revert_everything() -> anyhow::Result<()> {
    let j = actions::journal()?;
    let r = agent::revert_everything(&j).map_err(anyhow::Error::msg)?;
    let n = ["service", "agent"]
        .iter()
        .map(|k| r[k].as_array().map_or(0, Vec::len))
        .sum::<usize>();
    println!("undid {n} change(s)");
    Ok(())
}

/// What must not outlive Verity even without a journal: the session power
/// plan and the sign-in entry.
fn leftovers() {
    let sys = WinActionSys;
    if sys
        .active_scheme()
        .is_ok_and(|g| g.eq_ignore_ascii_case(SESSION_SCHEME))
    {
        if let Err(e) = sys.set_active_scheme(BALANCED) {
            eprintln!("warning: switching back to the Balanced power plan: {e}");
        }
    }
    if let Err(e) = sys.delete_session_scheme() {
        eprintln!("warning: deleting the \"Verity game session\" power plan: {e}");
    }
    // The installing user's entry; other users' entries point at a missing
    // file and Windows skips them.
    if let Err(e) = sys.reg_delete(RUN_KEY, RUN_NAME) {
        eprintln!("warning: removing the start-with-Windows entry: {e}");
    }
}

fn remove_dir(dir: &Path) -> anyhow::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("delete {}", dir.display()))
        }
        _ => Ok(()),
    }
}
