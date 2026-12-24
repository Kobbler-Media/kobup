use uuid::Uuid;

use super::hash_token;
use crate::DbPool;

pub struct GuestApp {
    pub project_id: String,
    pub channel: String,
}

pub async fn find(pool: &DbPool, token: &str) -> super::Result<Option<String>> {
    if token.is_empty() {
        return Ok(None);
    }
    let token_hash = hash_token(token);
    sqlx::query_scalar!("SELECT id FROM guests WHERE token_hash = ?", token_hash)
        .fetch_optional(pool)
        .await
}

pub async fn create(pool: &DbPool, token: &str) -> super::Result<String> {
    let id = Uuid::now_v7().to_string();
    let token_hash = hash_token(token);
    sqlx::query!(
        "INSERT INTO guests (id, token_hash) VALUES (?, ?)",
        id,
        token_hash,
    )
    .execute(pool)
    .await?;
    Ok(id)
}

pub async fn add_link(pool: &DbPool, guest_id: &str, share_link_id: &str) -> super::Result<()> {
    sqlx::query!(
        "INSERT INTO guest_links (guest_id, share_link_id) VALUES (?, ?) ON CONFLICT DO NOTHING",
        guest_id,
        share_link_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// What a guest's live links reach. The newest link wins when two are for the same project.
pub async fn apps(pool: &DbPool, guest_id: &str) -> super::Result<Vec<GuestApp>> {
    let mut apps = sqlx::query_as!(
        GuestApp,
        "SELECT s.project_id, c.name AS channel \
         FROM guest_links g JOIN share_links s ON s.id = g.share_link_id \
         JOIN channels c ON c.id = s.channel_id \
         WHERE g.guest_id = ? AND (s.expires_at IS NULL OR s.expires_at > datetime('now')) \
         ORDER BY s.project_id, s.id DESC",
        guest_id,
    )
    .fetch_all(pool)
    .await?;
    apps.dedup_by(|later, first| later.project_id == first.project_id);
    Ok(apps)
}
