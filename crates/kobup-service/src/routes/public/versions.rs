use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::Serialize;

use super::latest::{LatestQuery, LatestResponse, download_for, visible_channel};
use crate::AppState;
use crate::repositories::{channels::Channel, projects, projects::Project};
use crate::routes::{Access, AuthRejection, internal_error};
use crate::versions::{self, Found};

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
enum VersionDownload {
    Ready { download: Box<LatestResponse> },
    Fetching,
}

async fn visible_project(
    state: &AppState,
    slug: &str,
    access: &Access,
    channel: Option<String>,
) -> Result<(Project, Channel), Response> {
    let project = match projects::get_by_slug(&state.pool, slug).await {
        Ok(Some(project)) => project,
        Ok(None) => return Err((StatusCode::NOT_FOUND, "project not found").into_response()),
        Err(e) => return Err(internal_error("failed to get project", &e)),
    };
    let channel = visible_channel(state, &project, access, channel).await?;
    Ok((project, channel))
}

pub async fn list(
    State(state): State<AppState>,
    access: Access,
    Path(slug): Path<String>,
    Query(params): Query<LatestQuery>,
) -> Response {
    let (project, channel) = match visible_project(&state, &slug, &access, params.channel).await {
        Ok(found) => found,
        Err(resp) => return resp,
    };
    match versions::list(&state.pool, &project, &channel).await {
        Ok(versions) => Json(versions).into_response(),
        Err(e) => internal_error("failed to list versions", &e),
    }
}

/// How to download one version. One that is still only on GitHub is fetched first, so callers ask
/// again until it is ready.
pub async fn get(
    State(state): State<AppState>,
    access: Access,
    Path((slug, id)): Path<(String, String)>,
    Query(params): Query<LatestQuery>,
) -> Response {
    let (project, channel) =
        match visible_project(&state, &slug, &access, params.channel.clone()).await {
            Ok(found) => found,
            Err(resp) => return resp,
        };
    match versions::find(&state.pool, &project, &channel, &id).await {
        Ok(Some(Found::Stored(release))) => {
            match download_for(&state, project, release, &params).await {
                Ok(download) => Json(VersionDownload::Ready {
                    download: Box::new(download),
                })
                .into_response(),
                Err(resp) => resp,
            }
        }
        // Fetching costs disk and bandwidth, which strangers should not be able to spend.
        Ok(Some(Found::OnGithub(_))) if matches!(access, Access::Public) => {
            AuthRejection::Unauthorized.into_response()
        }
        Ok(Some(Found::OnGithub(entry))) => match state.github.fetch(project, entry) {
            Ok(()) => Json(VersionDownload::Fetching).into_response(),
            Err(message) => (StatusCode::BAD_GATEWAY, message).into_response(),
        },
        Ok(None) => (StatusCode::NOT_FOUND, "version not found").into_response(),
        Err(e) => internal_error("failed to find version", &e),
    }
}
