mod api;
mod collector;
mod compute_budget;
mod config;
mod metrics;
mod oracle;
mod rpc;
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

    tokio::spawn(collector::run(cfg.clone(), rpc.clone(), store.clone()));

    // TODO: grpc server for proto/fee_oracle.proto. needs tonic + prost + build.rs codegen,
    // skipping until somebody actually asks for it. REST covers everything for now

    let app = api::router(oracle::Oracle { store, rpc });
    let listener = tokio::net::TcpListener::bind(&cfg.listen_addr).await?;
    println!("listening on {}", cfg.listen_addr);
    axum::serve(listener, app).await?;
    Ok(())
}
