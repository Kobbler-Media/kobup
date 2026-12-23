use axum::{
    Json,
    extract::{ConnectInfo, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use webauthn_rs::prelude::{Passkey, PublicKeyCredential, RegisterPublicKeyCredential};

use super::auth::{client_ip, start_session};
use crate::passkeys::Passkeys;
use crate::repositories::{passkeys, users};
use crate::routes::SessionUser;
use crate::{AppState, DbPool};

const MAX_NAME_CHARS: usize = 64;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ChallengeResponse<T> {
    challenge_id: String,
    options: T,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishRegistration {
    challenge_id: String,
    name: String,
    credential: RegisterPublicKeyCredential,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FinishLogin {
    challenge_id: String,
    credential: PublicKeyCredential,
}

pub async fn list(State(state): State<AppState>, auth: SessionUser) -> Response {
    match passkeys::list(&state.pool, &auth.user_id).await {
        Ok(list) => Json(list).into_response(),
        Err(e) => internal(e, "failed to list passkeys"),
    }
}

pub async fn delete(
    State(state): State<AppState>,
    auth: SessionUser,
    Path(id): Path<String>,
) -> Response {
    match passkeys::delete(&state.pool, &auth.user_id, &id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "passkey not found").into_response(),
        Err(e) => internal(e, "failed to delete passkey"),
    }
}

pub async fn start_registration(State(state): State<AppState>, auth: SessionUser) -> Response {
    let service = match service(&state) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let email = match users::get_by_id(&state.pool, &auth.user_id).await {
        Ok(Some((_, email, _))) => email,
        Ok(None) => return (StatusCode::UNAUTHORIZED, "unauthorized").into_response(),
        Err(e) => return internal(e, "failed to fetch user"),
    };
    let existing = match stored(&state.pool, &auth.user_id).await {
        Ok(keys) => keys,
        Err(e) => return internal(e, "failed to load passkeys"),
    };
    match service.start_registration(&auth.user_id, &email, &existing) {
        Ok((challenge_id, options)) => Json(ChallengeResponse {
            challenge_id,
            options,
        })
        .into_response(),
        Err(e) => internal(e, "failed to start passkey registration"),
    }
}

pub async fn finish_registration(
    State(state): State<AppState>,
    auth: SessionUser,
    Json(payload): Json<FinishRegistration>,
) -> Response {
    let service = match service(&state) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let name = payload.name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
        return (StatusCode::BAD_REQUEST, "name must be 1-64 characters").into_response();
    }
    let passkey = match service.finish_registration(
        &payload.challenge_id,
        &auth.user_id,
        &payload.credential,
    ) {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(error = %e, "passkey registration rejected");
            return (StatusCode::BAD_REQUEST, "passkey was not accepted").into_response();
        }
    };
    let json = match serde_json::to_string(&passkey) {
        Ok(j) => j,
        Err(e) => return internal(e, "failed to store passkey"),
    };
    let credential_id = hex::encode(passkey.cred_id());
    match passkeys::create(&state.pool, &auth.user_id, name, &credential_id, &json).await {
        Ok(_) => StatusCode::CREATED.into_response(),
        Err(e)
            if e.as_database_error()
                .is_some_and(|d| d.is_unique_violation()) =>
        {
            (StatusCode::CONFLICT, "passkey is already registered").into_response()
        }
        Err(e) => internal(e, "failed to store passkey"),
    }
}

pub async fn start_login(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let service = match service(&state) {
        Ok(s) => s,
        Err(r) => return r,
    };
    if !state
        .passkey_limiter
        .check(client_ip(&state, &headers, peer))
    {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    }
    match service.start_login() {
        Ok((challenge_id, options)) => Json(ChallengeResponse {
            challenge_id,
            options,
        })
        .into_response(),
        Err(e) => internal(e, "failed to start passkey login"),
    }
}

pub async fn finish_login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<FinishLogin>,
) -> Response {
    let service = match service(&state) {
        Ok(s) => s,
        Err(r) => return r,
    };
    let rejected = || (StatusCode::UNAUTHORIZED, "passkey not recognised").into_response();
    let Some(user_id) = service.claimed_user(&payload.credential) else {
        return rejected();
    };
    let keys = match stored(&state.pool, &user_id).await {
        Ok(keys) => keys,
        Err(e) => return internal(e, "failed to load passkeys"),
    };
    let used = match service.finish_login(&payload.challenge_id, &payload.credential, keys) {
        Ok(key) => key,
        Err(e) => {
            tracing::warn!(error = %e, "passkey login rejected");
            return rejected();
        }
    };
    let json = match serde_json::to_string(&used) {
        Ok(j) => j,
        Err(e) => return internal(e, "login failed"),
    };
    if let Err(e) = passkeys::record_use(&state.pool, &hex::encode(used.cred_id()), &json).await {
        return internal(e, "login failed");
    }
    match users::get_by_id(&state.pool, &user_id).await {
        Ok(Some((id, email, role))) => start_session(&state, &headers, &id, role, email).await,
        Ok(None) => rejected(),
        Err(e) => internal(e, "login failed"),
    }
}

async fn stored(pool: &DbPool, user_id: &str) -> Result<Vec<Passkey>, StoredError> {
    passkeys::credentials(pool, user_id)
        .await?
        .iter()
        .map(|json| Ok(serde_json::from_str(json)?))
        .collect()
}

#[derive(Debug, thiserror::Error)]
enum StoredError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error("unreadable stored passkey: {0}")]
    Json(#[from] serde_json::Error),
}

#[allow(clippy::result_large_err)]
fn service(state: &AppState) -> Result<&Passkeys, Response> {
    state.passkeys.as_deref().ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            "passkeys need the server to be reached by a domain name",
        )
            .into_response()
    })
}

fn internal(e: impl std::fmt::Display, message: &'static str) -> Response {
    tracing::error!(error = %e, message);
    (StatusCode::INTERNAL_SERVER_ERROR, message).into_response()
}
