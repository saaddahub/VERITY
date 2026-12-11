//! `net.live` (docs/13-network.md): per-app upload and download rates from
//! Kernel-Network events. The trace runs only while a client asks for it and
//! stops 30 s after the last call, so an idle PC pays nothing. Only process
//! names and byte counts are kept; no address, port or host name.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};
use verity_core::actions::ActionSys;
use verity_sys::actions::WinActionSys;
use verity_sys::etw::{Config, Provider, Trace};
use verity_telemetry::net::{decode, NetTotals, KERNEL_NETWORK, KERNEL_NETWORK_KEYWORDS};

pub const SESSION: &str = "VerityNet";
const GUID: u128 = 0x5e1f0010_0000_4000_8000_000000000010;
/// The trace stops this long after the last `net.live`.
const IDLE_STOP: Duration = Duration::from_secs(30);

struct Running {
    trace: Trace,
    totals: Arc<Mutex<NetTotals>>,
    started: Instant,
    last_call: Instant,
    /// Totals at the previous call, for rates.
    prev: (Instant, HashMap<u32, (u64, u64)>),
    /// Names of processes seen, kept after they exit.
    names: HashMap<u32, String>,
}

#[derive(Default, Clone)]
pub struct NetMeter(Arc<Mutex<Option<Running>>>);

#[derive(Serialize, Default)]
struct App {
    name: String,
    up_bps: f64,
    down_bps: f64,
    up_total: u64,
    down_total: u64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl NetMeter {
    fn start(&self) -> Result<Running, String> {
        let totals: Arc<Mutex<NetTotals>> = Arc::default();
        let t = totals.clone();
        let trace = Trace::start(
            Config {
                name: SESSION,
                guid: GUID,
                kernel_flags: 0,
                providers: vec![Provider {
                    guid: KERNEL_NETWORK,
                    keywords: KERNEL_NETWORK_KEYWORDS,
                    level: 4,
                }],
            },
            Box::new(move |e| {
                if let Some((pid, size, dir)) = decode(e) {
                    lock(&t).add(pid, size, dir);
                }
            }),
        )
        .map_err(|e| format!("the network view is unavailable: {e}"))?;
        // Stops the trace once no client has asked for a while.
        let me = self.0.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(5));
            let mut g = lock(&me);
            match g.as_ref() {
                Some(r) if r.last_call.elapsed() < IDLE_STOP => {}
                Some(_) => {
                    if let Some(r) = g.take() {
                        r.trace.stop();
                    }
                    return;
                }
                None => return,
            }
        });
        let now = Instant::now();
        Ok(Running {
            trace,
            totals,
            started: now,
            last_call: now,
            prev: (now, HashMap::new()),
            names: HashMap::new(),
        })
    }

    /// Per-app rates since the previous call and totals since the view opened.
    pub fn live(&self) -> Result<Value, String> {
        let mut g = lock(&self.0);
        if g.is_none() {
            *g = Some(self.start()?);
        }
        let Some(r) = g.as_mut() else {
            return Err("the network view is unavailable".into());
        };
        let now = Instant::now();
        r.last_call = now;
        if let Ok(ps) = WinActionSys.processes() {
            for p in ps {
                r.names.insert(p.key.pid, p.name);
            }
        }
        let current = lock(&r.totals).by_pid.clone();
        let span = now.duration_since(r.prev.0).as_secs_f64();
        let mut apps: HashMap<String, App> = HashMap::new();
        for (pid, (up, down)) in &current {
            let name = match pid {
                0 | 4 => "System".to_string(),
                _ => r
                    .names
                    .get(pid)
                    .cloned()
                    .unwrap_or_else(|| "Ended apps".into()),
            };
            let (pu, pd) = r.prev.1.get(pid).copied().unwrap_or((0, 0));
            let a = apps.entry(name.clone()).or_insert_with(|| App {
                name,
                ..App::default()
            });
            a.up_total += up;
            a.down_total += down;
            if span > 0.2 {
                a.up_bps += up.saturating_sub(pu) as f64 / span;
                a.down_bps += down.saturating_sub(pd) as f64 / span;
            }
        }
        r.prev = (now, current);
        let mut list: Vec<App> = apps.into_values().collect();
        list.sort_by(|a, b| {
            (b.up_bps + b.down_bps)
                .total_cmp(&(a.up_bps + a.down_bps))
                .then((b.up_total + b.down_total).cmp(&(a.up_total + a.down_total)))
        });
        Ok(json!({
            "apps": list,
            "since_s": now.duration_since(r.started).as_secs(),
            "lost_events": r.trace.events_lost(),
        }))
    }
}

/// Echoes sent per network test phase, one every [`TEST_GAP`] (10 s).
const TEST_COUNT: u32 = 40;
const TEST_GAP: Duration = Duration::from_millis(250);

#[derive(Serialize, Debug, PartialEq)]
pub struct Latency {
    sent: usize,
    lost: usize,
    median_ms: Option<u32>,
    p95_ms: Option<u32>,
    /// Mean change between consecutive answered echoes.
    jitter_ms: Option<f64>,
}

fn latency(rtts: &[Option<u32>]) -> Latency {
    let ok: Vec<u32> = rtts.iter().flatten().copied().collect();
    let mut sorted = ok.clone();
    sorted.sort_unstable();
    let at = |q: f64| {
        sorted
            .get(((sorted.len() - 1) as f64 * q).round() as usize)
            .copied()
    };
    Latency {
        sent: rtts.len(),
        lost: rtts.len() - ok.len(),
        median_ms: if sorted.is_empty() { None } else { at(0.5) },
        p95_ms: if sorted.is_empty() { None } else { at(0.95) },
        jitter_ms: (ok.len() > 1).then(|| {
            ok.windows(2)
                .map(|w| w[0].abs_diff(w[1]) as f64)
                .sum::<f64>()
                / (ok.len() - 1) as f64
        }),
    }
}

/// `net.test`: latency to the default gateway over about 10 s. Contacts no
/// other host (docs/09-safety.md §3 amendment). The gateway's address is
/// neither returned nor logged.
pub fn test() -> Result<Value, String> {
    match verity_sys::netctl::gateway_rtts(TEST_COUNT, TEST_GAP).map_err(|e| e.to_string())? {
        Some(r) => Ok(json!(latency(&r))),
        None => Err("no router found: this PC has no IPv4 default gateway".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latency_summary() {
        let l = latency(&[Some(2), Some(4), None, Some(3), Some(10)]);
        assert_eq!(l.sent, 5);
        assert_eq!(l.lost, 1);
        assert_eq!(l.median_ms, Some(4)); // sorted 2,3,4,10: index round(1.5) = 2
        assert_eq!(l.p95_ms, Some(10));
        assert_eq!(l.jitter_ms, Some((2.0 + 1.0 + 7.0) / 3.0));
        let none = latency(&[None, None]);
        assert_eq!((none.median_ms, none.jitter_ms), (None, None));
    }
}
