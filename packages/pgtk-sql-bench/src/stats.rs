//! The median and the spread of a set of timed rounds.

use serde::Serialize;

/// The distribution of one measurement over the timed rounds, in nanoseconds.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Summary {
    pub median: f64,
    pub p25: f64,
    pub p75: f64,
    pub min: f64,
    pub max: f64,
}

/// The value at quantile `q` of sorted `values`, interpolated linearly.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    let position = q * (sorted.len() - 1) as f64;
    let low = position.floor() as usize;
    let high = position.ceil() as usize;
    sorted[low] + (sorted[high] - sorted[low]) * (position - low as f64)
}

impl Summary {
    pub fn of(values: &[u64]) -> Self {
        let mut sorted: Vec<f64> = values.iter().map(|&v| v as f64).collect();
        assert!(!sorted.is_empty(), "a summary needs at least one value");
        sorted.sort_by(f64::total_cmp);
        Summary {
            median: quantile(&sorted, 0.5),
            p25: quantile(&sorted, 0.25),
            p75: quantile(&sorted, 0.75),
            min: sorted[0],
            max: sorted[sorted.len() - 1],
        }
    }

    /// The interquartile range as a share of the median: a measure of the noise.
    pub fn relative_iqr(&self) -> f64 {
        if self.median > 0.0 {
            (self.p75 - self.p25) / self.median
        } else {
            0.0
        }
    }
}

/// MiB per second for `bytes` in `nanos` nanoseconds.
pub fn mib_per_s(bytes: u64, nanos: f64) -> f64 {
    if nanos > 0.0 {
        bytes as f64 / (nanos / 1e9) / (1024.0 * 1024.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn median_and_quartiles() {
        let s = Summary::of(&[5, 1, 3, 2, 4]);
        assert_eq!(s.median, 3.0);
        assert_eq!(s.p25, 2.0);
        assert_eq!(s.p75, 4.0);
        assert_eq!(s.min, 1.0);
        assert_eq!(s.max, 5.0);
    }

    #[test]
    fn even_count_interpolates() {
        let s = Summary::of(&[1, 2, 3, 4]);
        assert_eq!(s.median, 2.5);
    }

    #[test]
    fn throughput() {
        assert_eq!(mib_per_s(1024 * 1024, 1e9), 1.0);
        assert_eq!(mib_per_s(1, 0.0), 0.0);
    }
}
