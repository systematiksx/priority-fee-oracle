use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Summary {
    pub p50: u64,
    pub p75: u64,
    pub p90: u64,
    pub max: u64,
    pub samples: usize,
}

pub fn percentile(sorted: &[u64], p: f64) -> u64 {
    sorted[(sorted.len() as f64 * p) as usize]
}

pub fn summarize(mut v: Vec<u64>) -> Option<Summary> {
    if v.is_empty() {
        return None;
    }
    v.sort_unstable();
    Some(Summary {
        p50: percentile(&v, 0.5),
        p75: percentile(&v, 0.75),
        p90: percentile(&v, 0.9),
        max: *v.last().unwrap(),
        samples: v.len(),
    })
}
