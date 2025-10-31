import type { FeeEstimate } from "./index.js";

// raw ComputeBudget ix data, so callers don't need web3.js just for this.
// TODO: return a full instruction (program id + empty keys) once there's a tx builder to plug it into

export const COMPUTE_BUDGET_PROGRAM_ID = "ComputeBudget111111111111111111111111111111";

export function setComputeUnitPriceData(microLamports: bigint): Uint8Array {
  const buf = new Uint8Array(9);
  buf[0] = 3;
  new DataView(buf.buffer).setBigUint64(1, microLamports, true);
  return buf;
}

export function setComputeUnitLimitData(units: number): Uint8Array {
  const buf = new Uint8Array(5);
  buf[0] = 2;
  new DataView(buf.buffer).setUint32(1, units, true);
  return buf;
}

export type Level = "p50" | "p75" | "p90";

// p75 lands most of the time, p90 when it really has to get in. cap so one whale tx in the
// window doesn't make you pay 1 SOL for a swap
export function pickPrice(est: FeeEstimate, level: Level = "p75", cap?: bigint): bigint {
  const p = BigInt(est[level]);
  return cap !== undefined && p > cap ? cap : p;
}

// lamports on top of the base fee for a given limit
export function priorityLamports(microLamports: bigint, cuLimit: number): bigint {
  return (microLamports * BigInt(cuLimit) + 999_999n) / 1_000_000n;
}
