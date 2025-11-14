# priority-fee-oracle

"what priority fee do i set right now for a tx that writes to these accounts?"

Samples recent mainnet blocks, pulls the compute unit price out of every non-vote tx
(ComputeBudget `SetComputeUnitPrice`), keeps rolling windows in redis per account set and
serves p50/p75/p90/max over http. `getRecentPrioritizationFees` gets polled too, but it only
gives the *minimum* fee per slot, so it's a fallback, not the answer.

## run

```sh
cp .env.example .env   # put your rpc url in
docker compose up -d   # redis, prometheus, grafana
cargo run --release
```

```sh
# raydium SOL-USDC pool
curl 'localhost:8080/v1/fees?accounts=58oQChx4yWmvKdwLLZzBi4ChoCc2fqCUWBkwMihLYQo2'
```

```json
{
  "set_id": "b13c24d74aa18df4",
  "accounts": ["58oQChx4yWmvKdwLLZzBi4ChoCc2fqCUWBkwMihLYQo2"],
  "unit": "microlamports_per_cu",
  "source": "blocks",
  "p50": 10000,
  "p75": 74884,
  "p90": 300007,
  "max": 10000000,
  "samples": 41,
  "recent_fees": { "p50": 10000, "p75": 10000, "p90": 10002, "max": 17514, "samples": 300 },
  "window": { "tip_slot": 377905120, "from_slot": 377904820, "blocks": 13 }
}
```

Numbers are micro-lamports per CU, i.e. straight into `SetComputeUnitPrice`. No `accounts`
= global window.

Pass accounts your tx will **write-lock** (pools, vaults, bonding curves, your own token
accounts). Program ids are always read-only, so `?accounts=<program id>` never matches a
sampled tx and you just get the recent_fees fallback.

- `GET /v1/fees?accounts=a,b,c` fee estimate (max 16 accounts)
- `GET /health` 503 when redis is down, otherwise `{"ok": true, "tip_slot": ...}`
- `GET /metrics` prometheus

Grafana is on http://localhost:3000 (dashboard "priority fee oracle"), prometheus on :9090.

## config

env vars, `.env` is picked up:

| var | default | |
|---|---|---|
| `RPC_URL` | `https://api.mainnet-beta.solana.com` | |
| `RPC_MAX_RPS` | 4 | client side throttle |
| `RPC_MAX_TX_VERSION` | 0 | `maxSupportedTransactionVersion` for getBlock, newer txs are skipped |
| `REDIS_URL` | `redis://127.0.0.1:6379` | |
| `LISTEN_ADDR` | `0.0.0.0:8080` | |
| `WINDOW_SLOTS` | 300 | how far back the window goes (~2 min) |
| `SAMPLE_EVERY_SLOTS` | 20 | fetch at most one block per N slots |
| `POLL_MS` | 2000 | getSlot poll |
| `RECENT_FEES_MS` | 10000 | getRecentPrioritizationFees poll, one call per tracked set |
| `INCLUDE_ZERO_FEES` | false | count txs that set no cu price |
| `MIN_SAMPLES` | 10 | below this the block window is ignored and recent fees are used |
| `SET_IDLE_SECS` | 3600 | sets nobody asked about for this long are dropped |

## notes

- a set of accounts gets registered the first time someone asks for it. until the sampler
  has seen matching txs the answer comes from getRecentPrioritizationFees (`"source": "recent_fees"`)
- only every Nth block is fetched, a free tier rpc can't keep up with full blocks every slot
- txs with no cu price are skipped by default, most of them tip jito instead and they drag p50 to 0
- the window is per slot range, not per tx count, so quiet accounts end up with few samples
- grpc: `proto/fee_oracle.proto` is a draft, nothing serves it yet
- `clients/ts` is a tiny fetch wrapper + cli
