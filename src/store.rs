use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use redis::AsyncCommands;
use redis::aio::ConnectionManager;

use crate::rpc::PrioFee;

const KEY_TTL_SECS: i64 = 3600;

#[derive(Clone)]
pub struct Store {
    conn: ConnectionManager,
    window_slots: u64,
}

impl Store {
    pub async fn connect(url: &str, window_slots: u64) -> redis::RedisResult<Self> {
        let client = redis::Client::open(url)?;
        let conn = ConnectionManager::new(client).await?;
        Ok(Self { conn, window_slots })
    }

    // zset per account set, score = slot so the window can be cut by slot range.
    // member has to be unique per tx or same prices collapse into one entry
    pub async fn push_samples(&self, set: &str, slot: u64, prices: &[u64]) -> redis::RedisResult<()> {
        let items: Vec<(u64, String)> =
            prices.iter().enumerate().map(|(i, p)| (slot, format!("{slot}:{i}:{p}"))).collect();
        self.push(&format!("pfo:tx:{set}"), slot, &items).await
    }

    // getRecentPrioritizationFees gives one (min) fee per slot, so slot:fee is unique enough
    pub async fn push_recent_fees(&self, set: &str, fees: &[PrioFee]) -> redis::RedisResult<()> {
        let Some(tip) = fees.iter().map(|f| f.slot).max() else {
            return Ok(());
        };
        let items: Vec<(u64, String)> =
            fees.iter().map(|f| (f.slot, format!("{}:{}", f.slot, f.prioritization_fee))).collect();
        self.push(&format!("pfo:rpf:{set}"), tip, &items).await
    }

    async fn push(&self, key: &str, tip: u64, items: &[(u64, String)]) -> redis::RedisResult<()> {
        let mut conn = self.conn.clone();
        redis::pipe()
            .zadd_multiple(key, items)
            .ignore()
            .zrembyscore(key, 0, tip.saturating_sub(self.window_slots) as i64)
            .ignore()
            .expire(key, KEY_TTL_SECS)
            .ignore()
            .query_async(&mut conn)
            .await
    }

    pub async fn set_tip(&self, slot: u64) -> redis::RedisResult<()> {
        let mut conn = self.conn.clone();
        conn.set("pfo:tip", slot).await
    }

    pub async fn tip(&self) -> redis::RedisResult<Option<u64>> {
        let mut conn = self.conn.clone();
        conn.get("pfo:tip").await
    }

    // (slot, micro-lamports per CU)
    pub async fn samples(&self, set: &str) -> redis::RedisResult<Vec<(u64, u64)>> {
        self.values(&format!("pfo:tx:{set}")).await
    }

    pub async fn recent_fees(&self, set: &str) -> redis::RedisResult<Vec<(u64, u64)>> {
        self.values(&format!("pfo:rpf:{set}")).await
    }

    // keys only get trimmed when something is pushed, so a set that stopped getting hits would
    // keep serving its old samples. cut by the current tip on read
    async fn values(&self, key: &str) -> redis::RedisResult<Vec<(u64, u64)>> {
        let from = self.tip().await?.unwrap_or(0).saturating_sub(self.window_slots);
        let mut conn = self.conn.clone();
        let members: Vec<String> = conn.zrangebyscore(key, from, "+inf").await?;
        Ok(members
            .iter()
            .filter_map(|m| {
                let (slot, rest) = m.split_once(':')?;
                Some((slot.parse().ok()?, rest.rsplit(':').next()?.parse().ok()?))
            })
            .collect())
    }

    pub async fn register_set(&self, id: &str, accounts: &[String]) -> redis::RedisResult<()> {
        let mut conn = self.conn.clone();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        redis::pipe()
            .hset("pfo:sets", id, accounts.join(","))
            .ignore()
            .zadd("pfo:sets:seen", id, now)
            .ignore()
            .query_async(&mut conn)
            .await
    }

    pub async fn tracked_sets(&self) -> redis::RedisResult<HashMap<String, Vec<String>>> {
        let mut conn = self.conn.clone();
        let raw: HashMap<String, String> = conn.hgetall("pfo:sets").await?;
        Ok(raw.into_iter().map(|(id, a)| (id, a.split(',').map(String::from).collect())).collect())
    }
}
