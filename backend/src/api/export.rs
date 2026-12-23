use std::collections::HashMap;

use axum::Router;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::Result;
use crate::api::{AppState, blocking};
use crate::export::{read_tables, to_csv_zip, to_json};
use crate::validate::query_literal;

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/export", get(export))
}

async fn export(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Response> {
    let asked = query.get("format").map_or("json", String::as_str);
    let format = query_literal("format", asked, &["json", "csv"])?;
    let (kind, name) = if format == "json" {
        ("application/json", "kabtak-export.json")
    } else {
        ("application/zip", "kabtak-export-csv.zip")
    };
    let body = blocking(move || {
        let tables = state.db.read(read_tables)?;
        if format == "json" {
            to_json(&tables)
        } else {
            to_csv_zip(&tables)
        }
    })
    .await?
    .0;
    let headers = [
        (header::CONTENT_TYPE, kind.to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        ),
    ];
    Ok((headers, body).into_response())
}
