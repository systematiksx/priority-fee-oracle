export interface Percentiles {
  p50: number;
  p75: number;
  p90: number;
  max: number;
  samples: number;
}

export interface FeeWindow {
  tip_slot: number;
  from_slot: number;
  blocks: number;
}

// all fee numbers are micro-lamports per CU (what SetComputeUnitPrice takes)
export interface FeeEstimate extends Percentiles {
  set_id: string;
  accounts: string[];
  unit: "microlamports_per_cu";
  source: "blocks" | "recent_fees";
  recent_fees: Percentiles | null;
  window: FeeWindow;
}

export class FeeOracleError extends Error {
  constructor(
    public status: number,
    message: string,
  ) {
    super(message);
  }
}

export * from "./computeBudget.js";

// TODO: grpc client for proto/fee_oracle.proto, once the server side exists
export class FeeOracleClient {
  constructor(private baseUrl = "http://localhost:8080") {}

  async health(): Promise<boolean> {
    const res = await fetch(`${this.baseUrl}/health`);
    return res.ok;
  }

  async getFees(accounts: string[] = []): Promise<FeeEstimate> {
    const url = new URL("/v1/fees", this.baseUrl);
    if (accounts.length) url.searchParams.set("accounts", accounts.join(","));
    const res = await fetch(url);
    if (!res.ok) throw new FeeOracleError(res.status, await res.text());
    return (await res.json()) as FeeEstimate;
  }
}
