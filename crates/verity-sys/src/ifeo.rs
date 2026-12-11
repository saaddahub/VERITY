//! `sched.game_priority_ifeo` (docs/05-actions.md): a per-exe default CPU
//! priority under Image File Execution Options, which Windows applies when
//! the exe starts. Opens no process. The key path is this constant plus a
//! validated bare exe name; nothing else under HKLM can be written here.

use verity_core::OsError;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_INVALID_PARAMETER, WIN32_ERROR};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegDeleteKeyW, RegOpenKeyExW,
    RegQueryInfoKeyW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
    KEY_SET_VALUE, REG_DWORD, REG_OPTION_NON_VOLATILE, REG_VALUE_TYPE,
};

use crate::{check, wide};

const IFEO: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options";
const VALUE: &str = "CpuPriorityClass";

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the key came from RegOpenKeyExW/RegCreateKeyExW and is closed once.
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

/// A bare exe file name: no path, no wildcard, no control characters.
pub fn valid_exe(name: &str) -> bool {
    name.len() <= 128
        && name.to_ascii_lowercase().ends_with(".exe")
        && name.len() > 4
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-' | '(' | ')' | '+'))
}

fn paths(exe: &str) -> Result<(String, String), OsError> {
    if !valid_exe(exe) {
        return Err(OsError {
            api: "ifeo",
            code: ERROR_INVALID_PARAMETER.0,
        });
    }
    let exe_key = format!(r"{IFEO}\{exe}");
    Ok((format!(r"{exe_key}\PerfOptions"), exe_key))
}

fn open(path: &str) -> Result<Option<Key>, OsError> {
    let w = wide(path);
    let mut k = HKEY::default();
    // SAFETY: `w` is NUL-terminated; `k` is owned by `Key` below.
    let e = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(w.as_ptr()),
            None,
            KEY_READ,
            &mut k,
        )
    };
    if e == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    check("RegOpenKeyExW", e)?;
    Ok(Some(Key(k)))
}

/// The exe's `CpuPriorityClass`, if set.
pub fn priority(exe: &str) -> Result<Option<u32>, OsError> {
    let (perf, _) = paths(exe)?;
    let Some(k) = open(&perf)? else {
        return Ok(None);
    };
    let n = wide(VALUE);
    let mut ty = REG_VALUE_TYPE::default();
    let mut v = 0u32;
    let mut len = 4u32;
    // SAFETY: `v` is 4 writable bytes, as `len` says.
    let e = unsafe {
        RegQueryValueExW(
            k.0,
            PCWSTR(n.as_ptr()),
            None,
            Some(&mut ty),
            Some(std::ptr::from_mut(&mut v).cast()),
            Some(&mut len),
        )
    };
    if e == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    check("RegQueryValueExW", e)?;
    // Another type is not a priority Windows would apply.
    Ok((ty == REG_DWORD && len == 4).then_some(v))
}

/// True when the key has no values and no subkeys (or does not exist).
fn empty(path: &str) -> Result<bool, OsError> {
    let Some(k) = open(path)? else {
        return Ok(true);
    };
    let (mut subkeys, mut values) = (0u32, 0u32);
    // SAFETY: only the two counts are requested; both are valid out-pointers.
    check("RegQueryInfoKeyW", unsafe {
        RegQueryInfoKeyW(
            k.0,
            None,
            None,
            None,
            Some(&mut subkeys),
            None,
            None,
            Some(&mut values),
            None,
            None,
            None,
            None,
        )
    })?;
    Ok(subkeys == 0 && values == 0)
}

fn delete_if_empty(path: &str) -> Result<(), OsError> {
    if !empty(path)? {
        return Ok(());
    }
    let w = wide(path);
    // SAFETY: `w` is NUL-terminated; RegDeleteKeyW removes only a key without subkeys.
    let e: WIN32_ERROR = unsafe { RegDeleteKeyW(HKEY_LOCAL_MACHINE, PCWSTR(w.as_ptr())) };
    if e == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    check("RegDeleteKeyW", e)
}

/// Sets (or, with None, removes) the exe's `CpuPriorityClass`. Removing also
/// deletes `PerfOptions` and the exe's key when nothing else is left in them.
pub fn set_priority(exe: &str, class: Option<u32>) -> Result<(), OsError> {
    let (perf, exe_key) = paths(exe)?;
    match class {
        Some(v) => {
            let w = wide(&perf);
            let mut k = HKEY::default();
            // SAFETY: `w` is NUL-terminated; `k` is owned by `Key` below.
            check("RegCreateKeyExW", unsafe {
                RegCreateKeyExW(
                    HKEY_LOCAL_MACHINE,
                    PCWSTR(w.as_ptr()),
                    None,
                    PCWSTR::null(),
                    REG_OPTION_NON_VOLATILE,
                    KEY_SET_VALUE,
                    None,
                    &mut k,
                    None,
                )
            })?;
            let k = Key(k);
            let n = wide(VALUE);
            // SAFETY: `n` is NUL-terminated; the data is a 4-byte DWORD.
            check("RegSetValueExW", unsafe {
                RegSetValueExW(
                    k.0,
                    PCWSTR(n.as_ptr()),
                    None,
                    REG_DWORD,
                    Some(&v.to_le_bytes()),
                )
            })
        }
        None => {
            let (k, n) = (wide(&perf), wide(VALUE));
            // SAFETY: both strings are NUL-terminated.
            let e = unsafe {
                RegDeleteKeyValueW(HKEY_LOCAL_MACHINE, PCWSTR(k.as_ptr()), PCWSTR(n.as_ptr()))
            };
            if e != ERROR_FILE_NOT_FOUND {
                check("RegDeleteKeyValueW", e)?;
            }
            delete_if_empty(&perf)?;
            delete_if_empty(&exe_key)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_names_are_bare_and_safe() {
        for ok in [
            "game.exe",
            "VALORANT-Win64-Shipping.exe",
            "My Game (DX12).exe",
        ] {
            assert!(valid_exe(ok), "{ok}");
        }
        for bad in [
            r"..\x.exe",
            r"C:\g.exe",
            "a/b.exe",
            "*.exe",
            ".exe",
            "game.dll",
            "a\0.exe",
        ] {
            assert!(!valid_exe(bad), "{bad}");
        }
        assert!(set_priority(r"..\evil.exe", Some(6)).is_err());
    }

    #[test]
    fn reads_without_admin_rights() {
        // HKLM is readable by every user; nothing is set for a made-up exe.
        assert_eq!(priority("verity-no-such-game.exe").unwrap(), None);
    }
}
