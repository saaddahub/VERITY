//! The Lab (M7, docs/08-lab.md): does this change help this game on this
//! machine? Randomized paired blocks, a fixed seeded plan, exact permutation
//! p-values and t-intervals on the per-block relative differences.

pub mod analysis;
pub mod plan;
pub mod stats;

pub use analysis::{Analysis, Metric, Noise, RunMetrics, Verdict};
pub use plan::{Arm, Mode, Outcome, Plan, Run, RunFacts};

#[cfg(test)]
mod simulation {
    //! docs/08-lab.md "Tests": with no true effect, improves or hurts in at
    //! most 5% of 2,000 rigorous experiments; with 3T, improves in at least 80%.

    use rand_chacha::rand_core::{RngCore, SeedableRng};
    use rand_chacha::ChaCha8Rng;

    use super::analysis::{rigorous, Verdict, DEFAULT_THRESHOLD};
    use super::*;

    const EXPERIMENTS: usize = 2000;
    /// Run-to-run variation of every metric (coefficient of variation).
    const NOISE: f64 = 0.03;

    fn normal(rng: &mut ChaCha8Rng) -> f64 {
        // Box–Muller on two uniforms in (0, 1].
        let u = |r: &mut ChaCha8Rng| (r.next_u64() >> 11) as f64 / (1u64 << 53) as f64;
        let (u1, u2) = (1.0 - u(rng), u(rng));
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }

    fn metrics(rng: &mut ChaCha8Rng, scale: f64) -> RunMetrics {
        let mut m = |base: f64| base * scale * (1.0 + NOISE * normal(rng));
        RunMetrics {
            avg_fps: m(140.0),
            low_1pct_fps: m(100.0),
            low_01pct_fps: m(80.0),
            hitch_rate_per_min: 3.0 * (1.0 + NOISE * normal(rng)),
            pacing_spread_ms: 2.0,
        }
    }

    /// Share of experiments returning each verdict, with B's primary and
    /// average FPS scaled by `1 + effect`.
    fn simulate(effect: f64, blocks: usize, seed: u64) -> (f64, f64) {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let (mut improves, mut hurts) = (0, 0);
        for _ in 0..EXPERIMENTS {
            let pairs: Vec<_> = (0..blocks)
                .map(|_| (metrics(&mut rng, 1.0), metrics(&mut rng, 1.0 + effect)))
                .collect();
            match rigorous(&pairs, Metric::Low1pctFps, DEFAULT_THRESHOLD).verdict {
                Verdict::Improves => improves += 1,
                Verdict::Hurts => hurts += 1,
                _ => {}
            }
        }
        (
            improves as f64 / EXPERIMENTS as f64,
            hurts as f64 / EXPERIMENTS as f64,
        )
    }

    #[test]
    fn no_effect_rarely_claims_one() {
        for blocks in [6, 8, 12] {
            let (i, h) = simulate(0.0, blocks, 11 + blocks as u64);
            assert!(i + h <= 0.05, "blocks {blocks}: false positives {}", i + h);
        }
    }

    #[test]
    fn a_three_t_effect_is_found() {
        for blocks in [6, 8] {
            let (i, _) = simulate(3.0 * DEFAULT_THRESHOLD, blocks, 99 + blocks as u64);
            assert!(i >= 0.80, "blocks {blocks}: power {i}");
        }
    }

    #[test]
    fn a_three_t_loss_is_found() {
        let (_, h) = simulate(-3.0 * DEFAULT_THRESHOLD, 6, 5);
        assert!(h >= 0.80, "power {h}");
    }
}
