//! Where game launchers keep their libraries: registry reads and volume
//! listing for the library scan (docs/06-session-mode.md).

use std::path::PathBuf;

use verity_core::OsError;
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::ERROR_NO_MORE_ITEMS;
use windows::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetLogicalDriveStringsW, QueryDosDeviceW,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, HKEY_LOCAL_MACHINE, HKEY_USERS, KEY_READ,
};

use crate::system::{reg_string, reg_string_in};
use crate::{check, from_wide, wide};

const STEAM_KEY: &str = r"SOFTWARE\WOW6432Node\Valve\Steam";
const GOG_KEY: &str = r"SOFTWARE\WOW6432Node\GOG.com\Games";
/// Windows' installed-apps list (documented): 64-bit view, then the 32-bit one.
const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_WOW: &str = r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";
/// `ERROR_FILE_NOT_FOUND`: the key does not exist.
const NOT_FOUND: u32 = 2;
/// `DRIVE_FIXED` from WinBase.h.
const DRIVE_FIXED: u32 = 3;

/// Steam's install folder from HKLM (the service is SYSTEM, so HKCU is not the user's).
pub fn steam_install_dir() -> Option<PathBuf> {
    reg_string(STEAM_KEY, "InstallPath").ok().map(PathBuf::from)
}

/// One installed GOG game: (id, name, folder, listed exe).
pub struct GogGame {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub exe: Option<PathBuf>,
}

/// GOG Galaxy's per-game keys. Missing key means no GOG games.
pub fn gog_games() -> Result<Vec<GogGame>, OsError> {
    let ids = match subkeys(HKEY_LOCAL_MACHINE, GOG_KEY) {
        Ok(ids) => ids,
        Err(e) if e.code == NOT_FOUND => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    Ok(ids
        .into_iter()
        .filter_map(|id| {
            let key = format!(r"{GOG_KEY}\{id}");
            let name = reg_string(&key, "gameName").ok()?;
            let path = PathBuf::from(reg_string(&key, "path").ok()?);
            let exe = reg_string(&key, "exe").ok().map(PathBuf::from);
            Some(GogGame {
                id,
                name,
                path,
                exe,
            })
        })
        .collect())
}

/// One entry of Windows' installed-apps list (an uninstall registry key).
pub struct UninstallEntry {
    /// The key's own name, e.g. `Riot Game valorant.live`.
    pub key: String,
    pub name: String,
    pub publisher: String,
    pub install_location: String,
    pub display_icon: String,
    pub uninstall_string: String,
}

/// Installed-apps entries of the machine and of every signed-in user. The
/// service is SYSTEM, so users' entries come from their loaded hives under
/// HKEY_USERS. A hive or key that cannot be read is skipped.
pub fn uninstall_entries() -> Vec<UninstallEntry> {
    let mut places = vec![
        (HKEY_LOCAL_MACHINE, UNINSTALL.to_string()),
        (HKEY_LOCAL_MACHINE, UNINSTALL_WOW.to_string()),
    ];
    match subkeys(HKEY_USERS, "") {
        Ok(users) => places.extend(
            users
                .into_iter()
                // Real accounts only; `_Classes` hives hold file associations.
                .filter(|sid| sid.starts_with("S-1-5-21-") && !sid.ends_with("_Classes"))
                .map(|sid| (HKEY_USERS, format!(r"{sid}\{UNINSTALL}"))),
        ),
        Err(e) => tracing::warn!("user hives unreadable: {e}"),
    }
    let mut out = Vec::new();
    for (root, path) in places {
        let keys = match subkeys(root, &path) {
            Ok(k) => k,
            Err(e) if e.code == NOT_FOUND => continue,
            Err(e) => {
                tracing::warn!("installed apps unreadable at {path}: {e}");
                continue;
            }
        };
        for key in keys {
            let sub = format!(r"{path}\{key}");
            let get = |v: &str| reg_string_in(root, &sub, v).unwrap_or_default();
            out.push(UninstallEntry {
                name: get("DisplayName"),
                publisher: get("Publisher"),
                install_location: get("InstallLocation"),
                display_icon: get("DisplayIcon"),
                uninstall_string: get("UninstallString"),
                key,
            });
        }
    }
    out
}

fn subkeys(root: HKEY, path: &str) -> Result<Vec<String>, OsError> {
    let p = wide(path);
    let mut key = HKEY::default();
    // SAFETY: `p` is NUL-terminated; `key` receives the opened handle, closed below.
    let e = unsafe { RegOpenKeyExW(root, PCWSTR(p.as_ptr()), None, KEY_READ, &mut key) };
    check("RegOpenKeyExW", e)?;
    let mut out = Vec::new();
    let mut result = Ok(());
    for i in 0.. {
        // Registry key names are at most 255 characters.
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: `key` is open; `name`/`len` describe a writable buffer of `len` chars.
        let e = unsafe {
            RegEnumKeyExW(
                key,
                i,
                Some(PWSTR(name.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if e == ERROR_NO_MORE_ITEMS {
            break;
        }
        if let Err(err) = check("RegEnumKeyExW", e) {
            result = Err(err);
            break;
        }
        out.push(from_wide(&name[..len as usize]));
    }
    // SAFETY: `key` was opened above and is closed once.
    let _ = unsafe { RegCloseKey(key) };
    result.map(|_| out)
}

/// Root of each fixed drive, e.g. `C:\`.
pub fn fixed_volumes() -> Vec<PathBuf> {
    let mut buf = [0u16; 512];
    // SAFETY: `buf` is a writable buffer; the return is the length written.
    let n = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    if n == 0 || n > buf.len() {
        return Vec::new();
    }
    buf[..n]
        .split(|&c| c == 0)
        .filter(|s| !s.is_empty())
        .filter(|root| {
            let w: Vec<u16> = root.iter().copied().chain(Some(0)).collect();
            // SAFETY: `w` is a NUL-terminated root path.
            let kind = unsafe { GetDriveTypeW(PCWSTR(w.as_ptr())) };
            kind == DRIVE_FIXED
        })
        .map(|root| PathBuf::from(String::from_utf16_lossy(root)))
        .collect()
}

/// (NT device, drive) pairs such as (`\Device\HarddiskVolume3`, `C:`), so
/// kernel image paths can be compared with library paths.
pub fn dos_devices() -> Vec<(String, String)> {
    let mut buf = [0u16; 512];
    // SAFETY: `buf` is a writable buffer; the return is the length written.
    let n = unsafe { GetLogicalDriveStringsW(Some(&mut buf)) } as usize;
    if n == 0 || n > buf.len() {
        return Vec::new();
    }
    buf[..n]
        .split(|&c| c == 0)
        .filter(|s| s.len() >= 2)
        .filter_map(|root| {
            let drive = String::from_utf16_lossy(&root[..2]); // "C:"
            let w = wide(&drive);
            let mut target = [0u16; 512];
            // SAFETY: `w` is NUL-terminated; `target` is a writable buffer.
            let len = unsafe { QueryDosDeviceW(PCWSTR(w.as_ptr()), Some(&mut target)) };
            (len > 0).then(|| (from_wide(&target), drive))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_machine_and_user_installed_apps() {
        let all = uninstall_entries();
        assert!(all.iter().any(|e| !e.name.is_empty()));
    }
}
