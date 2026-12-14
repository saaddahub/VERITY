//! Verdicts from paired runs (docs/08-lab.md, "Verdict on the primary metric",
//! "Quick mode rule", "Noise floor and planning").

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::stats::{mean, sd, sign_flip_p, t95, t_interval, MAX_BLOCKS};

/// Default practical threshold T: smaller effects are not worth a change.
pub const DEFAULT_THRESHOLD: f64 = 0.03;
/// A guardrail regression beyond this (and significant) blocks "improves".
const GUARDRAIL_LIMIT: f64 = 0.02;
const ALPHA: f64 = 0.05;
/// Fewest blocks for a rigorous verdict: below this p cannot reach 0.05.
pub const MIN_RIGOROUS_BLOCKS: usize = 6;
/// Hitch rates near zero make relative change meaningless; below one hitch a
/// minute the difference is taken relative to this floor.
const HITCH_FLOOR_PER_MIN: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub enum Metric {
    AvgFps,
    Low1pctFps,
    Low01pctFps,
    HitchRate,
    PacingSpread,
}

impl Metric {
    pub const ALL: [Metric; 5] = [
        Metric::AvgFps,
        Metric::Low1pctFps,
        Metric::Low01pctFps,
        Metric::HitchRate,
        Metric::PacingSpread,
    ];

    pub fn higher_is_better(self) -> bool {
        matches!(
            self,
            Metric::AvgFps | Metric::Low1pctFps | Metric::Low01pctFps
        )
    }

    /// The denominator floor for relative change.
    fn floor(self) -> f64 {
        match self {
            Metric::HitchRate => HITCH_FLOOR_PER_MIN,
            _ => 1e-9,
        }
    }
}

/// One run's metrics, from `03-telemetry.md`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct RunMetrics {
    pub avg_fps: f64,
    pub low_1pct_fps: f64,
    pub low_01pct_fps: f64,
    pub hitch_rate_per_min: f64,
    pub pacing_spread_ms: f64,
}

impl RunMetrics {
    /// Field-by-field mean; the default for an empty slice.
    pub fn mean(runs: &[RunMetrics]) -> Self {
        let n = runs.len().max(1) as f64;
        let sum = |f: fn(&RunMetrics) -> f64| runs.iter().map(f).sum::<f64>() / n;
        Self {
            avg_fps: sum(|r| r.avg_fps),
            low_1pct_fps: sum(|r| r.low_1pct_fps),
            low_01pct_fps: sum(|r| r.low_01pct_fps),
            hitch_rate_per_min: sum(|r| r.hitch_rate_per_min),
            pacing_spread_ms: sum(|r| r.pacing_spread_ms),
        }
    }

    pub fn get(&self, m: Metric) -> f64 {
        match m {
            Metric::AvgFps => self.avg_fps,
            Metric::Low1pctFps => self.low_1pct_fps,
            Metric::Low01pctFps => self.low_01pct_fps,
            Metric::HitchRate => self.hitch_rate_per_min,
            Metric::PacingSpread => self.pacing_spread_ms,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub enum Verdict {
    Improves,
    Hurts,
    NoMeasurableEffect,
    Inconclusive,
    /// Quick mode only, labeled indicative.
    LargeEffectLikely,
}

/// One metric across the blocks. `change` and `ci` are the relative change of
/// the metric itself (B against A), so a hitch rate that falls is negative.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct MetricResult {
    pub metric: Metric,
    pub a_mean: f64,
    pub b_mean: f64,
    /// Per-block relative differences `(B − A) / A`.
    pub diffs: Vec<f64>,
    pub change: f64,
    pub ci: (f64, f64),
    pub p: f64,
    pub higher_is_better: bool,
}

impl MetricResult {
    fn of(metric: Metric, pairs: &[(RunMetrics, RunMetrics)]) -> Self {
        let diffs: Vec<f64> = pairs
            .iter()
            .map(|(a, b)| {
                let (a, b) = (a.get(metric), b.get(metric));
                (b - a) / a.max(metric.floor())
            })
            .collect();
        Self {
            metric,
            a_mean: mean(&pairs.iter().map(|p| p.0.get(metric)).collect::<Vec<_>>()),
            b_mean: mean(&pairs.iter().map(|p| p.1.get(metric)).collect::<Vec<_>>()),
            change: mean(&diffs),
            ci: t_interval(&diffs),
            p: sign_flip_p(&diffs),
            higher_is_better: metric.higher_is_better(),
            diffs,
        }
    }

    /// The change and CI in "better is positive" terms.
    pub fn gain(&self) -> (f64, (f64, f64)) {
        if self.higher_is_better {
            (self.change, self.ci)
        } else {
            (-self.change, (-self.ci.1, -self.ci.0))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Analysis {
    pub verdict: Verdict,
    /// True for the "better" direction of a quick-mode large effect.
    pub better: Option<bool>,
    pub primary: MetricResult,
    pub guardrails: Vec<MetricResult>,
    pub blocks: usize,
    /// Inconclusive: about how many more blocks would likely settle it.
    pub more_blocks: Option<usize>,
    /// Why "improves" was withheld, when a guardrail regressed.
    pub guardrail_note: Option<String>,
}

/// Between-run variation of each metric for a game and scene, from an A/A
/// calibration: coefficient of variation (sd / mean) of all valid runs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Noise {
    pub cv: BTreeMap<Metric, f64>,
    pub runs: usize,
}

impl Noise {
    pub fn from_runs(runs: &[RunMetrics]) -> Self {
        let cv = Metric::ALL
            .into_iter()
            .filter_map(|m| {
                let v: Vec<f64> = runs.iter().map(|r| r.get(m)).collect();
                let mu = mean(&v);
                (mu > m.floor() && v.len() >= 2).then(|| (m, sd(&v) / mu))
            })
            .collect();
        Self {
            cv,
            runs: runs.len(),
        }
    }

    /// Expected sd of a paired relative difference: √2 × CV.
    fn sd_d(&self, m: Metric) -> Option<f64> {
        self.cv.get(&m).map(|cv| std::f64::consts::SQRT_2 * cv)
    }

    /// Blocks a rigorous test likely needs so its CI half-width reaches T;
    /// None when even `MAX_BLOCKS` would not (too noisy at this threshold).
    pub fn blocks_needed(&self, m: Metric, threshold: f64) -> Option<usize> {
        let sd_d = self.sd_d(m)?;
        blocks_for(sd_d, threshold)
    }
}

/// Smallest n ≥ 6 with `t(n−1) · sd / √n ≤ T` (the spec's `n ≈ (t·sd/T)²`).
fn blocks_for(sd_d: f64, threshold: f64) -> Option<usize> {
    (MIN_RIGOROUS_BLOCKS..=MAX_BLOCKS).find(|&n| t95(n - 1) * sd_d / (n as f64).sqrt() <= threshold)
}

/// The guardrails for a primary metric: average FPS and hitch rate.
fn guardrails_for(primary: Metric) -> Vec<Metric> {
    [Metric::AvgFps, Metric::HitchRate]
        .into_iter()
        .filter(|m| *m != primary)
        .collect()
}

/// Rigorous analysis of `pairs` (A, B), one per block.
pub fn rigorous(pairs: &[(RunMetrics, RunMetrics)], primary: Metric, threshold: f64) -> Analysis {
    let p = MetricResult::of(primary, pairs);
    let guardrails: Vec<MetricResult> = guardrails_for(primary)
        .into_iter()
        .map(|m| MetricResult::of(m, pairs))
        .collect();
    let (g, (lo, hi)) = p.gain();
    let regressed: Vec<&MetricResult> = guardrails
        .iter()
        .filter(|r| r.p < ALPHA && r.gain().0 <= -GUARDRAIL_LIMIT)
        .collect();
    let significant = p.p < ALPHA && pairs.len() >= MIN_RIGOROUS_BLOCKS;
    let mut guardrail_note = None;
    let verdict = if significant && lo > 0.0 && g >= threshold {
        if regressed.is_empty() {
            Verdict::Improves
        } else {
            guardrail_note = Some(format!(
                "{} got worse, so this is not counted as an improvement.",
                regressed
                    .iter()
                    .map(|r| label(r.metric))
                    .collect::<Vec<_>>()
                    .join(" and ")
            ));
            Verdict::Inconclusive
        }
    } else if significant && hi < 0.0 && g <= -threshold {
        Verdict::Hurts
    } else if lo > -threshold && hi < threshold {
        Verdict::NoMeasurableEffect
    } else {
        Verdict::Inconclusive
    };
    let more_blocks = (verdict == Verdict::Inconclusive && guardrail_note.is_none()).then(|| {
        let needed = blocks_for(sd(&p.diffs), threshold).unwrap_or(MAX_BLOCKS);
        needed.saturating_sub(pairs.len()).max(1)
    });
    Analysis {
        verdict,
        better: None,
        primary: p,
        guardrails,
        blocks: pairs.len(),
        more_blocks,
        guardrail_note,
    }
}

/// Quick mode: "large effect likely" when every block agrees in sign, the mean
/// |d| is at least 2T and, with a calibration, more than twice its noise.
pub fn quick(
    pairs: &[(RunMetrics, RunMetrics)],
    primary: Metric,
    threshold: f64,
    noise: Option<&Noise>,
) -> Analysis {
    let mut a = rigorous(pairs, primary, threshold);
    let gains: Vec<f64> = a
        .primary
        .diffs
        .iter()
        .map(|d| if primary.higher_is_better() { *d } else { -d })
        .collect();
    let agree =
        !gains.is_empty() && (gains.iter().all(|g| *g > 0.0) || gains.iter().all(|g| *g < 0.0));
    let size = mean(&gains.iter().map(|g| g.abs()).collect::<Vec<_>>());
    let above_noise = noise
        .and_then(|n| n.sd_d(primary))
        .is_none_or(|sd_d| size > 2.0 * sd_d);
    let large = agree && size >= 2.0 * threshold && above_noise;
    a.verdict = if large {
        Verdict::LargeEffectLikely
    } else {
        Verdict::Inconclusive
    };
    a.better = large.then(|| gains[0] > 0.0);
    a.more_blocks = None;
    a.guardrail_note = None;
    a
}

pub fn label(m: Metric) -> &'static str {
    match m {
        Metric::AvgFps => "Average FPS",
        Metric::Low1pctFps => "1% low FPS",
        Metric::Low01pctFps => "0.1% low FPS",
        Metric::HitchRate => "Hitch rate",
        Metric::PacingSpread => "Pacing spread",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(low1: f64, avg: f64, hitch: f64) -> RunMetrics {
        RunMetrics {
            avg_fps: avg,
            low_1pct_fps: low1,
            low_01pct_fps: low1 * 0.8,
            hitch_rate_per_min: hitch,
            pacing_spread_ms: 2.0,
        }
    }

    fn pairs(gains: &[f64]) -> Vec<(RunMetrics, RunMetrics)> {
        gains
            .iter()
            .map(|g| (run(100.0, 140.0, 2.0), run(100.0 * (1.0 + g), 140.0, 2.0)))
            .collect()
    }

    #[test]
    fn clear_gain_improves() {
        let a = rigorous(
            &pairs(&[0.08, 0.09, 0.10, 0.07, 0.11, 0.09]),
            Metric::Low1pctFps,
            DEFAULT_THRESHOLD,
        );
        assert_eq!(a.verdict, Verdict::Improves);
        assert!((a.primary.change - 0.09).abs() < 1e-9);
        assert!(a.primary.p < 0.05);
    }

    #[test]
    fn clear_loss_hurts_and_flat_is_no_effect() {
        let hurt = rigorous(&pairs(&[-0.08; 6]), Metric::Low1pctFps, DEFAULT_THRESHOLD);
        assert_eq!(hurt.verdict, Verdict::Hurts);
        let flat = rigorous(
            &pairs(&[0.002, -0.003, 0.001, 0.0, -0.002, 0.003]),
            Metric::Low1pctFps,
            DEFAULT_THRESHOLD,
        );
        assert_eq!(flat.verdict, Verdict::NoMeasurableEffect);
    }

    #[test]
    fn wide_spread_is_inconclusive_with_a_block_estimate() {
        let a = rigorous(
            &pairs(&[0.12, -0.08, 0.10, -0.05, 0.09, 0.02]),
            Metric::Low1pctFps,
            DEFAULT_THRESHOLD,
        );
        assert_eq!(a.verdict, Verdict::Inconclusive);
        assert!(a.more_blocks.unwrap() >= 1);
    }

    #[test]
    fn a_guardrail_regression_withholds_improves() {
        let p: Vec<_> = [0.08, 0.09, 0.10, 0.07, 0.11, 0.09]
            .iter()
            .map(|g| (run(100.0, 140.0, 2.0), run(100.0 * (1.0 + g), 120.0, 2.0)))
            .collect();
        let a = rigorous(&p, Metric::Low1pctFps, DEFAULT_THRESHOLD);
        assert_eq!(a.verdict, Verdict::Inconclusive);
        assert!(a.guardrail_note.unwrap().contains("Average FPS"));
    }

    #[test]
    fn hitch_rate_lower_is_better_and_zero_is_safe() {
        let p: Vec<_> = (0..6)
            .map(|_| (run(100.0, 140.0, 0.0), run(100.0, 140.0, 0.0)))
            .collect();
        let a = rigorous(&p, Metric::HitchRate, DEFAULT_THRESHOLD);
        assert_eq!(a.verdict, Verdict::NoMeasurableEffect);
        let p: Vec<_> = (0..6)
            .map(|_| (run(100.0, 140.0, 4.0), run(100.0, 140.0, 2.0)))
            .collect();
        assert_eq!(
            rigorous(&p, Metric::HitchRate, DEFAULT_THRESHOLD).verdict,
            Verdict::Improves
        );
    }

    #[test]
    fn five_blocks_never_reach_a_rigorous_verdict() {
        let a = rigorous(&pairs(&[0.2; 5]), Metric::Low1pctFps, DEFAULT_THRESHOLD);
        assert_ne!(a.verdict, Verdict::Improves);
    }

    #[test]
    fn quick_mode_rule() {
        let big = quick(
            &pairs(&[0.08, 0.10, 0.09]),
            Metric::Low1pctFps,
            DEFAULT_THRESHOLD,
            None,
        );
        assert_eq!(big.verdict, Verdict::LargeEffectLikely);
        assert_eq!(big.better, Some(true));
        let mixed = quick(
            &pairs(&[0.08, -0.10, 0.09]),
            Metric::Low1pctFps,
            DEFAULT_THRESHOLD,
            None,
        );
        assert_eq!(mixed.verdict, Verdict::Inconclusive);
        // Above 2T but inside twice the calibrated noise: not enough.
        let noisy = Noise {
            cv: [(Metric::Low1pctFps, 0.05)].into(),
            runs: 8,
        };
        let a = quick(
            &pairs(&[0.08, 0.10, 0.09]),
            Metric::Low1pctFps,
            DEFAULT_THRESHOLD,
            Some(&noisy),
        );
        assert_eq!(a.verdict, Verdict::Inconclusive);
    }

    #[test]
    fn planning_from_noise() {
        let quiet = Noise {
            cv: [(Metric::Low1pctFps, 0.01)].into(),
            runs: 8,
        };
        assert_eq!(
            quiet.blocks_needed(Metric::Low1pctFps, DEFAULT_THRESHOLD),
            Some(6)
        );
        let noisy = Noise {
            cv: [(Metric::Low1pctFps, 0.04)].into(),
            runs: 8,
        };
        let n = noisy
            .blocks_needed(Metric::Low1pctFps, DEFAULT_THRESHOLD)
            .unwrap();
        assert!((10..=20).contains(&n), "{n}");
        let wild = Noise {
            cv: [(Metric::Low1pctFps, 0.2)].into(),
            runs: 8,
        };
        assert_eq!(
            wild.blocks_needed(Metric::Low1pctFps, DEFAULT_THRESHOLD),
            None
        );
        let n = Noise::from_runs(&[run(100.0, 140.0, 0.0), run(110.0, 140.0, 0.0)]);
        assert!(n.cv[&Metric::Low1pctFps] > 0.0);
        assert!(!n.cv.contains_key(&Metric::HitchRate));
    }
}
