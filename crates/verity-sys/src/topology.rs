//! The CPU's layout: CPU sets (`GetSystemCpuSetInformation`) and last-level
//! cache sizes (`GetLogicalProcessorInformationEx`).

use verity_core::topology::{CacheDomain, LogicalCpu, Topology};
use verity_core::OsError;
use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
use windows::Win32::System::SystemInformation::{
    CpuSetInformation, GetLogicalProcessorInformationEx, GetSystemCpuSetInformation, RelationCache,
    SYSTEM_CPU_SET_INFORMATION, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
};

use crate::hresult;

/// Every CPU set on the machine.
pub fn cpu_sets() -> Result<Vec<LogicalCpu>, OsError> {
    let mut len = 0u32;
    // SAFETY: size query; fails with ERROR_INSUFFICIENT_BUFFER.
    if !unsafe { GetSystemCpuSetInformation(None, 0, &mut len, None, None) }.as_bool() {
        let e = windows::core::Error::from_win32();
        if e.code() != ERROR_INSUFFICIENT_BUFFER.to_hresult() {
            return Err(hresult("GetSystemCpuSetInformation")(e));
        }
    }
    // u64 storage keeps the entries 8-byte aligned.
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` holds at least `len` bytes.
    if !unsafe {
        GetSystemCpuSetInformation(
            Some(buf.as_mut_ptr().cast::<SYSTEM_CPU_SET_INFORMATION>()),
            len,
            &mut len,
            None,
            None,
        )
    }
    .as_bool()
    {
        return Err(hresult("GetSystemCpuSetInformation")(
            windows::core::Error::from_win32(),
        ));
    }
    let bytes = buf.as_ptr().cast::<u8>();
    let mut out = Vec::new();
    let mut off = 0usize;
    while off + size_of::<SYSTEM_CPU_SET_INFORMATION>() <= len as usize {
        // SAFETY: `off` stays inside the `len` bytes Windows filled; each
        // entry starts 8-byte aligned and begins with its own size.
        let info = unsafe { &*bytes.add(off).cast::<SYSTEM_CPU_SET_INFORMATION>() };
        if info.Size == 0 {
            break;
        }
        if info.Type == CpuSetInformation {
            // SAFETY: `Type` says the union holds a CPU set.
            let cs = unsafe { info.Anonymous.CpuSet };
            out.push(LogicalCpu {
                set_id: cs.Id,
                group: cs.Group,
                index: cs.LogicalProcessorIndex,
                core: cs.CoreIndex,
                llc: cs.LastLevelCacheIndex,
                efficiency_class: cs.EfficiencyClass,
            });
        }
        off += info.Size as usize;
    }
    Ok(out)
}

/// Size of the largest-level cache each processor belongs to.
fn caches(cpus: &[LogicalCpu]) -> Result<Vec<CacheDomain>, OsError> {
    let mut len = 0u32;
    // SAFETY: size query; fails with ERROR_INSUFFICIENT_BUFFER.
    if let Err(e) = unsafe { GetLogicalProcessorInformationEx(RelationCache, None, &mut len) } {
        if e.code() != ERROR_INSUFFICIENT_BUFFER.to_hresult() {
            return Err(hresult("GetLogicalProcessorInformationEx")(e));
        }
    }
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` holds at least `len` bytes, 8-byte aligned.
    unsafe {
        GetLogicalProcessorInformationEx(
            RelationCache,
            Some(
                buf.as_mut_ptr()
                    .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(),
            ),
            &mut len,
        )
    }
    .map_err(hresult("GetLogicalProcessorInformationEx"))?;
    let bytes = buf.as_ptr().cast::<u8>();
    // (level, bytes, group, mask) of every data or unified cache.
    let mut found = Vec::new();
    let mut off = 0usize;
    while off + size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>() <= len as usize {
        // SAFETY: `off` stays inside the filled bytes; each entry gives its size.
        let info = unsafe {
            &*bytes
                .add(off)
                .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>()
        };
        if info.Size == 0 {
            break;
        }
        if info.Relationship == RelationCache {
            // SAFETY: the relationship says the union holds a cache.
            let c = unsafe { &info.Anonymous.Cache };
            // SAFETY: every cache entry carries at least one group mask.
            let m = unsafe { c.Anonymous.GroupMask };
            found.push((c.Level, u64::from(c.CacheSize), m.Group, m.Mask));
        }
        off += info.Size as usize;
    }
    let Some(top) = found.iter().map(|f| f.0).max() else {
        return Ok(Vec::new());
    };
    let mut out: Vec<CacheDomain> = Vec::new();
    for (_, size, group, mask) in found.into_iter().filter(|f| f.0 == top) {
        if let Some(cpu) = cpus
            .iter()
            .find(|c| c.group == group && c.index < 64 && mask & (1usize << c.index) != 0)
        {
            if !out.iter().any(|d| d.llc == cpu.llc) {
                out.push(CacheDomain {
                    llc: cpu.llc,
                    bytes: size,
                });
            }
        }
    }
    Ok(out)
}

pub fn topology() -> Result<Topology, OsError> {
    let cpus = cpu_sets()?;
    // Presets that need cache sizes are simply not offered without them.
    let caches = caches(&cpus).unwrap_or_default();
    Ok(Topology { cpus, caches })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_machine_topology() {
        let t = topology().unwrap();
        let n = std::thread::available_parallelism().unwrap().get();
        assert_eq!(t.cpus.len(), n);
        assert!(!t.caches.is_empty(), "{t:?}");
        assert!(t.caches.iter().all(|c| c.bytes >= 1 << 20));
    }
}
