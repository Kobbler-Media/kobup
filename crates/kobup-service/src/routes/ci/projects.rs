use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};

use crate::AppState;
use crate::repositories::projects;
use crate::routes::CiAuth;
use crate::routes::admin::projects::{CreateProjectRequest, detail, get_or_create};

pub async fn create(
    State(state): State<AppState>,
    ci_auth: CiAuth,
    Json(payload): Json<CreateProjectRequest>,
) -> Response {
    // A project-scoped token may link to its own project but never create another.
    if ci_auth.project_id.is_some() {
        return match find(&state, &ci_auth, &payload.slug).await {
            Ok(Some(project)) => detail(&state, project).await,
            Ok(None) => forbidden(),
            Err(resp) => resp,
        };
    }
    get_or_create(&state, payload).await
}

pub async fn get(
    State(state): State<AppState>,
    ci_auth: CiAuth,
    Path(slug): Path<String>,
) -> Response {
    match find(&state, &ci_auth, &slug).await {
        Ok(Some(project)) => detail(&state, project).await,
        Ok(None) => (StatusCode::NOT_FOUND, "project not found").into_response(),
        Err(resp) => resp,
    }
}

async fn find(
    state: &AppState,
    ci_auth: &CiAuth,
    slug: &str,
) -> Result<Option<projects::Project>, Response> {
    let project = projects::get_by_slug(&state.pool, slug)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "failed to get project");
            (StatusCode::INTERNAL_SERVER_ERROR, "failed to get project").into_response()
        })?;
    match (&project, &ci_auth.project_id) {
        (Some(p), Some(scoped)) if p.id != *scoped => Err(forbidden()),
        _ => Ok(project),
    }
}

fn forbidden() -> Response {
    (
        StatusCode::FORBIDDEN,
        "CI token is not authorized for this project",
    )
        .into_response()
}
