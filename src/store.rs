use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use redis::AsyncCommands;
use redis::aio::ConnectionManager;

use crate::rpc::PrioFee;
use crate::stats::Summary;

const KEY_TTL_SECS: i64 = 3600;

// nearest rank, same as stats::percentile. returns p50 p75 p90 max n blocks
const SUMMARY_LUA: &str = r#"
local members = redis.call('ZRANGEBYSCORE', KEYS[1], ARGV[1], '+inf')
local n = #members
if n == 0 then return {} end
local v, slots, blocks = {}, {}, 0
for i, m in ipairs(members) do
  local slot = string.match(m, '^(%d+):')
  if not slots[slot] then slots[slot] = true; blocks = blocks + 1 end
  v[i] = tonumber(string.match(m, '(%d+)$'))
end
table.sort(v)
local function pct(q)
  local rank = math.ceil(n * q / 100)
  if rank < 1 then rank = 1 end
  return v[rank]
end
return {pct(50), pct(75), pct(90), v[n], n, blocks}
"#;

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

    // does the sort inside redis so we don't ship the whole window over the wire on every request
    pub async fn summary(&self, set: &str) -> redis::RedisResult<Option<(Summary, usize)>> {
        let from = self.tip().await?.unwrap_or(0).saturating_sub(self.window_slots);
        let mut conn = self.conn.clone();
        let r: Vec<u64> =
            redis::Script::new(SUMMARY_LUA).key(format!("pfo:tx:{set}")).arg(from).invoke_async(&mut conn).await?;
        if r.len() < 6 {
            return Ok(None);
        }
        Ok(Some((Summary { p50: r[0], p75: r[1], p90: r[2], max: r[3], samples: r[4] as usize }, r[5] as usize)))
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
