//! Probe: Defender status, threat history and the scan method (docs/15-malware-scan.md).
//! `cargo run -p verity-probes --bin defender` reads only.
//! `cargo run -p verity-probes --bin defender -- scan` also calls
//! `MSFT_MpScan.Start(ScanType = 1)`: a real quick scan if Defender is running.

use verity_sys::wmi::{Value, Wmi};

const NS: &str = r"ROOT\Microsoft\Windows\Defender";

fn main() {
    println!("{:?}", verity_sys::wsc::antivirus_products());
    let w = Wmi::connect(NS).expect("connect");
    let props = [
        "AMRunningMode",
        "AntivirusEnabled",
        "RealTimeProtectionEnabled",
        "AntivirusSignatureAge",
        "QuickScanAge",
        "FullScanAge",
    ];
    let status = w
        .query("SELECT * FROM MSFT_MpComputerStatus", &props)
        .expect("status");
    for (p, v) in props.iter().zip(&status[0]) {
        println!("{p}: {v:?}");
    }
    let threats = w
        .query(
            "SELECT * FROM MSFT_MpThreatDetection",
            &[
                "ThreatID",
                "InitialDetectionTime",
                "ThreatStatusID",
                "ActionSuccess",
            ],
        )
        .expect("detections");
    println!("detections: {threats:?}");
    if std::env::args().nth(1).as_deref() == Some("scan") {
        let r = w.call(
            "MSFT_MpScan",
            "MSFT_MpScan",
            "Start",
            &[("ScanType", Value::Int(1))],
        );
        println!("MSFT_MpScan.Start: {r:?}");
    }
}
