use redis::aio::ConnectionManager;
use redis::AsyncCommands;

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

    // zset per account set, score = slot so the window can be cut by slot range
    pub async fn push_samples(&self, set: &str, slot: u64, prices: &[u64]) -> redis::RedisResult<()> {
        let mut conn = self.conn.clone();
        let items: Vec<(u64, u64)> = prices.iter().map(|p| (slot, *p)).collect();
        conn.zadd_multiple(format!("pfo:tx:{set}"), &items).await
    }

    pub async fn samples(&self, set: &str) -> redis::RedisResult<Vec<u64>> {
        let mut conn = self.conn.clone();
        conn.zrange(format!("pfo:tx:{set}"), 0, -1).await
    }
}
