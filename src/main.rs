mod api;
mod compute_budget;
mod config;
mod rpc;
mod sampler;
mod sets;
mod stats;
mod store;

use config::Config;
use rpc::RpcClient;
use store::Store;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let cfg = Config::from_env();
    println!("{cfg:#?}");
    let rpc = RpcClient::new(&cfg.rpc_url, cfg.rpc_max_rps);
    let store = Store::connect(&cfg.redis_url, cfg.window_slots).await?;

    let v: Vec<u64> = rpc.recent_fees(&[]).await?.iter().map(|f| f.prioritization_fee).collect();
    dbg!(stats::summarize(v));

    tokio::spawn(sampler::run(cfg.clone(), rpc, store.clone()));

    let app = api::router(api::AppState { store });
    let listener = tokio::net::TcpListener::bind(&cfg.listen_addr).await?;
    println!("listening on {}", cfg.listen_addr);
    axum::serve(listener, app).await?;
    Ok(())
}
