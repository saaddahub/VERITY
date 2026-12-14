//! An experiment's fixed plan, its progress and run validity
//! (docs/08-lab.md, "Core design", "Run validity", "State machine").

use rand_chacha::rand_core::{RngCore, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::analysis::{self, Analysis, Metric, Noise, RunMetrics, MIN_RIGOROUS_BLOCKS};
use crate::stats::MAX_BLOCKS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Arm {
    A,
    B,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub enum Mode {
    Quick,
    Rigorous,
    /// A/A: both arms leave the change off; measures the noise floor.
    Calibration,
    /// For a change that needs a restart: A and B alternate across restarts,
    /// several runs per boot (docs/08-lab.md, "Long-form").
    LongForm,
}

impl Mode {
    pub fn default_blocks(self) -> usize {
        match self {
            Mode::Quick => 3,
            Mode::Rigorous => MIN_RIGOROUS_BLOCKS,
            Mode::Calibration => 4,
            Mode::LongForm => MIN_RIGOROUS_BLOCKS,
        }
    }
}

/// Runs measured on each boot of a long-form experiment.
pub const LONG_FORM_RUNS_PER_BOOT: usize = 3;

fn one() -> usize {
    1
}

/// Fixed before the first run: no stopping early because the numbers look good.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Plan {
    pub mode: Mode,
    pub blocks: usize,
    #[cfg_attr(test, ts(type = "number"))]
    pub seed: u64,
    pub threshold: f64,
    pub primary: Metric,
    /// Runs per arm in each block, averaged: 1, or more in a long-form
    /// experiment, where each arm of a block is one boot.
    #[serde(default = "one")]
    #[cfg_attr(test, ts(type = "number"))]
    pub runs_per_boot: usize,
}

impl Plan {
    pub fn new(mode: Mode, blocks: Option<usize>, seed: u64) -> Result<Self, String> {
        let blocks = blocks.unwrap_or(mode.default_blocks());
        let min = match mode {
            Mode::Rigorous | Mode::LongForm => MIN_RIGOROUS_BLOCKS,
            _ => 2,
        };
        if !(min..=MAX_BLOCKS).contains(&blocks) {
            return Err(format!("blocks must be between {min} and {MAX_BLOCKS}"));
        }
        Ok(Self {
            mode,
            blocks,
            seed,
            threshold: analysis::DEFAULT_THRESHOLD,
            primary: Metric::Low1pctFps,
            runs_per_boot: if mode == Mode::LongForm {
                LONG_FORM_RUNS_PER_BOOT
            } else {
                1
            },
        })
    }

    /// Restarts a long-form experiment needs: one each time the arm changes,
    /// counting from and back to the change being off.
    pub fn restarts(&self) -> usize {
        let mut arm = Arm::A;
        let mut n = 0;
        for (_, a) in self.slots() {
            if a != arm {
                n += 1;
                arm = a;
            }
        }
        n + usize::from(arm == Arm::B)
    }

    /// Each block's arm order, drawn from the stored seed.
    pub fn order(&self) -> Vec<[Arm; 2]> {
        let mut rng = ChaCha8Rng::seed_from_u64(self.seed);
        (0..self.blocks)
            .map(|_| {
                if rng.next_u32() & 1 == 0 {
                    [Arm::A, Arm::B]
                } else {
                    [Arm::B, Arm::A]
                }
            })
            .collect()
    }

    /// Every planned run in order: (block, arm), 2 × blocks of them.
    pub fn slots(&self) -> Vec<(usize, Arm)> {
        self.order()
            .into_iter()
            .enumerate()
            .flat_map(|(b, arms)| arms.map(|a| (b, a)))
            .flat_map(|s| std::iter::repeat_n(s, self.runs_per_boot.max(1)))
            .collect()
    }

    /// The change is applied only in arm B of a real (non-A/A) experiment.
    pub fn applies(&self, arm: Arm) -> bool {
        arm == Arm::B && self.mode != Mode::Calibration
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub block: usize,
    pub arm: Arm,
    pub valid: bool,
    pub invalid_reason: Option<String>,
    pub metrics: Option<RunMetrics>,
    pub session_id: Option<i64>,
}

/// The first planned run without a valid result yet; None when all are done.
/// An invalid run leaves its slot open, so it is repeated.
pub fn next_slot(plan: &Plan, runs: &[Run]) -> Option<(usize, usize, Arm)> {
    let valid = |b: usize, a: Arm| {
        runs.iter()
            .filter(|r| r.valid && r.block == b && r.arm == a)
            .count()
    };
    let mut seen: std::collections::HashMap<(usize, Arm), usize> = Default::default();
    plan.slots()
        .into_iter()
        .enumerate()
        .find(|(_, (b, a))| {
            let k = seen.entry((*b, *a)).or_insert(0);
            *k += 1;
            valid(*b, *a) < *k
        })
        .map(|(i, (b, a))| (i, b, a))
}

/// The valid (A, B) pair of each block, in block order.
pub fn pairs(plan: &Plan, runs: &[Run]) -> Vec<(RunMetrics, RunMetrics)> {
    let need = plan.runs_per_boot.max(1);
    // The mean of the arm's last `need` valid runs in the block.
    let valid = |b: usize, arm: Arm| {
        let m: Vec<RunMetrics> = runs
            .iter()
            .rev()
            .filter(|r| r.valid && r.block == b && r.arm == arm)
            .filter_map(|r| r.metrics)
            .take(need)
            .collect();
        (m.len() == need).then(|| RunMetrics::mean(&m))
    };
    (0..plan.blocks)
        .filter_map(|b| Some((valid(b, Arm::A)?, valid(b, Arm::B)?)))
        .collect()
}

/// The finished experiment's result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
pub struct Outcome {
    pub analysis: Analysis,
    /// Calibration only: the noise floor it measured.
    pub noise: Option<Noise>,
}

pub fn finish(plan: &Plan, runs: &[Run], noise: Option<&Noise>) -> Outcome {
    let p = pairs(plan, runs);
    match plan.mode {
        Mode::Quick => Outcome {
            analysis: analysis::quick(&p, plan.primary, plan.threshold, noise),
            noise: None,
        },
        Mode::Rigorous | Mode::LongForm => Outcome {
            analysis: analysis::rigorous(&p, plan.primary, plan.threshold),
            noise: None,
        },
        Mode::Calibration => {
            let all: Vec<RunMetrics> = runs
                .iter()
                .filter(|r| r.valid)
                .filter_map(|r| r.metrics)
                .collect();
            Outcome {
                analysis: analysis::rigorous(&p, plan.primary, plan.threshold),
                noise: Some(Noise::from_runs(&all)),
            }
        }
    }
}

/// What the service observed during one run's measured window.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RunFacts {
    pub expected_s: f64,
    pub measured_s: f64,
    pub frames: u64,
    pub capture_gap: bool,
    pub power_changed: bool,
    pub lost_foreground: bool,
    /// A Verity security scan ran during the window.
    pub scan_active: bool,
}

/// Why a run does not count, if it does not. Plain words for the user.
pub fn invalid_reason(f: &RunFacts) -> Option<String> {
    if f.frames == 0 {
        return Some("the game showed no frames".into());
    }
    if f.power_changed {
        return Some("the charger was plugged in or pulled out".into());
    }
    if f.lost_foreground {
        return Some("the game was not in front for the whole run".into());
    }
    if f.scan_active {
        return Some("a security scan was running".into());
    }
    if f.capture_gap {
        return Some("the frame recording had a gap".into());
    }
    if f.expected_s > 0.0 && ((f.measured_s - f.expected_s) / f.expected_s).abs() > 0.05 {
        return Some(format!(
            "it measured {:.0} s instead of {:.0} s",
            f.measured_s, f.expected_s
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(block: usize, arm: Arm, valid: bool) -> Run {
        Run {
            block,
            arm,
            valid,
            invalid_reason: None,
            metrics: Some(RunMetrics {
                low_1pct_fps: if arm == Arm::B { 110.0 } else { 100.0 },
                avg_fps: 140.0,
                ..Default::default()
            }),
            session_id: None,
        }
    }

    #[test]
    fn order_is_seeded_and_balanced_within_blocks() {
        let p = Plan::new(Mode::Rigorous, Some(20), 42).unwrap();
        assert_eq!(p.order(), p.order());
        assert_ne!(
            p.order(),
            Plan::new(Mode::Rigorous, Some(20), 43).unwrap().order()
        );
        let o = p.order();
        assert!(o.contains(&[Arm::A, Arm::B]) && o.contains(&[Arm::B, Arm::A]));
        assert_eq!(p.slots().len(), 40);
    }

    #[test]
    fn plan_limits() {
        assert!(Plan::new(Mode::Rigorous, Some(5), 1).is_err());
        assert!(Plan::new(Mode::Rigorous, Some(21), 1).is_err());
        assert_eq!(Plan::new(Mode::Quick, None, 1).unwrap().blocks, 3);
        let cal = Plan::new(Mode::Calibration, None, 1).unwrap();
        assert!(!cal.applies(Arm::B));
        assert!(Plan::new(Mode::Quick, None, 1).unwrap().applies(Arm::B));
    }

    #[test]
    fn long_form_runs_several_per_boot_and_averages_them() {
        let p = Plan::new(Mode::LongForm, None, 5).unwrap();
        assert_eq!((p.blocks, p.runs_per_boot), (6, 3));
        let slots = p.slots();
        assert_eq!(slots.len(), 36);
        // Each arm of a block is three runs in a row: one boot.
        assert!(slots.chunks(3).all(|c| c[0] == c[1] && c[1] == c[2]));
        // A restart per arm change, plus one to put the change back.
        let changes = slots.windows(2).filter(|w| w[0].1 != w[1].1).count();
        let first_b = usize::from(slots[0].1 == Arm::B);
        let last_b = usize::from(slots[35].1 == Arm::B);
        assert_eq!(p.restarts(), changes + first_b + last_b);
        assert!(Plan::new(Mode::LongForm, Some(5), 1).is_err());

        let mut runs = vec![];
        for (n, (b, a)) in slots.iter().enumerate() {
            assert_eq!(next_slot(&p, &runs).map(|x| x.0), Some(n));
            let mut r = run(*b, *a, true);
            if let Some(m) = &mut r.metrics {
                // Within a boot the runs differ; the block uses their mean.
                m.low_1pct_fps += (n % 3) as f64;
            }
            runs.push(r);
        }
        assert_eq!(next_slot(&p, &runs), None);
        let pr = pairs(&p, &runs);
        assert_eq!(pr.len(), 6);
        assert!(pr
            .iter()
            .all(|(a, b)| a.low_1pct_fps == 101.0 && b.low_1pct_fps == 111.0));
        let out = finish(&p, &runs, None);
        assert_eq!(out.analysis.verdict, analysis::Verdict::Improves);
    }

    #[test]
    fn invalid_runs_are_repeated_and_progress_resumes() {
        let p = Plan::new(Mode::Quick, None, 7).unwrap();
        let slots = p.slots();
        let mut runs = vec![];
        assert_eq!(next_slot(&p, &runs), Some((0, slots[0].0, slots[0].1)));
        runs.push(run(slots[0].0, slots[0].1, false));
        // The invalid run's slot is still next.
        assert_eq!(next_slot(&p, &runs).unwrap().0, 0);
        for (b, a) in &slots {
            runs.push(run(*b, *a, true));
        }
        assert_eq!(next_slot(&p, &runs), None);
        assert_eq!(pairs(&p, &runs).len(), 3);
        let out = finish(&p, &runs, None);
        assert_eq!(out.analysis.verdict, analysis::Verdict::LargeEffectLikely);
    }

    #[test]
    fn validity_reasons() {
        let ok = RunFacts {
            expected_s: 90.0,
            measured_s: 89.0,
            frames: 9000,
            ..Default::default()
        };
        assert_eq!(invalid_reason(&ok), None);
        let pulled = RunFacts {
            power_changed: true,
            ..ok.clone()
        };
        assert!(invalid_reason(&pulled).unwrap().contains("charger"));
        let short = RunFacts {
            measured_s: 80.0,
            ..ok.clone()
        };
        assert!(invalid_reason(&short).unwrap().contains("80 s"));
        let behind = RunFacts {
            lost_foreground: true,
            ..ok
        };
        assert!(invalid_reason(&behind).is_some());
    }
}
