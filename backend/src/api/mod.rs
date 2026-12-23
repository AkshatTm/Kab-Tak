pub mod calibration;
pub mod chat;
pub mod export;
pub mod health;
pub mod plan;
pub mod schemas;
pub mod tasks;

use std::sync::Arc;

use axum::Router;

use crate::chat::service::ChatService;
use crate::db::Db;
use crate::timer::service::TaskService;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Db>,
    pub tasks: Arc<TaskService>,
    pub chat: Arc<ChatService>,
    pub token: Arc<str>,
}

pub fn router(state: AppState) -> Router {
    todo!()
}
