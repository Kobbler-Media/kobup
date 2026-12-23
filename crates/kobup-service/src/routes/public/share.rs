use axum::{
    Json,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;

use crate::AppState;
use crate::repositories::{artifacts, projects, releases, share_links};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SharedProjectResponse {
    name: String,
    description: String,
    package_name: String,
    icon_url: Option<String>,
    release: Option<SharedRelease>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SharedRelease {
    version_name: String,
    version_code: i64,
    release_notes: Option<String>,
    published_at: Option<String>,
    downloads: Vec<Download>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Download {
    url: String,
    size_bytes: i64,
    sha256: String,
    min_sdk: Option<i64>,
    supported_abis: Vec<String>,
    is_universal: bool,
}

pub async fn get(State(state): State<AppState>, Path(token): Path<String>) -> Response {
    match shared_project(&state, &token).await {
        // The token is in the URL, so keep responses out of shared caches.
        Ok(Some(project)) => (
            [(header::CACHE_CONTROL, "private, no-store")],
            Json(project),
        )
            .into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            "This link has expired or been removed.",
        )
            .into_response(),
        Err(e) => {
            tracing::error!(error = %e, "failed to open share link");
            (StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response()
        }
    }
}

async fn shared_project(
    state: &AppState,
    token: &str,
) -> Result<Option<SharedProjectResponse>, sqlx::Error> {
    let Some(shared) = share_links::open(&state.pool, token).await? else {
        return Ok(None);
    };
    let Some(project) = projects::get_by_id(&state.pool, &shared.project_id).await? else {
        return Ok(None);
    };
    let latest =
        releases::get_latest_published(&state.pool, &shared.project_id, &shared.channel_id).await?;
    let release = match latest {
        Some(release) => {
            let mut apks = artifacts::list_by_release(&state.pool, &release.id).await?;
            // A browser cannot say which ABI it runs on, so the APK that fits everything leads.
            apks.sort_by_key(|a| (!a.is_universal, a.size_bytes));
            Some(SharedRelease {
                version_name: release.version_name,
                version_code: release.version_code,
                release_notes: release.release_notes,
                published_at: release.published_at,
                downloads: apks
                    .into_iter()
                    .map(|a| Download {
                        url: format!(
                            "{}/api/v1/artifacts/{}/download",
                            state.config.base_url, a.id
                        ),
                        size_bytes: a.size_bytes,
                        sha256: a.sha256,
                        min_sdk: a.min_sdk,
                        supported_abis: serde_json::from_str(&a.supported_abis_json)
                            .unwrap_or_default(),
                        is_universal: a.is_universal,
                    })
                    .collect(),
            })
        }
        None => None,
    };
    Ok(Some(SharedProjectResponse {
        icon_url: project.icon_url(),
        name: project.name,
        description: project.description,
        package_name: project.package_name,
        release,
    }))
}
