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
use crate::repositories::{channels, releases, share_links};
use crate::routes::ShareAuth;

const MAX_DAYS: i64 = 3650;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateShareLink {
    name: String,
    channel: String,
    /// Shares just this version. Without it the link follows the channel's latest release.
    version_code: Option<i64>,
    expires_in_days: Option<i64>,
}

pub async fn list(
    State(state): State<AppState>,
    _auth: ShareAuth,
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
    _auth: ShareAuth,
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
    let channel = match channels::list_by_project(&state.pool, &project_id).await {
        Ok(list) => list.into_iter().find(|c| c.name == payload.channel),
        Err(e) => {
            tracing::error!(error = %e, "failed to list channels");
            return (StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response();
        }
    };
    let Some(channel) = channel else {
        return (StatusCode::NOT_FOUND, "channel not found").into_response();
    };
    let release = match payload.version_code {
        Some(code) => match releases::get_published_version(&state.pool, &channel.id, code).await {
            Ok(Some(release)) => Some(release),
            Ok(None) => return (StatusCode::NOT_FOUND, "version not found").into_response(),
            Err(e) => {
                tracing::error!(error = %e, "failed to get release");
                return (StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response();
            }
        },
        None => None,
    };

    let token = Alphanumeric.sample_string(&mut rand::rng(), state.config.token_length);
    let expires_at = payload.expires_in_days.map(|days| {
        (chrono::Utc::now() + chrono::Duration::days(days))
            .format("%Y-%m-%d %H:%M:%S")
            .to_string()
    });
    match share_links::create(
        &state.pool,
        share_links::CreateShareLink {
            project_id: &project_id,
            channel_id: &channel.id,
            release_id: release.as_ref().map(|r| r.id.as_str()),
            name,
            token: &token,
            expires_at: expires_at.as_deref(),
        },
    )
    .await
    {
        Ok(id) => (
            StatusCode::CREATED,
            Json(json!({
                "id": id,
                "token": token,
                "url": format!("{}/share/{token}", state.config.web_url()),
            })),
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
    _auth: ShareAuth,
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
