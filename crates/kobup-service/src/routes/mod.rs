pub mod admin;
pub mod ci;
pub mod health;
pub mod public;
mod release_upload;

use axum::extract::{FromRef, FromRequestParts, OptionalFromRequestParts};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::AppState;
use crate::DbPool;
use crate::auth::Role;
use crate::repositories::projects::{self, Project};
use crate::repositories::{api_tokens, auth_tokens, guests, user_projects};

// ---------------------------------------------------------------------------
// Auth extractors
// ---------------------------------------------------------------------------

/// Any signed-in web user, whatever their role.
#[derive(Debug, Clone)]
pub struct SessionUser {
    pub user_id: String,
    pub role: Role,
    limited: bool,
}

impl SessionUser {
    /// The projects this user is limited to, or None when they see them all.
    pub async fn projects(&self, pool: &DbPool) -> Result<Option<Vec<String>>, sqlx::Error> {
        if !self.limited {
            return Ok(None);
        }
        user_projects::list(pool, &self.user_id).await.map(Some)
    }

    /// The project, if there is one this user may see.
    pub async fn project(&self, state: &AppState, id: &str) -> Result<Project, Response> {
        let found = async {
            if self
                .projects(&state.pool)
                .await?
                .is_some_and(|allowed| !allowed.iter().any(|p| p == id))
            {
                return Ok(None);
            }
            projects::get_by_id(&state.pool, id).await
        };
        found
            .await
            .map_err(|e| internal_error("failed to get project", &e))?
            .ok_or_else(|| (StatusCode::NOT_FOUND, "project not found").into_response())
    }
}

/// A signed-in web user with the admin role.
#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: String,
}

#[derive(Debug)]
pub enum AuthRejection {
    Unauthorized,
    Forbidden,
}

impl IntoResponse for AuthRejection {
    fn into_response(self) -> Response {
        match self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized").into_response(),
            Self::Forbidden => (StatusCode::FORBIDDEN, "forbidden").into_response(),
        }
    }
}

impl<S> FromRequestParts<S> for SessionUser
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = AuthRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let token = extract_bearer(&parts.headers)
            .or_else(|| extract_session_cookie(&parts.headers))
            .unwrap_or_default();

        let user = auth_tokens::validate_with_user(&app_state.pool, &token, "session")
            .await
            .map_err(|_| AuthRejection::Unauthorized)?
            .ok_or(AuthRejection::Unauthorized)?;
        let role = Role::parse(&user.role).ok_or(AuthRejection::Forbidden)?;

        Ok(SessionUser {
            user_id: user.user_id,
            role,
            limited: user.limited,
        })
    }
}

impl<S> FromRequestParts<S> for AuthUser
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = AuthRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let session = SessionUser::from_request_parts(parts, state).await?;
        if session.role != Role::Admin {
            return Err(AuthRejection::Forbidden);
        }
        Ok(AuthUser {
            user_id: session.user_id,
        })
    }
}

/// An admin at the web UI, or a device one of them paired: Kobup can share apps itself.
#[derive(Debug, Clone)]
pub struct ShareAuth;

impl<S> FromRequestParts<S> for ShareAuth
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = AuthRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        if let Some(token) = extract_bearer(&parts.headers)
            && let Ok(Some(user)) =
                auth_tokens::validate_with_user(&app_state.pool, &token, "device").await
        {
            return match Role::parse(&user.role) {
                Some(Role::Admin) => Ok(ShareAuth),
                _ => Err(AuthRejection::Forbidden),
            };
        }
        AuthUser::from_request_parts(parts, state).await?;
        Ok(ShareAuth)
    }
}

/// Anyone who can sign a device in as themselves: at the web UI, or from a device they paired.
#[derive(Debug, Clone)]
pub struct DeviceOwner {
    pub user_id: String,
}

impl<S> FromRequestParts<S> for DeviceOwner
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = AuthRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        if let Some(token) = extract_bearer(&parts.headers)
            && let Ok(Some(user)) =
                auth_tokens::validate_with_user(&app_state.pool, &token, "device").await
        {
            return Ok(DeviceOwner {
                user_id: user.user_id,
            });
        }
        let session = SessionUser::from_request_parts(parts, state).await?;
        Ok(DeviceOwner {
            user_id: session.user_id,
        })
    }
}

/// A Kobup install set up from a share link. Extract as `Option<Guest>`: any other caller is None.
#[derive(Debug, Clone)]
pub struct Guest {
    pub id: String,
}

impl<S> OptionalFromRequestParts<S> for Guest
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &S,
    ) -> Result<Option<Self>, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let Some(token) = extract_bearer(&parts.headers) else {
            return Ok(None);
        };
        match guests::find(&app_state.pool, &token).await {
            Ok(id) => Ok(id.map(|id| Guest { id })),
            Err(e) => {
                tracing::error!(error = %e, "failed to look up guest");
                Err((StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response())
            }
        }
    }
}

/// CI auth (API token with project scoping).
#[derive(Debug, Clone)]
pub struct CiAuth {
    pub project_id: Option<String>,
}

impl<S> FromRequestParts<S> for CiAuth
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = AuthRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let token = extract_bearer(&parts.headers).unwrap_or_default();

        if let Ok(Some(project_id)) = api_tokens::validate(&app_state.pool, &token).await {
            return Ok(CiAuth { project_id });
        }

        // A CLI PIN-login token lives in auth_tokens (scope="ci"), not
        // api_tokens, and isn't scoped to a single project.
        auth_tokens::validate_token(&app_state.pool, &token, "ci")
            .await
            .map_err(|_| AuthRejection::Unauthorized)?
            .ok_or(AuthRejection::Unauthorized)?;

        Ok(CiAuth { project_id: None })
    }
}

/// What a caller of the public routes may see. A credential that no longer works is refused rather
/// than treated as no credential, or a removed guest would be shown the whole public catalog.
#[derive(Debug, Clone)]
pub enum Access {
    Public,
    /// Public projects and this one.
    Project(String),
    /// Only what the guest's links are for.
    Guest(String),
    /// Only these projects, which are all this user was given.
    Projects(Vec<String>),
    All,
}

impl<S> FromRequestParts<S> for Access
where
    S: Send + Sync,
    AppState: FromRef<S>,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let app_state = AppState::from_ref(state);
        let Some(token) = extract_bearer(&parts.headers) else {
            return Ok(Access::Public);
        };
        match access_for(&app_state, &token).await {
            Ok(Some(access)) => Ok(access),
            Ok(None) => Err(AuthRejection::Unauthorized.into_response()),
            Err(e) => {
                tracing::error!(error = %e, "failed to check credentials");
                Err((StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response())
            }
        }
    }
}

async fn access_for(state: &AppState, token: &str) -> Result<Option<Access>, sqlx::Error> {
    for scope in ["device", "session", "ci"] {
        if let Some(user) = auth_tokens::validate_with_user(&state.pool, token, scope).await? {
            if user.limited {
                let projects = user_projects::list(&state.pool, &user.user_id).await?;
                return Ok(Some(Access::Projects(projects)));
            }
            return Ok(Some(Access::All));
        }
    }
    if let Some(guest_id) = guests::find(&state.pool, token).await? {
        return Ok(Some(Access::Guest(guest_id)));
    }
    let ci = api_tokens::validate(&state.pool, token).await?;
    Ok(ci.map(|project| project.map_or(Access::All, Access::Project)))
}

fn internal_error(what: &str, error: &dyn std::fmt::Display) -> Response {
    tracing::error!(%error, "{what}");
    (StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response()
}

// ---------------------------------------------------------------------------
// Token extraction helpers
// ---------------------------------------------------------------------------

pub fn extract_bearer(headers: &HeaderMap) -> Option<String> {
    let auth = headers
        .get("authorization")
        .and_then(|val| val.to_str().ok())
        .unwrap_or("");
    let token = auth.strip_prefix("Bearer ").unwrap_or("").trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

pub fn extract_session_cookie(headers: &HeaderMap) -> Option<String> {
    let cookie_header = headers.get("cookie")?.to_str().ok()?;
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some(value) = trimmed.strip_prefix("kobup_session=") {
            let token = value.trim();
            if !token.is_empty() {
                return Some(token.to_string());
            }
        }
    }
    None
}
