//! Undocumented Windows APIs (CLAUDE.md): each behind the `undocumented`
//! feature, looked up at run time, with a documented fallback when missing.

use verity_core::OsError;
use windows::core::{s, w, GUID};
use windows::Win32::Foundation::{FARPROC, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};

use crate::hresult;

/// The power mode slider (Settings > System > Power). Verified on Windows 11
/// 25H2 (build 26200); see `docs/notes/decisions.md`.
///
/// Fallback when the functions are missing: `power.session_overlay` reports
/// "not applicable" and changes nothing.
pub struct PowerOverlay {
    get: unsafe extern "system" fn(*mut GUID) -> u32,
    set: unsafe extern "system" fn(GUID) -> u32,
}

fn lookup(module: HMODULE, name: windows::core::PCSTR) -> FARPROC {
    // SAFETY: `module` is a loaded module and `name` a NUL-terminated ASCII name.
    unsafe { GetProcAddress(module, name) }
}

impl PowerOverlay {
    /// None when this Windows has no power-mode API (or the feature is off).
    pub fn load() -> Result<Option<Self>, OsError> {
        if !cfg!(feature = "undocumented") {
            return Ok(None);
        }
        // SAFETY: loads the system copy of powrprof.dll only; the module stays
        // loaded for the life of the process, so the function pointers stay valid.
        let module =
            unsafe { LoadLibraryExW(w!("powrprof.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
                .map_err(hresult("LoadLibraryExW"))?;
        let (Some(get), Some(set)) = (
            lookup(module, s!("PowerGetActualOverlayScheme")),
            lookup(module, s!("PowerSetActiveOverlayScheme")),
        ) else {
            return Ok(None);
        };
        // SAFETY: the signatures are `DWORD (GUID*)` and `DWORD (GUID)`, checked
        // by the `actions` probe; on x64 a GUID argument is passed by reference.
        Ok(Some(unsafe {
            Self {
                get: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "system" fn(*mut GUID) -> u32,
                >(get),
                set: std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    unsafe extern "system" fn(GUID) -> u32,
                >(set),
            }
        }))
    }

    /// The overlay the user chose for the current power source.
    pub fn get(&self) -> Result<GUID, OsError> {
        let mut g = GUID::zeroed();
        // SAFETY: `g` is a valid out-parameter.
        let e = unsafe { (self.get)(&mut g) };
        crate::check(
            "PowerGetActualOverlayScheme",
            windows::Win32::Foundation::WIN32_ERROR(e),
        )?;
        Ok(g)
    }

    pub fn set(&self, g: GUID) -> Result<(), OsError> {
        // SAFETY: plain value argument.
        let e = unsafe { (self.set)(g) };
        crate::check(
            "PowerSetActiveOverlayScheme",
            windows::Win32::Foundation::WIN32_ERROR(e),
        )
    }
}

/// `SystemProcessInformation`, the documented information class.
const SYSTEM_PROCESS_INFORMATION: u32 = 5;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC000_0004_u32 as i32;
/// A snapshot larger than this is refused rather than allocated.
const MAX_SNAPSHOT_BYTES: usize = 64 << 20;

// x64 offsets in `SYSTEM_PROCESS_INFORMATION`. `CreateTime` lies inside the
// documented struct's `Reserved1` bytes, so its offset is undocumented.
const NEXT_ENTRY: usize = 0;
const CREATE_TIME: usize = 32;
const PROCESS_ID: usize = 80;

/// Start time (FILETIME, 100 ns since 1601) of every running process, read
/// from one system-wide snapshot that opens no process:
/// `NtQuerySystemInformation(SystemProcessInformation)`. Verified on Windows
/// 11 25H2 (build 26200); see `docs/notes/decisions.md`.
///
/// The caller checks the result against a start time it read itself before
/// trusting it. Fallback when this returns None or an error: every start time
/// is unknown (0), which leaves every process untouched.
pub fn process_start_times() -> Result<Option<Vec<(u32, u64)>>, OsError> {
    if !cfg!(feature = "undocumented") {
        return Ok(None);
    }
    type Query = unsafe extern "system" fn(u32, *mut std::ffi::c_void, u32, *mut u32) -> i32;
    // SAFETY: loads the system copy of ntdll.dll, which every process already
    // has loaded; it stays loaded, so the function pointer stays valid.
    let module = unsafe { LoadLibraryExW(w!("ntdll.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .map_err(hresult("LoadLibraryExW"))?;
    let Some(f) = lookup(module, s!("NtQuerySystemInformation")) else {
        return Ok(None);
    };
    // SAFETY: the documented signature is
    // `NTSTATUS (SYSTEM_INFORMATION_CLASS, PVOID, ULONG, PULONG)`.
    let query = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Query>(f) };
    // u64 elements keep the buffer 8-byte aligned, as the structs need.
    let mut buf: Vec<u64> = vec![0; 1 << 16];
    loop {
        let bytes = buf.len() * 8;
        let mut needed = 0u32;
        // SAFETY: `buf` is writable for `bytes` bytes; `needed` is a valid out-pointer.
        let status = unsafe {
            query(
                SYSTEM_PROCESS_INFORMATION,
                buf.as_mut_ptr().cast(),
                bytes as u32,
                &mut needed,
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH {
            // Processes start between calls, so ask for headroom.
            let want = (needed as usize).max(bytes) * 2;
            if want > MAX_SNAPSHOT_BYTES {
                return Err(OsError {
                    api: "NtQuerySystemInformation",
                    code: status as u32,
                });
            }
            buf.resize(want / 8, 0);
            continue;
        }
        if status < 0 {
            return Err(OsError {
                api: "NtQuerySystemInformation",
                code: status as u32,
            });
        }
        // SAFETY: the u64 buffer is viewed as its own bytes, same lifetime.
        let raw = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), bytes) };
        return Ok(Some(parse_process_times(raw)));
    }
}

/// Walks the snapshot's linked entries; stops at the first malformed one.
fn parse_process_times(raw: &[u8]) -> Vec<(u32, u64)> {
    let field = |at: usize| -> Option<u64> {
        Some(u64::from_le_bytes(raw.get(at..at + 8)?.try_into().ok()?))
    };
    let mut out = Vec::new();
    let mut at = 0usize;
    while let (Some(created), Some(pid), Some(next)) = (
        field(at + CREATE_TIME),
        field(at + PROCESS_ID),
        raw.get(at + NEXT_ENTRY..at + NEXT_ENTRY + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_le_bytes),
    ) {
        out.push((pid as u32, created));
        if next == 0 {
            break;
        }
        at += next as usize;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(next: u32, pid: u64, created: u64) -> Vec<u8> {
        let mut e = vec![0u8; 256];
        e[NEXT_ENTRY..NEXT_ENTRY + 4].copy_from_slice(&next.to_le_bytes());
        e[CREATE_TIME..CREATE_TIME + 8].copy_from_slice(&created.to_le_bytes());
        e[PROCESS_ID..PROCESS_ID + 8].copy_from_slice(&pid.to_le_bytes());
        e
    }

    #[test]
    fn parses_linked_entries() {
        let mut raw = entry(256, 0, 0);
        raw.extend(entry(256, 4, 11));
        raw.extend(entry(0, 1234, 99));
        assert_eq!(parse_process_times(&raw), vec![(0, 0), (4, 11), (1234, 99)]);
    }

    #[test]
    fn stops_at_a_truncated_buffer() {
        let mut raw = entry(256, 4, 11);
        raw.extend(&entry(0, 8, 22)[..40]);
        assert_eq!(parse_process_times(&raw), vec![(4, 11)]);
        assert!(parse_process_times(&[0u8; 10]).is_empty());
    }

    #[test]
    fn reads_this_process_start_time() {
        let times = process_start_times().unwrap().unwrap();
        assert!(times.len() > 10);
        assert!(times
            .iter()
            .any(|&(pid, t)| pid == std::process::id() && t > 0));
    }
}
