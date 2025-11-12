use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Config {
    pub rpc_url: String,
    pub rpc_max_rps: u32,
    pub rpc_max_tx_version: u8,
    pub redis_url: String,
    pub listen_addr: String,
    pub window_slots: u64,
    pub sample_every: u64,
    pub poll_interval: Duration,
    pub recent_fees_interval: Duration,
    pub include_zero_fees: bool,
    pub set_idle_secs: u64,
    pub min_samples: usize,
}

// provider keys live in the query string (?api-key=...), never log that part
pub fn redact(url: &str) -> String {
    match url.split_once('?') {
        Some((base, _)) => format!("{base}?***"),
        None => url.to_string(),
    }
}

fn env_or<T: std::str::FromStr>(key: &str, default: T) -> T {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            rpc_url: env_or("RPC_URL", "https://api.mainnet-beta.solana.com".to_string()),
            rpc_max_rps: env_or("RPC_MAX_RPS", 4),
            rpc_max_tx_version: env_or("RPC_MAX_TX_VERSION", 0),
            redis_url: env_or("REDIS_URL", "redis://127.0.0.1:6379".to_string()),
            listen_addr: env_or("LISTEN_ADDR", "0.0.0.0:8080".to_string()),
            // getBlock is what eats the rpc credits. every 20th slot over a 300 slot window is
            // still ~15 blocks per estimate
            window_slots: env_or("WINDOW_SLOTS", 300),
            sample_every: env_or("SAMPLE_EVERY_SLOTS", 20),
            poll_interval: Duration::from_millis(env_or("POLL_MS", 2000)),
            recent_fees_interval: Duration::from_millis(env_or("RECENT_FEES_MS", 10_000)),
            include_zero_fees: env_or("INCLUDE_ZERO_FEES", false),
            set_idle_secs: env_or("SET_IDLE_SECS", 3600),
            min_samples: env_or("MIN_SAMPLES", 10),
        }
    }
}
