// node dist/cli.js [account,account,...]
import { FeeOracleClient } from "./index.js";

const client = new FeeOracleClient(process.env.ORACLE_URL ?? "http://localhost:8080");
const accounts = (process.argv[2] ?? "").split(",").filter(Boolean);

const est = await client.getFees(accounts);
console.log(`set ${est.set_id} (${est.source}, ${est.samples} samples, ${est.window.blocks} blocks)`);
for (const q of ["p50", "p75", "p90", "max"] as const) {
  console.log(`  ${q.padEnd(4)} ${est[q]} uL/CU`);
}
