use crate::rpc::BlockTx;

pub const PROGRAM_ID: &str = "ComputeBudget111111111111111111111111111111";
const VOTE_PROGRAM: &str = "Vote111111111111111111111111111111111111111";
const DEFAULT_IX_CU: u32 = 200_000;
// simd-0170: builtins only get 3k reserved by default, not 200k
const BUILTIN_IX_CU: u32 = 3_000;
const MAX_CU: u32 = 1_400_000;

const BUILTINS: &[&str] = &[
    PROGRAM_ID,
    "11111111111111111111111111111111",
    "AddressLookupTab1e1111111111111111111111111",
    "BPFLoader1111111111111111111111111111111111",
    "BPFLoader2111111111111111111111111111111111",
    "BPFLoaderUpgradeab1e11111111111111111111111",
    "LoaderV411111111111111111111111111111111111",
    "Config1111111111111111111111111111111111111",
    "Stake11111111111111111111111111111111111111",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ix {
    RequestHeapFrame(u32),
    SetComputeUnitLimit(u32),
    // micro-lamports per CU
    SetComputeUnitPrice(u64),
    SetLoadedAccountsDataSizeLimit(u32),
}

// ix data is a borsh enum: 1 byte tag + LE payload. tag 0 was the old RequestUnits, dead
pub fn decode(data: &str) -> Option<Ix> {
    let raw = bs58::decode(data).into_vec().ok()?;
    let (tag, rest) = raw.split_first()?;
    let u32_at = || rest.get(..4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    match tag {
        1 => u32_at().map(Ix::RequestHeapFrame),
        2 => u32_at().map(Ix::SetComputeUnitLimit),
        3 => rest.get(..8).map(|b| Ix::SetComputeUnitPrice(u64::from_le_bytes(b.try_into().unwrap()))),
        4 => u32_at().map(Ix::SetLoadedAccountsDataSizeLimit),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TxFee {
    pub cu_price: u64,
    pub cu_limit: u32,
}

impl TxFee {
    pub fn priority_lamports(&self) -> u64 {
        (self.cu_price as u128 * self.cu_limit as u128).div_ceil(1_000_000) as u64
    }
}

// None for vote txs
pub fn tx_fee(tx: &BlockTx) -> Option<TxFee> {
    let msg = &tx.transaction.message;
    let mut price = 0;
    let mut limit = None;
    let mut builtin_ixs = 0;
    let mut other_ixs = 0;
    for ix in &msg.instructions {
        let program = msg.account_keys.get(ix.program_id_index)?.as_str();
        if program == VOTE_PROGRAM {
            return None;
        }
        if BUILTINS.contains(&program) {
            builtin_ixs += 1;
        } else {
            other_ixs += 1;
        }
        if program != PROGRAM_ID {
            continue;
        }
        match decode(&ix.data) {
            Some(Ix::SetComputeUnitPrice(p)) => price = p,
            Some(Ix::SetComputeUnitLimit(l)) => limit = Some(l),
            _ => {}
        }
    }
    // no explicit limit -> runtime default, 200k per ix (3k for builtins)
    let cu_limit = limit.unwrap_or((other_ixs * DEFAULT_IX_CU + builtin_ixs * BUILTIN_IX_CU).min(MAX_CU));
    Some(TxFee { cu_price: price, cu_limit })
}
