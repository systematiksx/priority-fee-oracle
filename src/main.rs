use serde_json::{json, Value};

mod compute_budget;

async fn rpc(client: &reqwest::Client, url: &str, method: &str, params: Value) -> anyhow::Result<Value> {
    let res: Value = client
        .post(url)
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
        .send()
        .await?
        .json()
        .await?;
    if let Some(err) = res.get("error") {
        anyhow::bail!("rpc error: {err}");
    }
    Ok(res["result"].clone())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    let url = std::env::var("RPC_URL").unwrap_or("https://api.mainnet-beta.solana.com".to_string());
    let client = reqwest::Client::new();

    let fees = rpc(&client, &url, "getRecentPrioritizationFees", json!([])).await?;
    let mut v: Vec<u64> = fees.as_array().unwrap().iter().map(|f| f["prioritizationFee"].as_u64().unwrap()).collect();
    v.sort();
    dbg!(v.len());

    for p in [0.5, 0.75, 0.9] {
        println!("p{} = {}", (p * 100.0) as u32, v[(v.len() as f64 * p) as usize]);
    }
    println!("max = {}", v.last().unwrap());

    // the min fee per slot is basically always 0, need actual txs
    let slot = rpc(&client, &url, "getSlot", json!([{"commitment": "confirmed"}])).await?.as_u64().unwrap();
    let block = rpc(
        &client,
        &url,
        "getBlock",
        json!([slot, {"encoding": "json", "transactionDetails": "full", "rewards": false, "commitment": "confirmed", "maxSupportedTransactionVersion": 0}]),
    )
    .await?;
    let txs = block["transactions"].as_array().unwrap();
    println!("slot {} txs {}", slot, txs.len());

    let mut with_price = 0;
    for tx in txs {
        let msg = &tx["transaction"]["message"];
        let keys = msg["accountKeys"].as_array().unwrap();
        for ix in msg["instructions"].as_array().unwrap() {
            let program = keys[ix["programIdIndex"].as_u64().unwrap() as usize].as_str().unwrap();
            if program != compute_budget::PROGRAM_ID {
                continue;
            }
            if let Some(compute_budget::Ix::SetComputeUnitPrice(p)) = compute_budget::decode(ix["data"].as_str().unwrap()) {
                println!("  {} uL/cu", p);
                with_price += 1;
            }
        }
    }
    println!("{}/{} txs set a cu price", with_price, txs.len());

    Ok(())
}
