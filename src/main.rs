use std::collections::HashMap;

mod compute_budget;
mod rpc;

use rpc::RpcClient;

fn pct(v: &[u64], p: f64) -> u64 {
    v[(v.len() as f64 * p) as usize]
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let url = std::env::var("RPC_URL").unwrap_or("https://api.mainnet-beta.solana.com".to_string());
    let rpc = RpcClient::new(&url);

    let mut v: Vec<u64> = rpc.recent_fees(&[]).await?.iter().map(|f| f.prioritization_fee).collect();
    v.sort();
    dbg!(v.len());
    println!("recent fees p50={} p75={} p90={} max={}", pct(&v, 0.5), pct(&v, 0.75), pct(&v, 0.9), v.last().unwrap());

    let slot = rpc.get_slot().await?;
    let block = rpc.get_block(slot).await?;

    let mut prices = vec![];
    let mut votes = 0;
    let mut per_account: HashMap<&str, Vec<u64>> = HashMap::new();
    for tx in &block.transactions {
        let Some(fee) = compute_budget::tx_fee(tx) else {
            votes += 1;
            continue;
        };
        prices.push(fee.cu_price);
        for k in tx.writable_keys() {
            per_account.entry(k).or_default().push(fee.cu_price);
        }
    }
    prices.sort();
    println!("slot {} txs {} votes {}", slot, block.transactions.len(), votes);
    println!("block p50={} p75={} p90={} max={}", pct(&prices, 0.5), pct(&prices, 0.75), pct(&prices, 0.9), prices.last().unwrap());

    let mut hot: Vec<_> = per_account.into_iter().collect();
    hot.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    for (k, mut v) in hot.into_iter().take(10) {
        v.sort();
        println!("  {:44} txs={:4} p75={}", k, v.len(), pct(&v, 0.75));
    }
    Ok(())
}
