//! Per-second bottleneck classification (docs/03-telemetry.md §6), the input
//! of rules D050–D052.

use serde::Serialize;
use verity_core::metrics::Frame;

/// Fewest frames a 1 s window needs to be judged.
const MIN_FRAMES: usize = 5;
/// A window is steady when this share of its frames sit within ±3% of its median.
const STEADY_SHARE: f64 = 0.9;
const TOLERANCE: f64 = 0.03;

/// Share of judged 1 s windows in each class; the four add up to 1.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct Shares {
    pub windows: usize,
    pub gpu: f64,
    pub cpu: f64,
    pub capped: f64,
    pub mixed: f64,
    /// Median frame rate of the capped windows, when there are any.
    pub cap_fps: Option<f64>,
}

fn median(v: &mut [f32]) -> f32 {
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

/// Frame rates a cap usually lands on for these refresh rates: each rate
/// divided by 1–4, and the 1–5 FPS below each rate that VRR users cap at.
pub fn cap_rates(refresh_hz: &[u32]) -> Vec<f64> {
    let mut out = Vec::new();
    for &r in refresh_hz.iter().filter(|&&r| r > 0) {
        let r = f64::from(r);
        out.extend((1..=4).map(|n| r / f64::from(n)));
        out.extend((1..=5).map(|k| r - f64::from(k)));
    }
    out
}

/// Classifies each 1 s window: GPU-bound if the median GPU busy time is at
/// least 90% of the frame time; capped if the frame time is steady and sits
/// on one of `caps`; CPU-bound if GPU busy is at most 75%; mixed otherwise.
/// Windows without GPU busy data are skipped.
pub fn shares(frames: &[Frame], qpc_freq: u64, caps: &[f64]) -> Shares {
    let mut s = Shares::default();
    let mut cap_fps = Vec::new();
    if qpc_freq == 0 {
        return s;
    }
    for w in frames.chunk_by(|a, b| a.qpc / qpc_freq == b.qpc / qpc_freq) {
        let mut ft: Vec<f32> = w
            .iter()
            .map(|f| f.frame_time_ms)
            .filter(|v| v.is_finite() && *v > 0.0)
            .collect();
        let mut gpu: Vec<f32> = w
            .iter()
            .map(|f| f.gpu_busy_ms)
            .filter(|v| v.is_finite() && *v > 0.0)
            .collect();
        if ft.len() < MIN_FRAMES || gpu.len() < MIN_FRAMES {
            continue;
        }
        let m = f64::from(median(&mut ft));
        let g = f64::from(median(&mut gpu));
        let near = |x: f64, target: f64| (x - target).abs() <= TOLERANCE * target;
        let steady = ft.iter().filter(|&&v| near(f64::from(v), m)).count() as f64
            >= STEADY_SHARE * ft.len() as f64;
        let fps = 1000.0 / m;
        s.windows += 1;
        if g >= 0.90 * m {
            s.gpu += 1.0;
        } else if steady && caps.iter().any(|&c| near(fps, c)) {
            s.capped += 1.0;
            cap_fps.push(fps as f32);
        } else if g <= 0.75 * m {
            s.cpu += 1.0;
        } else {
            s.mixed += 1.0;
        }
    }
    if s.windows > 0 {
        let n = s.windows as f64;
        s.gpu /= n;
        s.cpu /= n;
        s.capped /= n;
        s.mixed /= n;
    }
    if !cap_fps.is_empty() {
        s.cap_fps = Some(f64::from(median(&mut cap_fps)));
    }
    s
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const FREQ: u64 = 1000;

    /// `secs` seconds of frames at `ft` ms with `gpu` ms of GPU work; `jitter`
    /// alternates the frame time by that fraction.
    pub fn run(secs: u64, ft: f32, gpu: f32, jitter: f32) -> Vec<Frame> {
        let n = (secs as f32 * 1000.0 / ft) as u64;
        (0..n)
            .map(|i| {
                let t = if i % 2 == 0 {
                    ft * (1.0 + jitter)
                } else {
                    ft * (1.0 - jitter)
                };
                Frame {
                    qpc: (i as f32 * ft) as u64,
                    frame_time_ms: t,
                    cpu_busy_ms: t,
                    gpu_busy_ms: gpu,
                    displayed_time_ms: t,
                    display_latency_ms: f32::NAN,
                    present_mode: 1,
                    flags: 0,
                }
            })
            .collect()
    }

    #[test]
    fn classes() {
        let caps = cap_rates(&[60]);
        let gpu = shares(&run(10, 20.0, 19.8, 0.05), FREQ, &caps);
        assert_eq!((gpu.windows, gpu.gpu), (10, 1.0));

        let capped = shares(&run(10, 1000.0 / 60.0, 4.0, 0.0), FREQ, &caps);
        assert_eq!(capped.capped, 1.0);
        assert!((capped.cap_fps.unwrap() - 60.0).abs() < 0.5);

        // Steady but on no cap rate: a CPU-heavy synthetic load, not a cap.
        let cpu = shares(&run(10, 19.0, 4.0, 0.0), FREQ, &caps);
        assert_eq!((cpu.cpu, cpu.capped), (1.0, 0.0));
        // The same load with real jitter at 60 FPS is CPU-bound too.
        let jittery = shares(&run(10, 1000.0 / 60.0, 4.0, 0.2), FREQ, &caps);
        assert_eq!(jittery.cpu, 1.0);

        let mixed = shares(&run(10, 20.0, 16.0, 0.05), FREQ, &caps);
        assert_eq!(mixed.mixed, 1.0);
    }

    #[test]
    fn missing_data_judges_nothing() {
        assert_eq!(shares(&[], FREQ, &[]).windows, 0);
        assert_eq!(shares(&run(5, 20.0, 0.0, 0.0), FREQ, &[]).windows, 0);
        assert_eq!(shares(&run(5, 20.0, 10.0, 0.0), 0, &[]).windows, 0);
    }

    #[test]
    fn cap_rates_cover_divisors_and_vrr_caps() {
        let r = cap_rates(&[144, 0]);
        for want in [144.0, 72.0, 48.0, 36.0, 141.0, 139.0] {
            assert!(r.contains(&want), "{want}");
        }
        assert_eq!(r.len(), 9);
    }
}
