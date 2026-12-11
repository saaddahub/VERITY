//! Service Control Manager calls for `services.session_pause`
//! (docs/05-actions.md). Callers pass only names from the action's
//! compiled-in allowlist; start types are never changed.

use std::time::{Duration, Instant};

use verity_core::OsError;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST, ERROR_SERVICE_NOT_ACTIVE,
    ERROR_SERVICE_REQUEST_TIMEOUT,
};
use windows::Win32::System::Services::{
    CloseServiceHandle, ControlService, OpenSCManagerW, OpenServiceW, QueryServiceStatus,
    StartServiceW, SC_HANDLE, SC_MANAGER_CONNECT, SERVICE_CONTROL_STOP, SERVICE_QUERY_STATUS,
    SERVICE_START, SERVICE_STATUS, SERVICE_STATUS_CURRENT_STATE, SERVICE_STOP, SERVICE_STOPPED,
    SERVICE_STOP_PENDING,
};

use crate::wide;

/// How long a start or stop may take before it counts as failed.
const WAIT: Duration = Duration::from_secs(15);

struct Sc(SC_HANDLE);

impl Drop for Sc {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenSCManagerW/OpenServiceW and is closed once.
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

fn err(api: &'static str, e: windows::core::Error) -> OsError {
    OsError {
        api,
        code: (e.code().0 & 0xFFFF) as u32,
    }
}

/// None when the service is not installed.
fn open(name: &str, access: u32) -> Result<Option<Sc>, OsError> {
    // SAFETY: null machine and database names mean the local active database.
    let scm = unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) }
        .map_err(|e| err("OpenSCManagerW", e))?;
    let scm = Sc(scm);
    let w = wide(name);
    // SAFETY: `w` is NUL-terminated and outlives the call.
    match unsafe { OpenServiceW(scm.0, PCWSTR(w.as_ptr()), access) } {
        Ok(h) => Ok(Some(Sc(h))),
        Err(e) if (e.code().0 & 0xFFFF) as u32 == ERROR_SERVICE_DOES_NOT_EXIST.0 => Ok(None),
        Err(e) => Err(err("OpenServiceW", e)),
    }
}

fn state(s: &Sc) -> Result<SERVICE_STATUS_CURRENT_STATE, OsError> {
    let mut st = SERVICE_STATUS::default();
    // SAFETY: `st` is a valid out-pointer for the call.
    unsafe { QueryServiceStatus(s.0, &mut st) }.map_err(|e| err("QueryServiceStatus", e))?;
    Ok(st.dwCurrentState)
}

fn running(st: SERVICE_STATUS_CURRENT_STATE) -> bool {
    st != SERVICE_STOPPED && st != SERVICE_STOP_PENDING
}

pub fn is_running(name: &str) -> Result<Option<bool>, OsError> {
    match open(name, SERVICE_QUERY_STATUS)? {
        Some(s) => Ok(Some(running(state(&s)?))),
        None => Ok(None),
    }
}

pub fn set_running(name: &str, run: bool) -> Result<(), OsError> {
    let access = SERVICE_QUERY_STATUS | if run { SERVICE_START } else { SERVICE_STOP };
    let s = open(name, access)?.ok_or(OsError {
        api: "OpenServiceW",
        code: ERROR_SERVICE_DOES_NOT_EXIST.0,
    })?;
    if run {
        // SAFETY: no arguments are passed to the service.
        match unsafe { StartServiceW(s.0, None) } {
            Ok(()) => {}
            Err(e) if (e.code().0 & 0xFFFF) as u32 == ERROR_SERVICE_ALREADY_RUNNING.0 => {}
            Err(e) => return Err(err("StartServiceW", e)),
        }
    } else {
        let mut st = SERVICE_STATUS::default();
        // SAFETY: `st` is a valid out-pointer for the call.
        match unsafe { ControlService(s.0, SERVICE_CONTROL_STOP, &mut st) } {
            Ok(()) => {}
            Err(e) if (e.code().0 & 0xFFFF) as u32 == ERROR_SERVICE_NOT_ACTIVE.0 => {}
            Err(e) => return Err(err("ControlService", e)),
        }
    }
    let t = Instant::now();
    while t.elapsed() < WAIT {
        let st = state(&s)?;
        // Started means running, not merely "start pending".
        let done = if run {
            st == windows::Win32::System::Services::SERVICE_RUNNING
        } else {
            st == SERVICE_STOPPED
        };
        if done {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(OsError {
        api: if run {
            "StartServiceW"
        } else {
            "ControlService"
        },
        code: ERROR_SERVICE_REQUEST_TIMEOUT.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_service_state_unelevated() {
        // The event log service always runs; the made-up one is not installed.
        assert_eq!(is_running("EventLog").unwrap(), Some(true));
        assert_eq!(is_running("VerityNoSuchService").unwrap(), None);
        assert!(set_running("VerityNoSuchService", true).is_err());
    }
}
