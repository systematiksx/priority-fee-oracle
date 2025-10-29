use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use reqwest::StatusCode;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::Mutex;
use tokio::time::{Instant, sleep, sleep_until};
use tracing::warn;

use crate::metrics;

const MAX_RETRIES: u32 = 4;

#[derive(Debug, thiserror::Error)]
pub enum RpcError {
    #[error("http: {0}")]
    Http(reqwest::Error),
    #[error("rpc {code}: {message}")]
    Rpc { code: i64, message: String },
}

// reqwest puts the full url in its errors, and the url has the api key in it
impl From<reqwest::Error> for RpcError {
    fn from(e: reqwest::Error) -> Self {
        RpcError::Http(e.without_url())
    }
}

impl RpcError {
    // -32007 slot skipped, -32009 missing in long-term storage
    pub fn is_skipped(&self) -> bool {
        matches!(self, RpcError::Rpc { code: -32007 | -32009, .. })
    }

    // "Block not available for slot", happens right at the confirmed tip
    pub fn is_not_available(&self) -> bool {
        matches!(self, RpcError::Rpc { code: -32004, .. })
    }
}

#[derive(Deserialize)]
struct Response<T> {
    result: Option<T>,
    error: Option<ErrorObj>,
}

#[derive(Deserialize)]
struct ErrorObj {
    code: i64,
    message: String,
}

#[derive(Clone)]
pub struct RpcClient {
    http: reqwest::Client,
    url: String,
    id: Arc<AtomicU64>,
    // shared across all tasks, the provider limit is per key not per task
    next_at: Arc<Mutex<Instant>>,
    min_gap: Duration,
}

impl RpcClient {
    pub fn new(url: &str, max_rps: u32) -> Self {
        Self {
            http: reqwest::Client::builder().timeout(Duration::from_secs(20)).build().unwrap(),
            url: url.to_string(),
            id: Arc::new(AtomicU64::new(1)),
            next_at: Arc::new(Mutex::new(Instant::now())),
            min_gap: Duration::from_millis(1000 / max_rps.max(1) as u64),
        }
    }

    async fn throttle(&self) {
        let mut next = self.next_at.lock().await;
        if *next > Instant::now() {
            sleep_until(*next).await;
        }
        *next = Instant::now() + self.min_gap;
    }

    pub async fn call<T: DeserializeOwned>(&self, method: &str, params: Value) -> Result<T, RpcError> {
        let id = self.id.fetch_add(1, Ordering::Relaxed);
        let body = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        let mut attempt = 0;
        loop {
            self.throttle().await;
            let timer = metrics::RPC_LATENCY.with_label_values(&[method]).start_timer();
            let resp = self.http.post(&self.url).json(&body).send().await;
            timer.observe_duration();
            let resp = match resp {
                Ok(r) => r,
                Err(e) => {
                    metrics::RPC_REQUESTS.with_label_values(&[method, "http_error"]).inc();
                    return Err(e.into());
                }
            };
            let status = resp.status();
            metrics::RPC_REQUESTS.with_label_values(&[method, status.as_str()]).inc();
            if (status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error()) && attempt < MAX_RETRIES {
                attempt += 1;
                let backoff = Duration::from_millis(250 * 2u64.pow(attempt));
                warn!("{method}: {status}, retry in {backoff:?}");
                sleep(backoff).await;
                continue;
            }
            let res: Response<T> = resp.error_for_status()?.json().await?;
            if let Some(e) = res.error {
                metrics::RPC_REQUESTS.with_label_values(&[method, "rpc_error"]).inc();
                return Err(RpcError::Rpc { code: e.code, message: e.message });
            }
            return res.result.ok_or(RpcError::Rpc { code: 0, message: "null result".into() });
        }
    }

    pub async fn get_slot(&self) -> Result<u64, RpcError> {
        self.call("getSlot", json!([{"commitment": "confirmed"}])).await
    }

    pub async fn recent_fees(&self, accounts: &[String]) -> Result<Vec<PrioFee>, RpcError> {
        self.call("getRecentPrioritizationFees", json!([accounts])).await
    }

    // a tx newer than max_version makes the node fail the whole block (-32015)
    pub async fn get_block(&self, slot: u64, max_version: u8) -> Result<Block, RpcError> {
        let cfg = json!({
            "encoding": "json",
            "transactionDetails": "full",
            "rewards": false,
            "commitment": "confirmed",
            "maxSupportedTransactionVersion": max_version,
        });
        self.call("getBlock", json!([slot, cfg])).await
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrioFee {
    pub slot: u64,
    pub prioritization_fee: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub transactions: Vec<BlockTx>,
}

#[derive(Debug, Deserialize)]
pub struct BlockTx {
    pub transaction: Tx,
    pub meta: Option<Meta>,
    #[serde(default)]
    pub version: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct Tx {
    pub message: Message,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub header: Header,
    pub account_keys: Vec<String>,
    pub instructions: Vec<Instruction>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub num_required_signatures: usize,
    pub num_readonly_signed_accounts: usize,
    pub num_readonly_unsigned_accounts: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Instruction {
    pub program_id_index: usize,
    pub data: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Meta {
    pub loaded_addresses: Option<LoadedAddresses>,
}

#[derive(Debug, Default, Deserialize)]
pub struct LoadedAddresses {
    pub writable: Vec<String>,
}

impl BlockTx {
    // legacy and v0 are the only message layouts handled here
    pub fn known_version(&self) -> bool {
        match &self.version {
            None => true,
            Some(Value::String(s)) => s == "legacy",
            Some(v) => v.as_u64() == Some(0),
        }
    }

    // static keys: [signed writable | signed ro | unsigned writable | unsigned ro], then
    // v0 lookup table addresses (writable ones first)
    pub fn writable_keys(&self) -> Vec<&str> {
        let msg = &self.transaction.message;
        let h = &msg.header;
        let n = msg.account_keys.len();
        let mut out: Vec<&str> = msg
            .account_keys
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                if *i < h.num_required_signatures {
                    *i < h.num_required_signatures - h.num_readonly_signed_accounts
                } else {
                    *i < n - h.num_readonly_unsigned_accounts
                }
            })
            .map(|(_, k)| k.as_str())
            .collect();
        if let Some(la) = self.meta.as_ref().and_then(|m| m.loaded_addresses.as_ref()) {
            out.extend(la.writable.iter().map(|k| k.as_str()));
        }
        out
    }
}
