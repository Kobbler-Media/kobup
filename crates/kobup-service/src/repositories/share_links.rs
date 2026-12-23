use serde::Serialize;
use uuid::Uuid;

use super::hash_token;
use crate::DbPool;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareLink {
    pub id: String,
    pub name: String,
    pub channel: String,
    pub expires_at: Option<String>,
    pub last_used_at: Option<String>,
    pub created_at: String,
}

pub struct SharedProject {
    pub project_id: String,
    pub channel_id: String,
}

pub async fn list(pool: &DbPool, project_id: &str) -> super::Result<Vec<ShareLink>> {
    sqlx::query_as!(
        ShareLink,
        "SELECT s.id, s.name, c.name AS channel, s.expires_at, s.last_used_at, s.created_at \
         FROM share_links s JOIN channels c ON c.id = s.channel_id \
         WHERE s.project_id = ? ORDER BY s.created_at DESC, s.id DESC",
        project_id,
    )
    .fetch_all(pool)
    .await
}

pub async fn create(
    pool: &DbPool,
    project_id: &str,
    channel_id: &str,
    name: &str,
    token: &str,
    expires_at: Option<&str>,
) -> super::Result<String> {
    let id = Uuid::now_v7().to_string();
    let token_hash = hash_token(token);
    sqlx::query!(
        "INSERT INTO share_links (id, project_id, channel_id, name, token_hash, expires_at) VALUES (?, ?, ?, ?, ?, ?)",
        id,
        project_id,
        channel_id,
        name,
        token_hash,
        expires_at,
    )
    .execute(pool)
    .await?;
    Ok(id)
}

pub async fn open(pool: &DbPool, token: &str) -> super::Result<Option<SharedProject>> {
    let token_hash = hash_token(token);
    sqlx::query_as!(
        SharedProject,
        "UPDATE share_links SET last_used_at = datetime('now') \
         WHERE token_hash = ? AND (expires_at IS NULL OR expires_at > datetime('now')) \
         RETURNING project_id, channel_id",
        token_hash,
    )
    .fetch_optional(pool)
    .await
}

pub async fn delete(pool: &DbPool, id: &str) -> super::Result<bool> {
    let result = sqlx::query!("DELETE FROM share_links WHERE id = ?", id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}
