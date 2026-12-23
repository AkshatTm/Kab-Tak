use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::Value;

use crate::Result;
use crate::api::schemas::{ChatIn, CorrectionIn, CorrectionOut, OutcomeIn};
use crate::api::{AppState, blocking};
use crate::chat::service::{ChatResponse, OutcomeResponse};
use crate::validate::parse_body;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/chat", post(chat))
        .route("/api/chat/outcome", post(outcome))
        .route("/api/corrections", post(add_correction))
}

async fn chat(State(state): State<AppState>, body: Bytes) -> Result<Json<ChatResponse>> {
    let data: ChatIn = parse_body(&body)?;
    blocking(move || state.chat.parse(&data.text)).await
}

async fn outcome(State(state): State<AppState>, body: Bytes) -> Result<Json<OutcomeResponse>> {
    let data: OutcomeIn = parse_body(&body)?;
    blocking(move || state.chat.parse_outcome(&data.task_id, &data.text)).await
}

async fn add_correction(
    State(state): State<AppState>,
    body: Bytes,
) -> Result<(StatusCode, Json<CorrectionOut>)> {
    let data: CorrectionIn = parse_body(&body)?;
    let out = blocking(move || {
        let llm_output = data.llm_output_json.map(Value::Object);
        let id =
            state
                .chat
                .add_correction(&data.raw_text, llm_output.as_ref(), &data.corrected_json)?;
        Ok(CorrectionOut { id })
    })
    .await?;
    Ok((StatusCode::CREATED, out))
}
