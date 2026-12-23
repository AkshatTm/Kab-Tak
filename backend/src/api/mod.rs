pub mod calibration;
pub mod chat;
pub mod export;
pub mod health;
pub mod plan;
pub mod schemas;
pub mod settings;
pub mod tasks;

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::{Next, from_fn, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use serde_json::json;
use subtle::ConstantTimeEq;

use crate::chat::service::ChatService;
use crate::db::Db;
use crate::llm::config::{ProviderConfig, ProviderKeys};
use crate::timer::service::TaskService;
use crate::{Error, ORIGINS, Result, TOKEN_HEADER};

const METHODS: &str = "DELETE, GET, HEAD, OPTIONS, PATCH, POST, PUT, QUERY";
const PREFLIGHT_VARY: &str = "Origin, Access-Control-Request-Method, Access-Control-Request-Headers, Access-Control-Request-Private-Network";

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Db>,
    pub tasks: Arc<TaskService>,
    pub chat: Arc<ChatService>,
    pub token: Arc<str>,
    pub keys: ProviderKeys,
    pub providers: Arc<[ProviderConfig]>,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .merge(health::routes())
        .merge(tasks::routes())
        .merge(chat::routes())
        .merge(calibration::routes())
        .merge(export::routes())
        .merge(plan::routes())
        .merge(settings::routes())
        .fallback(|| async { detail(StatusCode::NOT_FOUND, "Not Found") })
        .method_not_allowed_fallback(|| async {
            detail(StatusCode::METHOD_NOT_ALLOWED, "Method Not Allowed")
        })
        .layer(from_fn_with_state(state.clone(), require_token))
        .layer(from_fn(cors))
        .with_state(state)
}

pub async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<Json<T>> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|error| Error::Internal(error.to_string()))?
        .map(Json)
}

fn detail(status: StatusCode, text: &str) -> Response {
    (status, Json(json!({ "detail": text }))).into_response()
}

async fn require_token(State(state): State<AppState>, request: Request, next: Next) -> Response {
    if request.uri().path().starts_with("/api/") {
        let given = request
            .headers()
            .get(TOKEN_HEADER)
            .map_or(&[][..], HeaderValue::as_bytes);
        if state.token.is_empty() || !bool::from(given.ct_eq(state.token.as_bytes())) {
            return detail(StatusCode::UNAUTHORIZED, "invalid token");
        }
    }
    next.run(request).await
}

async fn cors(request: Request, next: Next) -> Response {
    let headers = request.headers();
    let origin = headers.get(header::ORIGIN);
    let allowed = origin
        .filter(|given| ORIGINS.iter().any(|known| *given == known))
        .cloned();
    if request.method() == Method::OPTIONS
        && origin.is_some()
        && let Some(method) = headers.get(header::ACCESS_CONTROL_REQUEST_METHOD)
    {
        let asked = headers.get(header::ACCESS_CONTROL_REQUEST_HEADERS);
        return preflight(allowed, method, asked.cloned());
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.append(header::VARY, HeaderValue::from_static("Origin"));
    if let Some(origin) = allowed {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    }
    response
}

fn preflight(
    origin: Option<HeaderValue>,
    method: &HeaderValue,
    asked: Option<HeaderValue>,
) -> Response {
    let known = method
        .to_str()
        .is_ok_and(|method| METHODS.split(", ").any(|m| m == method));
    let mut response = match (&origin, known) {
        (Some(_), true) => "OK".into_response(),
        (None, true) => (StatusCode::BAD_REQUEST, "Disallowed CORS origin").into_response(),
        (Some(_), false) => (StatusCode::BAD_REQUEST, "Disallowed CORS method").into_response(),
        (None, false) => {
            (StatusCode::BAD_REQUEST, "Disallowed CORS origin, method").into_response()
        }
    };
    let headers = response.headers_mut();
    headers.insert(header::VARY, HeaderValue::from_static(PREFLIGHT_VARY));
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static(METHODS),
    );
    headers.insert(
        header::ACCESS_CONTROL_MAX_AGE,
        HeaderValue::from_static("600"),
    );
    if let Some(origin) = origin {
        headers.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    }
    if let Some(asked) = asked {
        headers.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, asked);
    }
    response
}
