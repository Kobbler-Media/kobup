use std::path::PathBuf;

use crate::repositories::{artifacts, projects};
use crate::storage::LocalStorage;
use crate::{DbPool, apk, apk_icon};

#[derive(Debug, thiserror::Error)]
enum RefreshError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Icon(#[from] apk_icon::IconError),
}

/// Takes the project's icon from its APK unless an admin uploaded one. A release is worth
/// keeping without an icon, so failures are only logged.
pub async fn refresh(pool: &DbPool, storage: &LocalStorage, project_id: &str) {
    if let Err(e) = try_refresh(pool, storage, project_id).await {
        tracing::warn!(project_id, error = %e, "could not take the project icon from its APK");
    }
}

async fn try_refresh(
    pool: &DbPool,
    storage: &LocalStorage,
    project_id: &str,
) -> Result<(), RefreshError> {
    let Some(project) = projects::get_by_id(pool, project_id).await? else {
        return Ok(());
    };
    if project.icon_custom {
        return Ok(());
    }
    let Some(apk) = artifacts::icon_source_path(pool, project_id).await? else {
        return Ok(());
    };
    let png = apk_icon::from_file(PathBuf::from(apk)).await?;
    store(pool, storage, project_id, &png, false).await?;
    Ok(())
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub async fn store(
    pool: &DbPool,
    storage: &LocalStorage,
    project_id: &str,
    data: &[u8],
    custom: bool,
) -> Result<(), StoreError> {
    let path = storage.store_icon(project_id, data).await?;
    let version = &apk::compute_sha256(data)[..12];
    let icon = projects::Icon {
        path: &path,
        version,
        custom,
    };
    projects::set_icon(pool, project_id, icon).await?;
    Ok(())
}

/// Projects released before icons were extracted get theirs on the next start.
pub async fn backfill(pool: &DbPool, storage: &LocalStorage) {
    match projects::list(pool).await {
        Ok(projects) => {
            for project in projects.iter().filter(|p| p.icon_path.is_none()) {
                refresh(pool, storage, &project.id).await;
            }
        }
        Err(e) => tracing::error!(error = %e, "failed to list projects for icon backfill"),
    }
}
