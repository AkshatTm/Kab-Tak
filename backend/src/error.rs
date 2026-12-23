use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};

use crate::validate::FieldError;

#[derive(Debug)]
pub enum Error {
    NotFound(String),
    BadInput(String),
    AlreadyRunning(String),
    RecoveryNeeded(String),
    InvalidTransition(String),
    InvalidAt(String),
    Invalid(Vec<FieldError>),
    Internal(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn status(&self) -> u16 {
        match self {
            Self::NotFound(_) => 404,
            Self::AlreadyRunning(_) | Self::InvalidTransition(_) => 409,
            Self::BadInput(_) | Self::RecoveryNeeded(_) | Self::InvalidAt(_) | Self::Invalid(_) => {
                422
            }
            Self::Internal(_) => 500,
        }
    }

    pub fn body(&self) -> Value {
        match self {
            Self::Invalid(errors) => json!({ "detail": errors }),
            Self::AlreadyRunning(task_id) => {
                json!({ "detail": self.to_string(), "running_task_id": task_id })
            }
            Self::Internal(_) => json!({ "detail": "Internal Server Error" }),
            _ => json!({ "detail": self.to_string() }),
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AlreadyRunning(task_id) => write!(f, "task {task_id} is already running"),
            Self::Invalid(errors) => write!(f, "{} validation errors", errors.len()),
            Self::NotFound(text)
            | Self::BadInput(text)
            | Self::RecoveryNeeded(text)
            | Self::InvalidTransition(text)
            | Self::InvalidAt(text)
            | Self::Internal(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for Error {}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        if let Self::Internal(cause) = &self {
            log::error!("request failed: {cause}");
            return (StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error").into_response();
        }
        let status = StatusCode::from_u16(self.status()).unwrap_or(StatusCode::BAD_REQUEST);
        (status, axum::Json(self.body())).into_response()
    }
}

macro_rules! internal {
    ($($source:ty),+) => {
        $(impl From<$source> for Error {
            fn from(error: $source) -> Self {
                Self::Internal(error.to_string())
            }
        })+
    };
}

internal!(rusqlite::Error, serde_json::Error, std::io::Error);
