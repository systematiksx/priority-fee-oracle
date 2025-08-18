use serde_json::{json, Value};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let url = std::env::var("RPC_URL").unwrap_or("https://api.mainnet-beta.solana.com".to_string());
    let client = reqwest::Client::new();

    let res: Value = client
        .post(&url)
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "getRecentPrioritizationFees", "params": []}))
        .send()
        .await?
        .json()
        .await?;

    let fees = res["result"].as_array().unwrap();
    for f in fees {
        println!("{} {}", f["slot"], f["prioritizationFee"]);
    }
    Ok(())
}
