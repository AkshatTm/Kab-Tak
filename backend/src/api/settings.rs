use axum::body::Bytes;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};

use crate::api::schemas::{SettingsIn, SettingsOut};
use crate::api::{AppState, blocking};
use crate::validate::parse_body;
use crate::{Error, Result};

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/settings", get(read).put(save))
}

fn current(state: &AppState) -> Result<SettingsOut> {
    let keys = state.providers.iter().map(|p| {
        let configured = !state.keys.get(&p.key_env).is_empty();
        (p.name.clone(), configured)
    });
    Ok(SettingsOut {
        idle_after_min: state.tasks.idle_after_min()?,
        keys: keys.collect(),
    })
}

async fn read(State(state): State<AppState>) -> Result<Json<SettingsOut>> {
    blocking(move || current(&state)).await
}

async fn save(State(state): State<AppState>, body: Bytes) -> Result<Json<SettingsOut>> {
    let data: SettingsIn = parse_body(&body)?;
    blocking(move || {
        let keys = data
            .keys
            .iter()
            .map(|(name, key)| {
                let provider = state.providers.iter().find(|p| p.name == *name);
                let provider =
                    provider.ok_or_else(|| Error::BadInput("unknown provider".into()))?;
                Ok((provider.key_env.as_str(), key))
            })
            .collect::<Result<Vec<_>>>()?;
        if let Some(name) = &data.new_category {
            state.tasks.add_category(name)?;
        }
        for (key_env, key) in keys {
            state.keys.save(key_env, key)?;
        }
        current(&state)
    })
    .await
}
