use std::collections::HashMap;

use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};

use crate::Result;
use crate::api::{AppState, blocking};
use crate::calib::insights::{InsightsOut, Range};
use crate::calib::service::CalibrationOut;
use crate::validate::query_literal;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/calibration", get(calibration))
        .route("/api/insights", get(insights))
}

async fn calibration(State(state): State<AppState>) -> Result<Json<CalibrationOut>> {
    blocking(move || state.tasks.calibration()).await
}

async fn insights(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<InsightsOut>> {
    let asked = query.get("range").map_or("all", String::as_str);
    let range = match query_literal("range", asked, &["7d", "30d", "all"])?.as_str() {
        "7d" => Range::Week,
        "30d" => Range::Month,
        _ => Range::All,
    };
    blocking(move || state.tasks.insights(range)).await
}
