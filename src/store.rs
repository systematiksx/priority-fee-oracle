use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use redis::aio::ConnectionManager;
use redis::AsyncCommands;

// ~1 min of slots
const WINDOW_SLOTS: u64 = 150;
const KEY_TTL_SECS: i64 = 3600;

#[derive(Clone)]
pub struct Store {
    conn: ConnectionManager,
}

impl Store {
    pub async fn connect(url: &str) -> redis::RedisResult<Self> {
        let client = redis::Client::open(url)?;
        let conn = ConnectionManager::new(client).await?;
        Ok(Self { conn })
    }

    // zset per account set, score = slot so the window can be cut by slot range.
    // member has to be unique per tx or same prices collapse into one entry
    pub async fn push_samples(&self, set: &str, slot: u64, prices: &[u64]) -> redis::RedisResult<()> {
        let mut conn = self.conn.clone();
        let key = format!("pfo:tx:{set}");
        let items: Vec<(u64, String)> = prices.iter().enumerate().map(|(i, p)| (slot, format!("{slot}:{i}:{p}"))).collect();
        redis::pipe()
            .zadd_multiple(&key, &items)
            .ignore()
            .zrembyscore(&key, 0, slot.saturating_sub(WINDOW_SLOTS) as i64)
            .ignore()
            .expire(&key, KEY_TTL_SECS)
            .ignore()
            .query_async(&mut conn)
            .await
    }

    pub async fn samples(&self, set: &str) -> redis::RedisResult<Vec<u64>> {
        let mut conn = self.conn.clone();
        let members: Vec<String> = conn.zrange(format!("pfo:tx:{set}"), 0, -1).await?;
        Ok(members.iter().filter_map(|m| m.rsplit(':').next()?.parse().ok()).collect())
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
