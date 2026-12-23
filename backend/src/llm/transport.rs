use std::time::Duration;

use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub url: String,
    pub api_key: String,
    pub body: Value,
    pub timeout: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportError {
    pub kind: String,
    pub message: String,
}

pub trait Transport: Send + Sync {
    fn post(&self, request: &Request) -> std::result::Result<Response, TransportError>;
}

pub struct UreqTransport;

fn failure(error: ureq::Error) -> TransportError {
    let kind = match error {
        ureq::Error::Timeout(_) => "Timeout",
        _ => "ConnectionError",
    };
    TransportError {
        kind: kind.into(),
        message: error.to_string(),
    }
}

impl Transport for UreqTransport {
    fn post(&self, request: &Request) -> std::result::Result<Response, TransportError> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_global(Some(request.timeout))
            .user_agent(concat!("kabtak/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let mut response = agent
            .post(&request.url)
            .header("authorization", format!("Bearer {}", request.api_key))
            .header("content-type", "application/json")
            .send(request.body.to_string())
            .map_err(failure)?;
        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        Ok(Response {
            status: response.status().as_u16(),
            content_type,
            body: response.body_mut().read_to_vec().map_err(failure)?,
        })
    }
}
