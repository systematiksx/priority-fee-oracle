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
pub struct FeeEstimate {
    pub set_id: String,
    pub accounts: Vec<String>,
    pub unit: &'static str,
    pub source: &'static str,
    #[serde(flatten)]
    pub fees: Summary,
    pub recent_fees: Option<Summary>,
}

#[derive(Clone)]
pub struct Oracle {
    pub store: Store,
    pub rpc: RpcClient,
}

impl Oracle {
    pub async fn estimate(&self, raw_accounts: &str) -> Result<FeeEstimate, OracleError> {
        let accounts = sets::parse_accounts(raw_accounts).map_err(OracleError::BadRequest)?;
        let set_id = sets::set_id(&accounts);
        if set_id != sets::GLOBAL {
            self.store.register_set(&set_id, &accounts).await?;
        }

        let tx = stats::summarize(self.store.samples(&set_id).await?);
        let mut recent = stats::summarize(self.store.recent_fees(&set_id).await?);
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
        Ok(FeeEstimate { set_id, accounts, unit: "microlamports_per_cu", source, fees, recent_fees: recent })
    }
}
