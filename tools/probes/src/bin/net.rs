//! Probe (elevated): checks the Microsoft-Windows-Kernel-Network payload
//! layout `verity-telemetry::net` assumes. Sends a known number of bytes over
//! loopback TCP inside this process (no other host is contacted) and compares
//! them with what the decoder counted for this pid.
//! `cargo run -p verity-probes --bin net` from an elevated terminal.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use verity_sys::etw::{Config, Provider, Trace};
use verity_telemetry::net::{decode, NetTotals, KERNEL_NETWORK, KERNEL_NETWORK_KEYWORDS};

const BYTES: usize = 8 << 20;

/// Event id -> (count, first payload length, header pid of the first one).
type Seen = Arc<Mutex<BTreeMap<u16, (u64, usize, u32)>>>;

fn main() {
    let totals: Arc<Mutex<NetTotals>> = Arc::default();
    let seen: Seen = Arc::default();
    let (t2, s2) = (totals.clone(), seen.clone());
    let trace = Trace::start(
        Config {
            name: "VerityProbeNet",
            guid: 0x5e1f0003_0000_4000_8000_000000000003,
            kernel_flags: 0,
            providers: vec![Provider {
                guid: KERNEL_NETWORK,
                keywords: KERNEL_NETWORK_KEYWORDS,
                level: 4,
            }],
        },
        Box::new(move |e| {
            if e.provider != KERNEL_NETWORK {
                return;
            }
            s2.lock()
                .unwrap()
                .entry(e.id)
                .or_insert((0, e.data.len(), e.pid))
                .0 += 1;
            if let Some((pid, size, dir)) = decode(e) {
                t2.lock().unwrap().add(pid, size, dir);
            }
        }),
    )
    .expect("start the trace (run elevated)");
    std::thread::sleep(Duration::from_millis(500));

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut s, _) = listener.accept().unwrap();
        let mut buf = vec![0u8; 64 * 1024];
        let mut got = 0usize;
        while got < BYTES {
            let n = s.read(&mut buf).unwrap();
            if n == 0 {
                break;
            }
            got += n;
        }
        got
    });
    let mut c = TcpStream::connect(addr).unwrap();
    let chunk = vec![7u8; 64 * 1024];
    for _ in 0..BYTES / chunk.len() {
        c.write_all(&chunk).unwrap();
    }
    drop(c);
    let received = server.join().unwrap();
    std::thread::sleep(Duration::from_secs(3));
    trace.stop();

    println!("event id: count, payload bytes, header pid");
    for (id, (n, len, pid)) in seen.lock().unwrap().iter() {
        println!("  {id}: {n}, {len}, {pid}");
    }
    let me = std::process::id();
    let (up, down) = totals
        .lock()
        .unwrap()
        .by_pid
        .get(&me)
        .copied()
        .unwrap_or((0, 0));
    let pct = |x: u64| x as f64 / BYTES as f64 * 100.0;
    println!("sent {BYTES} B, received {received} B over loopback");
    println!(
        "decoded for pid {me}: up {up} B ({:.1}%), down {down} B ({:.1}%)",
        pct(up),
        pct(down)
    );
    let ok = (95.0..=105.0).contains(&pct(up)) && (95.0..=105.0).contains(&pct(down));
    println!(
        "{}",
        if ok {
            "LAYOUT OK (within 5%)"
        } else {
            "LAYOUT NOT CONFIRMED"
        }
    );
}
