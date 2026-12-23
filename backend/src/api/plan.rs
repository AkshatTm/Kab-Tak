use axum::body::Bytes;
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};

use crate::Result;
use crate::api::{AppState, blocking};
use crate::plan::service::{PlanIn, PlanOut, check_plan};
use crate::validate::parse_body;

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/plan/check", post(plan_check))
}

async fn plan_check(State(state): State<AppState>, body: Bytes) -> Result<Json<PlanOut>> {
    let plan: PlanIn = parse_body(&body)?;
    blocking(move || check_plan(&state.db, state.tasks.clock().now(), &plan)).await
}
