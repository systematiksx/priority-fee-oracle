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
use tracing::info;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")))
        .init();
    let cfg = Config::from_env();
    info!(
        rpc = %config::redact(&cfg.rpc_url),
        redis = %cfg.redis_url,
        window_slots = cfg.window_slots,
        sample_every = cfg.sample_every,
        "starting"
    );
    let rpc = RpcClient::new(&cfg.rpc_url, cfg.rpc_max_rps);
    let store = Store::connect(&cfg.redis_url, cfg.window_slots).await?;

    tokio::spawn(collector::run(cfg.clone(), rpc.clone(), store.clone()));

    // TODO: grpc server for proto/fee_oracle.proto. needs tonic + prost + build.rs codegen,
    // skipping until somebody actually asks for it. REST covers everything for now

    let app = api::router(oracle::Oracle { store, rpc, window_slots: cfg.window_slots, min_samples: cfg.min_samples });
    let listener = tokio::net::TcpListener::bind(&cfg.listen_addr).await?;
    info!("listening on {}", cfg.listen_addr);
    axum::serve(listener, app).await?;
    Ok(())
}
