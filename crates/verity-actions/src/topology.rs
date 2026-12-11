//! CPU presets for process rules (docs/12-process-rules.md): offered only
//! when the CPU's real layout has them.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use verity_core::topology::Topology;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preset {
    /// Stable id a rule stores, such as "performance_cores".
    pub id: &'static str,
    pub name: &'static str,
    pub what: &'static str,
    pub set_ids: Vec<u32>,
}

/// Summary for the Processes screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub logical: usize,
    pub cores: usize,
    pub efficiency_classes: usize,
    pub l3_domains: usize,
    pub presets: Vec<Preset>,
}

fn ids(t: &Topology, keep: impl Fn(&verity_core::topology::LogicalCpu) -> bool) -> Vec<u32> {
    t.cpus
        .iter()
        .filter(|c| keep(c))
        .map(|c| c.set_id)
        .collect()
}

pub fn presets(t: &Topology) -> Vec<Preset> {
    let mut out = Vec::new();
    let classes: BTreeSet<u8> = t.cpus.iter().map(|c| c.efficiency_class).collect();
    if let (Some(&lo), Some(&hi)) = (classes.first(), classes.last()) {
        if lo != hi {
            out.push(Preset {
                id: "performance_cores",
                name: "Performance cores",
                what: "Only the fast cores.",
                set_ids: ids(t, |c| c.efficiency_class == hi),
            });
            out.push(Preset {
                id: "efficiency_cores",
                name: "Efficiency cores",
                what: "Only the low-power cores: good for background work.",
                set_ids: ids(t, |c| c.efficiency_class == lo),
            });
        }
    }
    let llcs: BTreeSet<(u16, u8)> = t.cpus.iter().map(|c| (c.group, c.llc)).collect();
    if llcs.len() >= 2 {
        let size = |llc: u8| t.caches.iter().find(|d| d.llc == llc).map(|d| d.bytes);
        let mut by_size: Vec<(u64, u8)> = llcs
            .iter()
            .filter_map(|&(_, l)| size(l).map(|s| (s, l)))
            .collect();
        by_size.sort_unstable();
        let distinct: BTreeSet<u64> = by_size.iter().map(|s| s.0).collect();
        if by_size.len() == 2 && distinct.len() == 2 {
            let (small, big) = (by_size[0].1, by_size[1].1);
            out.push(Preset {
                id: "cache_ccd",
                name: "Cache-heavy cores",
                what: "The cores that share the largest cache, which many games prefer.",
                set_ids: ids(t, |c| c.llc == big),
            });
            out.push(Preset {
                id: "frequency_ccd",
                name: "High-frequency cores",
                what: "The cores of the other die, which clock higher.",
                set_ids: ids(t, |c| c.llc == small),
            });
        }
        if let Some(&(g, first)) = llcs.first() {
            out.push(Preset {
                id: "one_ccd",
                name: "One die",
                what: "Only the cores of one die, so threads share a cache.",
                set_ids: ids(t, |c| c.group == g && c.llc == first),
            });
        }
    }
    let mut first_of_core: BTreeMap<(u16, u8), u32> = BTreeMap::new();
    for c in &t.cpus {
        first_of_core
            .entry((c.group, c.core))
            .and_modify(|id| *id = (*id).min(c.set_id))
            .or_insert(c.set_id);
    }
    if first_of_core.len() < t.cpus.len() {
        out.push(Preset {
            id: "one_thread_per_core",
            name: "One thread per core",
            what: "The first thread of each core, so no two threads share a core.",
            set_ids: first_of_core.into_values().collect(),
        });
    }
    out
}

pub fn summary(t: &Topology) -> Summary {
    let cores: BTreeSet<(u16, u8)> = t.cpus.iter().map(|c| (c.group, c.core)).collect();
    let classes: BTreeSet<u8> = t.cpus.iter().map(|c| c.efficiency_class).collect();
    let llcs: BTreeSet<(u16, u8)> = t.cpus.iter().map(|c| (c.group, c.llc)).collect();
    Summary {
        logical: t.cpus.len(),
        cores: cores.len(),
        efficiency_classes: classes.len(),
        l3_domains: llcs.len(),
        presets: presets(t),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use verity_core::topology::{CacheDomain, LogicalCpu};

    /// `cores` of (threads, efficiency class, llc).
    pub fn topo(cores: &[(u8, u8, u8)], caches: &[(u8, u64)]) -> Topology {
        let mut cpus = Vec::new();
        for (core, &(threads, class, llc)) in cores.iter().enumerate() {
            for _ in 0..threads {
                let n = cpus.len() as u8;
                cpus.push(LogicalCpu {
                    set_id: 256 + u32::from(n),
                    group: 0,
                    index: n,
                    core: core as u8,
                    llc,
                    efficiency_class: class,
                });
            }
        }
        Topology {
            cpus,
            caches: caches
                .iter()
                .map(|&(llc, bytes)| CacheDomain { llc, bytes })
                .collect(),
        }
    }

    fn preset_ids(t: &Topology) -> Vec<&'static str> {
        presets(t).iter().map(|p| p.id).collect()
    }

    #[test]
    fn the_dev_laptop_gets_only_one_thread_per_core() {
        // i5-11400H: 6 cores, 12 threads, one L3, no efficiency classes.
        let t = topo(&[(2, 0, 0); 6], &[(0, 12 << 20)]);
        let s = summary(&t);
        assert_eq!(
            (s.logical, s.cores, s.efficiency_classes, s.l3_domains),
            (12, 6, 1, 1)
        );
        assert_eq!(preset_ids(&t), ["one_thread_per_core"]);
        assert_eq!(s.presets[0].set_ids.len(), 6);
    }

    #[test]
    fn a_hybrid_cpu_gets_performance_and_efficiency_presets() {
        // 6 P-cores with SMT (class 1) and 8 E-cores (class 0), one L3.
        let mut cores = vec![(2, 1, 0); 6];
        cores.extend([(1, 0, 0); 8]);
        let t = topo(&cores, &[(0, 24 << 20)]);
        let p = presets(&t);
        assert_eq!(
            preset_ids(&t),
            [
                "performance_cores",
                "efficiency_cores",
                "one_thread_per_core"
            ]
        );
        assert_eq!(p[0].set_ids.len(), 12);
        assert_eq!(p[1].set_ids.len(), 8);
    }

    #[test]
    fn an_x3d_cpu_gets_cache_and_frequency_presets() {
        // Two 8-core dies: llc 0 with 96 MB (3D V-Cache), llc 8 with 32 MB.
        let mut cores = vec![(2, 0, 0); 8];
        cores.extend([(2, 0, 8); 8]);
        let t = topo(&cores, &[(0, 96 << 20), (8, 32 << 20)]);
        let p = presets(&t);
        assert_eq!(
            preset_ids(&t),
            [
                "cache_ccd",
                "frequency_ccd",
                "one_ccd",
                "one_thread_per_core"
            ]
        );
        assert!(p[0]
            .set_ids
            .iter()
            .all(|id| t.cpus.iter().any(|c| c.set_id == *id && c.llc == 0)));
        assert_eq!(p[1].set_ids.len(), 16);
        // Two equal dies (no V-Cache): one die, but no cache preset.
        let even = topo(&cores, &[(0, 32 << 20), (8, 32 << 20)]);
        assert_eq!(preset_ids(&even), ["one_ccd", "one_thread_per_core"]);
    }
}
