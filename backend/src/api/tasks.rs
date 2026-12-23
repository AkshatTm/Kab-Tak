use std::collections::HashMap;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};

use crate::Result;
use crate::api::schemas::{
    CategoryOut, CreatedTaskOut, PartTypeOut, RecoveryOut, SettingsOut, TaskOut,
};
use crate::api::{AppState, blocking};
use crate::timer::inputs::{KeepGoingIn, PauseIn, RetroIn, StopIn, TaskCreate, TaskPatch};
use crate::timer::service::{TaskService, TaskView};
use crate::validate::{parse_body, parse_optional_body, query_date};

type Reply = Result<Json<TaskOut>>;
type Created<T> = Result<(StatusCode, Json<T>)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/tasks", get(list_tasks).post(create_task))
        .route("/api/tasks/retro", post(log_retro))
        .route("/api/tasks/running", get(running_task))
        .route("/api/tasks/current", get(current_task))
        .route("/api/tasks/recovery", get(recovery))
        .route("/api/tasks/{task_id}", get(get_task).patch(patch_task))
        .route("/api/tasks/{task_id}/start", post(start))
        .route("/api/tasks/{task_id}/pause", post(pause))
        .route("/api/tasks/{task_id}/resume", post(resume))
        .route("/api/tasks/{task_id}/stop", post(stop))
        .route("/api/tasks/{task_id}/request-stop", post(request_stop))
        .route("/api/tasks/{task_id}/keep-going", post(keep_going))
        .route("/api/settings", get(settings))
        .route("/api/categories", get(categories))
        .route("/api/part-types", get(part_types))
}

async fn task(
    state: AppState,
    work: impl FnOnce(&TaskService) -> Result<TaskView> + Send + 'static,
) -> Reply {
    blocking(move || work(&state.tasks).map(TaskOut::from)).await
}

async fn create_task(State(state): State<AppState>, body: Bytes) -> Created<CreatedTaskOut> {
    let data: TaskCreate = parse_body(&body)?;
    let out = blocking(move || state.tasks.create_task(&data).map(CreatedTaskOut::from)).await?;
    Ok((StatusCode::CREATED, out))
}

async fn log_retro(State(state): State<AppState>, body: Bytes) -> Created<TaskOut> {
    let data: RetroIn = parse_body(&body)?;
    let out = task(state, move |tasks| tasks.log_retro(&data)).await?;
    Ok((StatusCode::CREATED, out))
}

async fn list_tasks(
    State(state): State<AppState>,
    Query(query): Query<HashMap<String, String>>,
) -> Result<Json<Vec<TaskOut>>> {
    let day = query.get("date").map(|text| query_date(text)).transpose()?;
    blocking(move || {
        let found = state.tasks.list_tasks(day)?;
        Ok(found.into_iter().map(TaskOut::from).collect())
    })
    .await
}

async fn running_task(State(state): State<AppState>) -> Result<Json<Option<TaskOut>>> {
    blocking(move || Ok(state.tasks.running_task()?.map(TaskOut::from))).await
}

async fn current_task(State(state): State<AppState>) -> Result<Json<Option<TaskOut>>> {
    blocking(move || Ok(state.tasks.current_task()?.map(TaskOut::from))).await
}

async fn recovery(State(state): State<AppState>) -> Result<Json<Option<RecoveryOut>>> {
    blocking(move || {
        Ok(state.tasks.recovery()?.map(|found| RecoveryOut {
            task: found.view.into(),
            suggested_at: found.suggestion.at,
            reason: found.suggestion.reason,
            gap_end: found.gap_end,
            long_gap: found.long_gap,
        }))
    })
    .await
}

async fn get_task(State(state): State<AppState>, Path(id): Path<String>) -> Reply {
    task(state, move |tasks| tasks.get_task(&id)).await
}

async fn patch_task(State(state): State<AppState>, Path(id): Path<String>, body: Bytes) -> Reply {
    let data: TaskPatch = parse_body(&body)?;
    task(state, move |tasks| tasks.update_task(&id, &data)).await
}

async fn start(State(state): State<AppState>, Path(id): Path<String>) -> Reply {
    task(state, move |tasks| tasks.start(&id)).await
}

async fn pause(State(state): State<AppState>, Path(id): Path<String>, body: Bytes) -> Reply {
    let data: PauseIn = parse_optional_body(&body)?.unwrap_or_default();
    task(state, move |tasks| tasks.pause(&id, &data)).await
}

async fn resume(State(state): State<AppState>, Path(id): Path<String>) -> Reply {
    task(state, move |tasks| tasks.resume(&id)).await
}

async fn stop(State(state): State<AppState>, Path(id): Path<String>, body: Bytes) -> Reply {
    let data: StopIn = parse_body(&body)?;
    task(state, move |tasks| tasks.stop(&id, &data)).await
}

async fn request_stop(State(state): State<AppState>, Path(id): Path<String>, body: Bytes) -> Reply {
    let data: Option<PauseIn> = parse_optional_body(&body)?;
    let at = data.and_then(|data| data.at);
    task(state, move |tasks| tasks.request_stop(&id, at)).await
}

async fn keep_going(State(state): State<AppState>, Path(id): Path<String>, body: Bytes) -> Reply {
    let data: KeepGoingIn = parse_optional_body(&body)?.unwrap_or_default();
    task(state, move |tasks| {
        tasks.keep_going(&id, data.answers_recovery)
    })
    .await
}

async fn settings(State(state): State<AppState>) -> Result<Json<SettingsOut>> {
    blocking(move || {
        Ok(SettingsOut {
            idle_after_min: state.tasks.idle_after_min()?,
        })
    })
    .await
}

async fn categories(State(state): State<AppState>) -> Result<Json<Vec<CategoryOut>>> {
    blocking(move || {
        let found = state.tasks.categories()?.into_iter();
        Ok(found
            .map(|c| CategoryOut {
                id: c.id,
                name: c.name,
                parent_id: c.parent_id,
            })
            .collect())
    })
    .await
}

async fn part_types(State(state): State<AppState>) -> Result<Json<Vec<PartTypeOut>>> {
    blocking(move || {
        let found = state.tasks.part_types()?.into_iter();
        Ok(found
            .map(|p| PartTypeOut {
                id: p.id,
                key: p.key,
                unit: p.unit,
                label: p.label,
            })
            .collect())
    })
    .await
}
