mod compute_budget;
mod rpc;
mod sampler;

use rpc::RpcClient;
use sampler::pct;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let url = std::env::var("RPC_URL").unwrap_or("https://api.mainnet-beta.solana.com".to_string());
    let rpc = RpcClient::new(&url);

    let mut v: Vec<u64> = rpc.recent_fees(&[]).await?.iter().map(|f| f.prioritization_fee).collect();
    v.sort();
    dbg!(v.len());
    println!("recent fees p50={} p75={} p90={} max={}", pct(&v, 0.5), pct(&v, 0.75), pct(&v, 0.9), v.last().unwrap());

    sampler::run(rpc).await;
    Ok(())
}
