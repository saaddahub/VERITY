//! Memory list sizes for `memory.standby_purge` (docs/05-actions.md), from
//! documented sources: `GlobalMemoryStatusEx` and the English PDH counters.

use verity_core::actions::MemoryLists;
use verity_core::OsError;
use windows::core::PCWSTR;
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE, PDH_FMT_LARGE, PDH_HCOUNTER, PDH_HQUERY,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

use crate::{hresult, wide};

/// The three standby lists together make up the standby cache.
const STANDBY: [&str; 3] = [
    r"\Memory\Standby Cache Reserve Bytes",
    r"\Memory\Standby Cache Normal Priority Bytes",
    r"\Memory\Standby Cache Core Bytes",
];

struct Query(PDH_HQUERY);

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: the query came from PdhOpenQueryW and is closed once.
        let _ = unsafe { PdhCloseQuery(self.0) };
    }
}

fn pdh(api: &'static str, status: u32) -> Result<(), OsError> {
    if status == 0 {
        Ok(())
    } else {
        Err(OsError { api, code: status })
    }
}

fn standby_bytes() -> Result<u64, OsError> {
    let mut q = PDH_HQUERY::default();
    // SAFETY: a null data source means live data; `q` is a valid out-parameter.
    pdh("PdhOpenQueryW", unsafe {
        PdhOpenQueryW(PCWSTR::null(), 0, &mut q)
    })?;
    let q = Query(q);
    let mut counters = Vec::new();
    for path in STANDBY {
        let w = wide(path);
        let mut c = PDH_HCOUNTER::default();
        // SAFETY: `w` is NUL-terminated; `c` is a valid out-parameter.
        pdh("PdhAddEnglishCounterW", unsafe {
            PdhAddEnglishCounterW(q.0, PCWSTR(w.as_ptr()), 0, &mut c)
        })?;
        counters.push(c);
    }
    // These are instantaneous counters: one collection is enough.
    // SAFETY: `q` is a valid open query.
    pdh("PdhCollectQueryData", unsafe { PdhCollectQueryData(q.0) })?;
    let mut total = 0u64;
    for c in counters {
        let mut v = PDH_FMT_COUNTERVALUE::default();
        // SAFETY: `c` belongs to `q`; `v` is a valid out-parameter.
        pdh("PdhGetFormattedCounterValue", unsafe {
            PdhGetFormattedCounterValue(c, PDH_FMT_LARGE, None, &mut v)
        })?;
        pdh("PdhGetFormattedCounterValue", v.CStatus)?;
        // SAFETY: PDH_FMT_LARGE was requested, so the union holds `largeValue`.
        total += unsafe { v.Anonymous.largeValue }.max(0) as u64;
    }
    Ok(total)
}

pub fn lists() -> Result<MemoryLists, OsError> {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: `m` is a valid, sized MEMORYSTATUSEX.
    unsafe { GlobalMemoryStatusEx(&mut m) }.map_err(hresult("GlobalMemoryStatusEx"))?;
    Ok(MemoryLists {
        total: m.ullTotalPhys,
        available: m.ullAvailPhys,
        standby: standby_bytes()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_machine_memory_lists() {
        let m = lists().unwrap();
        assert!(m.total > 1 << 30);
        assert!(m.available <= m.total);
        // Windows counts the standby cache inside available memory.
        assert!(m.standby <= m.available + (256 << 20), "{m:?}");
    }
}
