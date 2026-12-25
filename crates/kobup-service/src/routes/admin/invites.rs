use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use rand::distr::{Alphanumeric, SampleString};
use serde::Deserialize;
use serde_json::json;

use super::users::all_exist;
use crate::AppState;
use crate::repositories::invites;
use crate::routes::{AuthUser, internal_error};

const MAX_DAYS: i64 = 365;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateInvite {
    name: String,
    project_ids: Vec<String>,
    expires_in_days: i64,
}

pub async fn list(State(state): State<AppState>, _auth: AuthUser) -> Response {
    match invites::list(&state.pool).await {
        Ok(invites) => Json(invites).into_response(),
        Err(e) => internal_error("failed to list invites", &e),
    }
}

pub async fn create(
    State(state): State<AppState>,
    _auth: AuthUser,
    Json(payload): Json<CreateInvite>,
) -> Response {
    let name = payload.name.trim();
    if name.is_empty() {
        return (StatusCode::BAD_REQUEST, "name is required").into_response();
    }
    if !(1..=MAX_DAYS).contains(&payload.expires_in_days) {
        return (StatusCode::BAD_REQUEST, "expiry must be 1-365 days").into_response();
    }
    if payload.project_ids.is_empty() {
        return (StatusCode::BAD_REQUEST, "choose at least one app").into_response();
    }
    match all_exist(&state, &payload.project_ids).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::BAD_REQUEST, "project not found").into_response(),
        Err(e) => return internal_error("failed to list projects", &e),
    }

    let token = Alphanumeric.sample_string(&mut rand::rng(), state.config.token_length);
    let expires_at = (chrono::Utc::now() + chrono::Duration::days(payload.expires_in_days))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string();
    match invites::create(&state.pool, name, &token, &expires_at, &payload.project_ids).await {
        Ok(id) => (
            StatusCode::CREATED,
            Json(json!({
                "id": id,
                "token": token,
                "url": format!("{}/invite/{token}", state.config.web_url()),
            })),
        )
            .into_response(),
        Err(e) => internal_error("failed to create invite", &e),
    }
}

pub async fn delete(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(id): Path<String>,
) -> Response {
    match invites::delete(&state.pool, &id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "invite not found").into_response(),
        Err(e) => internal_error("failed to delete invite", &e),
    }
}
