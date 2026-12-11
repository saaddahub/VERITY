//! The CPU's layout as Windows reports it (docs/12-process-rules.md,
//! "Presets from the CPU's real layout").

use serde::{Deserialize, Serialize};

/// One logical processor, by its CPU set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogicalCpu {
    /// CPU set id: what `SetProcessDefaultCpuSets` takes.
    pub set_id: u32,
    pub group: u16,
    /// Group-relative logical processor number.
    pub index: u8,
    /// Group-relative core id: logical processors of one core share it.
    pub core: u8,
    /// Last-level cache id: logical processors sharing that cache share it.
    pub llc: u8,
    /// Higher is faster; all equal on a CPU without efficiency cores.
    pub efficiency_class: u8,
}

/// Size of each last-level cache, by the `llc` id of its processors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheDomain {
    pub llc: u8,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Topology {
    pub cpus: Vec<LogicalCpu>,
    /// Empty when the cache sizes could not be read.
    pub caches: Vec<CacheDomain>,
}
