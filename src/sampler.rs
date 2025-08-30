use std::collections::HashMap;
use std::time::Duration;

use crate::compute_budget;
use crate::rpc::{Block, RpcClient};
use crate::sets::GLOBAL;
use crate::store::Store;

// ~4s worth of slots. free tier can't eat every block
const SAMPLE_EVERY: u64 = 10;
const POLL: Duration = Duration::from_secs(2);
const RECENT_FEES_EVERY: Duration = Duration::from_secs(10);

pub async fn run(rpc: RpcClient, store: Store) {
    tokio::spawn(poll_recent_fees(rpc.clone(), store.clone()));

    // TODO: slotSubscribe over ws instead of polling getSlot?
    // let (mut ws, _) = tokio_tungstenite::connect_async(&ws_url).await?;
    // ws.send(json!({"jsonrpc": "2.0", "id": 1, "method": "slotSubscribe"}).to_string().into()).await?;
    let mut last: Option<u64> = None;
    let mut tick = tokio::time::interval(POLL);
    loop {
        tick.tick().await;
        let tip = match rpc.get_slot().await {
            Ok(s) => s,
            Err(e) => {
                eprintln!("getSlot: {e}");
                continue;
            }
        };
        if let Some(l) = last {
            if tip < l + SAMPLE_EVERY {
                continue;
            }
        }
        // tip can be a skipped slot, walk back a couple
        for slot in (tip - 2..=tip).rev() {
            match rpc.get_block(slot).await {
                Ok(block) => {
                    if let Err(e) = process(&store, slot, &block).await {
                        eprintln!("redis: {e}");
                    }
                    last = Some(slot);
                    break;
                }
                Err(e) if e.is_skipped() => continue,
                Err(e) => {
                    eprintln!("getBlock {slot}: {e}");
                    break;
                }
            }
        }
    }
}

// one call per set every 10s. fine while there are a handful of sets
async fn poll_recent_fees(rpc: RpcClient, store: Store) {
    let mut tick = tokio::time::interval(RECENT_FEES_EVERY);
    loop {
        tick.tick().await;
        let mut sets = store.tracked_sets().await.unwrap_or_default();
        sets.insert(GLOBAL.to_string(), vec![]);
        for (id, accounts) in sets {
            match rpc.recent_fees(&accounts).await {
                Ok(fees) => {
                    if let Err(e) = store.push_recent_fees(&id, &fees).await {
                        eprintln!("redis: {e}");
                    }
                }
                Err(e) => eprintln!("getRecentPrioritizationFees {id}: {e}"),
            }
        }
    }
}

async fn process(store: &Store, slot: u64, block: &Block) -> redis::RedisResult<()> {
    let sets = store.tracked_sets().await?;
    let mut global = vec![];
    let mut per_set: HashMap<&str, Vec<u64>> = HashMap::new();
    for tx in &block.transactions {
        let Some(fee) = compute_budget::tx_fee(tx) else {
            continue;
        };
        global.push(fee.cu_price);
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
    println!("slot {} +{} samples, {} sets hit", slot, global.len(), per_set.len());
    Ok(())
}
