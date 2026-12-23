use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};

use crate::api::schemas::Health;
use crate::api::{AppState, blocking};
use crate::{Result, VERSION};

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/health", get(health))
}

async fn health(State(state): State<AppState>) -> Result<Json<Health>> {
    blocking(move || {
        Ok(Health {
            status: "ok",
            version: VERSION,
            db: if state.db.check() { "ok" } else { "error" },
        })
    })
    .await
}
