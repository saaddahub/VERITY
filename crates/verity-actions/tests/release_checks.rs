//! docs/09-safety.md section 8, checked on every `cargo test`: the excluded
//! tweaks (section 4) and network code (section 3) appear nowhere in what
//! Verity ships. Specs and this file name them, so docs/ and this file are
//! not scanned.

use std::path::{Path, PathBuf};

const EXTENSIONS: [&str; 6] = ["rs", "ts", "tsx", "ps1", "nsh", "sql"];

/// Registry values, settings and commands from the blacklist.
const BLACKLIST: [&str; 14] = [
    "SystemResponsiveness",
    "NetworkThrottlingIndex",
    "Win32PrioritySeparation",
    "TcpAckFrequency",
    "TCPNoDelay",
    "useplatformclock",
    "disabledynamictick",
    "bcdedit",
    "PagingFiles",
    "REALTIME_PRIORITY_CLASS",
    "DisableAntiSpyware",
    "FeatureSettingsOverride",
    "GPU Priority",
    "EmptyWorkingSet",
];

/// Ways to talk to the network. The gateway ping uses ICMP only.
const NETWORK: [&str; 9] = [
    "TcpStream",
    "UdpSocket",
    "TcpListener",
    "WinHttp",
    "InternetOpen",
    "reqwest",
    "XMLHttpRequest",
    "WebSocket",
    "fetch(",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if p.is_dir() {
            // Build output, installed packages, generated types and dev-only probes.
            if !matches!(
                name.as_str(),
                "target" | "node_modules" | "dist" | "gen" | "generated" | "probes"
            ) {
                files(&p, out);
            }
        } else if EXTENSIONS.iter().any(|x| name.ends_with(&format!(".{x}")))
            && name != "release_checks.rs"
        {
            out.push(p);
        }
    }
}

fn hits(terms: &[&str]) -> Vec<String> {
    let mut all = vec![];
    for dir in ["crates", "apps", "tools"] {
        files(&root().join(dir), &mut all);
    }
    assert!(all.len() > 100, "found only {} source files", all.len());
    let mut found = vec![];
    for f in all {
        let text = std::fs::read_to_string(&f)
            .unwrap_or_default()
            .to_lowercase();
        for t in terms {
            if text.contains(&t.to_lowercase()) {
                found.push(format!("{}: {t}", f.display()));
            }
        }
    }
    found
}

#[test]
fn no_blacklisted_tweak_in_the_code() {
    let found = hits(&BLACKLIST);
    assert!(
        found.is_empty(),
        "blacklisted tweaks found:\n{}",
        found.join("\n")
    );
}

#[test]
fn no_network_code_in_the_code() {
    let found = hits(&NETWORK);
    assert!(
        found.is_empty(),
        "network code found:\n{}",
        found.join("\n")
    );
}
