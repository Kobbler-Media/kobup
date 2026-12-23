use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rand::distr::{Alphanumeric, SampleString};
use serde::Deserialize;
use serde_json::json;

use crate::AppState;
use crate::repositories::{channels, share_links};
use crate::routes::AuthUser;

const MAX_DAYS: i64 = 3650;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateShareLink {
    name: String,
    channel_id: String,
    expires_in_days: Option<i64>,
}

pub async fn list(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(project_id): Path<String>,
) -> Response {
    match share_links::list(&state.pool, &project_id).await {
        Ok(links) => Json(links).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "failed to list share links");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to list share links",
            )
                .into_response()
        }
    }
}

pub async fn create(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(project_id): Path<String>,
    Json(payload): Json<CreateShareLink>,
) -> Response {
    let name = payload.name.trim();
    if name.is_empty() {
        return (StatusCode::BAD_REQUEST, "name is required").into_response();
    }
    if payload
        .expires_in_days
        .is_some_and(|days| !(1..=MAX_DAYS).contains(&days))
    {
        return (StatusCode::BAD_REQUEST, "expiry must be 1-3650 days").into_response();
    }
    match channels::list_by_project(&state.pool, &project_id).await {
        Ok(list) if list.iter().any(|c| c.id == payload.channel_id) => {}
        Ok(_) => return (StatusCode::NOT_FOUND, "channel not found").into_response(),
        Err(e) => {
            tracing::error!(error = %e, "failed to list channels");
            return (StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response();
        }
    }

    let token = Alphanumeric.sample_string(&mut rand::rng(), state.config.token_length);
    let expires_at = payload.expires_in_days.map(|days| {
        (chrono::Utc::now() + chrono::Duration::days(days))
            .format("%Y-%m-%d %H:%M:%S")
            .to_string()
    });
    match share_links::create(
        &state.pool,
        &project_id,
        &payload.channel_id,
        name,
        &token,
        expires_at.as_deref(),
    )
    .await
    {
        Ok(id) => (
            StatusCode::CREATED,
            Json(json!({ "id": id, "token": token })),
        )
            .into_response(),
        Err(e) => {
            tracing::error!(error = %e, "failed to create share link");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to create share link",
            )
                .into_response()
        }
    }
}

pub async fn delete(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(id): Path<String>,
) -> Response {
    match share_links::delete(&state.pool, &id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "share link not found").into_response(),
        Err(e) => {
            tracing::error!(error = %e, "failed to delete share link");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to delete share link",
            )
                .into_response()
        }
    }
}
