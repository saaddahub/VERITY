//! A session's frame time shrunk to a few columns, for thumbnails of games
//! that have no cover art. Every frame is read, so no spike is ever missed;
//! only the slowest and fastest frame of each column survive.

/// Columns in a thumbnail: enough for a 300px-wide tile at 1x.
pub const COLS: usize = 96;

/// (fastest, slowest) frame time in each column, by elapsed time. A column
/// with no finite frame holds NaN, which serialises as null.
pub fn columns(ms: &[f32], cols: usize) -> (Vec<f32>, Vec<f32>) {
    let mut lo = vec![f32::NAN; cols];
    let mut hi = vec![f32::NAN; cols];
    let total: f64 = ms.iter().filter(|m| m.is_finite()).map(|&m| m as f64).sum();
    if total <= 0.0 || cols == 0 {
        return (lo, hi);
    }
    let mut t = 0.0f64;
    for &m in ms {
        if !m.is_finite() {
            continue;
        }
        let c = ((t / total) * cols as f64).min(cols as f64 - 1.0) as usize;
        if lo[c].is_nan() || m < lo[c] {
            lo[c] = m;
        }
        if hi[c].is_nan() || m > hi[c] {
            hi[c] = m;
        }
        t += m as f64;
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_every_spike_and_spreads_by_time() {
        let mut ms = vec![16.0f32; 1000];
        ms[500] = 90.0;
        ms[10] = f32::NAN;
        let (lo, hi) = columns(&ms, 10);
        assert_eq!(hi.iter().cloned().fold(0.0, f32::max), 90.0);
        // Frame 500 starts at 49.7% of elapsed time (one frame before it is missing).
        assert_eq!(hi[4], 90.0);
        assert!(lo.iter().all(|&v| v == 16.0));
        let (lo, _) = columns(&[], 4);
        assert!(lo.iter().all(|v| v.is_nan()));
    }
}
