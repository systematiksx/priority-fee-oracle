use axum::extract::{MatchedPath, Query, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::metrics;
use crate::oracle::{FeeEstimate, Oracle, OracleError};

pub fn router(oracle: Oracle) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/v1/fees", get(fees))
        .route("/metrics", get(|| async { metrics::render() }))
        .route_layer(middleware::from_fn(track))
        .layer(TraceLayer::new_for_http())
        // the ts client may run in a browser
        .layer(CorsLayer::permissive())
        .with_state(oracle)
}

async fn track(req: Request, next: Next) -> Response {
    let route = req.extensions().get::<MatchedPath>().map(|p| p.as_str().to_owned()).unwrap_or_default();
    let timer = metrics::HTTP_LATENCY.with_label_values(&[route.as_str()]).start_timer();
    let res = next.run(req).await;
    timer.observe_duration();
    metrics::HTTP_REQUESTS.with_label_values(&[route.as_str(), res.status().as_str()]).inc();
    res
}

// 503 if redis is gone, otherwise ok + where the collector is at
async fn health(State(oracle): State<Oracle>) -> (StatusCode, Json<Value>) {
    if let Err(e) = oracle.store.ping().await {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"ok": false, "error": e.to_string()})));
    }
    let tip = oracle.store.tip().await.ok().flatten();
    (StatusCode::OK, Json(json!({"ok": true, "tip_slot": tip})))
}

#[derive(Deserialize)]
struct FeesQuery {
    accounts: Option<String>,
}

impl IntoResponse for OracleError {
    fn into_response(self) -> Response {
        let status = match self {
            OracleError::BadRequest(_) => StatusCode::BAD_REQUEST,
            OracleError::NoData => StatusCode::SERVICE_UNAVAILABLE,
            OracleError::Redis(_) | OracleError::Rpc(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (status, self.to_string()).into_response()
    }
}

async fn fees(State(oracle): State<Oracle>, Query(q): Query<FeesQuery>) -> Result<Json<FeeEstimate>, OracleError> {
    Ok(Json(oracle.estimate(q.accounts.as_deref().unwrap_or("")).await?))
}
