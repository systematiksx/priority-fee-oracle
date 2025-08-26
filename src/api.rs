use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::sampler::pct;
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

async fn fees(State(st): State<AppState>) -> Result<Json<Value>, (StatusCode, String)> {
    let mut v = st.store.samples("global").await.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    if v.is_empty() {
        return Err((StatusCode::SERVICE_UNAVAILABLE, "no samples yet".into()));
    }
    v.sort();
    Ok(Json(json!({
        "p50": pct(&v, 0.5),
        "p75": pct(&v, 0.75),
        "p90": pct(&v, 0.9),
        "max": v.last(),
        "samples": v.len(),
    })))
}
