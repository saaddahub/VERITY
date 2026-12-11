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
const USER_TIME: usize = 40;
const KERNEL_TIME: usize = 48;
const BASE_PRIORITY: usize = 72;
const PROCESS_ID: usize = 80;

/// One process in the system-wide snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapProc {
    pub pid: u32,
    /// FILETIME.
    pub created: u64,
    /// User plus kernel time, 100 ns units.
    pub cpu: u64,
    /// Base priority: 4 idle, 6 below normal, 8 normal, 10 above normal, 13 high, 24 realtime.
    pub base_priority: i32,
}

/// Start time (FILETIME, 100 ns since 1601) of every running process, read
/// from one system-wide snapshot that opens no process:
/// `NtQuerySystemInformation(SystemProcessInformation)`. Verified on Windows
/// 11 25H2 (build 26200); see `docs/notes/decisions.md`.
///
/// The caller checks the result against a start time it read itself before
/// trusting it. Fallback when this returns None or an error: every start time
/// is unknown (0), which leaves every process untouched.
pub fn process_start_times() -> Result<Option<Vec<(u32, u64)>>, OsError> {
    Ok(process_snapshot()?.map(|v| v.into_iter().map(|p| (p.pid, p.created)).collect()))
}

/// Start time, CPU time and base priority of every running process, from the
/// same snapshot as [`process_start_times`]. Opens no process.
pub fn process_snapshot() -> Result<Option<Vec<SnapProc>>, OsError> {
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

const SYSTEM_PROCESS_ID_INFORMATION: u32 = 88;

#[repr(C)]
struct ProcessIdInformation {
    pid: usize,
    length: u16,
    maximum_length: u16,
    buffer: *mut u16,
}

/// The image path of process `pid` in NT form (`\Device\HarddiskVolume3\...`),
/// read without opening the process:
/// `NtQuerySystemInformation(SystemProcessIdInformation)`. **(verify)** on
/// the owner's build with `tools/m11-admin.ps1`.
///
/// Fallback when this returns None: `net.app_block` says it cannot find the
/// app's file and changes nothing.
pub fn image_path(pid: u32) -> Result<Option<String>, OsError> {
    if !cfg!(feature = "undocumented") {
        return Ok(None);
    }
    type Query = unsafe extern "system" fn(u32, *mut std::ffi::c_void, u32, *mut u32) -> i32;
    // SAFETY: as in `process_snapshot`.
    let module = unsafe { LoadLibraryExW(w!("ntdll.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .map_err(hresult("LoadLibraryExW"))?;
    let Some(f) = lookup(module, s!("NtQuerySystemInformation")) else {
        return Ok(None);
    };
    // SAFETY: as in `process_snapshot`.
    let query = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Query>(f) };
    // Paths are at most 32767 UTF-16 units.
    let mut name = vec![0u16; 1024];
    loop {
        let mut info = ProcessIdInformation {
            pid: pid as usize,
            length: 0,
            maximum_length: (name.len() * 2).min(u16::MAX as usize) as u16,
            buffer: name.as_mut_ptr(),
        };
        // SAFETY: `info` is the documented layout and its buffer holds
        // `maximum_length` bytes for the call's duration.
        let status = unsafe {
            query(
                SYSTEM_PROCESS_ID_INFORMATION,
                (&mut info as *mut ProcessIdInformation).cast(),
                std::mem::size_of::<ProcessIdInformation>() as u32,
                std::ptr::null_mut(),
            )
        };
        if status == STATUS_INFO_LENGTH_MISMATCH && name.len() < 32768 {
            name.resize(
                (usize::from(info.maximum_length) / 2 + 1).max(name.len() * 2),
                0,
            );
            continue;
        }
        if status < 0 {
            return Ok(None);
        }
        let n = (usize::from(info.length) / 2).min(name.len());
        return Ok(Some(String::from_utf16_lossy(&name[..n])));
    }
}

/// Walks the snapshot's linked entries; stops at the first malformed one.
fn parse_process_times(raw: &[u8]) -> Vec<SnapProc> {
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
        out.push(SnapProc {
            pid: pid as u32,
            created,
            cpu: field(at + USER_TIME)
                .unwrap_or(0)
                .saturating_add(field(at + KERNEL_TIME).unwrap_or(0)),
            base_priority: raw
                .get(at + BASE_PRIORITY..at + BASE_PRIORITY + 4)
                .and_then(|b| b.try_into().ok())
                .map_or(0, i32::from_le_bytes),
        });
        if next == 0 {
            break;
        }
        at += next as usize;
    }
    out
}

/// `SystemMemoryListInformation` and its `MemoryPurgeStandbyList` command.
const SYSTEM_MEMORY_LIST_INFORMATION: u32 = 80;
const MEMORY_PURGE_STANDBY_LIST: u32 = 4;

/// Enables a privilege the token holds for the life of the returned guard,
/// then puts the token back as it was.
struct Privilege {
    token: windows::Win32::Foundation::HANDLE,
    previous: windows::Win32::Security::TOKEN_PRIVILEGES,
}

impl Privilege {
    fn enable(name: windows::core::PCWSTR) -> Result<Self, OsError> {
        use windows::Win32::Foundation::{GetLastError, ERROR_NOT_ALL_ASSIGNED, HANDLE, LUID};
        use windows::Win32::Security::{
            AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES,
            SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
        };
        use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

        let mut token = HANDLE::default();
        // SAFETY: the pseudo-handle of this process; `token` is a valid out-pointer.
        unsafe {
            OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
                &mut token,
            )
        }
        .map_err(hresult("OpenProcessToken"))?;
        let close = |e| {
            // SAFETY: `token` came from OpenProcessToken and is closed once here.
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(token) };
            e
        };
        let mut luid = LUID::default();
        // SAFETY: `name` is a NUL-terminated privilege name; `luid` a valid out-pointer.
        unsafe { LookupPrivilegeValueW(None, name, &mut luid) }
            .map_err(hresult("LookupPrivilegeValueW"))
            .map_err(close)?;
        let want = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES {
                Luid: luid,
                Attributes: SE_PRIVILEGE_ENABLED,
            }],
        };
        let mut previous = TOKEN_PRIVILEGES::default();
        let mut len = 0u32;
        // SAFETY: `want` and `previous` are valid, sized TOKEN_PRIVILEGES.
        unsafe {
            AdjustTokenPrivileges(
                token,
                false,
                Some(&want),
                size_of::<TOKEN_PRIVILEGES>() as u32,
                Some(&mut previous),
                Some(&mut len),
            )
        }
        .map_err(hresult("AdjustTokenPrivileges"))
        .map_err(close)?;
        // Success with ERROR_NOT_ALL_ASSIGNED means the token lacks the privilege.
        // SAFETY: reads the calling thread's last error.
        if unsafe { GetLastError() } == ERROR_NOT_ALL_ASSIGNED {
            return Err(close(OsError {
                api: "AdjustTokenPrivileges",
                code: ERROR_NOT_ALL_ASSIGNED.0,
            }));
        }
        Ok(Self { token, previous })
    }
}

impl Drop for Privilege {
    fn drop(&mut self) {
        use windows::Win32::Security::AdjustTokenPrivileges;
        // SAFETY: `previous` is the state AdjustTokenPrivileges reported; an
        // empty one (privilege already enabled) restores nothing.
        let _ = unsafe {
            AdjustTokenPrivileges(self.token, false, Some(&self.previous), 0, None, None)
        };
        // SAFETY: the token came from OpenProcessToken and is closed once.
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.token) };
    }
}

/// Clears the standby list once: `NtSetSystemInformation(
/// SystemMemoryListInformation, MemoryPurgeStandbyList)`, with
/// `SeProfileSingleProcessPrivilege` enabled only for the call. **(verify)**
/// on each build: the admin test `standby_purge` checks the standby cache
/// shrinks.
///
/// Returns false when the function is missing or the feature is off; the
/// action then reports "not applicable" and changes nothing.
pub fn purge_standby_list() -> Result<bool, OsError> {
    if !cfg!(feature = "undocumented") {
        return Ok(false);
    }
    type Set = unsafe extern "system" fn(u32, *mut std::ffi::c_void, u32) -> i32;
    // SAFETY: loads the system copy of ntdll.dll, which every process already
    // has loaded; it stays loaded, so the function pointer stays valid.
    let module = unsafe { LoadLibraryExW(w!("ntdll.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .map_err(hresult("LoadLibraryExW"))?;
    let Some(f) = lookup(module, s!("NtSetSystemInformation")) else {
        return Ok(false);
    };
    // SAFETY: the signature is `NTSTATUS (SYSTEM_INFORMATION_CLASS, PVOID, ULONG)`.
    let set = unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, Set>(f) };
    let _privilege = Privilege::enable(w!("SeProfileSingleProcessPrivilege"))?;
    let mut command = MEMORY_PURGE_STANDBY_LIST;
    // SAFETY: the input is one ULONG command, as the information class expects.
    let status = unsafe {
        set(
            SYSTEM_MEMORY_LIST_INFORMATION,
            std::ptr::from_mut(&mut command).cast(),
            size_of::<u32>() as u32,
        )
    };
    if status < 0 {
        return Err(OsError {
            api: "NtSetSystemInformation",
            code: status as u32,
        });
    }
    Ok(true)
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
        let got: Vec<_> = parse_process_times(&raw)
            .iter()
            .map(|p| (p.pid, p.created))
            .collect();
        assert_eq!(got, vec![(0, 0), (4, 11), (1234, 99)]);
    }

    #[test]
    fn stops_at_a_truncated_buffer() {
        let mut raw = entry(256, 4, 11);
        raw.extend(&entry(0, 8, 22)[..40]);
        let got = parse_process_times(&raw);
        assert_eq!((got.len(), got[0].pid, got[0].created), (1, 4, 11));
        assert!(parse_process_times(&[0u8; 10]).is_empty());
    }

    #[test]
    fn reads_this_process_image_path() {
        let p = image_path(std::process::id()).unwrap().unwrap();
        let exe = std::env::current_exe().unwrap();
        let name = exe.file_name().unwrap().to_string_lossy().to_string();
        assert!(p.starts_with(r"\Device\"), "{p}");
        assert!(p.ends_with(&name), "{p}");
    }

    #[test]
    fn purge_needs_the_privilege() {
        // Unelevated the token lacks the privilege, so nothing is cleared.
        // Elevated runs are the admin test in verity-actions.
        if let Err(e) = purge_standby_list() {
            assert_eq!(e.api, "AdjustTokenPrivileges");
        }
    }

    #[test]
    fn reads_this_process_start_time() {
        let times = process_start_times().unwrap().unwrap();
        assert!(times.len() > 10);
        assert!(times
            .iter()
            .any(|&(pid, t)| pid == std::process::id() && t > 0));
    }

    #[test]
    fn snapshot_cpu_time_and_priority_match_this_process() {
        // Burn a little CPU so the time is non-zero.
        let mut x = 0u64;
        for i in 0..20_000_000u64 {
            x = x.wrapping_add(i * i);
        }
        assert!(x > 0);
        let me = process_snapshot()
            .unwrap()
            .unwrap()
            .into_iter()
            .find(|p| p.pid == std::process::id())
            .unwrap();
        assert!(me.cpu > 0, "{me:?}");
        assert_eq!(me.base_priority, 8, "{me:?}");
    }
}
