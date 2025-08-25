use std::time::Duration;

use crate::compute_budget;
use crate::rpc::{Block, RpcClient};
use crate::store::Store;

// ~4s worth of slots. free tier can't eat every block
const SAMPLE_EVERY: u64 = 10;
const POLL: Duration = Duration::from_secs(2);

pub fn pct(v: &[u64], p: f64) -> u64 {
    v[(v.len() as f64 * p) as usize]
}

pub async fn run(rpc: RpcClient, store: Store) {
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

async fn process(store: &Store, slot: u64, block: &Block) -> redis::RedisResult<()> {
    let prices: Vec<u64> = block.transactions.iter().filter_map(compute_budget::tx_fee).map(|f| f.cu_price).collect();
    if prices.is_empty() {
        return Ok(());
    }
    store.push_samples("global", slot, &prices).await?;

    let mut window = store.samples("global").await?;
    window.sort();
    println!(
        "slot {} txs {} window {} p50={} p75={} p90={} max={}",
        slot,
        prices.len(),
        window.len(),
        pct(&window, 0.5),
        pct(&window, 0.75),
        pct(&window, 0.9),
        window.last().unwrap()
    );
    Ok(())
}
