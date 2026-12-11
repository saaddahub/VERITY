//! Paired-difference statistics for the Lab (docs/08-lab.md, "Analysis").

/// Most blocks an experiment may plan: the exact permutation test enumerates
/// `2^n` sign assignments, about a million at 20.
pub const MAX_BLOCKS: usize = 20;

/// Two-sided 95% t critical values, df 1..=19 (enough for `MAX_BLOCKS`).
const T95: [f64; 19] = [
    12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.160,
    2.145, 2.131, 2.120, 2.110, 2.101, 2.093,
];

/// The 95% two-sided t critical value for `df` degrees of freedom.
pub fn t95(df: usize) -> f64 {
    match df {
        0 => f64::INFINITY,
        d if d <= T95.len() => T95[d - 1],
        // Never reached with MAX_BLOCKS; the df=19 value errs wide.
        _ => T95[T95.len() - 1],
    }
}

pub fn mean(x: &[f64]) -> f64 {
    if x.is_empty() {
        return 0.0;
    }
    x.iter().sum::<f64>() / x.len() as f64
}

/// Sample standard deviation (n − 1).
pub fn sd(x: &[f64]) -> f64 {
    if x.len() < 2 {
        return 0.0;
    }
    let m = mean(x);
    (x.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (x.len() - 1) as f64).sqrt()
}

/// 95% t-interval on the mean of paired differences.
pub fn t_interval(d: &[f64]) -> (f64, f64) {
    let m = mean(d);
    if d.len() < 2 {
        return (f64::NEG_INFINITY, f64::INFINITY);
    }
    let half = t95(d.len() - 1) * sd(d) / (d.len() as f64).sqrt();
    (m - half, m + half)
}

/// Exact two-sided sign-flip permutation p-value: the share of all `2^n`
/// sign assignments whose |mean| is at least the observed |mean|.
/// `d.len()` must not exceed `MAX_BLOCKS`; 1.0 for an empty slice.
pub fn sign_flip_p(d: &[f64]) -> f64 {
    let n = d.len().min(MAX_BLOCKS);
    if n == 0 {
        return 1.0;
    }
    let observed = d[..n].iter().sum::<f64>().abs();
    // Ties count as extreme; the tolerance absorbs float rounding.
    let tol = 1e-12 * d[..n].iter().map(|v| v.abs()).sum::<f64>().max(1e-300);
    let total = 1u64 << n;
    let hits = (0..total)
        .filter(|mask| {
            let s: f64 = (0..n)
                .map(|i| if mask >> i & 1 == 1 { -d[i] } else { d[i] })
                .sum();
            s.abs() >= observed - tol
        })
        .count();
    hits as f64 / total as f64
}

/// Holm step-down adjustment of a family of p-values, in input order.
pub fn holm(p: &[f64]) -> Vec<f64> {
    let m = p.len();
    let mut idx: Vec<usize> = (0..m).collect();
    idx.sort_by(|&a, &b| p[a].total_cmp(&p[b]));
    let mut out = vec![0.0; m];
    let mut running: f64 = 0.0;
    for (rank, &i) in idx.iter().enumerate() {
        running = running.max(((m - rank) as f64 * p[i]).min(1.0));
        out[i] = running;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn permutation_p_matches_hand_counts() {
        // n=3, sums of ±1±2±3: 6,4,2,0,0,-2,-4,-6; |s| >= 6 twice.
        assert!(close(sign_flip_p(&[1.0, 2.0, 3.0]), 2.0 / 8.0));
        // n=4, ±1±1±1±1: |s| >= 4 for all-plus and all-minus only.
        assert!(close(sign_flip_p(&[1.0; 4]), 2.0 / 16.0));
        // n=5, d = 1,1,1,1,-1: |s| >= 3 when at most one sign differs: 2·(1+5)=12.
        assert!(close(sign_flip_p(&[1.0, 1.0, 1.0, 1.0, -1.0]), 12.0 / 32.0));
        // n=6..8, all the same sign: the minimum p, 2/2^n.
        for n in 6..=8 {
            let d: Vec<f64> = (1..=n).map(|i| i as f64 / 100.0).collect();
            assert!(close(sign_flip_p(&d), 2.0 / (1u64 << n) as f64), "n={n}");
        }
        // Six blocks are the fewest that can reach p < 0.05.
        assert!(sign_flip_p(&[0.1; 5]) > 0.05);
        assert!(sign_flip_p(&[0.1; 6]) < 0.05);
        assert!(close(sign_flip_p(&[]), 1.0));
    }

    #[test]
    fn t_interval_matches_hand_computation() {
        // mean 2, sd 1, n 3: 2 ± 4.303/√3.
        let (lo, hi) = t_interval(&[1.0, 2.0, 3.0]);
        let half = 4.303 / 3f64.sqrt();
        assert!(close(lo, 2.0 - half) && close(hi, 2.0 + half));
        // n 6, d = 1..6: mean 3.5, sd √3.5, t(5) = 2.571.
        let d = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let (lo, hi) = t_interval(&d);
        let half = 2.571 * 3.5f64.sqrt() / 6f64.sqrt();
        assert!(close(lo, 3.5 - half) && close(hi, 3.5 + half));
        assert_eq!(t_interval(&[1.0]), (f64::NEG_INFINITY, f64::INFINITY));
    }

    #[test]
    fn holm_adjusts_in_input_order() {
        // Sorted 0.01, 0.02, 0.04 → ×3, ×2, ×1 = 0.03, 0.04, 0.04 (monotone).
        let a = holm(&[0.04, 0.01, 0.02]);
        assert!(close(a[0], 0.04) && close(a[1], 0.03) && close(a[2], 0.04));
        assert!(close(holm(&[0.9, 0.8])[0], 1.0));
    }
}
