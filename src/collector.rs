use std::collections::HashMap;

use crate::compute_budget;
use crate::config::Config;
use crate::metrics;
use crate::rpc::{Block, RpcClient};
use crate::sets::GLOBAL;
use crate::stats;
use crate::store::Store;
use tracing::{debug, info, warn};

pub async fn run(cfg: Config, rpc: RpcClient, store: Store) {
    tokio::spawn(poll_recent_fees(cfg.clone(), rpc.clone(), store.clone()));

    // TODO: slotSubscribe over ws instead of polling getSlot?
    // let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url).await?;
    // ws.send(json!({"jsonrpc": "2.0", "id": 1, "method": "slotSubscribe"}).to_string().into()).await?;
    let mut last: Option<u64> = None;
    let mut tick = tokio::time::interval(cfg.poll_interval);
    loop {
        tick.tick().await;
        let tip = match rpc.get_slot().await {
            Ok(s) => {
                metrics::LATEST_SLOT.set(s as i64);
                if let Err(e) = store.set_tip(s).await {
                    warn!("redis: {e}");
                }
                s
            }
            Err(e) => {
                warn!("getSlot: {e}");
                continue;
            }
        };
        if let Some(l) = last {
            // free tier can't eat every block
            if tip < l + cfg.sample_every {
                continue;
            }
        }
        // tip can be skipped, or confirmed but not servable yet (-32004). walk back a few
        for slot in (tip.saturating_sub(4)..=tip).rev() {
            match rpc.get_block(slot, cfg.rpc_max_tx_version).await {
                Ok(block) => {
                    if let Err(e) = process(&store, slot, &block, cfg.include_zero_fees).await {
                        warn!("redis: {e}");
                    }
                    last = Some(slot);
                    break;
                }
                Err(e) if e.is_skipped() => continue,
                Err(e) if e.is_not_available() => {
                    debug!("getBlock {slot}: not available yet");
                    continue;
                }
                Err(e) => {
                    warn!("getBlock {slot}: {e}");
                    break;
                }
            }
        }
    }
}

// one call per set per tick. fine while there are a handful of sets
// TODO: cap the number of tracked sets, anyone can register a few thousand and each one costs
// an rpc call every tick
async fn poll_recent_fees(cfg: Config, rpc: RpcClient, store: Store) {
    let mut tick = tokio::time::interval(cfg.recent_fees_interval);
    loop {
        tick.tick().await;
        match store.gc_sets(cfg.set_idle_secs).await {
            Ok(0) => {}
            Ok(n) => info!("dropped {n} idle sets"),
            Err(e) => warn!("gc: {e}"),
        }
        let mut sets = store.tracked_sets().await.unwrap_or_default();
        metrics::TRACKED_SETS.set(sets.len() as i64);
        sets.insert(GLOBAL.to_string(), vec![]);
        for (id, accounts) in sets {
            match rpc.recent_fees(&accounts).await {
                Ok(fees) => {
                    if let Err(e) = store.push_recent_fees(&id, &fees).await {
                        warn!("redis: {e}");
                    }
                    if id == GLOBAL {
                        if let Ok(Some(s)) = store.recent_fees(GLOBAL).await.as_deref().map(stats::summarize_samples) {
                            metrics::set_fee("recent_fees", &s);
                        }
                    }
                }
                Err(e) => warn!("getRecentPrioritizationFees {id}: {e}"),
            }
        }
    }
}

async fn process(store: &Store, slot: u64, block: &Block, include_zero: bool) -> redis::RedisResult<()> {
    let sets = store.tracked_sets().await?;
    let mut global = vec![];
    let mut per_set: HashMap<&str, Vec<u64>> = HashMap::new();
    let mut paid = 0;
    for tx in &block.transactions {
        if !tx.known_version() {
            metrics::TX_SKIPPED.with_label_values(&["version"]).inc();
            continue;
        }
        let Some(fee) = compute_budget::tx_fee(tx) else {
            metrics::TX_SKIPPED.with_label_values(&["vote"]).inc();
            continue;
        };
        // ~40% of non-vote txs set no price at all (they tip jito instead). counting them drags
        // p50 to 0 which is a useless recommendation
        if fee.cu_price == 0 && !include_zero {
            metrics::TX_SKIPPED.with_label_values(&["zero_price"]).inc();
            continue;
        }
        global.push(fee.cu_price);
        paid += fee.priority_lamports();
        if sets.is_empty() {
            continue;
        }
        let writable = tx.writable_keys();
        for (id, accounts) in &sets {
            if accounts.iter().any(|a| writable.contains(&a.as_str())) {
                per_set.entry(id.as_str()).or_default().push(fee.cu_price);
            }
        }
    }
    store.push_samples(GLOBAL, slot, &global).await?;
    for (id, prices) in &per_set {
        store.push_samples(id, slot, prices).await?;
    }
    metrics::BLOCKS_SAMPLED.inc();
    metrics::TX_SAMPLES.inc_by(global.len() as u64);
    if let Some(s) = stats::summarize_samples(&store.samples(GLOBAL).await?) {
        metrics::set_fee("blocks", &s);
    }
    info!(
        slot,
        samples = global.len(),
        sets_hit = per_set.len(),
        "block sampled, {:.4} SOL in prio fees",
        paid as f64 / 1e9
    );
    debug!(?per_set);
    Ok(())
}
