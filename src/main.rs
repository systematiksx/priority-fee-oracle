use std::collections::HashMap;

use serde_json::{json, Value};

mod compute_budget;

use compute_budget::Ix;

const VOTE_PROGRAM: &str = "Vote111111111111111111111111111111111111111";
const DEFAULT_IX_CU: u32 = 200_000;
const MAX_CU: u32 = 1_400_000;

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

// (cu price, cu limit) or None for vote txs
fn tx_fee(tx: &Value) -> Option<(u64, u32)> {
    let msg = &tx["transaction"]["message"];
    let keys = msg["accountKeys"].as_array()?;
    let mut price = 0;
    let mut limit = None;
    let mut other_ixs = 0;
    for ix in msg["instructions"].as_array()? {
        let program = keys[ix["programIdIndex"].as_u64()? as usize].as_str()?;
        if program == VOTE_PROGRAM {
            return None;
        }
        if program != compute_budget::PROGRAM_ID {
            other_ixs += 1;
            continue;
        }
        match compute_budget::decode(ix["data"].as_str()?) {
            Some(Ix::SetComputeUnitPrice(p)) => price = p,
            Some(Ix::SetComputeUnitLimit(l)) => limit = Some(l),
            _ => {}
        }
    }
    // no explicit limit -> runtime gives 200k per ix
    let limit = limit.unwrap_or((other_ixs * DEFAULT_IX_CU).min(MAX_CU));
    Some((price, limit))
}

// static keys: [signed writable | signed ro | unsigned writable | unsigned ro], then
// v0 lookup table addresses (writable ones first, those come in meta.loadedAddresses)
fn writable_keys(tx: &Value) -> Vec<String> {
    let msg = &tx["transaction"]["message"];
    let h = &msg["header"];
    let n_sig = h["numRequiredSignatures"].as_u64().unwrap_or(0) as usize;
    let ro_signed = h["numReadonlySignedAccounts"].as_u64().unwrap_or(0) as usize;
    let ro_unsigned = h["numReadonlyUnsignedAccounts"].as_u64().unwrap_or(0) as usize;
    let keys = msg["accountKeys"].as_array().unwrap();

    let mut out = vec![];
    for (i, k) in keys.iter().enumerate() {
        let writable = if i < n_sig { i < n_sig - ro_signed } else { i < keys.len() - ro_unsigned };
        if writable {
            out.push(k.as_str().unwrap().to_string());
        }
    }
    if let Some(loaded) = tx["meta"]["loadedAddresses"]["writable"].as_array() {
        out.extend(loaded.iter().filter_map(|k| k.as_str()).map(String::from));
    }
    out
}

fn pct(v: &[u64], p: f64) -> u64 {
    v[(v.len() as f64 * p) as usize]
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
    println!("recent fees p50={} p75={} p90={} max={}", pct(&v, 0.5), pct(&v, 0.75), pct(&v, 0.9), v.last().unwrap());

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

    let mut prices = vec![];
    let mut votes = 0;
    let mut per_account: HashMap<String, Vec<u64>> = HashMap::new();
    for tx in txs {
        match tx_fee(tx) {
            Some((price, _limit)) => {
                prices.push(price);
                for k in writable_keys(tx) {
                    per_account.entry(k).or_default().push(price);
                }
            }
            None => votes += 1,
        }
    }
    prices.sort();
    println!("slot {} txs {} votes {}", slot, txs.len(), votes);
    println!("block p50={} p75={} p90={} max={}", pct(&prices, 0.5), pct(&prices, 0.75), pct(&prices, 0.9), prices.last().unwrap());

    // hottest writable accounts in this block
    let mut hot: Vec<_> = per_account.into_iter().collect();
    hot.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    for (k, mut v) in hot.into_iter().take(10) {
        v.sort();
        println!("  {:44} txs={:4} p75={}", k, v.len(), pct(&v, 0.75));
    }

    Ok(())
}
