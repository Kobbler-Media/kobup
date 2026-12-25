use uuid::Uuid;

use super::hash_token;
use crate::DbPool;

pub async fn create(
    pool: &DbPool,
    user_id: &str,
    token: &str,
    scope: &str,
    expires_at: Option<&str>,
) -> super::Result<String> {
    let id = Uuid::now_v7().to_string();
    let token_hash = hash_token(token);
    sqlx::query!(
        "INSERT INTO auth_tokens (id, user_id, token_hash, scope, expires_at) VALUES (?, ?, ?, ?, ?)",
        id,
        user_id,
        token_hash,
        scope,
        expires_at,
    )
    .execute(pool)
    .await?;
    Ok(id)
}

/// Validate a token with the given scope. Returns the user_id if valid.
pub async fn validate_token(
    pool: &DbPool,
    token: &str,
    scope: &str,
) -> super::Result<Option<String>> {
    if token.is_empty() {
        return Ok(None);
    }
    let token_hash = hash_token(token);
    let row = sqlx::query_scalar!(
        "SELECT user_id FROM auth_tokens WHERE token_hash = ? AND scope = ? AND revoked = 0 AND (expires_at IS NULL OR expires_at > datetime('now'))",
        token_hash,
        scope,
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub struct SignedIn {
    pub user_id: String,
    pub role: String,
    /// Sees only the projects in `user_projects`.
    pub limited: bool,
}

/// Validate a token with the given scope. Returns who it belongs to if valid.
pub async fn validate_with_user(
    pool: &DbPool,
    token: &str,
    scope: &str,
) -> super::Result<Option<SignedIn>> {
    if token.is_empty() {
        return Ok(None);
    }
    let token_hash = hash_token(token);
    sqlx::query_as!(
        SignedIn,
        r#"SELECT u.id AS user_id, u.role, u.limited AS "limited: bool" FROM auth_tokens t JOIN users u ON u.id = t.user_id WHERE t.token_hash = ? AND t.scope = ? AND t.revoked = 0 AND (t.expires_at IS NULL OR t.expires_at > datetime('now'))"#,
        token_hash,
        scope,
    )
    .fetch_optional(pool)
    .await
}

/// Devices in use stay signed in; one that stops checking in lapses.
pub async fn renew_device(pool: &DbPool, token: &str) -> super::Result<()> {
    let token_hash = hash_token(token);
    sqlx::query!(
        "UPDATE auth_tokens SET expires_at = datetime('now', '+365 days') WHERE token_hash = ? AND scope = 'device' AND revoked = 0 AND expires_at > datetime('now')",
        token_hash,
    )
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn revoke_by_token(pool: &DbPool, token: &str) -> super::Result<bool> {
    let token_hash = hash_token(token);
    let result = sqlx::query!(
        "UPDATE auth_tokens SET revoked = 1 WHERE token_hash = ? AND revoked = 0",
        token_hash,
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}
