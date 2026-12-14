//! The Settings screen's app-side parts: starting with Windows (the current
//! user's Run key, Verity's own entry only) and the settings file used to
//! back up settings or carry them to another PC. Everything stays on this PC.

use serde_json::{json, Value};
use verity_core::actions::{ActionSys, RegValue};
use verity_sys::actions::WinActionSys;

use crate::{call, Res};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "Verity";
/// Started from the Run key: tray only, no window (saves ~440 MB).
pub const TRAY_ARG: &str = "--tray";
const FILE_VERSION: u64 = 1;
/// A settings file is a profile plus rules; anything bigger is not one.
const MAX_FILE: u64 = 256 * 1024;

/// A newer signed release, if there is one. Runs only when the user asks or
/// has opted in; only the app goes online, never the service
/// (docs/09-safety.md, section 3).
#[tauri::command]
pub async fn update_check(app: tauri::AppHandle) -> Res<Option<Value>> {
    use tauri_plugin_updater::UpdaterExt;
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    Ok(update.map(|u| json!({ "version": u.version, "notes": u.body })))
}

/// Downloads the update, checks its signature against the key built into
/// this version, then runs the installer, which closes Verity, upgrades the
/// service and keeps every setting and change.
#[tauri::command]
pub async fn update_install(app: tauri::AppHandle) -> Res<()> {
    use tauri_plugin_updater::UpdaterExt;
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or("Verity is already up to date")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn startup_get() -> Res<bool> {
    Ok(WinActionSys
        .reg_get(RUN_KEY, RUN_NAME)
        .map_err(|e| e.to_string())?
        .is_some())
}

#[tauri::command]
pub async fn startup_set(on: bool) -> Res<bool> {
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cmd = format!("\"{}\" {TRAY_ARG}", exe.display());
        WinActionSys.reg_set(RUN_KEY, RUN_NAME, &RegValue::Str(cmd))
    } else {
        WinActionSys.reg_delete(RUN_KEY, RUN_NAME)
    }
    .map_err(|e| e.to_string())?;
    startup_get().await
}

/// Writes the default session profile and the process rules to
/// `Downloads\verity-settings.json` and returns the path.
#[tauri::command]
pub async fn settings_export(app: tauri::AppHandle) -> Res<String> {
    use tauri::Manager;
    let profile = call("profile.get", json!({ "game_id": null })).await?;
    let rules: Vec<Value> = call("rules.list", json!({}))
        .await?
        .as_array()
        .map(|a| a.iter().map(|i| i["rule"].clone()).collect())
        .unwrap_or_default();
    let file = json!({
        "verity_settings": FILE_VERSION,
        "profile": profile["profile"],
        "rules": rules,
    });
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let path = dir.join("verity-settings.json");
    let text = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(path.display().to_string())
}

/// Reads a settings file the user picked. The service validates every part
/// when the screen applies it; this only checks it is a Verity settings file.
#[tauri::command]
pub async fn settings_read(path: String) -> Res<Value> {
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size > MAX_FILE {
        return Err("That file is too big to be a Verity settings file.".into());
    }
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&text)
        .map_err(|_| "That file is not a Verity settings file.".to_string())?;
    if v["verity_settings"].as_u64() != Some(FILE_VERSION) {
        return Err("That file is not a Verity settings file.".into());
    }
    Ok(v)
}
