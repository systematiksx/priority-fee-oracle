pub const PROGRAM_ID: &str = "ComputeBudget111111111111111111111111111111";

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
