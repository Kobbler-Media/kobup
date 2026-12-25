use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};

use crate::AppState;
use crate::repositories::channels::{self, Channel};
use crate::repositories::projects::{self, Project};
use crate::repositories::releases::{self, Release};
use crate::repositories::{artifacts, dex_metadata, guests};
use crate::routes::public::download;
use crate::routes::{Access, internal_error};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestQuery {
    pub channel: Option<String>,
    pub sdk_int: Option<i64>,
    pub abis: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestResponse {
    project_slug: String,
    version_name: String,
    version_code: i64,
    artifact_id: String,
    download_url: String,
    sha256: String,
    size_bytes: i64,
    min_sdk: Option<i64>,
    dex_metadata: Option<DexMetadataRef>,
    reason: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DexMetadataRef {
    min_api: i64,
    download_url: String,
    sha256: String,
    size_bytes: i64,
}

pub async fn latest_by_slug(
    State(state): State<AppState>,
    access: Access,
    Path(slug): Path<String>,
    Query(params): Query<LatestQuery>,
) -> Response {
    respond(latest_of_slug(&state, &slug, access, params).await)
}

/// The latest APK itself, for whoever has only an address to type or follow.
pub async fn download_by_slug(
    State(state): State<AppState>,
    access: Access,
    Path(slug): Path<String>,
    Query(params): Query<LatestQuery>,
) -> Response {
    match latest_of_slug(&state, &slug, access, params).await {
        Ok(latest) => download::download(State(state), Path(latest.artifact_id)).await,
        Err(resp) => resp,
    }
}

pub async fn latest_by_package(
    State(state): State<AppState>,
    access: Access,
    Path(package_name): Path<String>,
    Query(params): Query<LatestQuery>,
) -> Response {
    match projects::get_by_package_name(&state.pool, &package_name).await {
        Ok(Some(project)) => respond(latest(&state, project, access, params).await),
        Ok(None) => (StatusCode::NOT_FOUND, "package not found").into_response(),
        Err(e) => internal_error("failed to find project by package_name", &e),
    }
}

fn respond(latest: Result<LatestResponse, Response>) -> Response {
    match latest {
        Ok(latest) => Json(latest).into_response(),
        Err(resp) => resp,
    }
}

async fn latest_of_slug(
    state: &AppState,
    slug: &str,
    access: Access,
    params: LatestQuery,
) -> Result<LatestResponse, Response> {
    let project = projects::get_by_slug(&state.pool, slug)
        .await
        .map_err(|e| internal_error("failed to get project", &e))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "project not found").into_response())?;
    latest(state, project, access, params).await
}

async fn latest(
    state: &AppState,
    project: Project,
    access: Access,
    params: LatestQuery,
) -> Result<LatestResponse, Response> {
    let channel = visible_channel(state, &project, &access, params.channel.clone()).await?;
    let release = releases::get_latest_published(&state.pool, &project.id, &channel.id)
        .await
        .map_err(|e| internal_error("failed to get latest release", &e))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "no published release").into_response())?;
    download_for(state, project, release, &params).await
}

/// The channel this caller gets the project's releases from, if they may see it at all. Guests
/// are held to the one their link is for.
pub async fn visible_channel(
    state: &AppState,
    project: &Project,
    access: &Access,
    channel: Option<String>,
) -> Result<Channel, Response> {
    let shared = match access {
        Access::Guest(id) => guests::apps(&state.pool, id)
            .await
            .map_err(|e| internal_error("failed to list a guest's apps", &e))?
            .into_iter()
            .find(|a| a.project_id == project.id),
        _ => None,
    };
    let visible = match access {
        Access::All => true,
        Access::Project(id) => project.is_public() || *id == project.id,
        Access::Guest(_) => project.is_public() || shared.is_some(),
        Access::Projects(ids) => project.is_public() || ids.contains(&project.id),
        Access::Public => project.is_public(),
    };
    if !visible {
        return Err((StatusCode::NOT_FOUND, "project not found").into_response());
    }
    let name = shared
        .map(|app| app.channel)
        .or(channel)
        .unwrap_or_else(|| "stable".to_string());
    channels::get_by_name(&state.pool, &project.id, &name)
        .await
        .map_err(|e| internal_error("failed to get channel", &e))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "channel not found").into_response())
}

/// The release's best APK for the device asking.
pub async fn download_for(
    state: &AppState,
    project: Project,
    release: Release,
    params: &LatestQuery,
) -> Result<LatestResponse, Response> {
    let abis: Vec<String> = params
        .abis
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let artifact = artifacts::get_best_for_release(&state.pool, &release.id, params.sdk_int, &abis)
        .await
        .map_err(|e| internal_error("failed to find artifact", &e))?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "no compatible artifact").into_response())?;

    // Without the device's API level there is no telling which profile format it reads.
    let dex_metadata = match params.sdk_int {
        Some(sdk) => dex_metadata::get_for_sdk(&state.pool, &artifact.id, sdk)
            .await
            .map_err(|e| internal_error("failed to look up dex metadata", &e))?,
        None => None,
    };

    let base_url = &state.config.base_url;
    Ok(LatestResponse {
        project_slug: project.slug,
        version_name: release.version_name,
        version_code: release.version_code,
        download_url: format!("{base_url}/api/v1/artifacts/{}/download", artifact.id),
        dex_metadata: dex_metadata.map(|dm| DexMetadataRef {
            download_url: format!(
                "{base_url}/api/v1/artifacts/{}/dm/{}",
                artifact.id, dm.min_api
            ),
            min_api: dm.min_api,
            sha256: dm.sha256,
            size_bytes: dm.size_bytes,
        }),
        artifact_id: artifact.id,
        sha256: artifact.sha256,
        size_bytes: artifact.size_bytes,
        min_sdk: artifact.min_sdk,
        reason: None,
    })
}
