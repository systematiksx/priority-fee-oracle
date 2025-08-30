mod api;
mod compute_budget;
mod rpc;
mod sampler;
mod sets;
mod stats;
mod store;

use rpc::RpcClient;
use store::Store;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let url = std::env::var("RPC_URL").unwrap_or("https://api.mainnet-beta.solana.com".to_string());
    let rpc = RpcClient::new(&url);
    let redis_url = std::env::var("REDIS_URL").unwrap_or("redis://127.0.0.1:6379".to_string());
    let store = Store::connect(&redis_url).await?;

    let v: Vec<u64> = rpc.recent_fees(&[]).await?.iter().map(|f| f.prioritization_fee).collect();
    dbg!(stats::summarize(v));

    tokio::spawn(sampler::run(rpc, store.clone()));

    let app = api::router(api::AppState { store });
    let listener = tokio::net::TcpListener::bind("0.0.0.0:8080").await?;
    println!("listening on :8080");
    axum::serve(listener, app).await?;
    Ok(())
}
