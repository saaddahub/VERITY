//! `verity record` and `verity sessions ...`.

use std::io::Write;

use anyhow::{bail, Context};
use serde::Deserialize;
use serde_json::{json, Value};
use verity_core::metrics::{write_csv, Frame, CSV_HEADER};
use verity_core::telemetry::SessionSummary;

use crate::call;

#[derive(Deserialize)]
struct Session {
    id: i64,
    started_utc: String,
    #[serde(default)]
    frame_chunks: u32,
    summary: SessionSummary,
}

#[derive(Debug, PartialEq)]
struct RecordArgs {
    pid: Option<u32>,
    exe: Option<String>,
    desktop: bool,
    duration: Option<f64>,
}

fn parse_record_args(args: &[&str]) -> anyhow::Result<RecordArgs> {
    let mut out = RecordArgs {
        pid: None,
        exe: None,
        desktop: false,
        duration: None,
    };
    let mut mode: Option<&str> = None;
    let mut it = args.iter().copied();
    while let Some(flag) = it.next() {
        if flag == "--desktop" {
            out.desktop = true;
            continue;
        }
        let Some(value) = it.next() else {
            bail!("unknown or incomplete option {flag}");
        };
        match flag {
            "--pid" => {
                out.pid = Some(value.parse().context("--pid must be a number")?);
            }
            "--exe" => out.exe = Some(value.to_string()),
            "--duration" => {
                out.duration = Some(
                    value
                        .parse()
                        .context("--duration must be a number of seconds")?,
                );
            }
            "--mode" => mode = Some(value),
            _ => bail!("unknown or incomplete option {flag}"),
        }
    }
    if out.desktop && (out.pid.is_some() || out.exe.is_some()) {
        bail!("--desktop cannot be combined with --pid or --exe");
    }
    if !out.desktop && out.pid.is_none() && out.exe.is_none() {
        bail!("pass --pid <pid>, --exe <name>, or --desktop");
    }
    if mode.is_some_and(|m| m != "light") {
        bail!("only --mode light exists so far; standard and deep arrive with kernel tracing");
    }
    if out.desktop && out.duration.is_none() {
        out.duration = Some(10.0);
    }
    Ok(out)
}

pub fn record(args: &[&str]) -> anyhow::Result<()> {
    let r = parse_record_args(args)?;
    let refresh_hz = if r.desktop {
        verity_sys::displays().first().map(|d| d.current_hz)
    } else {
        None
    };
    eprintln!(
        "recording {}...",
        match r.duration {
            Some(s) => format!("for {s} s"),
            None => "until the process exits".into(),
        }
    );
    let s: Session = serde_json::from_value(call(
        "record.run",
        json!({
            "pid": r.pid,
            "exe": r.exe,
            "duration_s": r.duration,
            "desktop": r.desktop,
            "refresh_hz": refresh_hz,
        }),
    )?)?;
    print!("{}", render(&s));
    Ok(())
}

pub fn list() -> anyhow::Result<()> {
    let sessions: Vec<Session> = serde_json::from_value(call("sessions.list", json!({}))?)?;
    if sessions.is_empty() {
        println!("no sessions recorded yet");
    }
    for s in sessions {
        let st = &s.summary.stats;
        println!(
            "{:>4}  {}  {:<24} {:>7.1} FPS  1% low {:>6.1}  {} hitch(es)  {:.0} s",
            s.id,
            s.started_utc,
            s.summary.exe,
            st.avg_fps,
            st.low_1pct_fps,
            st.hitch_groups.len(),
            s.summary.capture_s
        );
    }
    Ok(())
}

fn get(id: &str) -> anyhow::Result<(Session, Value)> {
    let id: i64 = id.parse().context("session id must be a number")?;
    let raw = call("sessions.get", json!({ "id": id }))?;
    Ok((serde_json::from_value(raw.clone())?, raw))
}

pub fn show(id: &str, as_json: bool) -> anyhow::Result<()> {
    let (session, raw) = get(id)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&raw)?);
    } else {
        print!("{}", render(&session));
    }
    Ok(())
}

pub fn export(id: &str, path: &str) -> anyhow::Result<()> {
    let (session, _) = get(id)?;
    let file = std::fs::File::create(path).with_context(|| format!("create {path}"))?;
    let mut out = std::io::BufWriter::new(file);
    writeln!(out, "{CSV_HEADER}")?;
    let mut total = 0;
    for seq in 0..session.frame_chunks {
        let frames: Vec<Frame> = serde_json::from_value(call(
            "sessions.frames",
            json!({ "id": session.id, "seq": seq }),
        )?)?;
        total += frames.len();
        write_csv(&mut out, &frames)?;
    }
    out.flush()?;
    println!("wrote {total} frames to {path}");
    Ok(())
}

fn render(s: &Session) -> String {
    use std::fmt::Write;
    let (m, st) = (&s.summary, &s.summary.stats);
    let mut o = String::new();
    let _ = writeln!(
        o,
        "Session {} — {} (pid {}), {}",
        s.id, m.exe, m.pid, s.started_utc
    );
    let _ = writeln!(
        o,
        "  Captured  {:.1} s, {} frames; the first {:.0} s are left out of the numbers below",
        m.capture_s, m.total_frames, m.warmup_excluded_s
    );
    if let Some(d) = &m.desktop {
        if d.active_frames == 0 {
            let _ = writeln!(
                o,
                "  Desktop   no active composition (idle desktop), 0 missed refreshes (at {} Hz)",
                d.refresh_hz
            );
        } else {
            let _ = writeln!(
                o,
                "  Desktop   {:.1} s active ({} frames at {} Hz), {} missed refresh(es) ({:.1}/min), worst {:.1} ms",
                d.active_s,
                d.active_frames,
                d.refresh_hz,
                d.missed_refreshes,
                d.missed_per_min,
                d.worst_active_ms
            );
        }
    } else if st.frame_count == 0 {
        let _ = writeln!(o, "  No frames after the warm-up; record for longer.");
        return o;
    } else {
        let _ = writeln!(
            o,
            "  Average   {:.1} FPS over {:.1} s",
            st.avg_fps, st.duration_s
        );
        let _ = writeln!(
            o,
            "  Lows      1%: {:.1} FPS   0.1%: {:.1} FPS",
            st.low_1pct_fps, st.low_01pct_fps
        );
        let _ = writeln!(o, "  Pacing    {:.2} ms spread", st.pacing_spread_ms);
        let worst = st
            .hitch_groups
            .iter()
            .map(|g| g.worst_ms)
            .fold(0.0, f32::max);
        let _ = match st.hitch_groups.len() {
            0 => writeln!(o, "  Hitches   none"),
            n => writeln!(
                o,
                "  Hitches   {n} ({:.1} per minute), worst {worst:.1} ms",
                st.hitch_rate_per_min
            ),
        };
    }
    let _ = writeln!(
        o,
        "  GPU       {}",
        m.gpu_adapter
            .as_deref()
            .unwrap_or("not determined (no GPU activity seen)")
    );
    if !m.capture_gaps.is_empty() {
        let _ = writeln!(
            o,
            "  Gaps      {} stretch(es) without frame data; not counted as hitches",
            m.capture_gaps.len()
        );
    }
    let _ = writeln!(
        o,
        "  Overhead  {:.3}% CPU (budget {:.2}%){}",
        m.overhead_cpu_pct,
        m.overhead_budget_pct,
        if m.overhead_cpu_pct > m.overhead_budget_pct {
            "  OVER BUDGET"
        } else {
            ""
        }
    );
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_csv(text: &str) -> Vec<Frame> {
        text.lines()
            .skip(1)
            .map(|l| {
                let v: Vec<&str> = l.split(',').collect();
                let f = |i: usize| v[i].parse::<f32>().unwrap();
                Frame {
                    qpc: v[0].parse().unwrap(),
                    frame_time_ms: f(1),
                    cpu_busy_ms: f(2),
                    gpu_busy_ms: f(3),
                    displayed_time_ms: f(4),
                    display_latency_ms: f(5),
                    present_mode: v[6].parse().unwrap(),
                    flags: v[7].parse().unwrap(),
                }
            })
            .collect()
    }

    #[test]
    fn csv_round_trips_bit_for_bit() {
        let frames: Vec<Frame> = (0..500u64)
            .map(|i| Frame {
                qpc: 1_580_624_186_008 + i * 166_667,
                frame_time_ms: 16.5621 + i as f32 * 0.0137,
                cpu_busy_ms: 16.3538,
                gpu_busy_ms: 0.1988,
                displayed_time_ms: if i % 9 == 0 { f32::NAN } else { 20.8228 },
                display_latency_ms: f32::NAN,
                present_mode: 7,
                flags: (i % 4) as u8,
            })
            .collect();
        let mut out = format!("{CSV_HEADER}\n").into_bytes();
        write_csv(&mut out, &frames).unwrap();
        let back = parse_csv(std::str::from_utf8(&out).unwrap());
        assert_eq!(back.len(), frames.len());
        for (a, b) in back.iter().zip(&frames) {
            assert_eq!(a.qpc, b.qpc);
            assert_eq!(a.frame_time_ms.to_bits(), b.frame_time_ms.to_bits());
            assert_eq!(a.displayed_time_ms.is_nan(), b.displayed_time_ms.is_nan());
            assert_eq!((a.present_mode, a.flags), (b.present_mode, b.flags));
        }
    }

    #[test]
    fn options_are_checked() {
        assert_eq!(
            parse_record_args(&["--pid", "5"]).unwrap(),
            RecordArgs {
                pid: Some(5),
                exe: None,
                desktop: false,
                duration: None,
            }
        );
        assert_eq!(
            parse_record_args(&["--desktop"]).unwrap(),
            RecordArgs {
                pid: None,
                exe: None,
                desktop: true,
                duration: Some(10.0),
            }
        );
        assert_eq!(
            parse_record_args(&["--desktop", "--duration", "20"]).unwrap(),
            RecordArgs {
                pid: None,
                exe: None,
                desktop: true,
                duration: Some(20.0),
            }
        );
        assert!(parse_record_args(&["--desktop", "--exe", "dwm.exe"]).is_err());
        assert!(parse_record_args(&["--nope", "5"]).is_err());
        assert!(parse_record_args(&["--pid"]).is_err());
        assert!(record(&[]).is_err());
        assert!(record(&["--exe", "g.exe", "--mode", "deep"]).is_err());
    }

    #[test]
    fn desktop_sessions_render_cleanly() {
        use verity_core::metrics::{DesktopStats, FrameStats};
        use verity_core::telemetry::SessionSummary;

        let make = |desktop: DesktopStats| Session {
            id: 7,
            started_utc: "2026-11-16T00:00:00Z".into(),
            frame_chunks: 0,
            summary: SessionSummary {
                exe: "dwm.exe".into(),
                pid: 100,
                capture_mode: "light".into(),
                capture_s: 10.0,
                warmup_excluded_s: 5.0,
                total_frames: 0,
                stats: FrameStats {
                    frame_count: 0,
                    duration_s: 0.0,
                    avg_fps: 0.0,
                    low_1pct_fps: 0.0,
                    low_01pct_fps: 0.0,
                    pacing_spread_ms: 0.0,
                    hitch_groups: Vec::new(),
                    hitch_rate_per_min: 0.0,
                },
                gpu_adapter: None,
                capture_gaps: Vec::new(),
                unparsed_rows: 0,
                samples: 10,
                overhead_cpu_pct: 0.1,
                overhead_budget_pct: 0.3,
                desktop: Some(desktop),
            },
        };

        let idle = render(&make(DesktopStats {
            refresh_hz: 60,
            active_s: 0.0,
            active_frames: 0,
            missed_refreshes: 0,
            missed_per_min: 0.0,
            worst_active_ms: 0.0,
        }));
        assert!(
            idle.contains("no active composition (idle desktop), 0 missed refreshes (at 60 Hz)"),
            "{idle}"
        );

        let active = render(&make(DesktopStats {
            refresh_hz: 144,
            active_s: 4.5,
            active_frames: 648,
            missed_refreshes: 3,
            missed_per_min: 40.0,
            worst_active_ms: 21.2,
        }));
        assert!(active.contains("4.5 s active (648 frames at 144 Hz), 3 missed refresh(es) (40.0/min), worst 21.2 ms"), "{active}");
    }
}
