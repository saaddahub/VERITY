//! The rule set: D001–D003, D010–D013, D020, D024–D026, D030–D034, D040,
//! D050–D052.

use serde_json::{json, Value};
use verity_core::{CoreKind, Gpu, SystemInfo};

use crate::bottleneck::{cap_rates, shares};
use crate::{
    ActionRef, Confidence, DoctorContext, Evidence, EvidenceValue, Finding, Remedy, RemedyKind,
    Rule, RuleKind, SessionFacts, Severity,
};

pub static RULES: &[Rule] = &[
    Rule {
        id: "D001",
        kind: RuleKind::Session,
        eval: d001,
    },
    Rule {
        id: "D002",
        kind: RuleKind::Static,
        eval: d002,
    },
    Rule {
        id: "D003",
        kind: RuleKind::Static,
        eval: d003,
    },
    Rule {
        id: "D010",
        kind: RuleKind::Static,
        eval: d010,
    },
    Rule {
        id: "D011",
        kind: RuleKind::Session,
        eval: d011,
    },
    Rule {
        id: "D012",
        kind: RuleKind::Static,
        eval: d012,
    },
    Rule {
        id: "D013",
        kind: RuleKind::Session,
        eval: d013,
    },
    Rule {
        id: "D020",
        kind: RuleKind::Session,
        eval: d020,
    },
    Rule {
        id: "D024",
        kind: RuleKind::Static,
        eval: d024,
    },
    Rule {
        id: "D025",
        kind: RuleKind::Static,
        eval: d025,
    },
    Rule {
        id: "D026",
        kind: RuleKind::Static,
        eval: d026,
    },
    Rule {
        id: "D030",
        kind: RuleKind::Session,
        eval: d030,
    },
    Rule {
        id: "D031",
        kind: RuleKind::Session,
        eval: d031,
    },
    Rule {
        id: "D032",
        kind: RuleKind::Session,
        eval: d032,
    },
    Rule {
        id: "D033",
        kind: RuleKind::Session,
        eval: d033,
    },
    Rule {
        id: "D034",
        kind: RuleKind::Session,
        eval: d034,
    },
    Rule {
        id: "D040",
        kind: RuleKind::Static,
        eval: d040,
    },
    Rule {
        id: "D050",
        kind: RuleKind::Session,
        eval: d050,
    },
    Rule {
        id: "D051",
        kind: RuleKind::Session,
        eval: d051,
    },
    Rule {
        id: "D052",
        kind: RuleKind::Session,
        eval: d052,
    },
];

const MB: f64 = 1_048_576.0;
const GB: f64 = 1_073_741_824.0;
const POWER_SAVER: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";
/// Refresh rates assumed when no display is known, for the cap check.
const COMMON_REFRESH: [u32; 7] = [60, 75, 90, 120, 144, 165, 240];
/// A bottleneck verdict needs at least this many judged seconds.
const MIN_WINDOWS: usize = 10;

fn num(name: impl Into<String>, v: f64, unit: &str) -> Evidence {
    Evidence {
        name: name.into(),
        value: EvidenceValue::Number((v * 10.0).round() / 10.0),
        unit: unit.into(),
    }
}

fn text(name: impl Into<String>, v: impl Into<String>) -> Evidence {
    Evidence {
        name: name.into(),
        value: EvidenceValue::Text(v.into()),
        unit: String::new(),
    }
}

fn act(id: &str, params: Value) -> ActionRef {
    ActionRef {
        id: id.into(),
        params,
    }
}

fn actions(actions: Vec<ActionRef>, steps: &[&str]) -> Remedy {
    Remedy {
        kind: RemedyKind::Action,
        actions,
        steps: steps.iter().map(|s| s.to_string()).collect(),
    }
}

fn guide(steps: &[&str]) -> Remedy {
    Remedy {
        kind: RemedyKind::Guide,
        actions: Vec::new(),
        steps: steps.iter().map(|s| s.to_string()).collect(),
    }
}

#[allow(clippy::too_many_arguments)]
fn finding(
    id: &str,
    kind: RuleKind,
    severity: Severity,
    confidence: Confidence,
    title: impl Into<String>,
    evidence: Vec<Evidence>,
    explanation: &str,
    remedy: Remedy,
) -> Finding {
    Finding {
        rule_id: id.into(),
        kind,
        severity,
        confidence,
        title: title.into(),
        evidence,
        explanation: explanation.into(),
        remedy,
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Integrated GPUs report a small carve-out as dedicated memory; discrete
/// Intel Arc and AMD Radeon cards have 4 GB or more.
// shortcut: an APU set to a 2 GB+ frame buffer in firmware reads as discrete,
// which only stops D001/D002 from firing; upgrade to the D3DKMT adapter type.
fn integrated(g: &Gpu) -> bool {
    matches!(g.vendor_id, 0x8086 | 0x1002 | 0x1022) && (g.dedicated_vram_bytes as f64) < 2.0 * GB
}

fn discrete(g: &Gpu) -> bool {
    matches!(g.vendor_id, 0x10DE | 0x8086 | 0x1002 | 0x1022) && !integrated(g)
}

/// (integrated, discrete) on a hybrid-graphics machine.
fn hybrid(sys: &SystemInfo) -> Option<(&Gpu, &Gpu)> {
    Some((
        sys.gpus.iter().find(|g| integrated(g))?,
        sys.gpus.iter().find(|g| discrete(g))?,
    ))
}

/// Session events of one kind, if the capture records events at all.
fn events<'a>(
    s: &'a SessionFacts,
    kind: &'a str,
) -> impl Iterator<Item = &'a verity_core::telemetry::SysEvent> {
    s.events
        .iter()
        .filter(move |e| s.has_events() && e.kind == kind)
}

fn secs(s: &SessionFacts, ticks: u64) -> f64 {
    if s.qpc_freq == 0 {
        0.0
    } else {
        ticks as f64 / s.qpc_freq as f64
    }
}

/* ---------------- graphics path ---------------- */

fn d001(c: &DoctorContext) -> Option<Finding> {
    let s = c.session.as_ref()?;
    let sys = c.system.as_ref()?;
    let used = sys
        .gpus
        .iter()
        .find(|g| Some(&g.name) == s.gpu_adapter.as_ref())?;
    if !integrated(used) {
        return None;
    }
    let d = sys.gpus.iter().find(|g| discrete(g))?;
    let remedy = match &s.exe_path {
        Some(p) => actions(vec![act("gpu.preference", json!({ "exe": p }))], &[]),
        None => guide(&[
            "Add the game to the library, then set it to the high-performance GPU",
            "Or: Settings > System > Display > Graphics, pick the game, choose High performance",
        ]),
    };
    Some(finding(
        "D001",
        RuleKind::Session,
        Severity::High,
        Confidence::High,
        format!("{} ran on the integrated GPU", s.exe),
        vec![
            text("rendered on", &used.name),
            text("discrete GPU available", &d.name),
            num("integrated GPU memory", used.dedicated_vram_bytes as f64 / MB, "MB"),
            num("discrete GPU memory", d.dedicated_vram_bytes as f64 / MB, "MB"),
        ],
        "The game did its graphics work on the slower built-in GPU while a dedicated one sat idle. \
         Telling Windows to use the high-performance GPU for this game usually raises the frame rate a lot.",
        remedy,
    ))
}

fn d002(c: &DoctorContext) -> Option<Finding> {
    let (i, d) = hybrid(c.system.as_ref()?)?;
    let games = c.agent.games_without_gpu_pref.as_ref()?;
    if games.is_empty() {
        return None;
    }
    let names: Vec<&str> = games.iter().map(|g| file_name(g)).collect();
    Some(finding(
        "D002",
        RuleKind::Static,
        Severity::Medium,
        Confidence::Low,
        "Games have no graphics preference on a two-GPU laptop",
        vec![
            num("games without a preference", games.len() as f64, ""),
            text("games", names.join(", ")),
            text("integrated GPU", &i.name),
            text("discrete GPU", &d.name),
        ],
        "On a machine with two GPUs, Windows or the driver decides which one a game uses. \
         The driver usually picks right, but a per-game setting makes it certain.",
        actions(
            games
                .iter()
                .take(10)
                .map(|g| act("gpu.preference", json!({ "exe": g })))
                .collect(),
            &[],
        ),
    ))
}

fn d003(c: &DoctorContext) -> Option<Finding> {
    let slow: Vec<_> = c
        .agent
        .displays
        .as_ref()?
        .iter()
        .filter(|d| d.current_hz > 0 && d.current_hz < d.max_hz)
        .collect();
    let first = slow.first()?;
    let mut ev = Vec::new();
    for d in &slow {
        ev.push(num(
            format!("{} current refresh", d.device),
            d.current_hz.into(),
            "Hz",
        ));
        ev.push(num(
            format!("{} highest refresh", d.device),
            d.max_hz.into(),
            "Hz",
        ));
    }
    Some(finding(
        "D003",
        RuleKind::Static,
        Severity::High,
        Confidence::High,
        format!(
            "The display runs at {} Hz but supports {} Hz",
            first.current_hz, first.max_hz
        ),
        ev,
        "The screen shows fewer frames per second than it can, so games look less smooth whatever the frame rate. \
         Windows often leaves high-refresh screens at 60 Hz.",
        actions(
            slow.iter()
                .map(|d| act("display.max_refresh", json!({ "device": d.device })))
                .collect(),
            &[],
        ),
    ))
}

/* ---------------- power and thermals ---------------- */

fn d010(c: &DoctorContext) -> Option<Finding> {
    let now = c
        .system
        .as_ref()
        .map(|s| &s.power)
        .filter(|p| p.ac_online == Some(false) && p.battery_present);
    let in_session = c.session.as_ref().and_then(|s| {
        let t: f64 = events(s, "on_battery").map(|e| e.magnitude).sum();
        (t > 0.0).then_some((t, s.duration_s))
    });
    if now.is_none() && in_session.is_none() {
        return None;
    }
    let mut ev = Vec::new();
    if let Some(p) = now {
        ev.push(text("power source now", "battery"));
        if let Some(pct) = p.battery_percent {
            ev.push(num("battery charge", pct.into(), "%"));
        }
    }
    if let Some((t, dur)) = in_session {
        ev.push(num("time on battery during the session", t, "s"));
        if dur > 0.0 {
            ev.push(num("share of the session", 100.0 * t / dur, "%"));
        }
    }
    Some(finding(
        "D010",
        if in_session.is_some() { RuleKind::Session } else { RuleKind::Static },
        Severity::Critical,
        Confidence::High,
        "Gaming on battery",
        ev,
        "On battery, Windows and the laptop cut CPU and GPU power to save charge, often by half or more. \
         Plug in the charger before playing.",
        guide(&["Plug in the charger before you play"]),
    ))
}

fn d011(c: &DoctorContext) -> Option<Finding> {
    let s = c.session.as_ref()?;
    let (lost, ticks) = events(s, "ac_drain").fold((0.0, 0u64), |(l, t), e| {
        (l + e.magnitude, t + e.duration_ticks)
    });
    if lost <= 0.0 {
        return None;
    }
    Some(finding(
        "D011",
        RuleKind::Session,
        Severity::High,
        Confidence::Medium,
        "The charger cannot keep up while you play",
        vec![
            num("battery lost while plugged in", lost, "%"),
            num("over", secs(s, ticks) / 60.0, "min"),
        ],
        "The battery lost charge even though the laptop was plugged in, so the charger delivers less power than the laptop draws. \
         The laptop may then limit performance to protect the battery.",
        guide(&[
            "Use the charger that came with the laptop, or one with a higher wattage",
            "USB-C chargers and hubs are a common cause",
        ]),
    ))
}

fn d012(c: &DoctorContext) -> Option<Finding> {
    let sys = c.system.as_ref()?;
    if sys.power.ac_online != Some(true) {
        return None;
    }
    let mode = c.power_mode.as_ref().filter(|m| !m.best_performance);
    let saver = sys.power_scheme.guid.eq_ignore_ascii_case(POWER_SAVER);
    if mode.is_none() && !saver {
        return None;
    }
    let mut ev = Vec::new();
    let mut acts = Vec::new();
    let mut steps = Vec::new();
    if let Some(m) = mode {
        ev.push(text("power mode while plugged in", &m.name));
        acts.push(act("power.session_overlay", json!({})));
    }
    if saver {
        ev.push(text(
            "power plan",
            sys.power_scheme.name.as_deref().unwrap_or("Power saver"),
        ));
        steps.push("Control Panel > Power Options: choose the Balanced plan");
    }
    let mut remedy = if acts.is_empty() {
        guide(&steps)
    } else {
        actions(acts, &steps)
    };
    remedy.steps.retain(|s| !s.is_empty());
    Some(finding(
        "D012",
        RuleKind::Static,
        Severity::Medium,
        Confidence::High,
        "The power mode limits performance while plugged in",
        ev,
        "Windows is set to favour power saving even on the charger, so the CPU boosts later and less. \
         Best performance mode during play removes that limit; Verity puts your mode back afterwards.",
        remedy,
    ))
}

fn d013(c: &DoctorContext) -> Option<Finding> {
    let s = c.session.as_ref()?;
    if s.duration_s <= 0.0 {
        return None;
    }
    let (ticks, weighted) = events(s, "throttle").fold((0u64, 0.0), |(t, w), e| {
        (
            t + e.duration_ticks,
            w + e.magnitude * e.duration_ticks as f64,
        )
    });
    let share = secs(s, ticks) / s.duration_s;
    if share <= c.config.throttle_share {
        return None;
    }
    Some(finding(
        "D013",
        RuleKind::Session,
        if share > 0.3 { Severity::High } else { Severity::Medium },
        Confidence::High,
        "The CPU was held back by a power or heat limit",
        vec![
            num("share of the session limited", 100.0 * share, "%"),
            num("average drop in CPU performance", weighted / ticks as f64, "%"),
        ],
        "Windows reported the CPU running below its normal speed because of a power or temperature limit. \
         Frame rates fall while the limit holds.",
        guide(&[
            "Make sure the air vents are clear and the laptop sits on a hard surface",
            "Pick the performance mode in the laptop maker's control app",
            "Clean dust from the fans if the laptop is a few years old",
        ]),
    ))
}

/* ---------------- CPU, memory, storage ---------------- */

/// Windows' own processes, which D020 does not blame (docs/04-doctor.md:
/// "non-game, non-system processes").
fn system_process(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let n = n.strip_suffix(".exe").unwrap_or(&n);
    n.starts_with("verity")
        || matches!(
            n,
            "system"
                | "registry"
                | "memory compression"
                | "secure system"
                | "interrupts"
                | "dwm"
                | "csrss"
                | "audiodg"
                | "smss"
                | "wininit"
                | "lsass"
        )
}

fn d020(c: &DoctorContext) -> Option<Finding> {
    let s = c.session.as_ref()?;
    let sys = c.system.as_ref()?;
    let logical = sys.cpu.logical.len() as f64;
    if s.duration_s <= 0.0 || logical == 0.0 {
        return None;
    }
    let mut per: Vec<(String, f64)> = Vec::new();
    for e in events(s, "cpu_share").filter(|e| !system_process(&e.subject)) {
        let core_s = e.magnitude * secs(s, e.duration_ticks);
        match per.iter_mut().find(|(n, _)| *n == e.subject) {
            Some(p) => p.1 += core_s,
            None => per.push((e.subject.clone(), core_s)),
        }
    }
    for p in &mut per {
        p.1 = 100.0 * p.1 / (s.duration_s * logical);
    }
    per.sort_by(|a, b| b.1.total_cmp(&a.1));
    let total: f64 = per.iter().map(|p| p.1).sum();
    let top = per.first()?.1;
    if total <= c.config.background_total_pct && top <= c.config.background_single_pct {
        return None;
    }
    let mut ev = vec![num("background CPU, all processes", total, "% of CPU")];
    ev.extend(per.iter().take(5).map(|(n, v)| num(n, *v, "% of CPU")));
    let mut acts = vec![act("sched.background_ecoqos", json!({}))];
    if sys
        .cpu
        .logical
        .iter()
        .any(|l| l.kind == CoreKind::Efficiency)
    {
        acts.push(act("sched.background_cpusets", json!({})));
    }
    Some(finding(
        "D020",
        RuleKind::Session,
        if total > 25.0 {
            Severity::High
        } else {
            Severity::Medium
        },
        Confidence::High,
        format!(
            "Background programs took {:.0}% of the CPU during play",
            total
        ),
        ev,
        "Programs other than the game used CPU time the game could have had. \
         Session Mode can put them in efficiency mode while you play and restore them afterwards.",
        actions(
            acts,
            &["Close the listed programs if you do not need them while playing"],
        ),
    ))
}

/* ---------------- what ran beside the game (D030–D034) ---------------- */

/// A driver's DPC/ISR time counts as a latency spike above this (docs/04-doctor.md).
const DRIVER_SPIKE_US: f64 = 1000.0;
/// D033: a background process moving more than this.
const BACKGROUND_IO_MB_PER_MIN: f64 = 50.0;
/// Overlay modules by file name (lowercase), and whose overlay each is.
// (verify) names from the vendors' installs; extend as real sessions show more.
const OVERLAYS: [(&str, &str); 11] = [
    ("gameoverlayrenderer64.dll", "Steam overlay"),
    ("gameoverlayrenderer.dll", "Steam overlay"),
    ("discordhook64.dll", "Discord overlay"),
    ("discordhook.dll", "Discord overlay"),
    ("rtsshooks64.dll", "RivaTuner Statistics Server"),
    ("rtsshooks.dll", "RivaTuner Statistics Server"),
    ("nvspcap64.dll", "NVIDIA overlay"),
    ("eosovh-win64-shipping.dll", "Epic Games overlay"),
    ("igo64.dll", "EA app overlay"),
    ("igo32.dll", "EA app overlay"),
    ("owclient.dll", "Overwolf"),
];

fn d030(c: &DoctorContext) -> Option<Finding> {
    let s = c.session.as_ref()?;
    // (driver, spikes, worst µs)
    let mut per: Vec<(String, u32, f64)> = Vec::new();
    for e in events(s, "dpc")
        .chain(events(s, "isr"))
        .filter(|e| e.magnitude > DRIVER_SPIKE_US)
    {
        match per.iter_mut().find(|p| p.0 == e.subject) {
            Some(p) => {
                p.1 += 1;
                p.2 = p.2.max(e.magnitude);
            }
            None => per.push((e.subject.clone(), 1, e.magnitude)),
        }
    }
    per.sort_by(|a, b| b.1.cmp(&a.1).then(b.2.total_cmp(&a.2)));
    let (driver, count, worst) = per.first()?.clone();
    let mut ev = Vec::new();
    for (d, n, w) in per.iter().take(3) {
        ev.push(num(format!("{d}: spikes over 1 ms"), *n as f64, ""));
        ev.push(num(format!("{d}: longest"), w / 1000.0, "ms"));
    }
    let class = verity_story::analyze::driver_class(&driver);
    let device = match class {
        "network" => "network adapter",
        "gpu" => "graphics",
        "storage" => "storage controller",
        "usb" => "USB",
        "audio" => "audio",
        "acpi" => "power management (ACPI)",
        _ => "device",
    };
    let feature = match class {
        "network" => "Turn off the adapter's power saving in Device Manager, or switch from Wi-Fi to a cable to see if the spikes stop",
        "audio" => "Turn off audio enhancements and spatial sound for the output device",
        "usb" => "Unplug USB devices you do not need while playing, one at a time, to find the one that causes it",
        _ => "If the spikes continue after updating, check the device maker's site for a newer driver than Windows Update offers",
    };
    let steps = [
        format!("Update the {device} driver ({driver}) from the PC or device maker's site"),
        feature.to_string(),
    ];
    Some(finding(
        "D030",
        RuleKind::Session,
        if count >= 20 || worst >= 4000.0 {
            Severity::High
        } else {
            Severity::Medium
        },
        Confidence::Medium,
        format!("The {device} driver {driver} caused latency spikes"),
        ev,
        "A driver held the CPU for more than a millisecond at a time while you played. \
         Frames that need that CPU wait, which shows up as stutter.",
        Remedy {
            kind: RemedyKind::Guide,
            actions: Vec::new(),
            steps: steps.to_vec(),
        },
    ))
}

/// Minutes covered by a kind's events, and how many there were.
fn overlap(s: &SessionFacts, kind: &str) -> (f64, usize) {
    events(s, kind).fold((0.0, 0), |(m, n), e| {
        (m + secs(s, e.duration_ticks) / 60.0, n + 1)
    })
}

fn d031(c: &DoctorContext) -> Option<Finding> {
    let s = c.session.as_ref()?;
    let (minutes, n) = overlap(s, "scan");
    if n == 0 {
        return None;
    }
    Some(finding(
        "D031",
        RuleKind::Session,
        Severity::Medium,
        Confidence::High,
        "A security scan ran while you played",
        vec![num("scans", n as f64, ""), num("time scanning", minutes, "min")],
        "Microsoft Defender scanned files during the session. A scan reads the disk heavily and \
         uses CPU time, which can cause stutter. Defender should stay on.",
        guide(&[
            "Open Windows Security, Virus & threat protection, and check when scheduled scans run",
            "In Task Scheduler, under Microsoft > Windows > Windows Defender, move the scheduled scan to a time you do not play",
        ]),
    ))
}

fn d032(c: &DoctorContext) -> Option<Finding> {
    let s = c.session.as_ref()?;
    let (minutes, n) = overlap(s, "update");
    if n == 0 {
        return None;
    }
    Some(finding(
        "D032",
        RuleKind::Session,
        Severity::Medium,
        Confidence::High,
        "Windows Update was working while you played",
        vec![
            num("update activity", n as f64, ""),
            num("time updating", minutes, "min"),
        ],
        "Windows Update downloaded or installed updates during the session, which uses the disk, \
         the network and the CPU.",
        guide(&[
            "Open Settings, Windows Update, Advanced options, Active hours",
            "Set active hours to cover the times you usually play",
        ]),
    ))
}

fn d033(c: &DoctorContext) -> Option<Finding> {
    let s = c.session.as_ref()?;
    let minutes = s.duration_s / 60.0;
    if minutes <= 0.0 {
        return None;
    }
    let game = file_name(s.exe_path.as_deref().unwrap_or(&s.exe)).to_ascii_lowercase();
    let mut per: Vec<(String, f64)> = Vec::new();
    for e in events(s, "disk_burst")
        .filter(|e| !system_process(&e.subject) && e.subject.to_ascii_lowercase() != game)
    {
        match per.iter_mut().find(|p| p.0 == e.subject) {
            Some(p) => p.1 += e.magnitude,
            None => per.push((e.subject.clone(), e.magnitude)),
        }
    }
    per.retain(|p| p.1 / minutes > BACKGROUND_IO_MB_PER_MIN);
    per.sort_by(|a, b| b.1.total_cmp(&a.1));
    let top = per.first()?.0.clone();
    let mut ev = Vec::new();
    for (name, mb) in per.iter().take(5) {
        ev.push(num(
            format!("{name}: disk, at least"),
            mb / minutes,
            "MB/min",
        ));
    }
    Some(finding(
        "D033",
        RuleKind::Session,
        Severity::Medium,
        Confidence::High,
        format!("{top} used the disk heavily while you played"),
        ev,
        "A program other than the game read or wrote a lot of data during the session. \
         The figure counts only its busiest moments, so the real amount is higher. \
         Network use is not measured yet.",
        guide(&[
            "Pause its sync, download or backup before you play",
            "Or set it to run at a time you do not play",
        ]),
    ))
}

fn d034(c: &DoctorContext) -> Option<Finding> {
    let s = c.session.as_ref()?;
    let mut found: Vec<(&str, &str)> = Vec::new();
    for e in events(s, "module") {
        let name = e.subject.to_ascii_lowercase();
        if let Some((_, who)) = OVERLAYS.iter().find(|(m, _)| *m == name) {
            if !found.iter().any(|f| f.1 == *who) {
                found.push((&e.subject, who));
            }
        }
    }
    if found.is_empty() {
        return None;
    }
    let mut ev = vec![num("overlays loaded", found.len() as f64, "")];
    ev.extend(found.iter().map(|(m, who)| text(*who, *m)));
    Some(finding(
        "D034",
        RuleKind::Session,
        Severity::Info,
        Confidence::High,
        format!(
            "{} loaded into the game",
            found.iter().map(|f| f.1).collect::<Vec<_>>().join(", ")
        ),
        ev,
        "These overlays run inside the game. Most cost little, but some add frame time or stutter. \
         Verity does not assume either: the Lab can measure the game with one turned off.",
        guide(&[
            "In the Lab, start an experiment with \"Something I change myself\" and name the overlay",
            "Turn the overlay off in its own app when the Lab tells you to",
        ]),
    ))
}

fn d024(c: &DoctorContext) -> Option<Finding> {
    let hdd: Vec<_> = c
        .volumes
        .as_ref()?
        .iter()
        .filter(|v| v.seek_penalty == Some(true) && !v.games.is_empty())
        .collect();
    if hdd.is_empty() {
        return None;
    }
    let mut ev = Vec::new();
    for v in &hdd {
        ev.push(num(
            format!("games on {}", v.root),
            v.games.len() as f64,
            "",
        ));
        ev.push(text(
            format!("games on {} (hard disk)", v.root),
            v.games.join(", "),
        ));
    }
    Some(finding(
        "D024",
        RuleKind::Static,
        Severity::Medium,
        Confidence::High,
        "Games are installed on a hard disk",
        ev,
        "Hard disks read data many times slower than SSDs, which shows as long loading and stutter when a game streams its world. \
         Moving the game to an SSD removes that.",
        guide(&["Move the game to an SSD with the launcher's move or install-location option"]),
    ))
}

fn d025(c: &DoctorContext) -> Option<Finding> {
    let full: Vec<_> = c
        .volumes
        .as_ref()?
        .iter()
        .filter(|v| (v.system || !v.games.is_empty()) && v.size > 0)
        .filter(|v| (v.free as f64) < c.config.free_share * v.size as f64)
        .collect();
    let worst = full
        .iter()
        .map(|v| v.free as f64 / v.size as f64)
        .min_by(f64::total_cmp)?;
    let mut ev = Vec::new();
    for v in &full {
        ev.push(num(format!("free on {}", v.root), v.free as f64 / GB, "GB"));
        ev.push(num(
            format!("free on {} (share)", v.root),
            100.0 * v.free as f64 / v.size as f64,
            "%",
        ));
    }
    Some(finding(
        "D025",
        RuleKind::Static,
        if worst < 0.05 { Severity::High } else { Severity::Medium },
        Confidence::High,
        "A system or game drive is nearly full",
        ev,
        "Windows needs free space for updates, the page file and game patches; a nearly full drive also gets slower. \
         The Storage screen shows what fills it and what is safe to clear.",
        guide(&["Open Storage in Verity to see what takes the space and clear what you do not need"]),
    ))
}

fn d026(c: &DoctorContext) -> Option<Finding> {
    let items = c.agent.startup_enabled.as_ref()?;
    if items.len() < c.config.startup_items {
        return None;
    }
    let names: Vec<&str> = items.iter().take(10).map(String::as_str).collect();
    Some(finding(
        "D026",
        RuleKind::Static,
        Severity::Medium,
        Confidence::Medium,
        format!("{} programs start with Windows", items.len()),
        vec![
            num("enabled startup programs", items.len() as f64, ""),
            text("programs", names.join(", ")),
        ],
        "Each startup program slows sign-in and many keep running in the background while you play. \
         Turning off the ones you do not need is safe and can be undone.",
        actions(
            vec![act("startup.disable_item", json!({}))],
            &["Pick the programs you do not need on the Changes screen"],
        ),
    ))
}

/* ---------------- Windows settings ---------------- */

fn d040(c: &DoctorContext) -> Option<Finding> {
    if c.agent.game_mode_on != Some(false) {
        return None;
    }
    Some(finding(
        "D040",
        RuleKind::Static,
        Severity::Medium,
        Confidence::High,
        "Game Mode is off",
        vec![text("Game Mode", "off")],
        "Game Mode stops Windows Update from installing drivers and showing restart prompts during play. \
         It is on by default in Windows and costs nothing to leave on.",
        actions(vec![act("gamemode.enable", json!({}))], &[]),
    ))
}

/* ---------------- bottleneck ---------------- */

fn bottleneck(c: &DoctorContext) -> Option<(&SessionFacts, crate::bottleneck::Shares)> {
    let s = c.session.as_ref()?;
    let mut hz: Vec<u32> = c
        .agent
        .displays
        .iter()
        .flatten()
        .chain(c.system.iter().flat_map(|s| &s.displays))
        .flat_map(|d| [d.current_hz, d.max_hz])
        .collect();
    if hz.is_empty() {
        hz = COMMON_REFRESH.to_vec();
    }
    // In-game and driver caps also land on round rates whatever the screen does.
    let mut caps = cap_rates(&hz);
    caps.extend([30.0, 60.0, 120.0]);
    let sh = shares(&s.frames, s.qpc_freq, &caps);
    (sh.windows >= MIN_WINDOWS).then_some((s, sh))
}

fn judged(sh: &crate::bottleneck::Shares) -> Evidence {
    num("seconds judged", sh.windows as f64, "s")
}

fn d050(c: &DoctorContext) -> Option<Finding> {
    let (s, sh) = bottleneck(c)?;
    if sh.gpu <= c.config.gpu_bound_share {
        return None;
    }
    Some(finding(
        "D050",
        RuleKind::Session,
        Severity::Info,
        Confidence::High,
        format!("{} is limited by the GPU", s.exe),
        vec![num("time GPU-bound", 100.0 * sh.gpu, "%"), judged(&sh)],
        "The graphics card was the limit for most of the session, so system tweaks will change little. \
         Graphics settings are what move the frame rate here.",
        guide(&[
            "Lower the resolution scale or turn on an upscaler (DLSS, FSR or XeSS)",
            "Lower shadows and volumetric effects first; they cost the most",
        ]),
    ))
}

fn d051(c: &DoctorContext) -> Option<Finding> {
    let (s, sh) = bottleneck(c)?;
    if sh.cpu <= c.config.cpu_bound_share {
        return None;
    }
    Some(finding(
        "D051",
        RuleKind::Session,
        Severity::Medium,
        Confidence::High,
        format!("{} is limited by the CPU", s.exe),
        vec![num("time CPU-bound", 100.0 * sh.cpu, "%"), judged(&sh)],
        "The graphics card waited on the CPU for much of the session, so CPU time is what matters. \
         Background programs and power limits cost the most here.",
        actions(
            vec![act("sched.background_ecoqos", json!({}))],
            &[
                "Check the findings on background programs and CPU limits first",
                "Lower CPU-heavy settings: view distance, crowd density, physics",
            ],
        ),
    ))
}

fn d052(c: &DoctorContext) -> Option<Finding> {
    let (s, sh) = bottleneck(c)?;
    if sh.capped <= c.config.capped_share {
        return None;
    }
    let mut ev = vec![num("time at the cap", 100.0 * sh.capped, "%"), judged(&sh)];
    if let Some(fps) = sh.cap_fps {
        ev.insert(0, num("frame cap", fps, "FPS"));
    }
    Some(finding(
        "D052",
        RuleKind::Session,
        Severity::Info,
        Confidence::High,
        format!(
            "A frame cap held {} at {:.0} FPS",
            s.exe,
            sh.cap_fps.unwrap_or_default()
        ),
        ev,
        "The frame rate sat on a fixed limit, such as V-Sync or an in-game cap, for most of the session. \
         That is fine if you set it; raise or remove the cap for more frames.",
        Remedy {
            kind: RemedyKind::None,
            actions: Vec::new(),
            steps: Vec::new(),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bottleneck::tests::{run, FREQ};
    use crate::{evaluate, AgentFacts, PowerMode, VolumeFacts};
    use verity_core::telemetry::SysEvent;
    use verity_core::{Cpu, Display, LogicalProcessor, PowerScheme, PowerState, WindowsVersion};

    fn gpu(name: &str, vendor_id: u32, vram_mb: u64) -> Gpu {
        Gpu {
            name: name.into(),
            vendor_id,
            vendor: String::new(),
            dedicated_vram_bytes: vram_mb << 20,
            luids: vec![],
        }
    }

    fn sys(gpus: Vec<Gpu>) -> SystemInfo {
        SystemInfo {
            windows: WindowsVersion {
                major: 10,
                build: 26100,
                ubr: 0,
                display_version: None,
            },
            cpu: Cpu {
                model: "cpu".into(),
                logical: (0..10)
                    .map(|n| LogicalProcessor {
                        group: 0,
                        number: n,
                        efficiency_class: 0,
                        kind: CoreKind::Uniform,
                    })
                    .collect(),
            },
            gpus,
            displays: vec![],
            power: PowerState {
                ac_online: Some(true),
                battery_present: true,
                charging: true,
                battery_percent: Some(90),
            },
            power_scheme: PowerScheme {
                guid: "381b4222-f694-41f0-9685-ff5bb260df2e".into(),
                name: Some("Balanced".into()),
            },
        }
    }

    fn laptop() -> SystemInfo {
        sys(vec![
            gpu("Intel UHD", 0x8086, 128),
            gpu("RTX 4060", 0x10DE, 8192),
        ])
    }

    fn session(mode: &str, events: Vec<SysEvent>) -> SessionFacts {
        SessionFacts {
            id: 1,
            exe: "game.exe".into(),
            exe_path: Some(r"C:\Games\game.exe".into()),
            capture_mode: mode.into(),
            gpu_adapter: None,
            duration_s: 100.0,
            qpc_freq: FREQ,
            frames: vec![],
            events,
        }
    }

    fn ev(kind: &str, subject: &str, secs: f64, magnitude: f64) -> SysEvent {
        SysEvent {
            qpc: 0,
            duration_ticks: (secs * FREQ as f64) as u64,
            kind: kind.into(),
            subject: subject.into(),
            magnitude,
        }
    }

    fn ctx() -> DoctorContext {
        DoctorContext::default()
    }

    fn fires(c: &DoctorContext, id: &str) -> Option<Finding> {
        let r = RULES.iter().find(|r| r.id == id).unwrap();
        let f = (r.eval)(c);
        if let Some(f) = &f {
            assert_eq!(f.rule_id, id);
            assert!(!f.evidence.is_empty(), "{id} has no evidence");
            assert!(
                f.evidence
                    .iter()
                    .any(|e| matches!(e.value, EvidenceValue::Number(_)))
                    || matches!(id, "D040" | "D012"),
                "{id} has no number"
            );
        }
        f
    }

    fn val(f: &Finding, name: &str) -> EvidenceValue {
        f.evidence
            .iter()
            .find(|e| e.name == name)
            .unwrap()
            .value
            .clone()
    }

    #[test]
    fn d030_names_the_driver_with_spikes() {
        let mut c = ctx();
        let mut evs = vec![ev("dpc", "Netwtw10.sys", 0.002, 2500.0); 3];
        evs.push(ev("dpc", "quiet.sys", 0.0005, 600.0));
        c.session = Some(session("standard", evs));
        let f = fires(&c, "D030").unwrap();
        assert!(f.title.contains("network adapter") && f.title.contains("Netwtw10.sys"));
        assert_eq!(
            val(&f, "Netwtw10.sys: spikes over 1 ms"),
            EvidenceValue::Number(3.0)
        );
        assert!(f.evidence.iter().all(|e| !e.name.starts_with("quiet")));
        // Light captures have no events to read.
        c.session = Some(session("light", vec![ev("dpc", "x.sys", 0.01, 9000.0)]));
        assert!(fires(&c, "D030").is_none());
    }

    #[test]
    fn d031_d032_scans_and_updates_during_play() {
        let mut c = ctx();
        c.session = Some(session(
            "standard",
            vec![ev("scan", "Defender scan", 120.0, 0.0)],
        ));
        let f = fires(&c, "D031").unwrap();
        assert_eq!(val(&f, "time scanning"), EvidenceValue::Number(2.0));
        assert!(fires(&c, "D032").is_none());
        c.session = Some(session(
            "standard",
            vec![ev("update", "Windows Update install", 30.0, 0.0)],
        ));
        assert!(fires(&c, "D032").is_some());
        assert!(fires(&c, "D031").is_none());
    }

    #[test]
    fn d033_background_disk_use_over_50_mb_a_minute() {
        let mut c = ctx();
        // 100 s session: 100 MB is 60 MB/min, 80 MB is 48 MB/min.
        let mut evs = vec![ev("disk_burst", "OneDrive.exe", 0.25, 50.0); 2];
        evs.push(ev("disk_burst", "backup.exe", 0.25, 80.0));
        evs.push(ev("disk_burst", "game.exe", 0.25, 900.0));
        evs.push(ev("disk_io", "OneDrive.exe", 0.3, 300.0)); // a slow read, in ms
        c.session = Some(session("standard", evs));
        let f = fires(&c, "D033").unwrap();
        assert!(f.title.starts_with("OneDrive.exe"));
        assert_eq!(
            val(&f, "OneDrive.exe: disk, at least"),
            EvidenceValue::Number(60.0)
        );
        assert!(f
            .evidence
            .iter()
            .all(|e| !e.name.starts_with("backup") && !e.name.starts_with("game")));
    }

    #[test]
    fn d034_lists_overlays_once_each() {
        let mut c = ctx();
        let m = |name: &str| ev("module", name, 0.0, 0.0);
        c.session = Some(session(
            "standard",
            vec![
                m("GameOverlayRenderer64.dll"),
                m("gameoverlayrenderer.dll"),
                m("DiscordHook64.dll"),
                m("d3d11.dll"),
            ],
        ));
        let f = fires(&c, "D034").unwrap();
        assert_eq!(val(&f, "overlays loaded"), EvidenceValue::Number(2.0));
        assert_eq!(f.severity, Severity::Info);
        c.session = Some(session("standard", vec![m("d3d11.dll")]));
        assert!(fires(&c, "D034").is_none());
    }

    #[test]
    fn d001_integrated_gpu() {
        let mut c = ctx();
        c.system = Some(laptop());
        let mut s = session("light", vec![]);
        s.gpu_adapter = Some("Intel UHD".into());
        c.session = Some(s.clone());
        let f = fires(&c, "D001").unwrap();
        assert_eq!(
            val(&f, "rendered on"),
            EvidenceValue::Text("Intel UHD".into())
        );
        assert_eq!(
            val(&f, "discrete GPU available"),
            EvidenceValue::Text("RTX 4060".into())
        );
        assert_eq!(f.remedy.actions[0].params["exe"], r"C:\Games\game.exe");
        // Near miss: rendered on the discrete GPU; or a desktop with one GPU.
        s.gpu_adapter = Some("RTX 4060".into());
        c.session = Some(s.clone());
        assert!(fires(&c, "D001").is_none());
        s.gpu_adapter = Some("Intel UHD".into());
        c.session = Some(s);
        c.system = Some(sys(vec![gpu("Intel UHD", 0x8086, 128)]));
        assert!(fires(&c, "D001").is_none());
        // Missing data.
        c.session.as_mut().unwrap().gpu_adapter = None;
        assert!(fires(&c, "D001").is_none());
        assert!(fires(&ctx(), "D001").is_none());
    }

    #[test]
    fn d002_no_gpu_preference() {
        let mut c = ctx();
        c.system = Some(laptop());
        c.agent.games_without_gpu_pref = Some(vec![r"C:\G\a.exe".into(), r"C:\G\b.exe".into()]);
        let f = fires(&c, "D002").unwrap();
        assert_eq!(val(&f, "games"), EvidenceValue::Text("a.exe, b.exe".into()));
        assert_eq!(f.remedy.actions.len(), 2);
        c.agent.games_without_gpu_pref = Some(vec![]);
        assert!(fires(&c, "D002").is_none());
        // One GPU: true but harmless, so not created.
        c.agent.games_without_gpu_pref = Some(vec![r"C:\G\a.exe".into()]);
        c.system = Some(sys(vec![gpu("RTX 4060", 0x10DE, 8192)]));
        assert!(fires(&c, "D002").is_none());
        c.system = None;
        assert!(fires(&c, "D002").is_none());
    }

    fn display(cur: u32, max: u32) -> Display {
        Display {
            device: r"\\.\DISPLAY1".into(),
            width: 1920,
            height: 1080,
            current_hz: cur,
            max_hz: max,
        }
    }

    #[test]
    fn d003_refresh_below_max() {
        let mut c = ctx();
        c.agent.displays = Some(vec![display(60, 144)]);
        let f = fires(&c, "D003").unwrap();
        assert_eq!(
            val(&f, r"\\.\DISPLAY1 highest refresh"),
            EvidenceValue::Number(144.0)
        );
        assert_eq!(f.remedy.actions[0].id, "display.max_refresh");
        c.agent.displays = Some(vec![display(144, 144)]);
        assert!(fires(&c, "D003").is_none());
        c.agent.displays = None;
        assert!(fires(&c, "D003").is_none());
    }

    #[test]
    fn d010_on_battery() {
        let mut c = ctx();
        let mut s = laptop();
        s.power.ac_online = Some(false);
        c.system = Some(s.clone());
        let f = fires(&c, "D010").unwrap();
        assert_eq!((f.severity, f.kind), (Severity::Critical, RuleKind::Static));
        // In a session only.
        s.power.ac_online = Some(true);
        c.system = Some(s.clone());
        c.session = Some(session(
            "standard",
            vec![ev("on_battery", "on battery", 30.0, 30.0)],
        ));
        let f = fires(&c, "D010").unwrap();
        assert_eq!(val(&f, "share of the session"), EvidenceValue::Number(30.0));
        // Near miss: plugged in, and a desktop without battery reporting AC unknown.
        c.session = Some(session("standard", vec![]));
        assert!(fires(&c, "D010").is_none());
        s.power.ac_online = Some(false);
        s.power.battery_present = false;
        c.system = Some(s);
        assert!(fires(&c, "D010").is_none());
        // A Light session's events are not read (it has none).
        c.system = None;
        c.session = Some(session("light", vec![ev("on_battery", "", 30.0, 30.0)]));
        assert!(fires(&c, "D010").is_none());
        assert!(fires(&ctx(), "D010").is_none());
    }

    #[test]
    fn d011_charger_too_weak() {
        let mut c = ctx();
        c.session = Some(session("standard", vec![ev("ac_drain", "", 120.0, 3.0)]));
        let f = fires(&c, "D011").unwrap();
        assert_eq!(
            val(&f, "battery lost while plugged in"),
            EvidenceValue::Number(3.0)
        );
        assert_eq!(val(&f, "over"), EvidenceValue::Number(2.0));
        c.session = Some(session("standard", vec![ev("throttle", "", 120.0, 3.0)]));
        assert!(fires(&c, "D011").is_none());
        assert!(fires(&ctx(), "D011").is_none());
    }

    #[test]
    fn d012_power_mode() {
        let mut c = ctx();
        c.system = Some(laptop());
        c.power_mode = Some(PowerMode {
            name: "Balanced".into(),
            best_performance: false,
        });
        let f = fires(&c, "D012").unwrap();
        assert_eq!(f.remedy.actions[0].id, "power.session_overlay");
        // Power saver plan alone: guide only.
        let mut s = laptop();
        s.power_scheme.guid = POWER_SAVER.into();
        c.system = Some(s.clone());
        c.power_mode = Some(PowerMode {
            name: "Best performance".into(),
            best_performance: true,
        });
        let f = fires(&c, "D012").unwrap();
        assert_eq!(f.remedy.kind, RemedyKind::Guide);
        // Near miss: best performance on a normal plan; on battery Verity never asks.
        c.system = Some(laptop());
        assert!(fires(&c, "D012").is_none());
        s.power.ac_online = Some(false);
        c.system = Some(s);
        c.power_mode = Some(PowerMode {
            name: "Balanced".into(),
            best_performance: false,
        });
        assert!(fires(&c, "D012").is_none());
        assert!(fires(&ctx(), "D012").is_none());
    }

    #[test]
    fn d013_throttled() {
        let mut c = ctx();
        c.session = Some(session(
            "standard",
            vec![
                ev("throttle", "", 15.0, 20.0),
                ev("throttle", "", 5.0, 40.0),
            ],
        ));
        let f = fires(&c, "D013").unwrap();
        assert_eq!(
            val(&f, "share of the session limited"),
            EvidenceValue::Number(20.0)
        );
        assert_eq!(
            val(&f, "average drop in CPU performance"),
            EvidenceValue::Number(25.0)
        );
        c.session = Some(session("standard", vec![ev("throttle", "", 10.0, 20.0)]));
        assert!(fires(&c, "D013").is_none(), "exactly 10% is not over");
        c.session = Some(session("light", vec![]));
        assert!(fires(&c, "D013").is_none());
    }

    #[test]
    fn d020_background_cpu() {
        let mut c = ctx();
        c.system = Some(laptop());
        // 10 logical CPUs, 100 s: 1 core for the whole session is 10%.
        c.session = Some(session(
            "standard",
            vec![
                ev("cpu_share", "stress.exe", 100.0, 0.6),
                ev("cpu_share", "System.exe", 100.0, 3.0),
                ev("cpu_share", "chrome.exe", 50.0, 0.2),
            ],
        ));
        let f = fires(&c, "D020").unwrap();
        assert_eq!(val(&f, "stress.exe"), EvidenceValue::Number(6.0));
        assert_eq!(
            val(&f, "background CPU, all processes"),
            EvidenceValue::Number(7.0)
        );
        assert!(!f.evidence.iter().any(|e| e.name == "System.exe"));
        assert_eq!(f.remedy.actions.len(), 1, "no E-cores: no CPU sets action");
        // Near miss: 4% single, 8% total.
        c.session = Some(session(
            "standard",
            vec![
                ev("cpu_share", "a.exe", 100.0, 0.4),
                ev("cpu_share", "b.exe", 100.0, 0.4),
            ],
        ));
        assert!(fires(&c, "D020").is_none());
        c.system = None;
        assert!(fires(&c, "D020").is_none());
    }

    fn vol(
        root: &str,
        free_gb: u64,
        hdd: Option<bool>,
        system: bool,
        games: &[&str],
    ) -> VolumeFacts {
        VolumeFacts {
            root: root.into(),
            size: 100 << 30,
            free: free_gb << 30,
            seek_penalty: hdd,
            system,
            games: games.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn d024_game_on_hdd() {
        let mut c = ctx();
        c.volumes = Some(vec![
            vol("C:\\", 50, Some(false), true, &["A"]),
            vol("D:\\", 50, Some(true), false, &["B"]),
        ]);
        let f = fires(&c, "D024").unwrap();
        assert_eq!(
            val(&f, "games on D:\\ (hard disk)"),
            EvidenceValue::Text("B".into())
        );
        c.volumes = Some(vec![
            vol("D:\\", 50, Some(true), false, &[]),
            vol("E:\\", 50, None, false, &["B"]),
        ]);
        assert!(fires(&c, "D024").is_none());
        assert!(fires(&ctx(), "D024").is_none());
    }

    #[test]
    fn d025_drive_full() {
        let mut c = ctx();
        c.volumes = Some(vec![
            vol("C:\\", 4, None, true, &[]),
            vol("D:\\", 2, None, false, &[]),
        ]);
        let f = fires(&c, "D025").unwrap();
        assert_eq!(f.severity, Severity::High);
        assert!(
            !f.evidence.iter().any(|e| e.name.contains("D:")),
            "D: holds no games"
        );
        c.volumes = Some(vec![vol("C:\\", 10, None, true, &[])]);
        assert!(fires(&c, "D025").is_none(), "exactly 10% is not below");
        assert!(fires(&ctx(), "D025").is_none());
    }

    #[test]
    fn d026_startup_items() {
        let mut c = ctx();
        c.agent.startup_enabled = Some((0..9).map(|i| format!("app{i}")).collect());
        let f = fires(&c, "D026").unwrap();
        assert_eq!(
            val(&f, "enabled startup programs"),
            EvidenceValue::Number(9.0)
        );
        c.agent.startup_enabled = Some((0..7).map(|i| format!("app{i}")).collect());
        assert!(fires(&c, "D026").is_none());
        assert!(fires(&ctx(), "D026").is_none());
    }

    #[test]
    fn d040_game_mode() {
        let mut c = ctx();
        c.agent.game_mode_on = Some(false);
        assert_eq!(
            fires(&c, "D040").unwrap().remedy.actions[0].id,
            "gamemode.enable"
        );
        c.agent.game_mode_on = Some(true);
        assert!(fires(&c, "D040").is_none());
        assert!(fires(&ctx(), "D040").is_none());
    }

    fn with_frames(frames: Vec<verity_core::metrics::Frame>) -> DoctorContext {
        let mut c = ctx();
        c.agent.displays = Some(vec![display(60, 60)]);
        let mut s = session("light", vec![]);
        s.frames = frames;
        c.session = Some(s);
        c
    }

    #[test]
    fn d050_d051_d052_bottlenecks() {
        let gpu = with_frames(run(20, 20.0, 19.8, 0.05));
        assert!(fires(&gpu, "D050").is_some());
        assert!(fires(&gpu, "D051").is_none() && fires(&gpu, "D052").is_none());

        let cpu = with_frames(run(20, 19.0, 4.0, 0.0));
        assert!(fires(&cpu, "D051").is_some());
        assert!(fires(&cpu, "D050").is_none() && fires(&cpu, "D052").is_none());

        // 60 FPS on a 144 Hz screen is a cap too.
        let mut at144 = with_frames(run(20, 1000.0 / 60.0, 4.0, 0.0));
        at144.agent.displays = Some(vec![display(144, 144)]);
        assert!(fires(&at144, "D052").is_some());

        let capped = with_frames(run(20, 1000.0 / 60.0, 4.0, 0.0));
        let f = fires(&capped, "D052").unwrap();
        assert_eq!(val(&f, "frame cap"), EvidenceValue::Number(60.0));
        assert!(fires(&capped, "D051").is_none());

        // Near miss: half GPU-bound, half mixed fires nothing.
        let mut half = run(10, 20.0, 19.8, 0.05);
        let off = half.last().unwrap().qpc + 1000;
        half.extend(run(10, 20.0, 16.0, 0.05).into_iter().map(|mut f| {
            f.qpc += off;
            f
        }));
        let half = with_frames(half);
        for id in ["D050", "D051", "D052"] {
            assert!(fires(&half, id).is_none(), "{id}");
        }
        // Missing data: too short, or no GPU busy data.
        assert!(fires(&with_frames(run(5, 20.0, 19.8, 0.05)), "D050").is_none());
        assert!(fires(&with_frames(run(20, 20.0, 0.0, 0.05)), "D050").is_none());
    }

    #[test]
    fn evaluate_sorts_and_empty_context_is_quiet() {
        assert!(evaluate(&ctx()).is_empty());
        let mut c = ctx();
        c.agent = AgentFacts {
            game_mode_on: Some(false),
            displays: Some(vec![display(60, 144)]),
            ..Default::default()
        };
        let mut s = laptop();
        s.power.ac_online = Some(false);
        c.system = Some(s);
        let ids: Vec<String> = evaluate(&c).into_iter().map(|f| f.rule_id).collect();
        assert_eq!(ids, ["D010", "D003", "D040"]);
    }

    #[test]
    fn rule_ids_are_unique() {
        let mut ids: Vec<&str> = RULES.iter().map(|r| r.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), RULES.len());
    }
}
