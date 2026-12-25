use uuid::Uuid;

use crate::DbPool;

#[derive(Debug, Clone)]
pub struct GithubRelease {
    pub id: String,
    pub project_id: String,
    pub tag: String,
    pub notes: Option<String>,
    pub prerelease: bool,
    pub published_at: String,
    pub assets_json: String,
    pub version_code: Option<i64>,
}

pub struct IndexedRelease {
    pub tag: String,
    pub notes: Option<String>,
    pub prerelease: bool,
    pub published_at: String,
    pub assets_json: String,
}

pub async fn list(pool: &DbPool, project_id: &str) -> super::Result<Vec<GithubRelease>> {
    sqlx::query_as!(
        GithubRelease,
        r#"SELECT id, project_id, tag, notes, prerelease as "prerelease: bool", published_at, assets_json, version_code FROM github_releases WHERE project_id = ? ORDER BY published_at DESC"#,
        project_id,
    )
    .fetch_all(pool)
    .await
}

/// Makes the index what GitHub has now, keeping the ids devices may be holding.
pub async fn replace(
    pool: &DbPool,
    project_id: &str,
    releases: &[IndexedRelease],
) -> super::Result<()> {
    let mut tx = pool.begin().await?;
    let known = sqlx::query!(
        "SELECT id, tag FROM github_releases WHERE project_id = ?",
        project_id,
    )
    .fetch_all(&mut *tx)
    .await?;
    for gone in known
        .iter()
        .filter(|k| !releases.iter().any(|r| r.tag == k.tag))
    {
        sqlx::query!("DELETE FROM github_releases WHERE id = ?", gone.id)
            .execute(&mut *tx)
            .await?;
    }
    for release in releases {
        let id = Uuid::now_v7().to_string();
        sqlx::query!(
            "INSERT INTO github_releases (id, project_id, tag, notes, prerelease, published_at, assets_json) VALUES (?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (project_id, tag) DO UPDATE SET notes = excluded.notes, prerelease = excluded.prerelease, \
             published_at = excluded.published_at, assets_json = excluded.assets_json",
            id,
            project_id,
            release.tag,
            release.notes,
            release.prerelease,
            release.published_at,
            release.assets_json,
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn set_version_code(pool: &DbPool, id: &str, version_code: i64) -> super::Result<()> {
    sqlx::query!(
        "UPDATE github_releases SET version_code = ? WHERE id = ?",
        version_code,
        id,
    )
    .execute(pool)
    .await?;
    Ok(())
}
