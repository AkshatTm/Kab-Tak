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

impl Transport for UreqTransport {
    fn post(&self, request: &Request) -> std::result::Result<Response, TransportError> {
        todo!()
    }
}
