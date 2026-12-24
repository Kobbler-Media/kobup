use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use rand::distr::{Alphanumeric, SampleString};
use serde::Serialize;
use serde_json::json;

use crate::AppState;
use crate::repositories::{artifacts, guests, projects, releases, share_links};
use crate::routes::{Guest, extract_bearer};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SharedProjectResponse {
    name: String,
    description: String,
    package_name: String,
    icon_url: Option<String>,
    /// Whether the link follows new releases, so Kobup can keep the app up to date with it.
    updates: bool,
    /// The API a Kobup install talks to, which need not be where the link was opened.
    server_url: String,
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
        Ok(None) => gone(),
        Err(e) => {
            tracing::error!(error = %e, "failed to open share link");
            (StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response()
        }
    }
}

fn gone() -> Response {
    (
        StatusCode::NOT_FOUND,
        "This link has expired or been removed.",
    )
        .into_response()
}

/// Signs a Kobup install in with the link, or adds the link to the guest it already is.
pub async fn join(
    State(state): State<AppState>,
    Path(token): Path<String>,
    guest: Option<Guest>,
    headers: HeaderMap,
) -> Response {
    let link = match share_links::open(&state.pool, &token).await {
        Ok(Some(link)) => link,
        Ok(None) => return gone(),
        Err(e) => {
            tracing::error!(error = %e, "failed to open share link");
            return (StatusCode::INTERNAL_SERVER_ERROR, "internal error").into_response();
        }
    };
    if link.release_id.is_some() {
        return (
            StatusCode::CONFLICT,
            "This link is for one version and does not get updates.",
        )
            .into_response();
    }

    let joined = async {
        let (guest_id, guest_token) = match (guest, extract_bearer(&headers)) {
            (Some(guest), Some(token)) => (guest.id, token),
            _ => {
                let token = Alphanumeric.sample_string(&mut rand::rng(), state.config.token_length);
                (guests::create(&state.pool, &token).await?, token)
            }
        };
        guests::add_link(&state.pool, &guest_id, &link.id).await?;
        Ok::<_, sqlx::Error>(guest_token)
    };
    match joined.await {
        Ok(guest_token) => (
            StatusCode::CREATED,
            [(header::CACHE_CONTROL, "private, no-store")],
            Json(json!({ "token": guest_token })),
        )
            .into_response(),
        Err(e) => {
            tracing::error!(error = %e, "failed to add guest");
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
    let release = match &shared.release_id {
        Some(id) => releases::get_by_id(&state.pool, id).await?,
        None => {
            releases::get_latest_published(&state.pool, &shared.project_id, &shared.channel_id)
                .await?
        }
    };
    let release = match release {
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
        updates: shared.release_id.is_none(),
        server_url: state.config.base_url.clone(),
        name: project.name,
        description: project.description,
        package_name: project.package_name,
        release,
    }))
}
