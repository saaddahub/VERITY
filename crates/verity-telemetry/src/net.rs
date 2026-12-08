//! Per-app network use from Microsoft-Windows-Kernel-Network (docs/13-network.md).
//! Only the process id and the byte count are read; addresses and ports in
//! the same payload are never decoded or kept (docs/09-safety.md §7).
//!
//! Layout from the provider's manifest **(verify)** with
//! `tools/probes/src/bin/net.rs`: every send and receive event, TCP and UDP,
//! IPv4 and IPv6, starts with `PID: u32, size: u32`.

use std::collections::HashMap;

use verity_sys::etw::{read, EtwEvent};

pub const KERNEL_NETWORK: u128 = 0x7dd42a49_5329_4832_8dfd_43d979153a88;
/// `KERNEL_NETWORK_KEYWORD_IPV4 | KERNEL_NETWORK_KEYWORD_IPV6`.
pub const KERNEL_NETWORK_KEYWORDS: u64 = 0x10 | 0x20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
}

/// TCP send 10/26, receive 11/27; UDP send 42/58, receive 43/59 (IPv4/IPv6).
fn direction(id: u16) -> Option<Dir> {
    match id {
        10 | 26 | 42 | 58 => Some(Dir::Up),
        11 | 27 | 43 | 59 => Some(Dir::Down),
        _ => None,
    }
}

/// (pid, bytes, direction) of one send or receive.
pub fn decode(e: &EtwEvent) -> Option<(u32, u32, Dir)> {
    if e.provider != KERNEL_NETWORK {
        return None;
    }
    let dir = direction(e.id)?;
    let pid = read::u32_at(e.data, 0)?;
    let size = read::u32_at(e.data, 4)?;
    // A single send or receive larger than 64 MiB means a misread layout.
    (size <= 64 << 20).then_some((pid, size, dir))
}

/// Byte totals per process since the meter started.
#[derive(Debug, Default, Clone)]
pub struct NetTotals {
    pub by_pid: HashMap<u32, (u64, u64)>,
}

impl NetTotals {
    pub fn add(&mut self, pid: u32, bytes: u32, dir: Dir) {
        let t = self.by_pid.entry(pid).or_default();
        match dir {
            Dir::Up => t.0 += u64::from(bytes),
            Dir::Down => t.1 += u64::from(bytes),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(id: u16, data: &[u8]) -> EtwEvent<'_> {
        EtwEvent {
            provider: KERNEL_NETWORK,
            id,
            version: 0,
            opcode: 0,
            pid: 4,
            tid: 0,
            qpc: 0,
            data,
            is_64bit: true,
        }
    }

    fn payload(pid: u32, size: u32) -> Vec<u8> {
        let mut d = pid.to_le_bytes().to_vec();
        d.extend(size.to_le_bytes());
        d.extend([0u8; 28]); // addresses and ports, never read
        d
    }

    #[test]
    fn sends_and_receives_decode_by_id() {
        let d = payload(1234, 1460);
        assert_eq!(decode(&ev(10, &d)), Some((1234, 1460, Dir::Up)));
        assert_eq!(decode(&ev(27, &d)), Some((1234, 1460, Dir::Down)));
        assert_eq!(decode(&ev(42, &d)), Some((1234, 1460, Dir::Up)));
        assert_eq!(decode(&ev(59, &d)), Some((1234, 1460, Dir::Down)));
        // Connect, disconnect and retransmit carry no new bytes.
        assert_eq!(decode(&ev(12, &d)), None);
    }

    #[test]
    fn short_or_implausible_payloads_yield_nothing() {
        assert_eq!(decode(&ev(10, &[1, 2, 3])), None);
        assert_eq!(decode(&ev(10, &payload(1, u32::MAX))), None);
        let mut other = ev(10, &[0; 8]);
        other.provider = 1;
        assert_eq!(decode(&other), None);
    }

    #[test]
    fn totals_add_per_process_and_direction() {
        let mut t = NetTotals::default();
        t.add(7, 100, Dir::Up);
        t.add(7, 50, Dir::Down);
        t.add(7, 25, Dir::Up);
        assert_eq!(t.by_pid[&7], (125, 50));
    }
}
