use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::metrics;
use crate::rpc::RpcClient;
use crate::sets;
use crate::stats::{self, Summary};
use crate::store::Store;

#[derive(Clone)]
pub struct AppState {
    pub store: Store,
    pub rpc: RpcClient,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/v1/fees", get(fees))
        .route("/metrics", get(|| async { metrics::render() }))
        .with_state(state)
}

async fn health() -> &'static str {
    "ok"
}

#[derive(Deserialize)]
struct FeesQuery {
    accounts: Option<String>,
}

#[derive(Serialize)]
struct FeesResponse {
    set: String,
    accounts: Vec<String>,
    unit: &'static str,
    source: &'static str,
    #[serde(flatten)]
    fees: Summary,
    recent_fees: Option<Summary>,
}

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

async fn fees(
    State(st): State<AppState>,
    Query(q): Query<FeesQuery>,
) -> Result<Json<FeesResponse>, (StatusCode, String)> {
    let accounts = sets::parse_accounts(q.accounts.as_deref().unwrap_or("")).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let set = sets::set_id(&accounts);
    if set != sets::GLOBAL {
        st.store.register_set(&set, &accounts).await.map_err(internal)?;
    }
    let tx = stats::summarize(st.store.samples(&set).await.map_err(internal)?);
    let mut recent = stats::summarize(st.store.recent_fees(&set).await.map_err(internal)?);
    if tx.is_none() && recent.is_none() {
        // first time we see this set, the collector hasn't picked it up yet
        let fees = st.rpc.recent_fees(&accounts).await.map_err(internal)?;
        st.store.push_recent_fees(&set, &fees).await.map_err(internal)?;
        recent = stats::summarize(fees.iter().map(|f| f.prioritization_fee).collect());
    }
    // recent fees are per-slot minimums, only use them if there's nothing better
    let (source, fees) = match (tx, recent) {
        (Some(t), _) => ("blocks", t),
        (None, Some(r)) => ("recent_fees", r),
        (None, None) => return Err((StatusCode::SERVICE_UNAVAILABLE, "no samples yet".into())),
    };
    Ok(Json(FeesResponse { set, accounts, unit: "microlamports_per_cu", source, fees, recent_fees: recent }))
}
