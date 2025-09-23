export interface Percentiles {
  p50: number;
  p75: number;
  p90: number;
  max: number;
  samples: number;
}

export class FeeOracleClient {
  constructor(private baseUrl = "http://localhost:8080") {}

  async health(): Promise<boolean> {
    const res = await fetch(`${this.baseUrl}/health`);
    return res.ok;
  }
}
