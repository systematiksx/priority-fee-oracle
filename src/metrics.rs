use std::sync::LazyLock;

use prometheus::{
    Encoder, GaugeVec, HistogramVec, IntCounter, IntCounterVec, IntGauge, TextEncoder, register_gauge_vec,
    register_histogram_vec, register_int_counter, register_int_counter_vec, register_int_gauge,
};

pub static RPC_REQUESTS: LazyLock<IntCounterVec> = LazyLock::new(|| {
    register_int_counter_vec!("pfo_rpc_requests_total", "rpc calls by method and result", &["method", "status"])
        .unwrap()
});

pub static RPC_LATENCY: LazyLock<HistogramVec> = LazyLock::new(|| {
    register_histogram_vec!(
        "pfo_rpc_latency_seconds",
        "rpc call latency",
        &["method"],
        vec![0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0]
    )
    .unwrap()
});

pub static HTTP_REQUESTS: LazyLock<IntCounterVec> = LazyLock::new(|| {
    register_int_counter_vec!("pfo_http_requests_total", "api requests by route and status", &["route", "status"])
        .unwrap()
});

pub static HTTP_LATENCY: LazyLock<HistogramVec> = LazyLock::new(|| {
    register_histogram_vec!(
        "pfo_http_latency_seconds",
        "api latency",
        &["route"],
        vec![0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0]
    )
    .unwrap()
});

pub static LATEST_SLOT: LazyLock<IntGauge> =
    LazyLock::new(|| register_int_gauge!("pfo_latest_slot", "latest confirmed slot seen").unwrap());

pub static BLOCKS_SAMPLED: LazyLock<IntCounter> =
    LazyLock::new(|| register_int_counter!("pfo_blocks_sampled_total", "blocks fetched and processed").unwrap());

pub static TX_SAMPLES: LazyLock<IntCounter> =
    LazyLock::new(|| register_int_counter!("pfo_tx_samples_total", "non-vote txs pushed into windows").unwrap());

pub static TX_SKIPPED: LazyLock<IntCounterVec> = LazyLock::new(|| {
    register_int_counter_vec!("pfo_txs_skipped_total", "txs not counted, by reason", &["reason"]).unwrap()
});

// only the global set goes here, per-set labels would blow up cardinality
pub static FEE: LazyLock<GaugeVec> = LazyLock::new(|| {
    register_gauge_vec!("pfo_fee_microlamports", "current window percentiles", &["source", "quantile"]).unwrap()
});

pub static TRACKED_SETS: LazyLock<IntGauge> =
    LazyLock::new(|| register_int_gauge!("pfo_tracked_sets", "account sets being tracked").unwrap());

pub fn set_fee(source: &str, s: &crate::stats::Summary) {
    FEE.with_label_values(&[source, "p50"]).set(s.p50 as f64);
    FEE.with_label_values(&[source, "p75"]).set(s.p75 as f64);
    FEE.with_label_values(&[source, "p90"]).set(s.p90 as f64);
    FEE.with_label_values(&[source, "max"]).set(s.max as f64);
}

pub fn render() -> String {
    let mut buf = vec![];
    TextEncoder::new().encode(&prometheus::gather(), &mut buf).unwrap();
    String::from_utf8(buf).unwrap()
}
