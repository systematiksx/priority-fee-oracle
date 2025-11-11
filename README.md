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
curl 'localhost:8080/v1/fees?accounts=JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4'
```

```json
{
  "set_id": "2e801ee7ed7669c8",
  "accounts": ["JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4"],
  "unit": "microlamports_per_cu",
  "source": "blocks",
  "p50": 20000,
  "p75": 74884,
  "p90": 300007,
  "max": 10000000,
  "samples": 212,
  "recent_fees": { "p50": 0, "p75": 0, "p90": 0, "max": 22284, "samples": 150 },
  "window": { "tip_slot": 367120544, "from_slot": 367120244, "blocks": 11 }
}
```

Numbers are micro-lamports per CU, i.e. straight into `SetComputeUnitPrice`. No `accounts`
= global window.

- `GET /v1/fees?accounts=a,b,c` fee estimate (max 16 accounts)
- `GET /health`
- `GET /metrics` prometheus

Grafana is on http://localhost:3000 (dashboard "priority fee oracle"), prometheus on :9090.

## config

env vars, `.env` is picked up:

| var | default | |
|---|---|---|
| `RPC_URL` | `https://api.mainnet-beta.solana.com` | |
| `RPC_MAX_RPS` | 4 | client side throttle |
| `REDIS_URL` | `redis://127.0.0.1:6379` | |
| `LISTEN_ADDR` | `0.0.0.0:8080` | |
| `WINDOW_SLOTS` | 300 | how far back the window goes (~2 min) |
| `SAMPLE_EVERY_SLOTS` | 20 | fetch at most one block per N slots |
| `POLL_MS` | 2000 | getSlot poll |
| `RECENT_FEES_MS` | 10000 | getRecentPrioritizationFees poll, one call per tracked set |
| `INCLUDE_ZERO_FEES` | false | count txs that set no cu price |

## notes

- a set of accounts gets registered the first time someone asks for it. until the sampler
  has seen matching txs the answer comes from getRecentPrioritizationFees (`"source": "recent_fees"`)
- only every Nth block is fetched, a free tier rpc can't keep up with full blocks every slot
- txs with no cu price are skipped by default, most of them tip jito instead and they drag p50 to 0
- grpc: `proto/fee_oracle.proto` is a draft, nothing serves it yet
- `clients/ts` is a tiny fetch wrapper + cli
