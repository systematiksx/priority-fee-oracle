use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

use crate::sets;
use crate::stats::{self, Summary};
use crate::store::Store;

#[derive(Clone)]
pub struct AppState {
    pub store: Store,
}

pub fn router(state: AppState) -> Router {
    Router::new().route("/health", get(health)).route("/v1/fees", get(fees)).with_state(state)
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
    #[serde(flatten)]
    fees: Summary,
}

fn internal(e: impl std::fmt::Display) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
}

async fn fees(State(st): State<AppState>, Query(q): Query<FeesQuery>) -> Result<Json<FeesResponse>, (StatusCode, String)> {
    let accounts = sets::parse_accounts(q.accounts.as_deref().unwrap_or("")).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let set = sets::set_id(&accounts);
    if set != sets::GLOBAL {
        st.store.register_set(&set, &accounts).await.map_err(internal)?;
    }
    let v = st.store.samples(&set).await.map_err(internal)?;
    let Some(fees) = stats::summarize(v) else {
        return Err((StatusCode::SERVICE_UNAVAILABLE, "no samples yet".into()));
    };
    Ok(Json(FeesResponse { set, accounts, unit: "microlamports_per_cu", fees }))
}
