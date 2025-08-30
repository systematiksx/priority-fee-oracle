// an "account set" = the writable accounts a client cares about. txs that write-lock any of
// them compete for the same locks, so they get their own fee window.

pub const GLOBAL: &str = "global";
const MAX_ACCOUNTS: usize = 16;

pub fn parse_accounts(raw: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = raw.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
    out.sort();
    out.dedup();
    if out.len() > MAX_ACCOUNTS {
        return Err(format!("max {MAX_ACCOUNTS} accounts"));
    }
    for a in &out {
        match bs58::decode(a).into_vec() {
            Ok(b) if b.len() == 32 => {}
            _ => return Err(format!("bad pubkey: {a}")),
        }
    }
    Ok(out)
}

// fnv-1a, just needs to be stable across restarts (std hasher isn't guaranteed to be)
pub fn set_id(accounts: &[String]) -> String {
    if accounts.is_empty() {
        return GLOBAL.to_string();
    }
    let mut h: u64 = 0xcbf29ce484222325;
    for b in accounts.join(",").bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}
