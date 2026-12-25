use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};

use crate::routes::internal_error;
use crate::{AppState, auth, repositories};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListedUser {
    #[serde(flatten)]
    user: repositories::users::User,
    /// The only projects they see. Null for all of them.
    project_ids: Option<Vec<String>>,
}

pub async fn list(
    State(state): State<AppState>,
    _auth: crate::routes::AuthUser,
) -> impl IntoResponse {
    let listed = async {
        let mut listed = Vec::new();
        for user in repositories::users::list(&state.pool).await? {
            let project_ids = match user.limited {
                true => Some(repositories::user_projects::list(&state.pool, &user.id).await?),
                false => None,
            };
            listed.push(ListedUser { user, project_ids });
        }
        Ok::<_, sqlx::Error>(listed)
    };
    match listed.await {
        Ok(users) => Json(users).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "failed to list users");
            (StatusCode::INTERNAL_SERVER_ERROR, "failed to list users").into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct CreateUserRequest {
    pub email: String,
    pub password: String,
    pub role: String,
}

pub async fn create(
    State(state): State<AppState>,
    _auth: crate::routes::AuthUser,
    Json(payload): Json<CreateUserRequest>,
) -> impl IntoResponse {
    if payload.password.len() < 8 {
        return (
            StatusCode::BAD_REQUEST,
            "password must be at least 8 characters",
        )
            .into_response();
    }

    if auth::Role::parse(&payload.role).is_none() {
        return (StatusCode::BAD_REQUEST, "role must be admin or viewer").into_response();
    }

    let password_hash = match auth::hash_password(&payload.password) {
        Ok(h) => h,
        Err(e) => {
            tracing::error!(error = %e, "failed to hash password");
            return (StatusCode::INTERNAL_SERVER_ERROR, "failed to create user").into_response();
        }
    };

    let id = uuid::Uuid::now_v7().to_string();

    match repositories::users::create(
        &state.pool,
        &id,
        &payload.email,
        &password_hash,
        &payload.role,
    )
    .await
    {
        Ok(user) => (StatusCode::CREATED, Json(user)).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "failed to create user");
            (StatusCode::INTERNAL_SERVER_ERROR, "failed to create user").into_response()
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetProjectsRequest {
    /// Null lets them see everything.
    pub project_ids: Option<Vec<String>>,
}

pub async fn set_projects(
    State(state): State<AppState>,
    _auth: crate::routes::AuthUser,
    Path(id): Path<String>,
    Json(payload): Json<SetProjectsRequest>,
) -> Response {
    match repositories::users::get_by_id(&state.pool, &id).await {
        Ok(Some((_, _, role))) if auth::Role::parse(&role) == Some(auth::Role::Viewer) => {}
        Ok(Some(_)) => {
            return (StatusCode::BAD_REQUEST, "only viewers can be limited").into_response();
        }
        Ok(None) => return (StatusCode::NOT_FOUND, "user not found").into_response(),
        Err(e) => return internal_error("failed to get user", &e),
    }
    let ids = payload.project_ids.as_deref();
    match all_exist(&state, ids.unwrap_or_default()).await {
        Ok(true) => {}
        Ok(false) => return (StatusCode::BAD_REQUEST, "project not found").into_response(),
        Err(e) => return internal_error("failed to list projects", &e),
    }
    match repositories::user_projects::set(&state.pool, &id, ids).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => internal_error("failed to limit user", &e),
    }
}

pub async fn all_exist(state: &AppState, project_ids: &[String]) -> Result<bool, sqlx::Error> {
    let projects = repositories::projects::list(&state.pool).await?;
    Ok(project_ids
        .iter()
        .all(|id| projects.iter().any(|p| p.id == *id)))
}

#[derive(Deserialize)]
pub struct ResetPasswordRequest {
    pub password: String,
}

/// Admin resets another user's password.
pub async fn reset_password(
    State(state): State<AppState>,
    _auth: crate::routes::AuthUser,
    Path(id): Path<String>,
    Json(payload): Json<ResetPasswordRequest>,
) -> impl IntoResponse {
    if payload.password.len() < 8 {
        return (
            StatusCode::BAD_REQUEST,
            "password must be at least 8 characters",
        )
            .into_response();
    }

    let password_hash = match auth::hash_password(&payload.password) {
        Ok(h) => h,
        Err(e) => {
            tracing::error!(error = %e, "failed to hash password");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to reset password",
            )
                .into_response();
        }
    };

    match repositories::users::update_password(&state.pool, &id, &password_hash).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "user not found").into_response(),
        Err(e) => {
            tracing::error!(error = %e, "failed to reset password");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "failed to reset password",
            )
                .into_response()
        }
    }
}

pub async fn delete(
    State(state): State<AppState>,
    auth: crate::routes::AuthUser,
    Path(id): Path<String>,
) -> impl IntoResponse {
    if auth.user_id == id {
        return (StatusCode::BAD_REQUEST, "cannot delete yourself").into_response();
    }

    match repositories::users::delete(&state.pool, &id).await {
        Ok(true) => StatusCode::NO_CONTENT.into_response(),
        Ok(false) => (StatusCode::NOT_FOUND, "user not found").into_response(),
        Err(e) => {
            tracing::error!(error = %e, "failed to delete user");
            (StatusCode::INTERNAL_SERVER_ERROR, "failed to delete user").into_response()
        }
    }
}
