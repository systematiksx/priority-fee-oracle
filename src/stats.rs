use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Summary {
    pub p50: u64,
    pub p75: u64,
    pub p90: u64,
    pub max: u64,
    pub samples: usize,
}

// nearest rank: smallest value with at least q% of the samples <= it.
// integer math on purpose, 0.9 * 70 = 63.00000000000001 and ceil() does the rest
pub fn percentile(sorted: &[u64], q: usize) -> u64 {
    let rank = (sorted.len() * q).div_ceil(100);
    sorted[rank.clamp(1, sorted.len()) - 1]
}

pub fn summarize_samples(samples: &[(u64, u64)]) -> Option<Summary> {
    summarize(samples.iter().map(|(_, v)| *v).collect())
}

pub fn summarize(mut v: Vec<u64>) -> Option<Summary> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    Some(Summary {
        p50: percentile(&v, 50),
        p75: percentile(&v, 75),
        p90: percentile(&v, 90),
        max: *v.last().unwrap(),
        samples: v.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_rank() {
        let v: Vec<u64> = (1..=10).collect();
        assert_eq!(percentile(&v, 0), 1);
        assert_eq!(percentile(&v, 50), 5);
        assert_eq!(percentile(&v, 75), 8);
        assert_eq!(percentile(&v, 90), 9);
        assert_eq!(percentile(&v, 100), 10);
    }

    #[test]
    fn no_float_drift() {
        let v: Vec<u64> = (1..=70).collect();
        assert_eq!(percentile(&v, 90), 63);
    }

    #[test]
    fn single_sample() {
        assert_eq!(percentile(&[42], 50), 42);
        assert_eq!(percentile(&[42], 90), 42);
    }

    #[test]
    fn summarize_sorts() {
        let s = summarize(vec![5, 1, 4, 2, 3]).unwrap();
        assert_eq!((s.p50, s.p75, s.p90, s.max, s.samples), (3, 4, 5, 5, 5));
        assert!(summarize(vec![]).is_none());
    }
}
