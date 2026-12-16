use std::ffi::c_void;

use verity_core::telemetry::{ProcessApi, ProcessEntry};
use verity_core::OsError;
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::SystemInformation::{GetSystemTimePreciseAsFileTime, GetTickCount64};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetProcessTimes, OpenProcess, WaitForSingleObject,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
};

use crate::{from_wide, hresult};

/// Current QueryPerformanceCounter value.
pub fn qpc() -> u64 {
    let mut t = 0i64;
    // SAFETY: `t` is a valid out-parameter; the call cannot fail on supported Windows.
    let _ = unsafe { QueryPerformanceCounter(&mut t) };
    t as u64
}

/// QPC ticks per second.
pub fn qpc_freq() -> u64 {
    let mut f = 0i64;
    // SAFETY: `f` is a valid out-parameter; the call cannot fail on supported Windows.
    let _ = unsafe { QueryPerformanceFrequency(&mut f) };
    f as u64
}

/// When Windows last started, in seconds since 1601 (UTC). Stable within a
/// boot to a second or so; a restart changes it.
pub fn boot_time_s() -> u64 {
    // SAFETY: GetTickCount64 has no preconditions.
    let up_ms = unsafe { GetTickCount64() };
    (filetime_now() / 10_000_000).saturating_sub(up_ms / 1000)
}

/// Current UTC time as a FILETIME (100 ns since 1601).
pub fn filetime_now() -> u64 {
    // SAFETY: no preconditions.
    let ft = unsafe { GetSystemTimePreciseAsFileTime() };
    (ft.dwHighDateTime as u64) << 32 | ft.dwLowDateTime as u64
}

/// The real `ProcessApi`: a Toolhelp snapshot, which opens no process.
pub struct WinProcesses;

impl ProcessApi for WinProcesses {
    fn processes(&self) -> Result<Vec<ProcessEntry>, OsError> {
        // SAFETY: no preconditions; the returned handle is closed below.
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }
            .map_err(hresult("CreateToolhelp32Snapshot"))?;
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut out = Vec::new();
        // SAFETY: `snapshot` is valid and `entry.dwSize` is set; an error ends the walk.
        let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
        while more {
            out.push(ProcessEntry {
                pid: entry.th32ProcessID,
                name: from_wide(&entry.szExeFile),
            });
            // SAFETY: as above.
            more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
        }
        // SAFETY: `snapshot` came from CreateToolhelp32Snapshot and is closed once.
        let _ = unsafe { CloseHandle(snapshot) };
        Ok(out)
    }
}

/// Creation time of a process, in FILETIME ticks: with the pid, its identity.
fn created(handle: HANDLE) -> Result<u64, OsError> {
    let (mut created, mut exited) = (FILETIME::default(), FILETIME::default());
    let (mut kernel, mut user) = (FILETIME::default(), FILETIME::default());
    // SAFETY: `handle` is a live process handle; all four out-pointers are valid.
    unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) }
        .map_err(hresult("GetProcessTimes"))?;
    Ok((created.dwHighDateTime as u64) << 32 | created.dwLowDateTime as u64)
}

/// This process's identity: (pid, creation time).
pub fn own_identity() -> Result<(u32, u64), OsError> {
    // SAFETY: both calls only read the current process; the pseudo-handle is always valid.
    unsafe { Ok((GetCurrentProcessId(), created(GetCurrentProcess())?)) }
}

/// Waits up to `timeout_ms` for the process `(pid, created)` to exit. Returns
/// at once when it is already gone or the pid now names another process.
/// For Verity's own app handing over to its replacement, never for a game.
pub fn wait_exit(pid: u32, created_at: u64, timeout_ms: u32) -> Result<(), OsError> {
    // SAFETY: plain call; a failure means the process is gone (or not ours to wait on).
    let Ok(h) = (unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        )
    }) else {
        return Ok(());
    };
    let same = created(h).map(|c| c == created_at);
    // SAFETY: `h` is the live handle opened above; it is closed exactly once below.
    let waited = matches!(same, Ok(true)).then(|| unsafe { WaitForSingleObject(h, timeout_ms) });
    // SAFETY: as above.
    let _ = unsafe { CloseHandle(h) };
    match waited {
        Some(w) if w.0 == 0x102 => Err(OsError {
            api: "WaitForSingleObject (timed out)",
            code: w.0,
        }),
        _ => same.map(drop),
    }
}

fn cpu_time(handle: HANDLE) -> Result<u64, OsError> {
    let (mut created, mut exited) = (FILETIME::default(), FILETIME::default());
    let (mut kernel, mut user) = (FILETIME::default(), FILETIME::default());
    // SAFETY: `handle` is a live process handle; all four out-pointers are valid.
    unsafe { GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user) }
        .map_err(hresult("GetProcessTimes"))?;
    let ticks = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    Ok(ticks(kernel) + ticks(user))
}

/// Kernel plus user CPU time this process has used, in 100 ns units.
pub fn own_cpu_time() -> Result<u64, OsError> {
    // SAFETY: the pseudo-handle for the current process is always valid.
    cpu_time(unsafe { GetCurrentProcess() })
}

/// CPU time of a child process Verity started itself, in 100 ns units.
/// `raw` must be a live handle to that child (never a game's handle).
pub fn child_cpu_time(raw: *mut c_void) -> Result<u64, OsError> {
    cpu_time(HANDLE(raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wait_exit_follows_identity() {
        let (pid, created) = own_identity().unwrap();
        assert!(created > 0);
        // Same pid, other creation time: another process, so no wait.
        wait_exit(pid, created + 1, 10_000).unwrap();
        // This very process never exits during the test: a timeout.
        assert!(wait_exit(pid, created, 50).is_err());
        // An exited child: returns at once.
        let mut child = std::process::Command::new("cmd")
            .args(["/c", "exit"])
            .spawn()
            .unwrap();
        let child_pid = child.id();
        child.wait().unwrap();
        wait_exit(child_pid, 0, 10_000).unwrap();
    }
}
