use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

use crate::AppState;
use crate::github::{GithubError, Source};
use crate::repositories::{channels, projects, projects::Project};
use crate::routes::{AuthUser, SessionUser, internal_error};
use crate::versions::{self, Found, Version};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GithubStatus {
    source: Option<Source>,
    checking: bool,
    /// Why the last check failed.
    error: Option<String>,
    versions: Vec<Version>,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
enum FetchStatus {
    Ready,
    Fetching,
}

async fn project(state: &AppState, id: &str) -> Result<Project, Response> {
    match projects::get_by_id(&state.pool, id).await {
        Ok(Some(project)) => Ok(project),
        Ok(None) => Err((StatusCode::NOT_FOUND, "project not found").into_response()),
        Err(e) => Err(internal_error("failed to get project", &e)),
    }
}

fn refused(error: GithubError) -> Response {
    match error {
        GithubError::Invalid(_) | GithubError::NotFound => {
            (StatusCode::BAD_REQUEST, error.to_string()).into_response()
        }
        GithubError::Refused { .. } | GithubError::Http(_) => {
            (StatusCode::BAD_GATEWAY, error.to_string()).into_response()
        }
        _ => internal_error("GitHub source failed", &error),
    }
}

pub async fn status(
    State(state): State<AppState>,
    user: SessionUser,
    Path(project_id): Path<String>,
) -> Response {
    let project = match user.project(&state, &project_id).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    let source = Source::of(&project);
    let versions = async {
        match channels::get_by_name(&state.pool, &project.id, &project.default_channel).await? {
            Some(channel) if source.is_some() => {
                versions::list(&state.pool, &project, &channel).await
            }
            _ => Ok(Vec::new()),
        }
    };
    match versions.await {
        Ok(versions) => Json(GithubStatus {
            checking: state.github.is_checking(&project.id),
            error: state.github.last_error(&project.id),
            source,
            versions,
        })
        .into_response(),
        Err(e) => internal_error("failed to list versions", &e),
    }
}

/// Answers once the history is in; the latest release's APKs follow in the background.
pub async fn link(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(project_id): Path<String>,
    Json(source): Json<Source>,
) -> Response {
    let unlinked = match project(&state, &project_id).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    if let Err(e) = state.github.link(&unlinked, source).await {
        return refused(e);
    }
    let linked = match project(&state, &project_id).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    state.github.start_check(linked);
    StatusCode::OK.into_response()
}

pub async fn unlink(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(project_id): Path<String>,
) -> Response {
    match state.github.unlink(&project_id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => refused(e),
    }
}

pub async fn sync(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path(project_id): Path<String>,
) -> Response {
    match project(&state, &project_id).await {
        Ok(project) => {
            state.github.start_check(project);
            StatusCode::ACCEPTED.into_response()
        }
        Err(resp) => resp,
    }
}

pub async fn fetch(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path((project_id, id)): Path<(String, String)>,
) -> Response {
    let project = match project(&state, &project_id).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    let found = async {
        match channels::get_by_name(&state.pool, &project.id, &project.default_channel).await? {
            Some(channel) => versions::find(&state.pool, &project, &channel, &id).await,
            None => Ok(None),
        }
    };
    match found.await {
        Ok(Some(Found::Stored(_))) => Json(FetchStatus::Ready).into_response(),
        Ok(Some(Found::OnGithub(entry))) => match state.github.fetch(project, entry) {
            Ok(()) => Json(FetchStatus::Fetching).into_response(),
            Err(message) => (StatusCode::BAD_GATEWAY, message).into_response(),
        },
        Ok(None) => (StatusCode::NOT_FOUND, "version not found").into_response(),
        Err(e) => internal_error("failed to find version", &e),
    }
}
