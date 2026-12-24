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
    /// Set when the link is for one version rather than whatever is latest.
    pub version_name: Option<String>,
    /// Kobup installs following this link.
    pub devices: i64,
    pub expires_at: Option<String>,
    pub last_used_at: Option<String>,
    pub created_at: String,
}

pub struct OpenedLink {
    pub id: String,
    pub project_id: String,
    pub channel_id: String,
    pub release_id: Option<String>,
}

pub struct CreateShareLink<'a> {
    pub project_id: &'a str,
    pub channel_id: &'a str,
    pub release_id: Option<&'a str>,
    pub name: &'a str,
    pub token: &'a str,
    pub expires_at: Option<&'a str>,
}

pub async fn list(pool: &DbPool, project_id: &str) -> super::Result<Vec<ShareLink>> {
    sqlx::query_as!(
        ShareLink,
        r#"SELECT s.id, s.name, c.name AS channel, r.version_name AS "version_name?: String",
         (SELECT COUNT(*) FROM guest_links g WHERE g.share_link_id = s.id) AS "devices!: i64",
         s.expires_at, s.last_used_at, s.created_at
         FROM share_links s JOIN channels c ON c.id = s.channel_id
         LEFT JOIN releases r ON r.id = s.release_id
         WHERE s.project_id = ? ORDER BY s.created_at DESC, s.id DESC"#,
        project_id,
    )
    .fetch_all(pool)
    .await
}

pub async fn create(pool: &DbPool, link: CreateShareLink<'_>) -> super::Result<String> {
    let id = Uuid::now_v7().to_string();
    let token_hash = hash_token(link.token);
    sqlx::query!(
        "INSERT INTO share_links (id, project_id, channel_id, release_id, name, token_hash, expires_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        id,
        link.project_id,
        link.channel_id,
        link.release_id,
        link.name,
        token_hash,
        link.expires_at,
    )
    .execute(pool)
    .await?;
    Ok(id)
}

pub async fn open(pool: &DbPool, token: &str) -> super::Result<Option<OpenedLink>> {
    let token_hash = hash_token(token);
    sqlx::query_as!(
        OpenedLink,
        "UPDATE share_links SET last_used_at = datetime('now') \
         WHERE token_hash = ? AND (expires_at IS NULL OR expires_at > datetime('now')) \
         RETURNING id, project_id, channel_id, release_id",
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
