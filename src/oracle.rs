// the actual "what fee should i set" logic, kept out of the http layer so the
// grpc side (whenever it happens) can call the same thing

use serde::Serialize;

use crate::rpc::{RpcClient, RpcError};
use crate::sets;
use crate::stats::{self, Summary};
use crate::store::Store;

#[derive(Debug, thiserror::Error)]
pub enum OracleError {
    #[error("{0}")]
    BadRequest(String),
    #[error("no samples yet")]
    NoData,
    #[error("redis: {0}")]
    Redis(#[from] redis::RedisError),
    #[error("rpc: {0}")]
    Rpc(#[from] RpcError),
}

#[derive(Debug, Serialize)]
pub struct Window {
    pub tip_slot: u64,
    pub from_slot: u64,
    // distinct sampled blocks that had at least one matching tx
    pub blocks: usize,
}

#[derive(Debug, Serialize)]
pub struct FeeEstimate {
    pub set_id: String,
    pub accounts: Vec<String>,
    pub unit: &'static str,
    pub source: &'static str,
    #[serde(flatten)]
    pub fees: Summary,
    pub recent_fees: Option<Summary>,
    pub window: Window,
}

#[derive(Clone)]
pub struct Oracle {
    pub store: Store,
    pub rpc: RpcClient,
    pub window_slots: u64,
    pub min_samples: usize,
}

impl Oracle {
    pub async fn estimate(&self, raw_accounts: &str) -> Result<FeeEstimate, OracleError> {
        let accounts = sets::parse_accounts(raw_accounts).map_err(OracleError::BadRequest)?;
        let set_id = sets::set_id(&accounts);
        if set_id != sets::GLOBAL {
            self.store.register_set(&set_id, &accounts).await?;
        }

        let samples = self.store.samples(&set_id).await?;
        // 2 txs that happened to touch the pool is not a recommendation
        let tx = stats::summarize_samples(&samples).filter(|s| s.samples >= self.min_samples);
        let mut recent = stats::summarize_samples(&self.store.recent_fees(&set_id).await?);
        if tx.is_none() && recent.is_none() {
            // first time we see this set, the collector hasn't picked it up yet
            let fees = self.rpc.recent_fees(&accounts).await?;
            self.store.push_recent_fees(&set_id, &fees).await?;
            recent = stats::summarize(fees.iter().map(|f| f.prioritization_fee).collect());
        }

        // recent fees are per-slot minimums, only use them if there's nothing better
        let (source, fees) = match (tx, recent) {
            (Some(t), _) => ("blocks", t),
            (None, Some(r)) => ("recent_fees", r),
            (None, None) => return Err(OracleError::NoData),
        };
        let tip_slot = self.store.tip().await?.unwrap_or(0);
        let mut slots: Vec<u64> = samples.iter().map(|(s, _)| *s).collect();
        slots.dedup();
        let window = Window { tip_slot, from_slot: tip_slot.saturating_sub(self.window_slots), blocks: slots.len() };
        Ok(FeeEstimate { set_id, accounts, unit: "microlamports_per_cu", source, fees, recent_fees: recent, window })
    }
}
