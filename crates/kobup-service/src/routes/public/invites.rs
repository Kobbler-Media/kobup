use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::repositories::invites;
use crate::routes::{admin::auth::start_session, internal_error};
use crate::{AppState, auth};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InvitedApp {
    name: String,
    description: String,
    icon_url: Option<String>,
}

#[derive(Deserialize)]
pub struct SignUp {
    email: String,
    password: String,
}

/// The id of the invite the link is for, if it can still be used.
async fn open(state: &AppState, token: &str) -> Result<String, Response> {
    invites::find_open(&state.pool, token)
        .await
        .map_err(|e| internal_error("failed to open invite", &e))?
        .ok_or_else(gone)
}

fn gone() -> Response {
    (
        StatusCode::NOT_FOUND,
        "This invite has been used, has expired or was withdrawn.",
    )
        .into_response()
}

pub async fn get(State(state): State<AppState>, Path(token): Path<String>) -> Response {
    let id = match open(&state, &token).await {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    match invites::projects(&state.pool, &id).await {
        Ok(projects) => {
            let apps: Vec<InvitedApp> = projects
                .into_iter()
                .map(|p| InvitedApp {
                    icon_url: p.icon_url(),
                    name: p.name,
                    description: p.description,
                })
                .collect();
            // The token is in the URL, so keep responses out of shared caches.
            (
                [(header::CACHE_CONTROL, "private, no-store")],
                Json(json!({ "apps": apps })),
            )
                .into_response()
        }
        Err(e) => internal_error("failed to list invited apps", &e),
    }
}

/// Creates the account and signs it in.
pub async fn sign_up(
    State(state): State<AppState>,
    Path(token): Path<String>,
    headers: HeaderMap,
    Json(payload): Json<SignUp>,
) -> Response {
    let email = payload.email.trim();
    if !email.contains('@') {
        return (StatusCode::BAD_REQUEST, "invalid email").into_response();
    }
    if payload.password.len() < 8 {
        return (
            StatusCode::BAD_REQUEST,
            "password must be at least 8 characters",
        )
            .into_response();
    }
    // Before hashing, which is slow by design and must not be free to anyone without an invite.
    let id = match open(&state, &token).await {
        Ok(id) => id,
        Err(resp) => return resp,
    };
    let password_hash = match auth::hash_password(&payload.password) {
        Ok(hash) => hash,
        Err(e) => return internal_error("failed to hash password", &e),
    };
    let user_id = match invites::accept(&state.pool, &id, email, &password_hash).await {
        Ok(Some(user_id)) => user_id,
        Ok(None) => return gone(),
        Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
            return (StatusCode::CONFLICT, "That email already has an account.").into_response();
        }
        Err(e) => return internal_error("failed to accept invite", &e),
    };
    let mut resp = start_session(&state, &headers, &user_id, "viewer".into(), email.into()).await;
    if resp.status().is_success() {
        *resp.status_mut() = StatusCode::CREATED;
    }
    resp
}
