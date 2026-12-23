use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};

use crate::Result;
use crate::api::{AppState, blocking};
use crate::calib::service::CalibrationOut;

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/calibration", get(calibration))
}

async fn calibration(State(state): State<AppState>) -> Result<Json<CalibrationOut>> {
    blocking(move || state.tasks.calibration()).await
}
