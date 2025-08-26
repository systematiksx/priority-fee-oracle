use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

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

#[derive(Serialize)]
struct FeesResponse {
    set: String,
    unit: &'static str,
    #[serde(flatten)]
    fees: Summary,
}

async fn fees(State(st): State<AppState>) -> Result<Json<FeesResponse>, (StatusCode, String)> {
    let v = st.store.samples("global").await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let Some(fees) = stats::summarize(v) else {
        return Err((StatusCode::SERVICE_UNAVAILABLE, "no samples yet".into()));
    };
    Ok(Json(FeesResponse { set: "global".into(), unit: "microlamports_per_cu", fees }))
}
